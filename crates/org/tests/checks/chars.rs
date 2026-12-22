use crate::emacs::script;
use org_model::AtomKind;
use org_syntax::heading_parts;
use org_syntax::spans::{Span, SpanKind, spans};
use testkit::emacs::{Emacs, ORG};

type Taken = fn(char) -> bool;

const PLACES: [(&str, Taken); 2] = [("tag", in_tag), ("label", in_label)];

fn in_tag(c: char) -> bool {
    let line = format!("* T :a{c}b:");
    heading_parts(&line, 1, |_| false).tags.is_some()
}

fn in_label(c: char) -> bool {
    matches!(
        spans(&format!("[fn:{c}]"))[..],
        [Span {
            kind: SpanKind::Atom(AtomKind::FootnoteRef(_)),
            ..
        }]
    )
}

/// Each character of a line of `chars.el`, and whether Org takes it.
fn run(line: &str) -> impl Iterator<Item = (char, bool)> {
    let fields: Vec<u32> = line
        .split(' ')
        .map(|f| u32::from_str_radix(f, 16).unwrap())
        .collect();
    let [start, end, taken] = fields[..] else {
        panic!("{line:?} is a run")
    };
    (start..=end).map(move |code| (char::from_u32(code).unwrap(), taken == 1))
}

#[test]
#[ignore = "compares with Org; make test-org"]
fn emacs_takes_the_characters_we_take_in_tags_and_footnote_labels() {
    let emacs = match Emacs::find() {
        Ok(e) => e,
        Err(why) => return testkit::skipped("characters of tags and labels", &why),
    };
    let (_, theirs) = emacs.run(&script("chars.el"), &PLACES.map(|(name, _)| name));
    let mut wrong = Vec::new();
    for ((name, ours), theirs) in PLACES.into_iter().zip(theirs) {
        let chars: Vec<(char, bool)> = theirs.lines().flat_map(run).collect();
        assert!(chars.len() > 100_000, "{} characters tried", chars.len());
        for (c, taken) in chars.into_iter().filter(|&(c, taken)| ours(c) != taken) {
            let who = if taken { "only Org" } else { "only we" };
            wrong.push(format!("{name} U+{:04X} {c:?}: {who} take it", c as u32));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ from Org {ORG}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
