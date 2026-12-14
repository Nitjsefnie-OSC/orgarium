use crate::probe::{Painted, painted, record};
use crate::shape::{Corner, corner, smooth};
use crate::sideways::{Reading, turn};
use crate::{Icon, Probed};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Hsla, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, ease_out_quint, point, px,
};
use gpui_base::motion::{Transition, transition};
use std::rc::Rc;
use std::time::Duration;

pub const TEXT: f32 = 11.;
pub const ROOM: f32 = 110.;
const ACROSS: f32 = 6.;
const FORWARD: f32 = 5.;
const SLOPE: f32 = 0.36;
const ENDS: f32 = 7.;
const OVERLAP: f32 = 5.;
const ROUND: f32 = 5.;
pub(crate) const FOOT: f32 = 4.;
const ICON: f32 = 13.;
pub const MOVE: Duration = Duration::from_millis(180);

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type Hover = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct Tab {
    pub id: SharedString,
    pub name: SharedString,
    pub icon: Option<Icon>,
    pub tint: (Hsla, Hsla),
    pub front: bool,
    pub open: bool,
    pub on_click: Handler,
    pub on_hover: Hover,
    pub on_menu: Option<OnMenu>,
    /// A tab without drops takes no list row dragged onto it.
    pub drops: Option<Drops>,
}

pub type OnMenu = Rc<dyn Fn(gpui::Point<Pixels>, &mut Window, &mut App)>;
pub type OnDrop = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a tab does with a list row dragged over it, and dropped on it.
#[derive(Clone)]
pub struct Drops {
    pub over: Hover,
    pub drop: OnDrop,
}

pub(crate) fn takes_drops<E: InteractiveElement>(el: E, t: &Tab) -> E {
    use crate::list::Dragged;
    let Some(Drops { over, drop }) = t.drops.clone() else {
        return el;
    };
    el.on_drag_move::<Dragged>(move |e, window, cx| {
        over(e.bounds.contains(&e.event.position), window, cx)
    })
    .can_drop(|d, _, _| d.is::<Dragged>())
    .on_drop(move |_: &Dragged, window, cx| drop(window, cx))
}

impl Tab {
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        tint: (Hsla, Hsla),
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_hover: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        Tab {
            id: id.into(),
            name: name.into(),
            icon: None,
            tint,
            front: false,
            open: false,
            on_click: Rc::new(on_click),
            on_hover: Rc::new(on_hover),
            on_menu: None,
            drops: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub top: f32,
    pub length: f32,
    pub rest: f32,
    pub forward: f32,
}

impl Place {
    pub fn slope(width: f32) -> f32 {
        width * SLOPE
    }

    pub(crate) fn lift(&self, width: f32) -> f32 {
        ((width - self.rest) / (self.forward - self.rest)).clamp(0., 1.)
    }
}

pub fn layout(tabs: &[Tab], font: &[u8], top: f32) -> Vec<Place> {
    let mut at = top;
    let mut places = Vec::new();
    for t in tabs {
        let (across, along) = match t.icon {
            Some(_) => (ICON, ICON),
            None => turn(font, &t.name, TEXT, ROOM, Reading::Up)
                .map_or((ICON, ICON), |n| (n.width, n.height)),
        };
        // Whole pixels, so the tabs' straight edges fall on one column and stay crisp.
        let rest = (across + 2. * ACROSS).round();
        let forward = rest + FORWARD;
        let length = (along + 2. * (Place::slope(forward) + ENDS)).round();
        places.push(Place {
            top: at,
            length,
            rest,
            forward,
        });
        at += length - OVERLAP;
    }
    places
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eased {
    pub width: f32,
    pub open: f32,
}

pub fn ease(tabs: &[Tab], places: &[Place], window: &mut Window, cx: &mut App) -> Vec<Eased> {
    let policy = Transition::new(MOVE).ease(ease_out_quint());
    let mut eased = Vec::new();
    for (t, p) in tabs.iter().zip(places) {
        let out = px(if t.front || t.open { p.forward } else { p.rest });
        let width = transition((t.id.clone(), "width"), out, policy.clone(), window, cx);
        let open = px(if t.open { 1. } else { 0. });
        let open = transition((t.id.clone(), "open"), open, policy.clone(), window, cx);
        eased.push(Eased {
            width: f32::from(width).round(),
            open: f32::from(open),
        });
    }
    eased
}

#[derive(IntoElement)]
pub struct Binder {
    tabs: Vec<Tab>,
    eased: Vec<Eased>,
    width: f32,
    top: f32,
    font: &'static [u8],
    ink: Hsla,
}

pub fn binder(
    tabs: Vec<Tab>,
    eased: Vec<Eased>,
    width: f32,
    top: f32,
    font: &'static [u8],
    ink: Hsla,
) -> Binder {
    Binder {
        tabs,
        eased,
        width,
        top,
        font,
        ink,
    }
}

impl RenderOnce for Binder {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let places = layout(&self.tabs, self.font, self.top);
        let mut order: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| self.eased[i].open == 0.)
            .rev()
            .collect();
        order.sort_by_key(|&i| self.tabs[i].front);
        let ink = self.ink;
        let drawn = order.into_iter().map(|i| {
            let (t, p, w) = (&self.tabs[i], places[i], self.eased[i].width);
            let (fill, id, open) = (t.tint.1, t.id.clone(), t.open);
            let paint = canvas(
                |_, _, _| {},
                move |b: Bounds<Pixels>, _, window, cx| {
                    let (right, top) = (f32::from(b.right()), f32::from(b.top()));
                    let shape = outline(right, top, w, p.length, false);
                    fall(&shape, p.lift(w), ink, window);
                    if let Some(path) = smooth(&shape, None) {
                        window.paint_path(path, fill);
                    }
                    record(cx, |c| {
                        c.tabs.push((id.clone(), open));
                        c.painted.push((id.clone(), Painted::Shape));
                    });
                },
            );
            button(t, p, w)
                .right_0()
                .child(paint.absolute().size_full())
                .child(label(t, p, self.font))
        });
        div()
            .relative()
            .w(px(self.width))
            .h_full()
            .children(drawn.collect::<Vec<_>>())
    }
}

pub(crate) fn outline(right: f32, top: f32, w: f32, length: f32, feet: bool) -> [Corner; 4] {
    let s = Place::slope(w);
    let foot = if feet { FOOT } else { 0. };
    [
        corner(point(px(right), px(top + length)), foot),
        corner(point(px(right - w), px(top + length - s)), ROUND),
        corner(point(px(right - w), px(top + s)), ROUND),
        corner(point(px(right), px(top)), foot),
    ]
}

pub(crate) fn fall(shape: &[Corner], lift: f32, ink: Hsla, window: &mut Window) {
    const REST: [(f32, f32, f32); 4] = [
        (-0.5, 1., 0.05),
        (-1., 2., 0.03),
        (-1.5, 3., 0.015),
        (-1.5, 3., 0.),
    ];
    const LIFTED: [(f32, f32, f32); 4] = [
        (-0.5, 1., 0.06),
        (-1., 2., 0.045),
        (-1.5, 3.5, 0.03),
        (-2., 5., 0.018),
    ];
    let mix = |a: f32, b: f32| a + (b - a) * lift;
    for (r, l) in REST.iter().zip(LIFTED) {
        let (dx, dy, a) = (mix(r.0, l.0), mix(r.1, l.1), mix(r.2, l.2));
        let moved: Vec<_> = shape
            .iter()
            .map(|c| corner(point(c.at.x + px(dx), c.at.y + px(dy)), c.radius))
            .collect();
        if let Some(path) = smooth(&moved, None) {
            window.paint_path(path, ink.opacity(a));
        }
    }
}

pub(crate) fn crisp(corners: &[Corner]) -> Vec<Corner> {
    let half = px(0.5);
    corners
        .iter()
        .map(|c| corner(point(c.at.x - half, c.at.y + half), c.radius))
        .collect()
}

pub(crate) fn button(t: &Tab, p: Place, w: f32) -> gpui_base::Button {
    let id = t.id.clone();
    let (click, hover, menu) = (t.on_click.clone(), t.on_hover.clone(), t.on_menu.clone());
    takes_drops(gpui_base::Button::new(t.id.clone()), t)
        .role(Role::Tab)
        .accessibility_label(t.name.clone())
        .aria_selected(t.open || t.front)
        .focusable(false)
        .tab_stop(false)
        .occlude()
        .probe(move || id.clone())
        .absolute()
        .top(px(p.top))
        .w(px(w))
        .h(px(p.length))
        .on_click(move |e, window, cx| click(e, window, cx))
        .on_hover(move |over, window, cx| hover(*over, window, cx))
        .on_mouse_down(gpui::MouseButton::Right, move |e, window, cx| {
            if let Some(menu) = &menu {
                menu(e.position, window, cx);
            }
        })
}

pub(crate) fn label(t: &Tab, p: Place, font: &[u8]) -> AnyElement {
    let color = t.tint.0;
    let inner = match t.icon {
        Some(icon) => Some(icon.draw(ICON, color).into_any_element()),
        None => crate::sideways(font, &t.name, TEXT, ROOM, Reading::Up, color),
    };
    let id = t.id.clone();
    div()
        .absolute()
        .top_0()
        .left_0()
        .w(px(p.rest))
        .h(px(p.length))
        .flex()
        .items_center()
        .justify_center()
        .children(inner)
        .probe({
            let id = id.clone();
            move || SharedString::from(format!("{id}-label"))
        })
        .child(painted(id, Painted::Label))
        .into_any_element()
}
