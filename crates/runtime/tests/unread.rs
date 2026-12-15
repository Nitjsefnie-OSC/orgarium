use notebook::{Listed, Scope, notes_in};
use runtime::LiveIndex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

enum Step {
    Read,
    Unreadable,
    Unfinished,
    LiveEdit,
    Moved(&'static str),
    Removed,
}

struct Case {
    step: Step,
    late_read: bool,
    read: Option<Option<SystemTime>>,
    here: &'static [&'static str],
    handed: &'static [&'static str],
}

const WALKED: Option<SystemTime> = Some(SystemTime::UNIX_EPOCH);

fn listed(path: &Path) -> Listed {
    Listed {
        path: path.to_path_buf(),
        modified: WALKED,
    }
}

#[test]
fn a_note_listed_but_unread_is_never_taken_for_one_read() {
    let root = PathBuf::from("/nb");
    let a = root.join("a.org");
    let parsed = || notes_in(&org_syntax::parse("#+title: A\n"), &a);
    let case = |step, late_read, read, here, handed| Case {
        step,
        late_read,
        read,
        here,
        handed,
    };
    let cases = [
        case(Step::Read, false, Some(None), &[], &[]),
        case(Step::Unreadable, false, None, &[], &[]),
        case(Step::Unfinished, false, None, &[], &[]),
        case(Step::LiveEdit, false, Some(WALKED), &[], &[]),
        case(
            Step::Moved("/nb/sub/b.org"),
            true,
            None,
            &["/nb/sub/b.org"],
            &[],
        ),
        case(
            Step::Moved("/other/b.org"),
            true,
            None,
            &[],
            &["/other/b.org"],
        ),
        case(Step::Removed, true, None, &[], &[]),
    ];
    for Case {
        step,
        late_read,
        read,
        here,
        handed,
    } in cases
    {
        let mut idx = LiveIndex::new(Scope::Folder(root.clone()));
        let scan = idx.next_gen();
        assert!(idx.list(scan, &[listed(&a)]));
        let snap = idx.snapshot();
        assert!(snap.is_listed() && snap.notes().is_empty() && !snap.is_ready());
        let (mut arrivals, mut reread) = (runtime::Arrivals::default(), Vec::new());
        match step {
            Step::Read => _ = idx.apply_changes(scan, vec![(a.clone(), parsed())], vec![]),
            Step::Unreadable => _ = idx.apply_changes(scan, vec![], vec![a.clone()]),
            Step::Unfinished => {}
            Step::LiveEdit => _ = idx.upsert(a.clone(), parsed()),
            Step::Moved(to) => (_, arrivals, reread) = idx.moved(&a, Path::new(to)),
            Step::Removed => _ = idx.remove_under(&a),
        }
        if late_read {
            idx.apply_changes(scan, vec![(a.clone(), parsed())], vec![]);
        }
        idx.finish_scan(scan, &[a.clone()].into_iter().collect::<HashSet<_>>());
        let snap = idx.snapshot();
        let notes: Vec<_> = (snap.notes().iter())
            .map(|n| (n.path.clone(), n.modified))
            .collect();
        let paths = |ps: &[&str]| ps.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(
            notes,
            read.map(|at| (a.clone(), at))
                .into_iter()
                .collect::<Vec<_>>()
        );
        assert!(snap.unread().is_empty() && snap.is_ready());
        assert_eq!(reread, paths(here), "read again where it lands");
        assert_eq!(
            arrivals.files,
            paths(handed),
            "handed to the notebook it lands in"
        );
    }

    let mut idx = LiveIndex::new(Scope::Folder(root.clone()));
    let scan = idx.next_gen();
    idx.list(scan, &[listed(&a)]);
    idx.apply_changes(scan, vec![(a.clone(), parsed())], vec![]);
    idx.finish_scan(scan, &[a.clone()].into_iter().collect());
    let rescan = idx.next_gen();
    let b = root.join("b.org");
    assert!(idx.list(rescan, &[listed(&a), listed(&b)]));
    let snap = idx.snapshot();
    assert_eq!(
        snap.unread().len(),
        1,
        "a note read stays read when listed again"
    );
    assert!(
        snap.is_read() && !snap.is_ready(),
        "a rescan's new note waits to be read"
    );
    assert!(snap.has(&b), "an unread note is there for a name or a move");
    let files: Vec<&Path> = snap.note_files().collect();
    assert_eq!(
        files,
        [a.as_path(), b.as_path()],
        "every note file, read or not"
    );

    let refresh = idx.next_gen();
    let relisted = idx.next_gen();
    let c = root.join("c.org");
    idx.list(relisted, &[listed(&c)]);
    let parsed_c = notes_in(&org_syntax::parse("#+title: C\n"), &c);
    idx.apply_changes(refresh, vec![(c.clone(), parsed_c)], vec![]);
    let snap = idx.snapshot();
    let read_c = snap.notes().iter().any(|n| n.path == c);
    let unread_c = snap.unread().iter().any(|n| n.path == c);
    assert!(
        unread_c && !read_c,
        "a read older than its listing waits for the newer read"
    );

    let unsorted = notebook::Index::default().with_unread(true, vec![listed(&c), listed(&b)]);
    assert!(unsorted.has(&b) && unsorted.has(&c));

    let mut idx = LiveIndex::new(Scope::Folder(root.clone()));
    let scan = idx.next_gen();
    let opened = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(7);
    idx.upsert_read(a.clone(), parsed(), Some(opened));
    idx.list(scan, &[listed(&a)]);
    idx.apply_changes(scan, vec![(a.clone(), parsed())], vec![]);
    idx.finish_scan(scan, &[a.clone()].into_iter().collect());
    let time = idx
        .snapshot()
        .notes()
        .iter()
        .find(|n| n.path == a)
        .map(|n| n.modified);
    assert_eq!(
        time,
        Some(Some(opened)),
        "a note opened before its scan keeps the time it was read with"
    );
    let older = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(3);
    idx.upsert_read(a.clone(), parsed(), Some(older));
    let time = idx
        .snapshot()
        .notes()
        .iter()
        .find(|n| n.path == a)
        .map(|n| n.modified);
    assert_eq!(
        time,
        Some(Some(opened)),
        "an older read never takes back a newer time"
    );
}
