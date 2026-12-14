use super::drawer_preview_tests::{pass, pass_over};
use super::drawer_tests::{click, drawer, key, plan, tab};
use super::spine::WIDTH;
use super::tests::{app, frame, real};
use gpui::{SharedString, VisualTestContext};
use runtime::spine::Key;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ui_kit::Controls;
use ui_kit::probe::{Edge, Foot, Painted};

const NEAR_FOOT: f32 = 14.;
const CLOSED: (bool, bool) = (false, false);
const FLOATING: (bool, bool) = (true, false);
const DOCKED: (bool, bool) = (true, true);

type Step = fn(&mut VisualTestContext, &Path);
type In = fn(&Path) -> Key;

#[derive(Clone, Copy, Debug)]
enum Out {
    Spine,
    Floating,
    Docked,
    Full,
}

struct Case {
    step: &'static str,
    act: Step,
    drawer: (bool, bool),
    shows: In,
    sweep: Option<(Out, Out)>,
}

fn case(step: &'static str, act: Step, drawer: (bool, bool), shows: In) -> Case {
    let sweep = None;
    Case {
        step,
        act,
        drawer,
        shows,
        sweep,
    }
}

fn swept(step: &'static str, act: Step, drawer: (bool, bool), sweep: (Out, Out)) -> Case {
    let (shows, sweep) = (lit as In, Some(sweep));
    Case {
        step,
        act,
        drawer,
        shows,
        sweep,
    }
}

fn cases() -> Vec<Case> {
    let expand: Step = |cx, _| click(cx, "drawer-notebook");
    let contract: Step = |cx, _| click(cx, "contract");
    let pin: Step = |cx, _| cx.simulate_keystrokes(key());
    vec![
        case("closed on a note", |_, _| {}, CLOSED, lit),
        case(
            "opens on the lit tab",
            |cx, w| pass_over(cx, &tab(w)),
            FLOATING,
            lit,
        ),
        case(
            "previews the next tab",
            |cx, w| pass_over(cx, &tab(&next(w))),
            FLOATING,
            |w| Key::Notebook(next(w)),
        ),
        case(
            "previews a far tab",
            |cx, _| pass_over(cx, "tab-home"),
            FLOATING,
            |_| Key::Home,
        ),
        case(
            "back on the lit tab",
            |cx, w| pass_over(cx, &tab(w)),
            FLOATING,
            lit,
        ),
        case("goes", |cx, _| pass(cx, 900., 600., 0), CLOSED, lit),
        case("docked", pin, DOCKED, lit),
        case(
            "docked, a tab hovered",
            |cx, w| pass_over(cx, &tab(&next(w))),
            DOCKED,
            lit,
        ),
        case("popped out", pin, FLOATING, lit),
        swept(
            "grown to its page",
            expand,
            CLOSED,
            (Out::Floating, Out::Full),
        ),
        swept(
            "back into the note",
            contract,
            CLOSED,
            (Out::Full, Out::Spine),
        ),
        case("docked again", pin, DOCKED, lit),
        swept(
            "grown from docked",
            expand,
            CLOSED,
            (Out::Docked, Out::Full),
        ),
        swept(
            "back into the dock",
            contract,
            DOCKED,
            (Out::Full, Out::Docked),
        ),
        case(
            "Home's page",
            |cx, _| click(cx, "tab-home"),
            CLOSED,
            |_| Key::Home,
        ),
    ]
}

fn lit(work: &Path) -> Key {
    Key::Notebook(work.to_path_buf())
}

fn next(work: &Path) -> PathBuf {
    work.parent().unwrap().join("personal")
}

#[test]
fn every_frame_draws_each_tab_once_and_the_edge_whole_round_the_open_ones() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    super::chrome::FLOATING.with(|f| f.set(true));
    let (_, work, cx) = plan(&mut app, &real(&dir));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let mut controls = BTreeMap::new();
    for c in cases() {
        let step = c.step;
        let (mut notes, mut sweeps) = (vec![left_of(cx, "note-body")], Vec::new());
        (c.act)(cx, &work);
        let mut pages = Vec::new();
        for frame in 0..16 {
            let at = format!("{step}, frame {frame}");
            check(cx, &at);
            in_place(cx, &mut controls, &at);
            notes.push(left_of(cx, "note-body"));
            pages.extend(left_of(cx, "page-body"));
            sweeps.extend(width_of(cx, "sweep"));
            cx.executor().advance_clock(Duration::from_millis(16));
        }
        let notes: Vec<f32> = notes.into_iter().flatten().collect();
        smooth(&notes, &format!("{step}: the note"));
        if c.sweep.is_some() {
            let still = |at: &[f32]| at.windows(2).all(|w| w[0] == w[1]);
            assert!(
                still(&notes),
                "{step}: the note moves under the sweep: {notes:?}"
            );
            assert!(
                still(&pages),
                "{step}: the page moves as it sweeps: {pages:?}"
            );
        }
        smooth(&sweeps, &format!("{step}: the sweep"));
        assert_eq!(!sweeps.is_empty(), c.sweep.is_some(), "{step}: swept");
        if let Some((from, to)) = c.sweep {
            let ends = (out(cx, from), out(cx, to));
            sweeps_from_to(cx, &sweeps, ends, step);
        }
        assert_eq!(drawer(cx), c.drawer, "{step}");
        papers(cx, (c.shows)(&work), c.drawer, step);
    }
}

fn sweeps_from_to(cx: &mut VisualTestContext, sweeps: &[f32], (from, to): (f32, f32), step: &str) {
    let toward = to - from;
    let way = toward.signum();
    let between = |w: &f32| (w - from) * way >= -1.5 && (to - w) * way >= -1.5;
    assert!(
        sweeps.iter().all(between),
        "{step}: swept outside {from}..{to}: {sweeps:?}"
    );
    let one_way = sweeps.windows(2).all(|w| (w[1] - w[0]) * way >= -0.5);
    assert!(one_way, "{step}: swept back and forth: {sweeps:?}");
    let last = sweeps[sweeps.len() - 1];
    let near = toward.abs() * 0.05 + 1.;
    assert!(
        (last - to).abs() <= near,
        "{step}: stopped at {last}, not {to}"
    );
    if to < out(cx, Out::Full) {
        let note = left_of(cx, "note-body").unwrap() - left_of(cx, "window-inner").unwrap();
        assert_eq!(
            note,
            WIDTH + to,
            "{step}: the note ends at {note}, not beside {to}"
        );
    }
}

fn papers(cx: &mut VisualTestContext, shows: Key, drawer: (bool, bool), step: &str) {
    let paper = cx.update(|_, cx| super::columns::theme_of(&shows, cx).paper);
    let (open, sheets) = cx.update(|_, cx| {
        let c = cx.global::<Controls>();
        let open = c.edge.iter().filter_map(|e| match *e {
            Edge::Fill { paper, .. } => Some(paper),
            _ => None,
        });
        (open.collect::<Vec<_>>(), c.sheets.clone())
    });
    assert_eq!(
        open,
        vec![paper],
        "{step}: one tab open, in the paper of what it opens into"
    );
    if drawer == FLOATING {
        assert!(
            sheets.contains(&paper),
            "{step}: the drawer in the paper of what it shows"
        );
    }
}

fn smooth(at: &[f32], what: &str) {
    let travel = at.first().zip(at.last()).map_or(0., |(a, b)| (b - a).abs());
    let most = at
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0., f32::max);
    assert!(most <= travel / 2. + 1., "{what} jumps {most} of {travel}");
}

fn out(cx: &mut VisualTestContext, out: Out) -> f32 {
    let frame = frame(cx);
    cx.update(|window, cx| {
        let f = frame.read(cx);
        match out {
            Out::Spine => 0.,
            Out::Floating => f.fitted(f.drawer.float_width, window),
            Out::Docked => f.fitted(f.drawer.width, window),
            Out::Full => super::chrome::inner_width(window) - WIDTH,
        }
    })
}

const CONTROLS: [&str; 6] = [
    "sidebar", "back", "forward", "minimize", "maximize", "close",
];

/// The header's controls stay where they were first drawn, whatever draws them.
fn in_place(
    cx: &mut VisualTestContext,
    seen: &mut BTreeMap<&str, gpui::Bounds<gpui::Pixels>>,
    at: &str,
) {
    for name in CONTROLS {
        let now = cx.update(|_, cx| Controls::get(cx, name));
        let now = now.unwrap_or_else(|| panic!("{at}: {name} not drawn"));
        let first = *seen.entry(name).or_insert(now);
        assert_eq!(now, first, "{at}: {name} moved");
    }
}

fn left_of(cx: &mut VisualTestContext, name: &str) -> Option<f32> {
    cx.update(|_, cx| Controls::get(cx, name).map(|b| f32::from(b.left())))
}

fn width_of(cx: &mut VisualTestContext, name: &str) -> Option<f32> {
    cx.update(|_, cx| Controls::get(cx, name).map(|b| f32::from(b.size.width)))
}

fn check(cx: &mut VisualTestContext, at: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let height = cx.update(|window, _| f32::from(window.viewport_size().height));
    cx.update(|_, cx| {
        let c = cx.global::<Controls>();
        let mut layers: BTreeMap<_, (usize, usize)> = BTreeMap::new();
        for (id, open) in &c.tabs {
            let n = layers.entry(id.clone()).or_default();
            match open {
                true => n.1 += 1,
                false => n.0 += 1,
            }
        }
        let buttons = c
            .drawn
            .keys()
            .filter(|k| k.starts_with("tab-") && !k.ends_with("-label"));
        for id in buttons {
            let (bodies, shapes) = layers.get(id).copied().unwrap_or_default();
            let once = bodies <= 1 && shapes <= 1 && bodies + shapes >= 1;
            assert!(
                once,
                "{at}: {id} drawn {bodies} times in the spine, {shapes} open"
            );
        }
        for id in &c.full {
            let bodies = layers.get(id).map_or(0, |n| n.0);
            assert_eq!(bodies, 0, "{at}: {id} open, yet drawn in the spine too");
        }
        let ys = c.ends.iter().map(|e| e.1);
        let (top, bottom) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
        let top_or_bottom = |y: i32| y == top || y == bottom;
        for end in c.ends.iter().filter(|e| !top_or_bottom(e.1)) {
            let met = c.ends.iter().filter(|e| *e == end).count();
            assert!(met > 1, "{at}: a stroke ends alone at {end:?}");
        }
        edge_is_whole(&c.edge, height, at);
        if let Some(window) = c.drawn.get("window-inner") {
            for (paper, corner) in &c.papers {
                within_corner(*window, *paper, *corner, at);
            }
        }
        let eased = |f: &Foot| f.reach <= 540 * f.open / 100 + 3;
        let whole = |f: &Foot| f.open < 100 || f.reach >= 537;
        let feet = c.feet.iter().all(|f| eased(f) && whole(f));
        assert!(
            feet,
            "{at}: a foot curving unlike its tab's opening: {:?}",
            c.feet
        );
        let (mut stroked, mut filled) = (c.feet.clone(), c.filled_feet.clone());
        stroked.sort();
        filled.sort();
        assert_eq!(stroked, filled, "{at}: feet filled unlike they are stroked");
        let last =
            |id: &SharedString, what| c.painted.iter().rposition(|p| *p == (id.clone(), what));
        for id in layers.keys() {
            let (shape, label) = (last(id, Painted::Shape), last(id, Painted::Label));
            assert!(
                shape.is_some() && shape < label,
                "{at}: {id}'s label under its tab"
            );
            let b = c.drawn[id];
            let w = f32::from(b.size.width);
            assert_eq!(w, w.round(), "{at}: {id} is {w} wide");
            let label = c.drawn[&SharedString::from(format!("{id}-label"))];
            assert_eq!(
                label.left(),
                b.left(),
                "{at}: {id}'s label off its outer edge"
            );
        }
    });
}

fn edge_is_whole(edge: &[Edge], height: f32, at: &str) {
    let opens: Vec<(f32, f32)> = edge
        .iter()
        .filter_map(|e| match *e {
            Edge::Fill { from, to, .. } => Some((from, to)),
            _ => None,
        })
        .collect();
    let near_foot = |y: f32| {
        let near = |a: f32| (y - a).abs() < NEAR_FOOT;
        opens.iter().any(|&(a, b)| near(a) || near(b))
    };
    let line = |y: f32| -> f32 {
        let alpha = |e: &Edge| match *e {
            Edge::Line { alpha, .. } if e.covers(y) => alpha,
            _ => 0.,
        };
        edge.iter().map(alpha).sum()
    };
    let runs = edge.iter().filter_map(|e| match *e {
        Edge::Line { from, to, .. } => Some((from, to)),
        _ => None,
    });
    let (top, bottom) = runs.fold((height, 0f32), |(t, b), (f, e)| (t.min(f), b.max(e)));
    for y in (top.ceil() as i32..bottom.floor() as i32).map(|y| y as f32 + 0.5) {
        if near_foot(y) {
            continue;
        }
        let inside = opens.iter().any(|&(a, b)| y > a && y < b);
        let want = if inside { 0. } else { 1. };
        let got = line(y);
        assert!(
            (got - want).abs() < 0.01,
            "{at}: line {got} at {y}, not {want}"
        );
    }
}

/// A fill reaching into the window's rounded bottom-right corner rounds at least as much, so
/// nothing paints past the window's edge there.
fn within_corner(
    window: gpui::Bounds<gpui::Pixels>,
    paper: gpui::Bounds<gpui::Pixels>,
    corner: f32,
    at: &str,
) {
    let radius = super::chrome::WINDOW_RADIUS - 1.;
    let edge = |b: gpui::Bounds<gpui::Pixels>| (f32::from(b.right()), f32::from(b.bottom()));
    let ((wr, wb), (pr, pb)) = (edge(window), edge(paper));
    let (from_right, from_bottom) = (wr - pr, wb - pb);
    if from_right >= radius || from_bottom >= radius {
        return;
    }
    let inner = (pr - corner, pb - corner);
    let outer = (wr - radius, wb - radius);
    let (dx, dy) = ((inner.0 - outer.0).max(0.), (inner.1 - outer.1).max(0.));
    let reach = (dx * dx + dy * dy).sqrt() + corner;
    assert!(
        reach <= radius + 0.5,
        "{at}: a fill paints past the window's corner: {paper:?} rounding {corner} in {window:?}"
    );
}
