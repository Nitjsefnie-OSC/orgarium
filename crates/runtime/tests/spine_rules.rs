use runtime::spine::{Key, Tab, spine};
use runtime::{Config, ConfigFile, Look, Query, Sources};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use testkit::{Machine, Rng, Rule, Transition, cases};

const NOTEBOOKS: [&str; 3] = ["a", "b", "c"];
const DIRS: [&str; 3] = ["", "x", "inbox"];

/// The config's text, run through the real writer and parser at every step, and the
/// spine it gives.
#[derive(Clone)]
struct Spine {
    text: String,
    config: Config,
    tabs: Vec<Tab>,
}

#[derive(Clone, Debug)]
enum Step {
    Notebook(usize),
    View(usize, usize, &'static str),
    Move(usize, usize),
    Remove(usize),
}

impl fmt::Debug for Spine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let root = root().display().to_string();
        write!(f, "{:?}", self.text.replace(&root, "~"))
    }
}

fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        for n in NOTEBOOKS {
            std::fs::create_dir_all(dir.join(n)).unwrap();
        }
        runtime::canonicalize(&dir).unwrap()
    })
}

fn with_file<T>(text: &str, f: impl FnOnce(&ConfigFile) -> T) -> (T, String) {
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let path = root().join(format!("config-{n}.toml"));
    std::fs::write(&path, text).unwrap();
    let file = ConfigFile { path, home: None };
    let out = f(&file);
    let text = std::fs::read_to_string(&file.path).unwrap();
    std::fs::remove_file(&file.path).unwrap();
    (out, text)
}

impl Spine {
    fn of(text: String) -> Spine {
        let config = with_file(&text, ConfigFile::load).0.unwrap();
        let tabs = spine(&config);
        Spine { text, config, tabs }
    }
}

fn apply(now: &mut Spine, step: &Step) -> Vec<()> {
    let (_, text) = with_file(&now.text, |file| match step {
        Step::Notebook(n) => file.add_notebook(&root().join(NOTEBOOKS[*n])).map(drop),
        Step::View(id, n, dir) => {
            let query = Query {
                sources: Sources::Folders(vec![root().join(NOTEBOOKS[*n]).join(dir)]),
                filter: None,
            };
            file.add_view(&format!("v{id}"), &query, None, &Look::default())
        }
        Step::Move(from, to) => file.move_tab(*from, *to).map(drop),
        Step::Remove(at) => file.remove_tab(*at).map(drop),
    });
    *now = Spine::of(text);
    Vec::new()
}

fn choose(now: &Spine, rng: &mut Rng) -> Step {
    let n = now.config.tabs.len();
    match rng.below(6) {
        0 => Step::Notebook(rng.below(NOTEBOOKS.len())),
        1 | 2 => Step::View(
            rng.below(4),
            rng.below(NOTEBOOKS.len()),
            DIRS[rng.below(DIRS.len())],
        ),
        3 | 4 if n > 0 => Step::Move(rng.below(n), rng.below(n)),
        _ if n > 0 => Step::Remove(rng.below(n)),
        _ => Step::Notebook(rng.below(NOTEBOOKS.len())),
    }
}

type T<'a> = Transition<'a, Spine, Step, ()>;

fn keys_follow_their_tabs(t: &T) -> Result<(), String> {
    let (before, after) = (&t.before.tabs, &t.after.tabs);
    for (i, tab) in after.iter().enumerate() {
        if after[..i].iter().any(|o| o.key() == tab.key()) {
            return Err(format!("two tabs are {:?}", tab.key()));
        }
    }
    if matches!(t.step, Step::Remove(_)) {
        return Ok(());
    }
    let user = |tabs: &[Tab], key: &Key| {
        let on = tabs.iter().find(|t| t.key() == key);
        on.and_then(Tab::user).cloned()
    };
    for tab in &after[2..] {
        let was = user(before, tab.key());
        if was.is_some() && was.as_ref() != tab.user() {
            return Err(format!("{:?} was {was:?}, is {:?}", tab.key(), tab.user()));
        }
    }
    Ok(())
}

const RULES: &[Rule<Spine, Step, ()>] = &[("a key stays with its tab", keys_follow_their_tabs)];

const SPINE: Machine<Spine, Step, ()> = Machine {
    open: |_| {
        let notebooks = NOTEBOOKS.map(|n| format!("[[tab]]\nnotebook = {:?}\n", root().join(n)));
        Spine::of(notebooks.concat())
    },
    choose,
    apply,
    rules: RULES,
};

#[test]
fn random_configs_keep_each_key_with_its_tab() {
    SPINE.explore("spine", cases(16, 1000), 16);
}

#[test]
fn the_rule_can_fail() {
    let a = root().join("a").display().to_string();
    let good = Spine::of(format!(
        "[[tab]]\nnotebook = {a:?}\n\n[[tab]]\nid = \"v0\"\nfolders = [{:?}]\n\n\
         [[tab]]\nid = \"v1\"\nfolders = [{:?}]\n",
        format!("{a}/x"),
        format!("{a}/inbox"),
    ));
    let mut swapped = good.clone();
    let user = |i: usize| good.tabs[i].user().cloned().unwrap();
    let (runtime::Tab::View { id: v0, .. }, runtime::Tab::View { id: v1, .. }) = (user(3), user(4))
    else {
        unreachable!()
    };
    let renamed = |i: usize, id: &str| match user(i) {
        runtime::Tab::View {
            query, inbox, look, ..
        } => Tab::of_config(runtime::Tab::View {
            id: id.to_owned(),
            query,
            inbox,
            look,
        }),
        runtime::Tab::Notebook { .. } => unreachable!(),
    };
    swapped.tabs[3] = renamed(4, &v0);
    swapped.tabs[4] = renamed(3, &v1);
    let t = Transition {
        before: &good,
        step: &Step::Move(1, 2),
        effects: &[],
        after: &swapped,
    };
    assert!(
        keys_follow_their_tabs(&t).is_err(),
        "{} cannot fail",
        RULES[0].0
    );
    let fine = Transition { after: &good, ..t };
    assert!(keys_follow_their_tabs(&fine).is_ok());
}
