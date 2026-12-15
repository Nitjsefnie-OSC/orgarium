#![allow(clippy::disallowed_types, clippy::disallowed_methods, reason = "tests")]
use gpui::{AppContext, TestAppContext};
use runtime::test_support::{IoPause, buf_reader};
use runtime::{AUTOSAVE_DELAY, CanonicalPath, DocumentStore, Input, Phase, read_note};
use std::fs;
use std::sync::{Arc, Mutex};

#[gpui::test]
async fn rebind_under_preserves_dirty_edits_and_avoids_missing_conflict(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = runtime::canonicalize(dir.path()).unwrap();
    let old = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    let next = CanonicalPath::from_resolved(root.join("b.org"));
    fs::write(old.as_path(), "v0").unwrap();
    let base = read_note(&old).unwrap();
    let buf = Arc::new(Mutex::new((0u64, "v0".to_owned())));
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(old.clone(), base, 0, buf_reader(&buf));
        s
    });

    fs::rename(old.as_path(), next.as_path()).unwrap();
    let moved = store.update(cx, |s, cx| {
        s.rebind_under(old.as_path(), next.as_path(), cx)
    });
    assert_eq!(moved, vec![(old.clone(), next.clone())]);
    store.update(cx, |s, cx| {
        s.notify_watch_event(
            &runtime::WatchEvent::Changed(vec![old.as_path().to_path_buf()]),
            cx,
        )
    });
    cx.run_until_parked();
    store.read_with(cx, |s, _| {
        assert!(s.state(&old).is_none());
        assert_eq!(s.state(&next).map(|st| &st.phase), Some(&Phase::Synced));
    });

    *buf.lock().unwrap() = (1, "v1".to_owned());
    store.update(cx, |s, cx| s.send(&next, Input::Edited { rev: 1 }, cx));
    cx.executor().advance_clock(AUTOSAVE_DELAY);
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(next.as_path()).unwrap(), "v1");
    assert!(!old.as_path().exists());
}

#[gpui::test]
async fn a_note_moved_while_it_is_written_saves_at_its_new_path(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = runtime::canonicalize(dir.path()).unwrap();
    let old = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    let next = CanonicalPath::from_resolved(root.join("b.org"));
    fs::write(old.as_path(), "v0").unwrap();
    let base = read_note(&old).unwrap();
    let buf = Arc::new(Mutex::new((1u64, "v1".to_owned())));
    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(old.clone(), base, 0, buf_reader(&buf));
        s
    });

    let saved = store.update(cx, |s, cx| s.flush_one(&old, false, false, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "the write paused at the old path");

    fs::rename(old.as_path(), next.as_path()).unwrap();
    store.update(cx, |s, cx| {
        s.rebind_under(old.as_path(), next.as_path(), cx)
    });
    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(saved.await, Ok(1));
    assert_eq!(fs::read_to_string(next.as_path()).unwrap(), "v1");
    assert!(!old.as_path().exists());
    store.read_with(cx, |s, cx| assert!(s.is_clean(&next, cx)));
}

#[gpui::test]
async fn a_save_waiting_on_a_disk_check_is_answered_when_the_note_moves(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = runtime::canonicalize(dir.path()).unwrap();
    let old = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    let next = CanonicalPath::from_resolved(root.join("b.org"));
    fs::write(old.as_path(), "v0").unwrap();
    let base = read_note(&old).unwrap();
    let buf = Arc::new(Mutex::new((0u64, "v0".to_owned())));
    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(old.clone(), base, 0, buf_reader(&buf));
        s
    });

    store.update(cx, |s, cx| s.send(&old, Input::DiskChanged, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "the disk check paused");
    let saved = store.update(cx, |s, cx| s.flush_one(&old, false, false, cx));

    fs::rename(old.as_path(), next.as_path()).unwrap();
    store.update(cx, |s, cx| {
        s.rebind_under(old.as_path(), next.as_path(), cx)
    });
    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(saved.await, Ok(0));
    assert_eq!(fs::read_to_string(next.as_path()).unwrap(), "v0");
    store.read_with(cx, |s, cx| assert!(s.is_clean(&next, cx)));
}

#[gpui::test]
async fn a_closed_note_moved_during_its_last_write_keeps_its_edits(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = runtime::canonicalize(dir.path()).unwrap();
    let old = CanonicalPath::resolve(&root.join("a.org")).unwrap();
    let next = CanonicalPath::from_resolved(root.join("b.org"));
    fs::write(old.as_path(), "v0").unwrap();
    let base = read_note(&old).unwrap();
    let buf = Arc::new(Mutex::new((1u64, "v1".to_owned())));
    let pause = IoPause::before();
    let store = cx.new(|_| {
        let mut s = DocumentStore::new();
        s.register(old.clone(), base, 0, buf_reader(&buf));
        s
    });

    let saved = store.update(cx, |s, cx| s.flush_one(&old, false, false, cx));
    cx.run_until_parked();
    assert!(pause.try_take_started(), "the last write paused");
    store.update(cx, |s, cx| s.unregister(&old, cx));

    fs::rename(old.as_path(), next.as_path()).unwrap();
    store.update(cx, |s, cx| {
        s.rebind_under(old.as_path(), next.as_path(), cx)
    });
    pause.disarm();
    pause.release();
    cx.run_until_parked();

    assert_eq!(saved.await, Ok(1));
    assert_eq!(fs::read_to_string(next.as_path()).unwrap(), "v1");
}
