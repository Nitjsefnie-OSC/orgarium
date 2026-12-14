use super::drawer_preview_tests::{pass, pass_over};
use super::drawer_tests::{click, drawer, key, plan, tab};
use super::tests::{app, real};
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

fn steps() -> Vec<(&'static str, Step, (bool, bool), In)> {
    vec![
        ("closed on a note", |_, _| {}, CLOSED, lit),
        (
            "opens on the lit tab",
            |cx, w| pass_over(cx, &tab(w)),
            FLOATING,
            lit,
        ),
        (
            "previews the next tab",
            |cx, w| pass_over(cx, &tab(&next(w))),
            FLOATING,
            |w| Key::Notebook(next(w)),
        ),
        (
            "previews a far tab",
            |cx, _| pass_over(cx, "tab-home"),
            FLOATING,
            |_| Key::Home,
        ),
        (
            "back on the lit tab",
            |cx, w| pass_over(cx, &tab(w)),
            FLOATING,
            lit,
        ),
        ("goes", |cx, _| pass(cx, 900., 600., 0), CLOSED, lit),
        ("docked", |cx, _| cx.simulate_keystrokes(key()), DOCKED, lit),
        (
            "docked, a tab hovered",
            |cx, w| pass_over(cx, &tab(&next(w))),
            DOCKED,
            lit,
        ),
        (
            "popped out",
            |cx, _| cx.simulate_keystrokes(key()),
            FLOATING,
            lit,
        ),
        (
            "the notebook's page",
            |cx, _| click(cx, "drawer-notebook"),
            CLOSED,
            lit,
        ),
        (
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
    let (_, work, cx) = plan(&mut app, &real(&dir));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    for (step, act, state, shows) in steps() {
        let mut pages = vec![column(cx)];
        act(cx, &work);
        for frame in 0..14 {
            check(cx, &format!("{step}, frame {frame}"));
            pages.push(column(cx));
            cx.executor().advance_clock(Duration::from_millis(16));
        }
        let travel = (pages[pages.len() - 1] - pages[0]).abs();
        let most = pages
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0., f32::max);
        assert!(
            most <= travel / 2. + 1.,
            "{step}: the page jumps {most} of {travel}"
        );
        assert_eq!(drawer(cx), state, "{step}");
        let paper = cx.update(|_, cx| super::columns::theme_of(&shows(&work), cx).paper);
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
        if state == FLOATING {
            assert!(
                sheets.contains(&paper),
                "{step}: the drawer in the paper of what it shows"
            );
        }
    }
}

fn column(cx: &mut VisualTestContext) -> f32 {
    cx.update(|_, cx| Controls::get(cx, "page-column").map_or(0., |b| f32::from(b.left())))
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
        let top_or_bottom = |y: i32| y == 0 || y == (height * 100.) as i32;
        for end in c.ends.iter().filter(|e| !top_or_bottom(e.1)) {
            let met = c.ends.iter().filter(|e| *e == end).count();
            assert!(met > 1, "{at}: a stroke ends alone at {end:?}");
        }
        edge_is_whole(&c.edge, height, at);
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
    for y in (0..height as i32).map(|y| y as f32 + 0.5) {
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
