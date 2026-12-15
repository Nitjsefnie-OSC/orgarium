use super::drawer_preview_tests::pass_over;
use super::drawer_tests::{click, plan, tab};
use super::registry::{focus_existing, live_shell_at, open_notes};
use super::tests::{app, frame, real};
use std::fs;
use std::time::Duration;

#[test]
fn a_note_left_for_its_page_is_not_open_while_the_page_sweeps_in() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    super::chrome::FLOATING.with(|f| f.set(true));
    let (left, work, cx) = plan(&mut app, &real(&dir));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let path = left.read_with(cx, |s, _| s.path.clone());
    pass_over(cx, &tab(&work));
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    click(cx, "drawer-notebook");
    let sweeps = frame(cx).read_with(cx, |f, _| f.drawer.sweep.borrow().is_some());
    assert!(sweeps, "the page sweeps in");
    assert!(cx.cx.update(|cx| open_notes(None, cx)).is_empty());
    assert!(!cx.cx.update(|cx| focus_existing(&path, cx)));
    left.read_with(cx, |s, _| {
        let hears = s._store_events.is_some()
            || s._notebook_events.is_some()
            || s._settings_events.is_some();
        assert!(!hears && s._events.is_none(), "the note left hears nothing");
    });

    let file = path.as_path().to_path_buf();
    let rename =
        |cx: &mut gpui::App| super::files::rename_title(file.clone(), "Renamed".into(), cx);
    let renamed = cx.cx.update(rename);
    cx.run_until_parked();
    assert!(renamed.is_ready());
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("#+title: Renamed"),
        "the rename reaches the file: {text}"
    );

    cx.cx.update(|cx| crate::open_or_focus(path.clone(), cx));
    cx.run_until_parked();
    assert_eq!(cx.cx.update(|cx| cx.windows().len()), 2, "a second window");
    let shell = cx.cx.update(|cx| live_shell_at(&file, cx)).unwrap();
    assert_ne!(shell, left, "the note open is the second window's");
}
