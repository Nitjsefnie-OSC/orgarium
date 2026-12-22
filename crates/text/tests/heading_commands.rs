use org_model::PlanningKind::{self, Closed, Deadline, Scheduled};
use org_model::{BlockKind, Heading, Moment};
use org_text::{Selection, TextEditor};

fn now() -> Moment {
    Moment {
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(),
        time: None,
        until: None,
    }
}

fn after(text: &str, f: impl FnOnce(&mut TextEditor)) -> (String, Heading) {
    let mut e = TextEditor::new(text);
    f(&mut e);
    let BlockKind::Heading(h) = &e.note.doc().blocks[0].kind else {
        panic!("no heading in {:?}", e.text())
    };
    (e.text().to_owned(), h.clone())
}

fn meta(h: &Heading) -> (Option<&str>, Option<char>, String, Vec<String>) {
    let title = h.title.text.clone();
    let p = h.priority.map(|p| p.to_string().chars().next().unwrap());
    (h.keyword.as_deref(), p, title, h.tags.clone())
}

const A: Option<org_model::Priority> = Some(org_model::Priority(b'A'));

type Case = (
    &'static str,
    fn(&mut TextEditor),
    &'static str,
    (
        Option<&'static str>,
        Option<char>,
        &'static str,
        &'static [&'static str],
    ),
);

/// As `org-todo`, `org-priority` and `org-set-tags` write them.
const CASES: [Case; 14] = [
    (
        "*  TODO x\n",
        |e| e.set_priority(0, A),
        "*  TODO [#A] x\n",
        (Some("TODO"), Some('A'), "x", &[]),
    ),
    (
        "*  TODO  [#B]  x  :a:\n",
        |e| e.set_priority(0, A),
        "*  TODO  [#A]  x  :a:\n",
        (Some("TODO"), Some('A'), "x", &["a"]),
    ),
    (
        "* TODO \n",
        |e| e.set_priority(0, A),
        "* TODO [#A]\n",
        (Some("TODO"), Some('A'), "", &[]),
    ),
    (
        "* TODO :a:\n",
        |e| e.set_todo(0, None, now()),
        "*      :a:\n",
        (None, None, "", &["a"]),
    ),
    (
        "* [#A] :a:\n",
        |e| e.set_priority(0, None),
        "*      :a:\n",
        (None, None, "", &["a"]),
    ),
    (
        "*  TODO  [#B]  x\n",
        |e| e.set_todo(0, None, now()),
        "*  [#B]  x\n",
        (None, Some('B'), "x", &[]),
    ),
    (
        "* :a:\n",
        |e| e.set_todo(0, Some("TODO"), now()),
        "* TODO :a:\n",
        (Some("TODO"), None, "", &["a"]),
    ),
    (
        "* :a:\n",
        |e| e.set_priority(0, A),
        "* [#A] :a:\n",
        (None, Some('A'), "", &["a"]),
    ),
    (
        "* [#A]\n",
        |e| e.set_tags(0, &["b".into()]),
        "* [#A] :b:\n",
        (None, Some('A'), "", &["b"]),
    ),
    (
        "* x\n",
        |e| e.set_todo(0, Some("TODO"), now()),
        "* TODO x\n",
        (Some("TODO"), None, "x", &[]),
    ),
    (
        "* x   \n",
        |e| e.set_tags(0, &["b".into()]),
        "* x :b:\n",
        (None, None, "x", &["b"]),
    ),
    (
        "* x\r\n",
        |e| e.set_tags(0, &["b".into()]),
        "* x :b:\r\n",
        (None, None, "x", &["b"]),
    ),
    (
        "* :a:\n",
        |e| e.set_tags(0, &[]),
        "* \n",
        (None, None, "", &[]),
    ),
    (
        "*  TODO  [#B]  x  :a:\n",
        |e| e.set_tags(0, &[]),
        "*  TODO  [#B]  x\n",
        (Some("TODO"), Some('B'), "x", &[]),
    ),
];

#[test]
fn state_priority_and_tags_write_what_orgs_commands_write() {
    for (before, command, line, (state, priority, title, tags)) in CASES {
        let (text, h) = after(before, command);
        assert_eq!(text, line, "{before:?}");
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        assert_eq!(
            meta(&h),
            (state, priority, title.into(), tags),
            "{before:?}"
        );
    }
}

#[test]
fn a_priority_cookie_org_cannot_read_is_text() {
    let (_, h) = after("* TODO\n", |_| {});
    assert_eq!(meta(&h), (Some("TODO"), None, "".into(), vec![]));
    for text in ["* [#字] x\n", "* [#07] x\n", "* [#65] x\n", "* [#AB] x\n"] {
        let (_, h) = after(text, |_| {});
        assert_eq!(meta(&h).1, None, "{text:?}");
    }
    let (_, h) = after("* [#64] x\n", |_| {});
    assert_eq!(
        h.priority,
        Some(org_model::Priority(64)),
        "a number up to 64"
    );
}

fn stamp(s: &str) -> org_model::Timestamp {
    org_syntax::parse_timestamp(s).unwrap().0
}

type PlanningCase = (
    &'static str,
    PlanningKind,
    Option<&'static str>,
    &'static str,
    &'static str,
);

const ODD: &str = "  SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-28 Wed 23:00> ";
const ALL: &str =
    "SCHEDULED: <2025-05-28 Wed> CLOSED: [2025-05-27 Tue 10:00] DEADLINE: <2025-05-30 Fri>";

const PLANNING: [PlanningCase; 12] = [
    (
        ODD,
        Deadline,
        Some("<2025-05-29 Thu 23:00>"),
        "  DEADLINE: <2025-05-29 Thu 23:00> SCHEDULED: <2025-05-28  Wed>",
        "ULED: ",
    ),
    (
        ODD,
        Deadline,
        Some("<2025-05-29 Thu 23:00>"),
        "  DEADLINE: <2025-05-29 Thu 23:00> SCHEDULED: <2025-05-28  Wed>",
        "DEADLINE: ",
    ),
    (
        ODD,
        Scheduled,
        None,
        "  DEADLINE:  <2025-05-28 Wed 23:00> ",
        "LINE: ",
    ),
    (
        ODD,
        Deadline,
        None,
        "  SCHEDULED: <2025-05-28  Wed> ",
        "ULED: ",
    ),
    (
        ODD,
        Closed,
        Some("[2025-05-28 Wed 10:00]"),
        "  CLOSED: [2025-05-28 Wed 10:00] SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-28 Wed 23:00>",
        "SCHEDULED: ",
    ),
    (
        ALL,
        Scheduled,
        Some("<2025-05-29 Thu>"),
        "SCHEDULED: <2025-05-29 Thu> DEADLINE: <2025-05-30 Fri>",
        "DEADLINE: ",
    ),
    (
        ALL,
        Deadline,
        Some("<2025-05-31 Sat>"),
        "DEADLINE: <2025-05-31 Sat> SCHEDULED: <2025-05-28 Wed>",
        "\nBody",
    ),
    (
        ALL,
        Closed,
        Some("[2025-05-28 Wed 10:00]"),
        "CLOSED: [2025-05-28 Wed 10:00] SCHEDULED: <2025-05-28 Wed> DEADLINE: <2025-05-30 Fri>",
        "Task",
    ),
    (
        "CLOSED: [2025-05-27 Tue 10:00] \r",
        Scheduled,
        Some("<2025-05-29 Thu>"),
        "SCHEDULED: <2025-05-29 Thu>\r",
        "\nBody",
    ),
    (
        "  SCHEDULED: <2025-05-28 Wed>",
        Scheduled,
        Some("<2025-05-29 Thu>"),
        "  SCHEDULED: <2025-05-29 Thu>",
        "\nBody",
    ),
    (
        "SCHEDULED: <2025-05-28 Wed> DEADLINE: <2025-05-30 Fri>",
        Scheduled,
        Some("<2025-05-29 Thu 09:00>"),
        "SCHEDULED: <2025-05-29 Thu 09:00> DEADLINE: <2025-05-30 Fri>",
        " DEADLINE: ",
    ),
    (
        "DEADLINE: <2025-05-30 Fri> \u{a0}",
        Scheduled,
        Some("<2025-05-29 Thu>"),
        "SCHEDULED: <2025-05-29 Thu> DEADLINE: <2025-05-30 Fri> \u{a0}",
        "\u{a0}",
    ),
];

#[test]
fn a_date_set_goes_first_and_the_text_around_it_and_the_caret_stay() {
    for (line, kind, date, after, at) in PLANNING {
        let note = format!("* Task\n{line}\nBody\n");
        let mut e = TextEditor::new(note.as_str());
        e.set_selection(Selection::caret(note.find(at).unwrap()));
        e.set_planning(0, kind, date.map(stamp));
        assert_eq!(
            e.text(),
            format!("* Task\n{after}\nBody\n"),
            "{kind:?} {date:?} in {line:?}"
        );
        let caret = Selection::caret(e.text().find(at).unwrap());
        assert_eq!(e.sel, caret, "{kind:?} {date:?} in {line:?}");
        assert!(e.undo());
        assert_eq!(e.text(), note, "one undo step");
    }
    let mut e = TextEditor::new("* Task\nSCHEDULED: <2025-05-28  Wed>\nBody\n");
    e.set_planning(0, Deadline, Some(stamp("<2025-05-30 Fri>")));
    assert_eq!(
        e.text(),
        "* Task\nDEADLINE: <2025-05-30 Fri> SCHEDULED: <2025-05-28  Wed>\nBody\n"
    );
    e.set_planning(0, Scheduled, None);
    e.set_planning(0, Deadline, None);
    assert_eq!(e.text(), "* Task\nBody\n");
    e.set_planning(0, Scheduled, Some(stamp("<2025-05-28 Wed>")));
    assert_eq!(e.text(), "* Task\nSCHEDULED: <2025-05-28 Wed>\nBody\n");
}
