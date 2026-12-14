use super::drawer_pin_tests::{drag_to, let_go};
use super::drawer_tests::{
    away, click, drawer, key, on_spine, plan, rest, root_of, row, showing, tab,
};
use super::frame::Shown;
use super::history::Step as Move;
use super::notebook_page_tests::drawn;
use super::tests::{app, frame, real, step_key};
use gpui::{Modifiers, VisualTestContext, px};
use runtime::spine::Key;
use std::path::Path;
use std::time::Duration;
use ui_kit::Controls;

pub(super) fn rest_on_tab(cx: &mut VisualTestContext, root: &Path) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|_, cx| Controls::get(cx, &tab(root))).unwrap();
    rest(cx, f32::from(at.center().x), f32::from(at.center().y));
}

fn shows(cx: &mut VisualTestContext) -> Option<String> {
    drawer(cx).0.then(|| showing(cx)).flatten()
}

fn chosen(cx: &mut VisualTestContext) -> String {
    drawer(cx);
    let frame = frame(cx);
    cx.update(|_, cx| match &frame.read(cx).drawer.chosen {
        Key::Home => "Home".to_owned(),
        key => key
            .root()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
    })
}

fn tree_is_chosen(cx: &mut VisualTestContext) -> bool {
    let frame = frame(cx);
    cx.update(|_, cx| {
        let drawer = &frame.read(cx).drawer;
        drawer
            .tree()
            .is_some_and(|t| t.read(cx).tab == drawer.chosen)
    })
}

fn screen(cx: &mut VisualTestContext) -> String {
    let frame = frame(cx);
    cx.update(|_, cx| match &frame.read(cx).shown {
        Shown::Note(shell) => name_of(shell.read(cx).path.as_path()),
        Shown::Notebook(page) => format!("{} page", name_of(page.read(cx).tab.root().unwrap())),
        Shown::Dashboard(_) => "Home page".to_owned(),
        Shown::Empty(_) => "nothing".to_owned(),
    })
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

type Step = fn(&mut VisualTestContext, &Path);

struct Case {
    case: &'static str,
    setup: Step,
    act: Step,
    drawer: (bool, bool),
    shows: Option<&'static str>,
    chosen: &'static str,
    screen: &'static str,
}

fn case(
    case: &'static str,
    setup: Step,
    act: Step,
    drawer: (bool, bool),
    shows: Option<&'static str>,
    chosen: &'static str,
    screen: &'static str,
) -> Case {
    Case {
        case,
        setup,
        act,
        drawer,
        shows,
        chosen,
        screen,
    }
}

const FLOATING: (bool, bool) = (true, false);
const DOCKED: (bool, bool) = (true, true);
const CLOSED: (bool, bool) = (false, false);

fn none(_: &mut VisualTestContext, _: &Path) {}

fn rested(cx: &mut VisualTestContext, personal: &Path) {
    rest_on_tab(cx, personal);
}

fn by_the_pointer() -> Vec<Case> {
    let personal = Some("personal");
    vec![
        case(
            "a rest", none, rested, FLOATING, personal, "work", "plan.org",
        ),
        case(
            "back from the drawer's list",
            |cx, work| {
                rest_on_tab(cx, work);
                let frame = frame(cx);
                let card = cx.update(|_, cx| frame.read(cx).drawer.area.get()).unwrap();
                rest(cx, f32::from(card.center().x), f32::from(card.center().y));
            },
            rested,
            FLOATING,
            personal,
            "work",
            "plan.org",
        ),
        case(
            "it moves with the pointer",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                rest_on_tab(cx, &personal.parent().unwrap().join("work"));
            },
            FLOATING,
            Some("work"),
            "work",
            "plan.org",
        ),
        case(
            "a rest then a leave",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                away(cx);
            },
            CLOSED,
            None,
            "work",
            "plan.org",
        ),
        case(
            "back on the spine, the lit tab",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                away(cx);
                on_spine(cx);
            },
            FLOATING,
            Some("work"),
            "work",
            "plan.org",
        ),
    ]
}

fn by_a_click() -> Vec<Case> {
    let personal = Some("personal");
    vec![
        case(
            "a rest then a click",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, &tab(personal));
            },
            CLOSED,
            None,
            "personal",
            "personal page",
        ),
        case(
            "a click on a previewed tab left on a note",
            |cx, work| {
                let personal = root_of(work).join("personal");
                click(cx, &tab(&personal));
                click(cx, &row(&personal.join("ideas.org")));
                cx.simulate_keystrokes(step_key(Move::Back));
                away(cx);
            },
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, &tab(personal));
            },
            FLOATING,
            personal,
            "personal",
            "ideas.org",
        ),
        case(
            "a click without a rest",
            none,
            |cx, personal| click(cx, &tab(personal)),
            FLOATING,
            personal,
            "personal",
            "plan.org",
        ),
        case(
            "a note opened from the preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, &row(&personal.join("ideas.org")));
            },
            FLOATING,
            personal,
            "personal",
            "ideas.org",
        ),
        case(
            "the sidebar button during a preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, "sidebar");
            },
            DOCKED,
            Some("work"),
            "work",
            "plan.org",
        ),
        case(
            "open as a page during a preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                click(cx, "drawer-notebook");
            },
            CLOSED,
            None,
            "personal",
            "personal page",
        ),
        case(
            "the edge dragged to the page during a preview",
            none,
            |cx, personal| {
                rest_on_tab(cx, personal);
                drag_to(cx, 700.);
                let_go(cx);
            },
            CLOSED,
            None,
            "personal",
            "personal page",
        ),
    ]
}

fn pinned_beside_home(cx: &mut VisualTestContext, work: &Path) {
    cx.simulate_keystrokes(key());
    let loose = root_of(work).join("loose.org");
    std::fs::write(&loose, "#+title: Loose\n").unwrap();
    let frame = frame(cx);
    cx.update(|window, cx| {
        frame.update(cx, |f, cx| {
            f.open_here_from(loose, Key::Home, false, window, cx)
        })
    });
    cx.run_until_parked();
}

fn where_none_shows() -> Vec<Case> {
    vec![
        case(
            "docked",
            |cx, _| cx.simulate_keystrokes(key()),
            rested,
            DOCKED,
            Some("work"),
            "work",
            "plan.org",
        ),
        case(
            "on a page",
            |cx, work| {
                click(cx, &tab(work));
                click(cx, &tab(work));
            },
            rested,
            CLOSED,
            None,
            "work",
            "work page",
        ),
        case(
            "pinned beside a note under Home",
            pinned_beside_home,
            rested,
            FLOATING,
            Some("personal"),
            "Home",
            "loose.org",
        ),
        case(
            "pinned beside a note under Home, then a leave",
            pinned_beside_home,
            |cx, personal| {
                rest_on_tab(cx, personal);
                away(cx);
            },
            CLOSED,
            None,
            "Home",
            "loose.org",
        ),
    ]
}

#[test]
fn resting_on_a_tab_previews_its_notebook_in_the_floating_drawer_and_a_click_on_it_opens_its_page()
{
    let all = [by_the_pointer(), by_a_click(), where_none_shows()];
    for c in all.into_iter().flatten() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let (_, work, cx) = plan(&mut app, &real(&dir));
        (c.setup)(cx, &work);
        (c.act)(cx, &root_of(&work).join("personal"));
        let case = c.case;
        assert_eq!(drawer(cx), c.drawer, "{case}: the drawer");
        assert_eq!(shows(cx).as_deref(), c.shows, "{case}: it shows");
        assert_eq!(chosen(cx), c.chosen, "{case}: the chosen tab");
        assert_eq!(screen(cx), c.screen, "{case}: the screen");
        if c.drawer == DOCKED {
            assert!(tree_is_chosen(cx), "{case}: docked, the chosen tab's tree");
        }
    }
}

#[test]
fn a_floating_drawer_slides_away_on_the_notebook_it_previewed_and_is_gone_once_put_away() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let personal = root_of(&work).join("personal");
    rest_on_tab(cx, &personal);
    let ideas = row(&personal.join("ideas.org"));
    assert!(drawn(cx, &ideas), "previewing personal");
    cx.simulate_mouse_move(gpui::point(px(900.), px(600.)), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(drawer(cx), CLOSED, "the pointer away, it goes");
    assert_eq!(chosen(cx), "work", "back to the lit tab");
    cx.executor().advance_clock(Duration::from_millis(40));
    assert!(drawn(cx, &ideas), "sliding away, on personal still");
    cx.executor().advance_clock(Duration::from_millis(500));
    assert!(!drawn(cx, &ideas), "put away, gone");
}

#[test]
fn each_tab_s_view_comes_in_as_its_own_though_the_inbox_shares_its_notebook_s_root() {
    let work = Path::new("/notes/work");
    let tabs = [
        Key::Home,
        Key::Inbox,
        Key::Notebook(work.to_path_buf()),
        Key::Notebook(work.join("inbox")),
    ];
    let ids: std::collections::HashSet<_> = tabs.iter().map(super::drawer_view::view_id).collect();
    assert_eq!(ids.len(), tabs.len(), "{ids:?}");
}

/// The pointer over a control for no time at all.
fn pass_over(cx: &mut VisualTestContext, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.update(|_, cx| Controls::get(cx, name)).unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

fn pass(cx: &mut VisualTestContext, x: f32, y: f32, wait: u64) {
    cx.simulate_mouse_move(gpui::point(px(x), px(y)), None, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(wait));
    cx.run_until_parked();
}

#[test]
fn the_pointer_going_fast_shows_each_tab_it_crosses_at_once_and_going_by_the_spine_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (_, work, cx) = plan(&mut app, &real(&dir));
    let personal = root_of(&work).join("personal");
    pass_over(cx, &tab(&personal));
    assert_eq!(
        shows(cx).as_deref(),
        Some("personal"),
        "opened by a tab at once"
    );
    pass_over(cx, "tab-home");
    assert_eq!(shows(cx).as_deref(), Some("Home"), "the next tab at once");
    pass_over(cx, &tab(&work));
    assert_eq!(shows(cx).as_deref(), Some("work"));
    pass(cx, 900., 600., 40);
    pass(cx, 150., 600., 500);
    assert_eq!(
        drawer(cx),
        FLOATING,
        "out of it and straight back, it stays"
    );
    pass(cx, 900., 600., 500);
    assert_eq!(drawer(cx), CLOSED);
    pass(cx, 20., 600., 20);
    pass(cx, 900., 600., 500);
    assert_eq!(
        drawer(cx),
        CLOSED,
        "the pointer going by the spine opens nothing"
    );
}
