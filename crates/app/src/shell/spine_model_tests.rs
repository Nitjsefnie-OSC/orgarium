use super::drawer_preview_tests::{pass, pass_over};
use super::drawer_tests::{click, drawer, key, plan, tab};
use super::tests::{app, real};
use gpui::VisualTestContext;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use ui_kit::Controls;
use ui_kit::probe::{Edge, Painted};

const FOOT_ZONE: f32 = 7.;

type Step = fn(&mut VisualTestContext, &Path);

const CLOSED: (bool, bool) = (false, false);
const FLOATING: (bool, bool) = (true, false);
const DOCKED: (bool, bool) = (true, true);

fn steps() -> Vec<(&'static str, Step, (bool, bool), usize)> {
    vec![
        ("closed on a note", |_, _| {}, CLOSED, 1),
        (
            "opens on the lit tab",
            |cx, work| pass_over(cx, &tab(work)),
            FLOATING,
            1,
        ),
        (
            "previews the next tab",
            |cx, work| pass_over(cx, &tab(&sibling(work))),
            FLOATING,
            2,
        ),
        (
            "previews a far tab",
            |cx, _| pass_over(cx, "tab-home"),
            FLOATING,
            2,
        ),
        (
            "back on the lit tab",
            |cx, work| pass_over(cx, &tab(work)),
            FLOATING,
            1,
        ),
        ("goes", |cx, _| pass(cx, 900., 600., 0), CLOSED, 1),
        ("docked", |cx, _| cx.simulate_keystrokes(key()), DOCKED, 1),
        (
            "docked, a tab hovered",
            |cx, work| pass_over(cx, &tab(&sibling(work))),
            DOCKED,
            1,
        ),
        (
            "popped out",
            |cx, _| cx.simulate_keystrokes(key()),
            FLOATING,
            1,
        ),
        (
            "the notebook's page",
            |cx, _| click(cx, "drawer-notebook"),
            CLOSED,
            1,
        ),
        ("Home's page", |cx, _| click(cx, "tab-home"), CLOSED, 1),
    ]
}

fn sibling(work: &Path) -> std::path::PathBuf {
    work.parent().unwrap().join("personal")
}

#[test]
fn every_frame_draws_each_tab_once_and_the_edge_whole_round_the_open_ones() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    for (step, act, state, open) in steps() {
        act(cx, &work);
        for frame in 0..14 {
            check(cx, &format!("{step}, frame {frame}"));
            cx.executor().advance_clock(Duration::from_millis(16));
        }
        assert_eq!(drawer(cx), state, "{step}");
        let opened = cx.update(|_, cx| cx.global::<Controls>().tabs.iter().filter(|t| t.1).count());
        assert_eq!(opened, open, "{step}: tabs open");
    }
}

fn check(cx: &mut VisualTestContext, at: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let height = cx.update(|window, _| f32::from(window.viewport_size().height));
    cx.update(|_, cx| {
        let c = cx.global::<Controls>();
        let mut times: BTreeMap<_, usize> = BTreeMap::new();
        c.tabs
            .iter()
            .for_each(|(id, _)| *times.entry(id.clone()).or_default() += 1);
        assert!(
            times.values().all(|&n| n == 1),
            "{at}: a tab drawn twice: {times:?}"
        );
        assert!(c.tabs.iter().any(|(_, open)| *open), "{at}: no tab open");
        edge_is_whole(&c.edge, height, at);
        let full = c.feet.iter().all(|f| f.reach >= 540);
        assert!(full, "{at}: a foot cut short: {:?}", c.feet);
        let (mut stroked, mut filled) = (c.feet.clone(), c.filled_feet.clone());
        stroked.sort();
        filled.sort();
        assert_eq!(stroked, filled, "{at}: feet filled unlike they are stroked");
        let at_paint =
            |id: &gpui::SharedString, what| c.painted.iter().position(|p| p == &(id.clone(), what));
        for (id, _) in &c.tabs {
            let (shape, label) = (at_paint(id, Painted::Shape), at_paint(id, Painted::Label));
            assert!(
                shape < label && shape.is_some(),
                "{at}: {id}'s label not over its tab"
            );
            let b = c.drawn[id];
            let w = f32::from(b.size.width);
            assert_eq!(w, w.round(), "{at}: {id} is {w} wide");
            let label = c.drawn[&gpui::SharedString::from(format!("{id}-label"))];
            assert_eq!(
                label.left(),
                b.left(),
                "{at}: {id}'s label left its outer edge"
            );
        }
    });
}

fn edge_is_whole(edge: &[Edge], height: f32, at: &str) {
    let opens: Vec<(f32, f32)> = edge
        .iter()
        .filter_map(|e| match *e {
            Edge::Fill { from, to } => Some((from, to)),
            _ => None,
        })
        .collect();
    let near_foot = |y: f32| {
        opens
            .iter()
            .any(|&(a, b)| (y - a).abs() < FOOT_ZONE || (y - b).abs() < FOOT_ZONE)
    };
    let inside = |y: f32| opens.iter().any(|&(a, b)| y > a && y < b);
    let lined = |y: f32| {
        edge.iter()
            .any(|e| matches!(e, Edge::Line { .. }) && e.covers(y))
    };
    for y in (0..height as i32).map(|y| y as f32 + 0.5) {
        if near_foot(y) {
            continue;
        }
        match inside(y) {
            true => assert!(!lined(y), "{at}: the line crosses an open tab at {y}"),
            false => assert!(lined(y), "{at}: no line at {y}"),
        }
    }
}
