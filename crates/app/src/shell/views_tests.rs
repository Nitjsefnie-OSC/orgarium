use super::cross_tests::drag_onto;
use super::inbox_tests::naming;
use super::notebook_commands_tests::{page_on_plan, rescan, with_page, with_page_in};
use super::notebook_page_tests::drawn;
use super::paste_tests::row_id;
use super::tests::{app, cmd, folder, real};
use gpui::{Entity, VisualTestContext};
use runtime::spine::Key;
use runtime::{Look, Query, Sources};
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
/// hiring/, and `tagged` waits for lists over queries.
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
fn a_folder_view_is_a_tab_whose_page_lists_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_views(&work, cx);
    let spine = cx.update(|_, cx| super::spine_tabs::spine(cx));
    let keys: Vec<_> = spine.iter().map(|t| t.key().clone()).collect();
    let mut want = vec![Key::Home, Key::Inbox, Key::Notebook(work.clone())];
    want.extend(["meetings", "hiring", "aside"].map(key));
    assert_eq!(keys, want);
    for id in ["meetings", "hiring", "aside"] {
        assert!(drawn(cx, &format!("tab-view-{id}")), "{id}");
    }
    show(&frame, &key("meetings"), cx);
    assert_eq!(with_page(&frame, cx, |p, _| p.tab.clone()), key("meetings"));
    let row = |rel: &str| format!("row-{}", row_id(&work, rel));
    assert!(drawn(cx, &row("meetings/plan.org")));
    assert!(!drawn(cx, &row("release.org")));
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
fn ctrl_n_in_a_view_whose_inbox_it_does_not_show_names_the_note_where_it_shows() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (frame, work, cx) = page_on_plan(&mut app, &real(&dir));
    with_views(&work, cx);
    show(&frame, &key("aside"), cx);
    cx.simulate_keystrokes(&cmd("n"));
    cx.run_until_parked();
    let notebook = Key::Notebook(work.clone());
    assert_eq!(naming(&frame, cx), Some(("page", notebook, false)));
    cx.simulate_input("Idea");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(work.join("hiring/Idea.org").exists());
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
