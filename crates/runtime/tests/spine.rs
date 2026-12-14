use runtime::spine::{Key, Note, Reach, Tab, lit, matches};
use runtime::{Look, Query, Sources};
use std::path::{Path, PathBuf};

fn notebook(root: &str) -> runtime::Tab {
    runtime::Tab::Notebook {
        root: PathBuf::from(root),
        look: Look::default(),
    }
}

fn view(id: &str, sources: Sources, filter: Option<&str>) -> runtime::Tab {
    runtime::Tab::View {
        id: id.to_owned(),
        query: Query {
            sources,
            filter: filter.map(str::to_owned),
        },
        inbox: None,
        look: Look::default(),
    }
}

fn folders(of: &[(&str, &str)]) -> Sources {
    let folder = |&(notebook, dir): &(&str, &str)| Path::new(notebook).join(dir);
    Sources::Folders(of.iter().map(folder).collect())
}

fn spine(config: Vec<runtime::Tab>) -> (Vec<Tab>, Vec<String>) {
    let labels = config.iter().map(|t| match t {
        runtime::Tab::Notebook { root, .. } => root.display().to_string(),
        runtime::Tab::View { id, .. } => id.clone(),
    });
    let built_in = ["Home".to_owned(), "Inbox".to_owned()].into_iter();
    let labels = built_in.chain(labels).collect();
    let inbox = runtime::Config {
        tabs: config.clone(),
        ..Default::default()
    };
    let inbox = Tab::inbox(inbox.inbox_folder());
    let tabs = config.into_iter().map(Tab::of_config);
    ([Tab::HOME, inbox].into_iter().chain(tabs).collect(), labels)
}

fn label(tab: &Tab, spine: &[Tab], labels: &[String]) -> String {
    match spine.iter().position(|t| t.key() == tab.key()) {
        Some(at) => labels[at].clone(),
        None => tab.key().root().unwrap().display().to_string(),
    }
}

#[test]
fn a_note_lights_the_tab_it_came_from_else_the_first_that_shows_it_else_its_notebook_s_else_home() {
    let (spine, labels) = spine(vec![
        view("work", folders(&[("/a", "work")]), None),
        notebook("/a"),
        notebook("/b"),
        view("travel", Sources::All, Some("#travel")),
        view("exams", folders(&[("/b", "")]), Some("#exam")),
        view("everything", Sources::All, None),
    ]);
    let at = |name: &str| &spine[labels.iter().position(|l| l == name).unwrap()];
    let cases: [(&str, Option<&str>, Option<&str>, &str); 14] = [
        ("/a/x.org", Some("/a"), None, "/a"),
        ("/a/work/y.org", Some("/a"), None, "work"),
        ("/a/work/y.org", Some("/a"), Some("/a"), "/a"),
        ("/a/workshop.org", Some("/a"), None, "/a"),
        ("/a/x.org", Some("/a"), Some("work"), "/a"),
        ("/b/z.org", Some("/b"), Some("Home"), "/b"),
        ("/b/z.org", Some("/b"), Some("exams"), "/b"),
        ("/b/z.org", Some("/b"), Some("everything"), "everything"),
        ("/g/n.org", Some("/g"), Some("everything"), "/g"),
        ("/c/l.org", None, None, "Home"),
        ("/a/inbox/n.org", Some("/a"), Some("Inbox"), "Inbox"),
        ("/a/inbox/n.org", Some("/a"), None, "Inbox"),
        ("/a/inbox/n.org", Some("/a"), Some("/a"), "/a"),
        ("/b/z.org", Some("/b"), Some("Inbox"), "/b"),
    ];
    for (path, notebook, from, want) in cases {
        let note = Note {
            path: Path::new(path),
            notebook: notebook.map(Path::new),
        };
        let got = lit(note, from.map(at), &spine);
        assert_eq!(label(&got, &spine, &labels), want, "{path} from {from:?}");
    }
}

#[test]
fn with_notebook_tabs_alone_a_note_lights_its_notebook_s_tab() {
    let (spine, _) = spine(vec![notebook("/a"), notebook("/b")]);
    let cases = [
        (Some("/a"), Key::Notebook("/a".into())),
        (Some("/b"), Key::Notebook("/b".into())),
        (None, Key::Home),
    ];
    for (notebook, want) in cases {
        let note = Note {
            path: Path::new("/a/b/x.org"),
            notebook: notebook.map(Path::new),
        };
        for from in [None, Some(&spine[0]), Some(&spine[1]), Some(&spine[2])] {
            assert_eq!(*lit(note, from, &spine).key(), want, "{notebook:?}");
        }
    }
}

fn into(mut tab: runtime::Tab, folder: &str) -> runtime::Tab {
    if let runtime::Tab::View { inbox, .. } = &mut tab {
        *inbox = Some(PathBuf::from(folder));
    }
    tab
}

#[test]
fn a_tab_puts_in_its_inbox_else_the_inbox_and_then_lights_itself_only_where_it_shows_that() {
    let (tabs, labels) = spine(vec![
        notebook("/a"),
        notebook("/b"),
        into(view("own", Sources::All, Some("#b")), "/b/new"),
        view("work", folders(&[("/a", "work")]), None),
        view("travel", Sources::All, Some("#travel")),
        into(view("m", folders(&[("/a", "m")]), None), "/a/m"),
        into(view("aside", folders(&[("/a", "m")]), None), "/a/work"),
        into(view("stray", folders(&[("/a", "x")]), None), "/c/new"),
    ]);
    let at = |label: &str| &tabs[labels.iter().position(|l| l == label).unwrap()];
    let cases = [
        ("Home", Some(("/a/inbox", "/a", "Inbox"))),
        ("Inbox", Some(("/a/inbox", "/a", "Inbox"))),
        ("/a", Some(("/a", "/a", "/a"))),
        ("/b", Some(("/b", "/b", "/b"))),
        ("own", Some(("/b/new", "/b", "/b"))),
        ("work", Some(("/a/inbox", "/a", "Inbox"))),
        ("travel", Some(("/a/inbox", "/a", "Inbox"))),
        ("m", Some(("/a/m", "/a", "m"))),
        ("aside", Some(("/a/work", "/a", "/a"))),
        ("stray", None),
    ];
    for (tab, want) in cases {
        let got = at(tab).put(&tabs).map(|p| (p.dir, p.root, p.tab));
        let want =
            want.map(|(dir, root, lights)| (dir.into(), root.into(), at(lights).key().clone()));
        assert_eq!(got, want, "{tab}");
    }
    let (alone, _) = spine(Vec::new());
    assert_eq!(alone[0].put(&alone), None);
}

#[test]
fn a_notebook_shows_a_tree_of_its_folder_and_a_view_over_one_folder_a_list_of_it() {
    let (tabs, labels) = spine(vec![
        notebook("/a"),
        view("work", folders(&[("/a", "work")]), None),
        view("two", folders(&[("/a", "x"), ("/a", "y")]), None),
        view("travel", folders(&[("/a", "")]), Some("#travel")),
        view("lost", folders(&[("/c", "d")]), None),
    ]);
    let reach = |root: &str, folder: &str, inbox: &str, tree: bool| Reach {
        root: root.into(),
        folder: folder.into(),
        inbox: inbox.into(),
        tree,
    };
    let cases = [
        ("Home", None),
        ("Inbox", Some(reach("/a", "/a/inbox", "/a/inbox", false))),
        ("/a", Some(reach("/a", "/a", "/a", true))),
        ("work", Some(reach("/a", "/a/work", "/a/inbox", false))),
        ("two", None),
        ("travel", None),
        ("lost", None),
    ];
    for (tab, want) in cases {
        let tab = &tabs[labels.iter().position(|l| l == tab).unwrap()];
        assert_eq!(tab.reach(&tabs), want, "{:?}", tab.key());
    }
    let git = Tab::of_config(notebook("/g"));
    assert_eq!(
        git.reach(&tabs),
        Some(reach("/g", "/g", "/g", true)),
        "off the spine"
    );
}

#[test]
fn the_filter_keeps_notes_by_words_of_their_title_or_file_and_by_the_start_of_a_tag() {
    let cases: [(&str, &str, &str, &[&str], bool); 9] = [
        ("", "Quarterly planning", "q1.org", &[], true),
        ("plan", "Quarterly planning", "q1.org", &[], true),
        ("QUARTER plan", "Quarterly planning", "q1.org", &[], true),
        (
            "#q1",
            "Quarterly planning",
            "x.org",
            &["planning", "q1"],
            true,
        ),
        (
            "#plan quarterly",
            "Quarterly planning",
            "x.org",
            &["planning"],
            true,
        ),
        (
            "#release",
            "Quarterly planning",
            "x.org",
            &["planning"],
            false,
        ),
        ("standup", "Quarterly planning", "x.org", &[], false),
        ("q1-notes", "Quarterly planning", "q1-notes.org", &[], true),
        ("#ning", "Quarterly planning", "x.org", &["planning"], false),
    ];
    for (filter, title, file, tags, want) in cases {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        let path = Path::new("/n").join(file);
        assert_eq!(matches(filter, title, &path, &tags), want, "{filter:?}");
    }
}
