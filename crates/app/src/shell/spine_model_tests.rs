use super::drawer_preview_tests::{pass, pass_over};
use super::drawer_tests::{click, drawer, key, plan, tab};
use super::tests::{app, real};
use gpui::{SharedString, VisualTestContext};
use runtime::spine::Key;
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
        act(cx, &work);
        for frame in 0..14 {
            check(cx, &format!("{step}, frame {frame}"));
            cx.executor().advance_clock(Duration::from_millis(16));
        }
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
        let buttons = c
            .drawn
            .keys()
            .filter(|k| k.starts_with("tab-") && !k.ends_with("-label"));
        for id in buttons {
            assert_eq!(
                times.get(id),
                Some(&1),
                "{at}: {id} not drawn once: {times:?}"
            );
        }
        let top_or_bottom = |y: i32| y == 0 || y == (height * 100.) as i32;
        for end in c.ends.iter().filter(|e| !top_or_bottom(e.1)) {
            let met = c.ends.iter().filter(|e| *e == end).count();
            assert!(met > 1, "{at}: a stroke ends alone at {end:?}");
        }
        for (id, low, high) in &c.reaches {
            let b = c.drawn[id];
            let (top, bottom) = (f32::from(b.top()), f32::from(b.bottom()));
            assert!(
                *low <= top && *high >= bottom,
                "{at}: {id}'s fill short of its base"
            );
        }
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
            Edge::Fill { from, to, open, .. } => Some((from, to, open)),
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
