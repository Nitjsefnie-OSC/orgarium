use super::setup;
use runtime::{Look, Nesting, Query, Refusal, Sources, Tab, check_id, make_folder, nesting};
use std::fs;
use std::io;
use std::path::PathBuf;

#[test]
fn a_folder_is_free_tracked_inside_a_notebook_or_holding_some() {
    let dir = tempfile::tempdir().unwrap();
    let home = runtime::canonicalize(dir.path()).unwrap();
    let at = |rel: &str| home.join(rel);
    let notebooks = [at("notes"), at("src/a/docs"), at("src/b/docs")];
    fs::create_dir_all(at("notes/work")).unwrap();
    let cases = [
        ("free beside them", "notes2", Nesting::Free),
        ("free and not there yet", "new/one", Nesting::Free),
        ("tracked", "notes", Nesting::Tracked),
        (
            "tracked by another spelling",
            "notes/work/..",
            Nesting::Tracked,
        ),
        ("inside", "notes/work", Nesting::Inside(at("notes"))),
        (
            "inside and not there yet",
            "notes/x/y",
            Nesting::Inside(at("notes")),
        ),
        (
            "holding two",
            "src",
            Nesting::Holds(vec![at("src/a/docs"), at("src/b/docs")]),
        ),
        (
            "holding one",
            "src/b",
            Nesting::Holds(vec![at("src/b/docs")]),
        ),
    ];
    for (what, folder, want) in cases {
        assert_eq!(nesting(&at(folder), &notebooks), want, "{what}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_into_a_notebook_is_inside_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = runtime::canonicalize(dir.path()).unwrap();
    fs::create_dir_all(home.join("notes/work")).unwrap();
    std::os::unix::fs::symlink(home.join("notes/work"), home.join("link")).unwrap();
    let answer = nesting(&home.join("link"), &[home.join("notes")]);
    assert_eq!(answer, Nesting::Inside(home.join("notes")));
}

#[test]
fn a_new_folder_is_made_with_its_parents_never_over_one_there_and_gone_when_tracking_fails() {
    let dir = tempfile::tempdir().unwrap();
    let at = |rel: &str| dir.path().join(rel);
    fs::create_dir_all(at("Notes/taken")).unwrap();
    let ok = || Ok::<_, io::Error>(());
    let fails = || Err::<(), _>(io::Error::other("tab 3: id \"a\" is taken"));
    type Then = fn() -> io::Result<()>;
    type Case<'a> = (&'a str, &'a str, Then, Result<(), Refusal>, [bool; 2]);
    let taken = || Err(Refusal::Folder("taken is there already".into()));
    let refused = || Err(Refusal::Then("tab 3: id \"a\" is taken".into()));
    let cases: [Case; 5] = [
        ("made", "Notes/plan", ok, Ok(()), [true; 2]),
        (
            "with its parents",
            "Missing/Notes/plan",
            ok,
            Ok(()),
            [true; 2],
        ),
        ("there already", "Notes/taken", ok, taken(), [true; 2]),
        (
            "tracking fails",
            "Notes/gone",
            fails,
            refused(),
            [false, true],
        ),
        (
            "and its parents",
            "Gone/Deep/plan",
            fails,
            refused(),
            [false; 2],
        ),
    ];
    for (what, folder, then, want, there) in cases {
        assert_eq!(make_folder(&at(folder), then), want, "{what}");
        let top = folder.split('/').next().unwrap();
        assert_eq!([at(folder).is_dir(), at(top).is_dir()], there, "{what}");
    }
}

#[test]
fn an_id_is_checked_and_suggested_from_a_name() {
    let taken = ["work", "notes", "notes-2"];
    let checks = [
        ("work-2", Ok(())),
        ("", Err("An id cannot be empty.")),
        (
            "Work",
            Err("An id is lowercase letters, digits, and dashes."),
        ),
        (
            "a b",
            Err("An id is lowercase letters, digits, and dashes."),
        ),
        ("work", Err("The view work has that id already.")),
    ];
    for (id, want) in checks {
        let got = check_id(id, taken);
        assert_eq!(got, want.map_err(str::to_owned), "{id:?}");
    }
    let suggested = [
        ("Recipes", "recipes"),
        ("My  Work!", "my-work"),
        ("Été 2026", "t-2026"),
        ("work", "work-2"),
        ("Notes", "notes-3"),
        ("…", "view"),
    ];
    for (name, want) in suggested {
        let got = runtime::suggest_id(name, taken);
        assert_eq!(got, want, "{name:?}");
        assert_eq!(check_id(&got, taken), Ok(()), "{name:?}");
    }
}

fn over(id: &str, folder: PathBuf, name: &str, theme: &str) -> Tab {
    Tab::View {
        id: id.into(),
        query: Query {
            sources: Sources::Folders(vec![folder]),
            filter: None,
        },
        inbox: None,
        look: Look {
            name: Some(name.into()),
            theme: Some(theme.into()),
        },
    }
}

#[test]
fn a_folder_holding_notebooks_is_tracked_once_they_turn_into_views_in_their_places() {
    let (_dir, file) = setup();
    let home = file.home.clone().unwrap();
    let text = "# mine\n[[tab]]\nnotebook = \"~/src/a\"\nname = \"A\" # kept\n\n\
                [[tab]]\nnotebook = \"~/notes\"\n\n\
                [[tab]]\nnotebook = \"~/src/b\"\ntheme = \"red\"\n";
    fs::create_dir_all(file.path.parent().unwrap()).unwrap();
    fs::write(&file.path, text).unwrap();
    let a = over("a", home.join("src/a"), "A", "teal");
    let b = over("b", home.join("src/b"), "b", "red");
    let refusals = [
        ("one left a notebook", vec![a.clone()], "holds the notebook"),
        (
            "an id taken",
            vec![a.clone(), over("a", home.join("src/b"), "b", "red")],
            "id \"a\" is taken",
        ),
        (
            "one over no notebook",
            vec![a.clone(), b.clone(), over("x", home.join("x"), "x", "red")],
            "is not a tracked notebook",
        ),
    ];
    for (what, views, says) in refusals {
        let err = file.track(&home.join("src"), &Look::default(), &views);
        assert!(err.unwrap_err().to_string().contains(says), "{what}");
        assert_eq!(fs::read_to_string(&file.path).unwrap(), text, "{what}");
    }
    let look = Look {
        name: Some("Code".into()),
        theme: Some("blue".into()),
    };
    assert!(file.track(&home.join("src"), &look, &[a, b]).unwrap());
    let want = "inbox = \"~/src/a/inbox\"\n# mine\n[[tab]]\nid = \"a\"\nfolders = [\"~/src/a\"]\nname = \"A\" # kept\ntheme = \"teal\"\n\n\
                [[tab]]\nnotebook = \"~/notes\"\n\n\
                [[tab]]\nid = \"b\"\nfolders = [\"~/src/b\"]\nname = \"b\"\ntheme = \"red\"\n\n\
                [[tab]]\nnotebook = \"~/src\"\nname = \"Code\"\ntheme = \"blue\"\n";
    assert_eq!(fs::read_to_string(&file.path).unwrap(), want);
    let config = file.load().unwrap();
    assert!(config.problems.is_empty(), "{:?}", config.problems);
    let notebooks: Vec<_> = config.notebooks().map(|r| r.to_path_buf()).collect();
    assert_eq!(notebooks, [home.join("notes"), home.join("src")]);
    let inbox = config.inbox_folder();
    assert_eq!(
        inbox,
        Some(home.join("src/a/inbox")),
        "the Inbox stays where it was"
    );
}
