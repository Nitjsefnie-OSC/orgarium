use super::cross_tests::drag_onto;
use super::drawer_tests::click;
use super::notebook_commands_tests::{page_on_plan, rescan, with_page, with_page_in};
use super::notebook_page_tests::drawn;
use super::notebook_tree::Key::{Modified, Notebook, Tags, Title};
use super::notebook_tree::NotebookEvent;
use super::paste_tests::row_id;
use super::tests::{app, folder, real};
use gpui::{Entity, VisualTestContext};
use runtime::spine::Key;
use runtime::{Look, Query, Sources, WatchEvent};
use std::fs;
use std::path::{Path, PathBuf};

fn view(id: &str, folder: PathBuf, filter: Option<&str>, inbox: Option<PathBuf>) -> runtime::Tab {
    runtime::Tab::View {
        id: id.into(),
        query: Query {
            sources: Sources::Folders(vec![folder]),
            filter: filter.map(Into::into),
        },
        inbox,
        look: Look::default(),
    }
}

/// `meetings` keeps its new notes, `hiring` sends them to the Inbox, `aside` puts them in
/// hiring/, and `tagged` lists the notes tagged release.
fn with_views(work: &Path, cx: &mut VisualTestContext) {
    let tabs = vec![
        folder(work.to_path_buf()),
        view(
            "meetings",
            work.join("meetings"),
            None,
            Some(work.join("meetings")),
        ),
        view("hiring", work.join("hiring"), None, None),
        view(
            "aside",
            work.join("meetings"),
            None,
            Some(work.join("hiring")),
        ),
        view("tagged", work.to_path_buf(), Some("#release"), None),
    ];
    let config = runtime::Config {
        tabs,
        ..Default::default()
    };
    cx.update(|_, cx| super::registry::set_config(config, cx));
    cx.run_until_parked();
}

fn show(frame: &Entity<super::frame::Frame>, key: &Key, cx: &mut VisualTestContext) {
    cx.update(|window, cx| frame.update(cx, |f, cx| f.show_page(key.clone(), window, cx)));
    cx.run_until_parked();
}

fn key(id: &str) -> Key {
    Key::View(id.into())
}

#[test]
fn every_view_is_a_tab_whose_page_lists_what_it_keeps_as_the_index_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_views(&work, cx);
    let spine = cx.update(|_, cx| super::spine_tabs::spine(cx));
    let keys: Vec<_> = spine.iter().map(|t| t.key().clone()).collect();
    let mut want = vec![Key::Home, Key::Inbox, Key::Notebook(work.clone())];
    want.extend(["meetings", "hiring", "aside", "tagged"].map(key));
    assert_eq!(keys, want);
    for id in ["meetings", "hiring", "aside", "tagged"] {
        assert!(drawn(cx, &format!("tab-view-{id}")), "{id}");
    }
    show(&frame, &key("meetings"), cx);
    assert_eq!(with_page(&frame, cx, |p, _| p.tab.clone()), key("meetings"));
    let row = |rel: &str| format!("row-{}", row_id(&work, rel));
    assert!(drawn(cx, &row("meetings/plan.org")));
    assert!(!drawn(cx, &row("release.org")));
    show(&frame, &key("tagged"), cx);
    assert!(drawn(cx, &row("release.org")));
    assert!(!drawn(cx, &row("meetings/plan.org")));
    fs::write(work.join("release.org"), "#+title: Release checklist\n").unwrap();
    rescan(&frame, cx);
    assert!(
        !drawn(cx, &row("release.org")),
        "untagged, it leaves the list"
    );
}

fn with_releases(work: &Path, cx: &mut VisualTestContext) -> PathBuf {
    let school = work.with_file_name("school");
    fs::create_dir_all(&school).unwrap();
    fs::write(
        school.join("exam.org"),
        "#+title: Exam\n#+filetags: :release:\n",
    )
    .unwrap();
    fs::write(
        school.join("lectures.org"),
        "#+title: Lectures\nSee [[file:exam.org][Exam]].\n",
    )
    .unwrap();
    let everywhere = runtime::Tab::View {
        id: "releases".into(),
        query: Query {
            sources: Sources::All,
            filter: Some("#release".into()),
        },
        inbox: None,
        look: Look::default(),
    };
    let config = runtime::Config {
        tabs: vec![
            folder(work.to_path_buf()),
            folder(school.clone()),
            everywhere,
        ],
        ..Default::default()
    };
    cx.update(|_, cx| super::registry::set_config(config, cx));
    school
}

#[test]
fn a_view_over_several_notebooks_names_each_note_s_notebook_and_opens_it_under_itself() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    let school = with_releases(&work, cx);
    let lectures = school.join("lectures.org");
    show(&frame, &key("releases"), cx);
    let notes = with_page(&frame, cx, |p, _| {
        let keys = p.view.keys();
        let notes = p
            .notes
            .iter()
            .map(|n| (n.title.clone(), n.notebook.clone()));
        (keys, notes.collect::<Vec<_>>())
    });
    let keys = [Title, Notebook, Tags, Modified];
    let want = [("Release checklist", "work"), ("Exam", "school")];
    let want = want.map(|(t, n)| (t.to_owned(), n.to_owned())).to_vec();
    assert_eq!(notes, (keys.to_vec(), want));
    let id = runtime::encode_path(&school.join("exam.org"));
    with_page_in(&frame, cx, |p, w, cx| {
        p.rename_file_only = true;
        p.rename(&id, "final", w, cx);
    });
    cx.run_until_parked();
    let links = fs::read_to_string(&lectures).unwrap();
    assert!(links.contains("[[file:final.org][Exam]]"), "{links}");
    let exam = school.join("final.org");
    with_page(&frame, cx, |_, cx| {
        cx.emit(NotebookEvent::Show(exam.clone()))
    });
    cx.run_until_parked();
    let lit = |cx: &mut VisualTestContext| cx.update(|_, cx| frame.read(cx).lit(cx));
    assert_eq!(lit(cx), key("releases"));
    fs::write(&exam, "#+title: Exam\n").unwrap();
    cx.update(|_, cx| {
        let notebooks = super::registry::live_notebooks(cx);
        let of_school = notebooks.into_iter().find(|n| n.read(cx).root() == school);
        of_school
            .unwrap()
            .update(cx, |n, cx| n.dispatch_watch_event(&WatchEvent::Rescan, cx))
    });
    cx.run_until_parked();
    assert_eq!(
        lit(cx),
        Key::Notebook(school.clone()),
        "untagged, it leaves the view"
    );
    click(cx, "tab-view-releases");
    let drawer = frame.read_with(cx, |f, _| (f.drawer.open, f.drawer.chosen.clone()));
    assert_eq!(drawer, (true, key("releases")), "its tab opens its list");
}

#[test]
fn a_view_takes_a_drop_only_where_it_then_shows_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_views(&work, cx);
    let release = row_id(&work, "release.org");
    for id in ["hiring", "aside"] {
        drag_onto(cx, &release, &format!("tab-view-{id}"));
        assert!(work.join("release.org").exists(), "{id} takes no drop");
    }
    with_page(&frame, cx, |p, cx| p.start_drag(&release, cx));
    for (id, takes) in [("hiring", false), ("aside", false), ("meetings", true)] {
        show(&frame, &key(id), cx);
        let lit = with_page(&frame, cx, |p, cx| p.takes_drop(&p.dir_at(None), cx));
        assert_eq!(lit, takes, "{id}'s list");
    }
    show(&frame, &Key::Notebook(work.clone()), cx);
    drag_onto(cx, &release, "tab-view-meetings");
    assert!(
        work.join("meetings/release.org").exists(),
        "meetings keeps it"
    );
}

#[test]
fn the_menu_below_the_rows_shows_the_inbox_in_the_file_manager_once_it_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    show(&frame, &Key::Inbox, cx);
    for made in [false, true] {
        if made {
            fs::create_dir_all(work.join("inbox")).unwrap();
            fs::write(work.join("inbox/first.org"), "").unwrap();
            rescan(&frame, cx);
        }
        let at = Default::default();
        with_page_in(&frame, cx, |p, window, cx| {
            p.show_menu(None, at, window, cx)
        });
        assert!(drawn(cx, "menu-New note here"));
        assert_eq!(drawn(cx, "menu-Show in file manager"), made);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }
}
