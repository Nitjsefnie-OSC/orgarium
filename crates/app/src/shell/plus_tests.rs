use super::drawer_tests::click;
use super::frame::Frame;
use super::notebook_page_tests::drawn;
use super::plus::{Folders, PLUS, Plus};
use super::plus_view::{CANCEL, CREATE, OFFER, THEME};
use super::tests::{app, cmd, frame, real};
use gpui::{Entity, Focusable, VisualTestContext, px, size};
use runtime::spine::Key;
use runtime::{ConfigFile, Tab};
use std::fs;
use std::path::{Path, PathBuf};
use ui_kit::{Controls, PromptField};

const CONFIG: &str = "[[tab]]\nnotebook = \"~/notes\"\n\n\
    [[tab]]\nnotebook = \"~/src/a\"\nname = \"A\"\n\n\
    [[tab]]\nnotebook = \"~/src/b\"\ntheme = \"red\"\n\n\
    [[tab]]\nid = \"recipes\"\nfolders = [\"~/notes/recipes\"]\n";

type Field = fn(&Plus) -> &Entity<PromptField>;

struct Card<'a> {
    cx: &'a mut VisualTestContext,
    file: ConfigFile,
    home: PathBuf,
}

fn card<'a>(app: &'a mut gpui::TestAppContext, home: &Path) -> Card<'a> {
    for folder in [
        "notes/recipes",
        "notes/work",
        "src/a",
        "src/b",
        "Notes/taken",
        "loose",
    ] {
        fs::create_dir_all(home.join(folder)).unwrap();
    }
    let file = ConfigFile {
        path: home.join("config/config.toml"),
        home: Some(home.to_path_buf()),
    };
    fs::create_dir_all(home.join("config")).unwrap();
    fs::write(&file.path, CONFIG).unwrap();
    app.update(|cx| {
        crate::init(cx);
        super::registry::set_config_file_for_test(file.clone(), cx);
        let config = super::notebooks::read_config_in(Some(file.clone())).unwrap();
        super::registry::set_config(config, cx);
    });
    let (_, cx) = app.add_window_view(Frame::dashboard);
    cx.simulate_resize(size(px(1000.), px(760.)));
    cx.run_until_parked();
    click(cx, "tab-add");
    let home = home.to_path_buf();
    Card { cx, file, home }
}

impl Card<'_> {
    fn plus(&mut self) -> Option<Entity<Plus>> {
        frame(self.cx).read_with(self.cx, |f, _| f.plus_card())
    }

    fn field(&mut self, pick: Field) -> Entity<PromptField> {
        let plus = self.plus().expect("the card is open");
        plus.read_with(self.cx, |p, _| pick(p).clone())
    }

    fn retype(&mut self, pick: Field, text: &str) {
        let field = self.field(pick);
        self.cx
            .update(|window, cx| window.focus(&field.focus_handle(cx), cx));
        self.cx.simulate_keystrokes(&cmd("a"));
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn error(&mut self, pick: Field) -> Option<String> {
        let field = self.field(pick);
        field.read_with(self.cx, |f, _| f.error().map(|e| e.to_string()))
    }

    fn ready(&mut self) -> bool {
        let plus = self.plus().expect("the card is open");
        plus.read_with(self.cx, |p, cx| !p.busy && p.plan(cx).is_some())
    }

    fn said(&mut self) -> Option<String> {
        drawn(self.cx, OFFER);
        let c = |cx: &gpui::App| {
            cx.global::<Controls>()
                .texts
                .get(OFFER)
                .map(|t| t.to_string())
        };
        self.cx
            .update(|_, cx| c(cx))
            .filter(|_| drawn(self.cx, OFFER))
    }

    fn existing(&mut self, rel: &str) {
        let (plus, folder) = (self.plus().unwrap(), self.home.join(rel));
        self.cx
            .update(|window, cx| plus.update(cx, |p, cx| p.existing(folder, window, cx)));
        self.cx.run_until_parked();
    }

    fn page(&mut self) -> Key {
        frame(self.cx).read_with(self.cx, |f, cx| f.lit(cx))
    }

    fn tabs(&self) -> Vec<String> {
        let config = self.file.load().unwrap();
        assert!(config.problems.is_empty(), "{:?}", config.problems);
        let at = |p: &Path| p.strip_prefix(&self.home).unwrap().display().to_string();
        let each = config.tabs.iter().map(|t| match t {
            Tab::Notebook { root, look } => format!("{} {:?}", at(root), look.name),
            Tab::View { id, look, .. } => format!("{id} {:?} {:?}", look.name, look.theme),
        });
        each.collect()
    }
}

fn name(p: &Plus) -> &Entity<PromptField> {
    &p.name
}

fn path(p: &Plus) -> &Entity<PromptField> {
    &p.path
}

fn id(p: &Plus) -> &Entity<PromptField> {
    &p.id
}

const BEFORE: [&str; 4] = [
    "notes None",
    "src/a Some(\"A\")",
    "src/b None",
    "recipes None None",
];

#[test]
fn new_notebook_makes_its_folder_as_named_tracks_it_and_shows_its_page() {
    type Act = fn(&mut Card);
    let typed: Act = |c| c.cx.simulate_input("Plan");
    let moved: Act = |c| {
        c.cx.simulate_input("Plan");
        c.retype(path, "~/elsewhere/plans");
    };
    let themed: Act = |c| {
        c.cx.simulate_input("Plan");
        click(c.cx, THEME);
        click(c.cx, &format!("{THEME}-1"));
    };
    let cases: [(&str, Act, &str, &str, Option<&str>); 3] = [
        (
            "named as typed",
            typed,
            "Notes/Plan",
            "Notes/Plan None",
            None,
        ),
        (
            "put elsewhere",
            moved,
            "elsewhere/plans",
            "elsewhere/plans Some(\"Plan\")",
            None,
        ),
        (
            "with a theme",
            themed,
            "Notes/Plan",
            "Notes/Plan None",
            Some("red"),
        ),
    ];
    for (what, act, folder, tab, theme) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let mut c = card(&mut app, &real(&dir));
        assert!(!c.ready(), "{what}: nothing to create before a name");
        act(&mut c);
        click(c.cx, CREATE);
        assert!(c.plus().is_none(), "{what}: the card closes");
        let made = c.home.join(folder);
        assert!(made.is_dir(), "{what}: the folder is made");
        let mut want: Vec<_> = BEFORE.map(str::to_owned).to_vec();
        want.push(tab.to_owned());
        assert_eq!(c.tabs(), want, "{what}");
        let last = c.file.load().unwrap().tabs.pop().unwrap();
        assert_eq!(last.look().theme.as_deref(), theme, "{what}");
        let tab = format!("tab-{}", runtime::encode_path(&made));
        assert_eq!(c.page(), Key::Notebook(made), "{what}: its page shows");
        assert!(drawn(c.cx, &tab), "{what}: the spine has its tab");
    }
}

#[test]
fn a_name_or_folder_that_cannot_be_made_says_why_as_typed_and_the_disk_has_the_last_word() {
    type Act = fn(&mut Card);
    let cases: [(&str, Act, Field, &str); 4] = [
        (
            "taken",
            |c| c.cx.simulate_input("Taken"),
            name,
            "Taken is there already",
        ),
        (
            "a character",
            |c| c.cx.simulate_input("a:b"),
            name,
            "A name cannot hold ':'.",
        ),
        (
            "reserved",
            |c| c.cx.simulate_input("CON"),
            name,
            "Windows keeps the name \"CON\" for itself.",
        ),
        (
            "relative",
            |c| c.retype(path, "notes2"),
            path,
            "Write the folder in full, from ~ or the top.",
        ),
    ];
    for (what, act, field, says) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let mut c = card(&mut app, &real(&dir));
        act(&mut c);
        assert_eq!(c.error(field).as_deref(), Some(says), "{what}");
        assert!(!c.ready(), "{what}: Create is off");
    }
    for folder in ["~/loose", "~/notes/recipes", "~/src"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let mut c = card(&mut app, &real(&dir));
        c.cx.simulate_input("Plan");
        c.retype(path, folder);
        let said = c.said().unwrap_or_default();
        assert!(
            said.ends_with("is there already. Open existing folder… adds it."),
            "{folder}: {said}"
        );
        assert!(!c.ready(), "{folder}: Create is off");
        let view = c.plus().unwrap().read_with(c.cx, |p, _| p.offers_view());
        assert!(!view, "{folder}: and no view is offered");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let mut c = card(&mut app, &real(&dir));
    c.cx.simulate_input("Late");
    fs::create_dir_all(c.home.join("Notes/Late")).unwrap();
    assert!(c.ready(), "the listing was read before it came");
    c.cx.simulate_keystrokes("enter");
    c.cx.run_until_parked();
    assert_eq!(c.error(name).as_deref(), Some("Late is there already"));
    assert!(
        !c.field(name).read_with(c.cx, |f, _| f.waiting()),
        "open to fix"
    );
    assert_eq!(c.tabs(), BEFORE, "nothing is tracked");
}

#[test]
fn a_folder_inside_a_notebook_is_offered_as_a_view_of_it_by_an_id_checked_as_typed() {
    type Act = fn(&mut Card);
    let new: Act = |c| {
        c.cx.simulate_input("Recipes");
        c.retype(path, "~/notes/cooking");
    };
    let old: Act = |c| c.existing("notes/recipes");
    let cases: [(&str, Act, &str, &str, &str); 2] = [
        (
            "a new folder",
            new,
            "recipes-2",
            "recipes-2 Some(\"Recipes\") None",
            "notes/cooking",
        ),
        (
            "an existing one",
            old,
            "recipes-2",
            "recipes-2 None None",
            "notes/recipes",
        ),
    ];
    for (what, act, suggested, tab, folder) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let mut c = card(&mut app, &real(&dir));
        act(&mut c);
        let said = c.said().unwrap_or_default();
        assert!(
            said.contains("is inside the notebook notes"),
            "{what}: {said}"
        );
        let value = c.field(id).read_with(c.cx, |f, cx| f.value(cx));
        assert_eq!(value, suggested, "{what}: an id from its name, free");
        c.retype(id, "recipes");
        assert_eq!(
            c.error(id).as_deref(),
            Some("The view recipes has that id already.")
        );
        assert!(!c.ready(), "{what}");
        c.retype(id, suggested);
        c.cx.simulate_keystrokes("enter");
        c.cx.run_until_parked();
        assert!(c.plus().is_none(), "{what}: the card closes");
        let mut want: Vec<_> = BEFORE.map(str::to_owned).to_vec();
        want.push(tab.to_owned());
        assert_eq!(c.tabs(), want, "{what}");
        assert!(c.home.join(folder).is_dir(), "{what}");
        assert_eq!(
            c.page(),
            Key::View(suggested.into()),
            "{what}: its page shows"
        );
    }
}

#[test]
fn a_folder_holding_notebooks_turns_them_into_views_where_their_tabs_are() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let mut c = card(&mut app, &real(&dir));
    c.existing("src");
    let said = c.said().unwrap_or_default();
    let says = "holds 2 notebooks. Tracking it turns them into views of it: A as a, b as b";
    assert!(said.contains(says), "{said}");
    assert!(
        said.contains("links, tags, and backlinks then span src"),
        "{said}"
    );
    click(c.cx, CREATE);
    assert!(c.plus().is_none());
    let want = [
        "notes None",
        "a Some(\"A\") Some(\"teal\")",
        "b Some(\"b\") Some(\"red\")",
        "recipes None None",
        "src None",
    ];
    let a = note_page::theme::hue_for("a");
    assert_eq!(
        c.tabs(),
        want.map(|t| t.replace("teal", a)),
        "a keeps the hue its name gave it"
    );
    assert_eq!(c.page(), Key::Notebook(c.home.join("src")));
}

#[test]
fn a_free_or_tracked_folder_picked_shows_its_page_and_cancel_or_escape_writes_nothing() {
    let cases: [(&str, &str, bool); 2] = [("free", "loose", true), ("tracked", "notes", false)];
    for (what, folder, added) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let mut c = card(&mut app, &real(&dir));
        c.existing(folder);
        assert!(c.plus().is_none(), "{what}: nothing to ask");
        let mut want: Vec<_> = BEFORE.map(str::to_owned).to_vec();
        want.extend(added.then(|| format!("{folder} None")));
        assert_eq!(c.tabs(), want, "{what}");
        assert_eq!(c.page(), Key::Notebook(c.home.join(folder)), "{what}");
        let tab = format!("tab-{}", runtime::encode_path(&c.home.join(folder)));
        assert!(drawn(c.cx, &tab), "{what}: the spine has its tab");
    }
    type Act = fn(&mut Card);
    let leaves: [(&str, Act); 3] = [
        ("Cancel", |c| click(c.cx, CANCEL)),
        ("Escape in a field", |c| {
            c.cx.simulate_keystrokes("P escape")
        }),
        ("Escape on a button", |c| {
            let create = c
                .plus()
                .unwrap()
                .read_with(c.cx, |p, _| p.buttons[1].clone());
            c.cx.update(|window, cx| window.focus(&create, cx));
            c.cx.simulate_keystrokes("escape");
        }),
    ];
    for (what, leave) in leaves {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let mut c = card(&mut app, &real(&dir));
        assert!(drawn(c.cx, PLUS), "{what}");
        leave(&mut c);
        c.cx.run_until_parked();
        assert!(c.plus().is_none(), "{what}");
        assert_eq!(c.tabs(), BEFORE, "{what}");
        assert!(!c.home.join("Notes/P").exists(), "{what}");
    }
}

#[test]
fn a_folder_is_written_in_full_with_every_part_a_name_any_system_takes() {
    let dir = tempfile::tempdir().unwrap();
    let home = real(&dir);
    let there = std::collections::HashSet::from(["taken".to_owned()]);
    let folders = |known: Option<PathBuf>| Folders {
        base: home.join("Notes"),
        home: known,
        there: std::rc::Rc::new(there.clone().into()),
        follow: Default::default(),
    };
    let (with, without) = (folders(Some(home.clone())), folders(None));
    let full = "Write the folder in full, from ~ or the top.";
    let cases: [(&str, &Folders, &str, Result<&str, &str>); 9] = [
        ("under the home", &with, "~/Notes/Plan", Ok("Notes/Plan")),
        ("the home", &with, "~", Ok("")),
        ("empty", &with, "", Err("A folder cannot be empty.")),
        ("relative", &with, "notes", Err(full)),
        ("another user's", &with, "~bob/x", Err(full)),
        ("no home to start from", &without, "~/x", Err(full)),
        (
            "a character",
            &with,
            "~/a:b/Plan",
            Err("A name cannot hold ':'."),
        ),
        (
            "reserved",
            &with,
            "~/CON/x",
            Err("Windows keeps the name \"CON\" for itself."),
        ),
        (
            "taken",
            &with,
            "~/Notes/Taken",
            Err("Taken is there already"),
        ),
    ];
    for (what, folders, text, want) in cases {
        let parts = |p: PathBuf| p.components().collect::<PathBuf>();
        let want = want.map(|rel| parts(home.join(rel))).map_err(str::to_owned);
        assert_eq!(folders.folder(text).map(parts), want, "{what}");
    }
}

#[test]
fn a_picked_folder_waits_unedited_cannot_be_cancelled_midway_and_a_refusal_shows_on_the_card() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let mut c = card(&mut app, &real(&dir));
    let (plus, folder) = (c.plus().unwrap(), c.home.join("notes/work"));
    let waiting = c.cx.update(|window, cx| {
        plus.update(cx, |p, cx| {
            p.existing(folder, window, cx);
            p.close(cx);
            p.name.read(cx).waiting()
        })
    });
    assert!(waiting, "the fields wait for the answer");
    c.cx.run_until_parked();
    assert!(c.plus().is_some(), "and the card stays");
    assert!(
        c.said()
            .unwrap_or_default()
            .contains("is inside the notebook notes")
    );
    fs::write(&c.file.path, "[[tab]\n").unwrap();
    c.existing("loose");
    assert!(c.plus().is_some(), "a refused folder keeps the card");
    drawn(c.cx, "plus-failed");
    let failed =
        c.cx.update(|_, cx| cx.global::<Controls>().texts.get("plus-failed").cloned());
    assert!(
        failed.is_some_and(|f| f.contains("config.toml")),
        "and says why"
    );
    let typed = c.field(name).read_with(c.cx, |f, _| f.error().cloned());
    assert_eq!(typed, None, "not on a field it did not come from");
}
