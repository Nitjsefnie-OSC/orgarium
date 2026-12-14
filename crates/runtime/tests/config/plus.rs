use super::setup;
use runtime::{Nesting, nesting};
use std::fs;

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

