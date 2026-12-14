use runtime::spine::{Key, Note, Put, Tab, lit, spine};
use runtime::{Config, ConfigFile, Look, Query, Sources};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use testkit::{Machine, Rng, Rule, Transition, cases};

const NOTEBOOKS: [&str; 3] = ["a", "b", "c"];
const DIRS: [&str; 4] = ["", "x", "x/y", "inbox"];

type Folder = (usize, &'static str);

/// The config's text, run through the real writer and parser at every step, with the
/// spine it gives and where each of its tabs puts things.
#[derive(Clone)]
struct Spine {
    text: String,
    config: Config,
    tabs: Vec<Tab>,
    puts: Vec<Option<Put>>,
}

#[derive(Clone, Debug)]
enum Step {
    Notebook(usize),
    View {
        id: usize,
        folders: Vec<Folder>,
        filter: bool,
        inbox: Option<Folder>,
    },
    Move(usize, usize),
    Remove(usize),
    Inbox(Folder),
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

fn folder((n, dir): Folder) -> PathBuf {
    let folder = root().join(NOTEBOOKS[n]);
    if dir.is_empty() {
        folder
    } else {
        folder.join(dir)
    }
}

impl Spine {
    fn of(text: String) -> Spine {
        let config = with_file(&text, ConfigFile::load).0.unwrap();
        let tabs = spine(&config);
        let puts = tabs.iter().map(|t| t.put(&tabs)).collect();
        Spine {
            text,
            config,
            tabs,
            puts,
        }
    }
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

fn apply(now: &mut Spine, step: &Step) -> Vec<()> {
    let (_, text) = with_file(&now.text, |file| match step {
        Step::Notebook(n) => file.add_notebook(&folder((*n, ""))).map(drop),
        Step::View {
            id,
            folders,
            filter,
            inbox,
        } => {
            let sources = match folders.is_empty() {
                true => Sources::All,
                false => Sources::Folders(folders.iter().copied().map(folder).collect()),
            };
            let query = Query {
                sources,
                filter: filter.then(|| "#t".to_owned()),
            };
            let inbox = inbox.map(folder);
            let id = format!("v{id}");
            file.add_view(&id, &query, inbox.as_deref(), &Look::default())
        }
        Step::Move(from, to) => file.move_tab(*from, *to).map(drop),
        Step::Remove(at) => file.remove_tab(*at).map(drop),
        Step::Inbox(at) => {
            let tabs = now.text.find("[[tab]]").unwrap_or(now.text.len());
            let inbox = format!("inbox = {:?}\n", folder(*at).display().to_string());
            std::fs::write(&file.path, inbox + &now.text[tabs..])
        }
    });
    *now = Spine::of(text);
    Vec::new()
}

fn choose(now: &Spine, rng: &mut Rng) -> Step {
    let n = now.config.tabs.len();
    let folder = |rng: &mut Rng| (rng.below(NOTEBOOKS.len()), DIRS[rng.below(DIRS.len())]);
    match rng.below(10) {
        0 => Step::Notebook(rng.below(NOTEBOOKS.len())),
        1..=4 => {
            let many = [1, 1, 0, 2][rng.below(4)];
            let folders = (0..many).map(|_| folder(rng)).collect();
            Step::View {
                id: rng.below(6),
                folders,
                filter: many == 0 || rng.one_in(4),
                inbox: rng.one_in(2).then(|| folder(rng)),
            }
        }
        5..=7 if n > 0 => Step::Move(rng.below(n), rng.below(n)),
        8 if n > 0 => Step::Remove(rng.below(n)),
        _ => Step::Inbox(folder(rng)),
    }
}

fn under(path: &Path, spine: &[Tab]) -> Option<PathBuf> {
    let root = spine
        .iter()
        .filter_map(Tab::root)
        .find(|r| path.starts_with(r));
    root.map(Path::to_path_buf)
}

type T<'a> = Transition<'a, Spine, Step, ()>;

fn keeps_only_where_it_lists(t: &T) -> Result<(), String> {
    let spine = &t.after.tabs;
    for (tab, put) in spine.iter().zip(&t.after.puts) {
        let Some(put) = put else { continue };
        let reach = tab.reach(spine);
        let lists = reach.is_some_and(|r| put.dir.starts_with(&r.folder));
        let path = put.dir.join("new.org");
        let notebook = under(&put.dir, spine);
        let note = Note {
            path: &path,
            notebook: notebook.as_deref(),
        };
        let shows = lit(note, None, spine);
        let named = if lists { tab.key() } else { shows.key() };
        if put.tab != *named {
            return Err(format!(
                "{:?} puts into {:?} and names {:?}, not {named:?}",
                tab.key(),
                put.dir,
                put.tab
            ));
        }
    }
    Ok(())
}

fn lands_in_a_notebook(t: &T) -> Result<(), String> {
    let spine = &t.after.tabs;
    for (tab, put) in spine.iter().zip(&t.after.puts) {
        match put {
            Some(put) if under(&put.dir, spine).is_none() => {
                return Err(format!("{:?} puts into {:?}", tab.key(), put.dir));
            }
            None if t.after.config.notebooks().next().is_some() => {
                return Err(format!("{:?} puts nowhere", tab.key()));
            }
            _ => {}
        }
    }
    Ok(())
}

fn lists_notebooks_and_folder_views(t: &T) -> Result<(), String> {
    let config = &t.after.config;
    let roots: Vec<_> = config.notebooks().collect();
    let listed = |tab: &runtime::Tab| match tab {
        runtime::Tab::Notebook { .. } => true,
        runtime::Tab::View { query, .. } => match (&query.sources, &query.filter) {
            (Sources::Folders(one), None) => {
                one.len() == 1 && roots.iter().any(|r| one[0].starts_with(r))
            }
            _ => false,
        },
    };
    let want: Vec<_> = config.tabs.iter().filter(|t| listed(t)).collect();
    let got: Vec<_> = t.after.tabs[2..].iter().filter_map(Tab::user).collect();
    let built_in = [Key::Home, Key::Inbox];
    if got != want
        || t.after
            .tabs
            .iter()
            .map(Tab::key)
            .take(2)
            .ne(built_in.iter())
    {
        let keys: Vec<_> = t.after.tabs.iter().map(Tab::key).collect();
        return Err(format!("the spine is {keys:?}"));
    }
    Ok(())
}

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

const RULES: &[Rule<Spine, Step, ()>] = &[
    (
        "a tab keeps what it puts only where it lists it",
        keeps_only_where_it_lists,
    ),
    ("what a tab puts lands in a notebook", lands_in_a_notebook),
    (
        "the spine lists the notebooks and the folder views, in order",
        lists_notebooks_and_folder_views,
    ),
    ("a key stays with its tab", keys_follow_their_tabs),
];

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
fn random_configs_keep_the_spine_s_rules() {
    SPINE.explore("spine", cases(16, 1000), 16);
}

#[test]
fn every_rule_can_fail() {
    let one = |t: &str| Spine::of(t.to_owned());
    let a = folder((0, "")).display().to_string();
    let views = format!(
        "[[tab]]\nnotebook = {a:?}\n\n[[tab]]\nid = \"v0\"\nfolders = [{:?}]\n\n\
         [[tab]]\nid = \"v1\"\nfolders = [{:?}]\n",
        format!("{a}/x"),
        format!("{a}/inbox"),
    );
    let good = one(&views);
    let mut wrong_tab = good.clone();
    wrong_tab.puts[2].as_mut().unwrap().tab = Key::Home;
    let mut nowhere = good.clone();
    nowhere.puts[3].as_mut().unwrap().dir = PathBuf::from("/elsewhere");
    let mut missing = good.clone();
    missing.tabs.pop();
    let mut swapped = good.clone();
    swapped.tabs.swap(3, 4);
    let (k3, k4) = (good.tabs[3].key().clone(), good.tabs[4].key().clone());
    swapped.tabs[3] = with_key(&swapped.tabs[3], k3);
    swapped.tabs[4] = with_key(&swapped.tabs[4], k4);
    let cases = [(0, wrong_tab), (1, nowhere), (2, missing), (3, swapped)];
    for (rule, after) in cases {
        let t = Transition {
            before: &good,
            step: &Step::Move(1, 2),
            effects: &[],
            after: &after,
        };
        assert!(
            (RULES[rule].1)(&t).is_err(),
            "{} cannot fail",
            RULES[rule].0
        );
        let fine = Transition { after: &good, ..t };
        assert!((RULES[rule].1)(&fine).is_ok(), "{}", RULES[rule].0);
    }
}

fn with_key(tab: &Tab, key: Key) -> Tab {
    let Key::View(id) = key else { unreachable!() };
    let Some(runtime::Tab::View {
        query, inbox, look, ..
    }) = tab.user().cloned()
    else {
        unreachable!()
    };
    Tab::of_config(runtime::Tab::View {
        id,
        query,
        inbox,
        look,
    })
}
