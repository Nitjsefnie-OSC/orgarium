use runtime::{DiskState, Effect, Input, IoOutcome, IoSlot, NoteState, SaveMode, hash_bytes};
use std::fmt;
use std::sync::Arc;
use testkit::{Machine, Rng, Rule, Transition, cases};

const BODIES: [&str; 4] = ["v0", "v1", "ext", "other"];

fn disk(text: &str) -> DiskState {
    DiskState::Present {
        text: Arc::from(text),
        hash: hash_bytes(text.as_bytes()),
    }
}

#[derive(Clone, Debug)]
enum Step {
    Edit,
    Save,
    ForceSave,
    Debounce,
    DiskChanged,
    Reload,
    Lease(bool),
    Move,
    Done(Answer),
    Stale(Answer),
}

/// An operation's outcome, shown by what it says rather than by its hashes.
#[derive(Clone)]
struct Answer(IoOutcome);

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let disk = |d: &DiskState| match d {
            DiskState::Present { text, .. } => format!("{text:?}"),
            DiskState::Missing => "no file".into(),
        };
        match &self.0 {
            IoOutcome::WriteOk { text, .. } => write!(f, "wrote {text:?}"),
            IoOutcome::WriteConflict(d) => write!(f, "write conflict with {}", disk(d)),
            IoOutcome::WriteError(e) => write!(f, "write error {e:?}"),
            IoOutcome::ReadOk(d) => write!(f, "read {}", disk(d)),
            IoOutcome::ReadError(e) => write!(f, "read error {e:?}"),
            IoOutcome::Aborted => write!(f, "aborted"),
        }
    }
}

/// The real state, the saves asked for and not yet answered, the operations
/// started, and the one a move dropped.
#[derive(Clone)]
struct Note {
    state: NoteState,
    waiting: Vec<(u64, SaveMode)>,
    ops: Vec<u64>,
    dropped: Option<u64>,
}

impl Note {
    fn new(base: DiskState) -> Self {
        Self {
            state: NoteState::new(base, 0),
            waiting: Vec::new(),
            ops: Vec::new(),
            dropped: None,
        }
    }

    fn in_flight(&self) -> Option<u64> {
        match self.state.io {
            IoSlot::Writing { op_id, .. } | IoSlot::Reading { op_id, .. } => Some(op_id),
            IoSlot::Idle => None,
        }
    }

    fn answerable(&self) -> Option<u64> {
        self.in_flight().filter(|&op| Some(op) != self.dropped)
    }
}

impl fmt::Debug for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.state.base {
            DiskState::Present { text, .. } => write!(f, "a note read as {text:?}"),
            DiskState::Missing => write!(f, "a note with no file"),
        }
    }
}

fn open(rng: &mut Rng) -> Note {
    Note::new(some_disk(rng))
}

fn some_disk(rng: &mut Rng) -> DiskState {
    match rng.one_in(4) {
        true => DiskState::Missing,
        false => disk(rng.pick(&BODIES)),
    }
}

fn outcome(rng: &mut Rng, writing: bool) -> Answer {
    Answer(match (writing, rng.below(6)) {
        (true, 0..=2) => {
            let text = rng.pick(&BODIES);
            let hash = hash_bytes(text.as_bytes());
            let text = Arc::from(text);
            IoOutcome::WriteOk { rev: 0, hash, text }
        }
        (true, 3) => IoOutcome::WriteConflict(some_disk(rng)),
        (true, 4) => IoOutcome::WriteError("disk full".into()),
        (true, _) => IoOutcome::Aborted,
        (false, 0..=3) => IoOutcome::ReadOk(some_disk(rng)),
        (false, _) => IoOutcome::ReadError("permission denied".into()),
    })
}

fn choose(note: &Note, rng: &mut Rng) -> Step {
    let writing = matches!(note.state.io, IoSlot::Writing { .. });
    let answers = if note.answerable().is_some() { 8 } else { 0 };
    match rng.below(14 + answers) {
        0..=4 => Step::Edit,
        5 => Step::Save,
        6 => Step::ForceSave,
        7 | 8 => Step::Debounce,
        9 => Step::DiskChanged,
        10 => Step::Reload,
        11 => Step::Lease(!note.state.leased),
        12 => Step::Move,
        13 => {
            let writing = rng.one_in(2);
            Step::Stale(outcome(rng, writing))
        }
        _ => Step::Done(outcome(rng, writing)),
    }
}

/// The answer to the operation in flight, if its task is alive and the answer is of its kind.
fn answer(note: &Note, outcome: &Answer) -> Option<Input> {
    let op_id = note.answerable()?;
    let outcome = match (note.state.io, &outcome.0) {
        (IoSlot::Writing { rev, .. }, IoOutcome::WriteOk { hash, text, .. }) => {
            IoOutcome::WriteOk {
                rev,
                hash: *hash,
                text: Arc::clone(text),
            }
        }
        (
            IoSlot::Writing { .. },
            IoOutcome::WriteConflict(_) | IoOutcome::WriteError(_) | IoOutcome::Aborted,
        )
        | (IoSlot::Reading { .. }, IoOutcome::ReadOk(_) | IoOutcome::ReadError(_)) => {
            outcome.0.clone()
        }
        _ => return None,
    };
    Some(Input::IoDone { op_id, outcome })
}

fn apply(note: &mut Note, step: &Step) -> Vec<Effect> {
    let live = note.state.live_rev;
    let input = match step {
        Step::Edit => Input::Edited { rev: live + 1 },
        Step::Save | Step::ForceSave => {
            let force = matches!(step, Step::ForceSave);
            let mode = if force {
                SaveMode::Force
            } else {
                SaveMode::Normal
            };
            note.waiting.push((live, mode));
            Input::Flush { rev: live, force }
        }
        Step::Debounce => Input::DebounceFired,
        Step::DiskChanged => Input::DiskChanged,
        Step::Reload => Input::ReloadRequested,
        Step::Lease(leased) => Input::LeaseChanged { leased: *leased },
        Step::Move => {
            note.dropped = note.in_flight();
            Input::Rebound
        }
        Step::Done(outcome) => match answer(note, outcome) {
            Some(input) => input,
            None => return Vec::new(),
        },
        Step::Stale(outcome) => {
            let now = note.in_flight();
            let Some(&op_id) = note.ops.iter().rev().find(|&&op| Some(op) != now) else {
                return Vec::new();
            };
            let outcome = outcome.0.clone();
            Input::IoDone { op_id, outcome }
        }
    };
    let effects = note.state.apply(input);
    for effect in &effects {
        match effect {
            Effect::StartWrite { op_id, .. } | Effect::StartRead { op_id } => note.ops.push(*op_id),
            Effect::ResolveWaiters { up_to_rev } => note.waiting.retain(|w| w.0 > *up_to_rev),
            Effect::FailWaiters { include_forced, .. } => note
                .waiting
                .retain(|w| w.1 == SaveMode::Force && !include_forced),
            _ => {}
        }
    }
    effects
}

type Seen<'a> = Transition<'a, Note, Step, Effect>;

const RULES: &[Rule<Note, Step, Effect>] = &[
    ("every save is answered, or waits for the page", answered),
    ("nothing waits on a task that was dropped", nothing_orphaned),
    (
        "one operation at a time, and only a read is replaced",
        one_at_a_time,
    ),
    ("a stale answer changes nothing", stale_is_quiet),
    (
        "no reload while the page holds the note",
        no_reload_while_leased,
    ),
    ("no reload over edits nobody asked to drop", edits_kept),
];

fn answered(t: &Seen) -> Result<(), String> {
    match (t.after.state.io, t.after.waiting.as_slice()) {
        (IoSlot::Idle, [_, ..]) if !t.after.state.leased => Err(format!(
            "nothing is in flight, yet saves wait: {:?}",
            t.after.waiting
        )),
        _ => Ok(()),
    }
}

fn nothing_orphaned(t: &Seen) -> Result<(), String> {
    match t.after.in_flight() {
        Some(op) if Some(op) == t.after.dropped => Err(format!("{:?}", t.after.state.io)),
        _ => Ok(()),
    }
}

fn one_at_a_time(t: &Seen) -> Result<(), String> {
    let started = t
        .effects
        .iter()
        .filter(|e| matches!(e, Effect::StartWrite { .. } | Effect::StartRead { .. }))
        .count();
    let free = matches!(t.before.state.io, IoSlot::Idle | IoSlot::Reading { .. })
        || matches!(t.step, Step::Done(_) | Step::Move);
    match started {
        0 => Ok(()),
        1 if free => Ok(()),
        n => Err(format!("{n} started over {:?}", t.before.state.io)),
    }
}

fn stale_is_quiet(t: &Seen) -> Result<(), String> {
    let changed = format!("{:?}", t.before.state) != format!("{:?}", t.after.state);
    match t.step {
        Step::Stale(_) if changed || !t.effects.is_empty() => Err(format!("{:?}", t.effects)),
        _ => Ok(()),
    }
}

fn reloads(t: &Seen) -> bool {
    t.effects
        .iter()
        .any(|e| matches!(e, Effect::ApplyReload { .. }))
}

fn no_reload_while_leased(t: &Seen) -> Result<(), String> {
    match t.before.state.leased && reloads(t) {
        true => Err("reloaded".into()),
        false => Ok(()),
    }
}

fn edits_kept(t: &Seen) -> Result<(), String> {
    let s = &t.before.state;
    let asked = matches!(
        s.io,
        IoSlot::Reading {
            user_reload: true,
            ..
        }
    );
    match reloads(t) && s.live_rev > s.saved_rev && !asked {
        true => Err(format!("reloaded over edits up to {}", s.live_rev)),
        false => Ok(()),
    }
}

const NOTE: Machine<Note, Step, Effect> = Machine {
    open,
    choose,
    apply,
    rules: RULES,
};

#[test]
fn random_steps_keep_every_promise() {
    NOTE.explore("note state", cases(2000, 20000), 60);
}

#[test]
fn a_forced_save_during_a_reload_that_finds_no_file_is_answered() {
    let steps = [
        Step::Reload,
        Step::ForceSave,
        Step::Done(Answer(IoOutcome::ReadOk(DiskState::Missing))),
    ];
    NOTE.replay(Note::new(disk("v0")), &steps);
}

#[test]
fn a_note_moved_while_it_is_written_is_written_again() {
    NOTE.replay(Note::new(disk("v0")), &[Step::Edit, Step::Save, Step::Move]);
}

#[test]
fn a_save_waiting_on_a_disk_check_is_answered_when_the_note_moves() {
    let steps = [Step::DiskChanged, Step::Save, Step::Move];
    NOTE.replay(Note::new(disk("v0")), &steps);
}

fn fails(
    rule: &'static str,
    before: Note,
    step: Step,
    effects: &[Effect],
    after: Note,
) -> &'static str {
    let (_, check) = RULES.iter().find(|r| r.0 == rule).expect(rule);
    let t = Transition {
        before: &before,
        step: &step,
        effects,
        after: &after,
    };
    assert!(check(&t).is_err(), "{rule} lets a broken step pass");
    rule
}

#[test]
fn every_rule_can_fail() {
    let idle = Note::new(disk("v0"));
    let mut waiting = idle.clone();
    waiting.waiting.push((0, SaveMode::Force));
    let mut writing = idle.clone();
    writing.state.io = IoSlot::Writing {
        op_id: 1,
        rev: 0,
        mode: SaveMode::Normal,
    };
    let mut orphaned = writing.clone();
    orphaned.dropped = Some(1);
    let mut leased = idle.clone();
    leased.state.leased = true;
    let mut dirty = idle.clone();
    dirty.state.live_rev = 1;
    let read = || Step::Done(Answer(IoOutcome::ReadOk(disk("ext"))));
    let reload = [Effect::ApplyReload {
        text: Arc::from("ext"),
        hash: hash_bytes(b"ext"),
        epoch: 1,
    }];
    let stale = Step::Stale(Answer(IoOutcome::ReadError("gone".into())));

    let checked = [
        fails(RULES[0].0, idle.clone(), Step::Save, &[], waiting),
        fails(RULES[1].0, writing.clone(), Step::Move, &[], orphaned),
        fails(
            RULES[2].0,
            writing.clone(),
            Step::Edit,
            &[Effect::StartRead { op_id: 2 }],
            writing,
        ),
        fails(
            RULES[3].0,
            idle.clone(),
            stale,
            &[Effect::NotifyPhase],
            idle.clone(),
        ),
        fails(RULES[4].0, leased, read(), &reload, idle.clone()),
        fails(RULES[5].0, dirty, read(), &reload, idle),
    ];
    assert_eq!(checked.len(), RULES.len(), "every rule has a case");
}

#[test]
fn reset_clears_leased_flag() {
    let mut state = NoteState::new(disk("v0"), 0);
    state.apply(Input::LeaseChanged { leased: true });
    assert!(state.leased);
    state.reset(disk("v1"), 0);
    assert!(!state.leased, "reset must clear leased for the new page");
}
