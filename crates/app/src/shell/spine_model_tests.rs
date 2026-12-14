use super::drawer_preview_tests::{pass, pass_over};
use super::drawer_tests::{click, drawer, key, plan, tab};
use super::tests::{app, real};
use gpui::{SharedString, VisualTestContext};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ui_kit::Controls;
use ui_kit::probe::{Edge, Painted};

const NEAR_FOOT: f32 = 14.;
const CLOSED: (bool, bool) = (false, false);
const FLOATING: (bool, bool) = (true, false);
const DOCKED: (bool, bool) = (true, true);

type Step = fn(&mut VisualTestContext, &Path);

fn steps() -> Vec<(&'static str, Step, (bool, bool))> {
    vec![
        ("closed on a note", |_, _| {}, CLOSED),
        (
            "opens on the lit tab",
            |cx, w| pass_over(cx, &tab(w)),
            FLOATING,
        ),
        (
            "previews the next tab",
            |cx, w| pass_over(cx, &tab(&next(w))),
            FLOATING,
        ),
        (
            "previews a far tab",
            |cx, _| pass_over(cx, "tab-home"),
            FLOATING,
        ),
        (
            "back on the lit tab",
            |cx, w| pass_over(cx, &tab(w)),
            FLOATING,
        ),
        ("goes", |cx, _| pass(cx, 900., 600., 0), CLOSED),
        ("docked", |cx, _| cx.simulate_keystrokes(key()), DOCKED),
        (
            "docked, a tab hovered",
            |cx, w| pass_over(cx, &tab(&next(w))),
            DOCKED,
        ),
        (
            "popped out",
            |cx, _| cx.simulate_keystrokes(key()),
            FLOATING,
        ),
        (
            "the notebook's page",
            |cx, _| click(cx, "drawer-notebook"),
            CLOSED,
        ),
        ("Home's page", |cx, _| click(cx, "tab-home"), CLOSED),
    ]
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
    for (step, act, state) in steps() {
        act(cx, &work);
        for frame in 0..14 {
            check(cx, &format!("{step}, frame {frame}"));
            cx.executor().advance_clock(Duration::from_millis(16));
        }
        assert_eq!(drawer(cx), state, "{step}");
        let open = cx.update(|_, cx| {
            let edge = &cx.global::<Controls>().edge;
            edge.iter()
                .filter(|e| matches!(e, Edge::Fill { .. }))
                .count()
        });
        assert_eq!(open, 1, "{step}: one tab open");
    }
}

fn check(cx: &mut VisualTestContext, at: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let height = cx.update(|window, _| f32::from(window.viewport_size().height));
    cx.update(|_, cx| {
        let c = cx.global::<Controls>();
        let mut times: BTreeMap<_, usize> = BTreeMap::new();
        for (id, _) in &c.tabs {
            *times.entry(id.clone()).or_default() += 1;
        }
        assert!(
            times.values().all(|&n| n == 1),
            "{at}: drawn twice: {times:?}"
        );
        edge_is_whole(&c.edge, height, at);
        let full = c
            .feet
            .iter()
            .all(|f| (f.reach - 540 * f.open / 100).abs() <= 3);
        assert!(
            full,
            "{at}: a foot not curving as far as its tab is open: {:?}",
            c.feet
        );
        let (mut stroked, mut filled) = (c.feet.clone(), c.filled_feet.clone());
        stroked.sort();
        filled.sort();
        assert_eq!(stroked, filled, "{at}: feet filled unlike they are stroked");
        let painted =
            |id: &SharedString, what| c.painted.iter().position(|p| *p == (id.clone(), what));
        for (id, _) in &c.tabs {
            let (shape, label) = (painted(id, Painted::Shape), painted(id, Painted::Label));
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
    let opens: Vec<(f32, f32, f32)> = edge
        .iter()
        .filter_map(|e| match *e {
            Edge::Fill { from, to, open } => Some((from, to, open)),
            _ => None,
        })
        .collect();
    let near_foot = |y: f32| {
        opens
            .iter()
            .any(|&(a, b, _)| (y - a).abs() < NEAR_FOOT || (y - b).abs() < NEAR_FOOT)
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
        let inside = opens.iter().find(|&&(a, b, _)| y > a && y < b);
        let want = inside.map_or(1., |&(_, _, open)| 1. - open);
        let got = line(y);
        assert!(
            (got - want).abs() < 0.01,
            "{at}: line {got} at {y}, not {want}"
        );
    }
}
