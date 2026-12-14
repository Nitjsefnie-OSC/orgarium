use super::frame::{Frame, Shown};
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Styled, Window, div, ease_out_quint,
    prelude::FluentBuilder, px,
};
use note_page::style;
use runtime::spine::Key;
use std::time::{Duration, Instant};
use ui_kit::Probed;

const SWEEP: Duration = Duration::from_millis(200);

pub(super) struct Sweep {
    kept: Shown,
    from: f32,
    to: f32,
    note_left: f32,
    start: Instant,
}

impl Frame {
    pub(super) fn body_of(&self, shown: &Shown, cx: &mut App) -> AnyElement {
        let body = match shown {
            Shown::Note(shell) => shell.clone().into_any_element(),
            Shown::Dashboard(d) => d.clone().into_any_element(),
            Shown::Notebook(p) => p.clone().into_any_element(),
            Shown::Empty(tab) => super::notebook_page::empty(tab, cx),
        };
        match shown {
            Shown::Note(_) => div()
                .size_full()
                .child(body)
                .probe("note-body")
                .into_any_element(),
            _ => body,
        }
    }

    /// A note giving way to its drawer's page grows the page out of the drawer, and back.
    pub(super) fn start_sweep(
        &mut self,
        left: Shown,
        was: Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let full = super::chrome::inner_width(window) - super::spine::WIDTH;
        let (drawn, docked) = self.drawer.drawn_at.get();
        let now = self.lit(cx);
        let expands = matches!(left, Shown::Note(_))
            && self.on_page()
            && drawn > 0.
            && self.drawer.parting.borrow().as_ref() == Some(&now);
        let contracts =
            !matches!(left, Shown::Note(_) | Shown::Empty(_)) && !self.on_page() && now == was;
        let (from, to, note_left) = match (expands, contracts) {
            (true, _) => (drawn, full, if docked { drawn } else { 0. }),
            (_, true) => {
                let to = if self.docks(window) {
                    self.fitted(self.drawer.width, window)
                } else {
                    0.
                };
                (full, to, to)
            }
            _ => return,
        };
        let start = cx.background_executor().now();
        if !cx.reduce_motion() {
            *self.drawer.sweep.borrow_mut() = Some(Sweep {
                kept: left,
                from,
                to,
                note_left,
                start,
            });
        }
    }

    pub(super) fn sweeping(&self, window: &mut Window, cx: &App) -> bool {
        let mut sweep = self.drawer.sweep.borrow_mut();
        let done = sweep
            .as_ref()
            .is_some_and(|s| cx.background_executor().now() >= s.start + SWEEP);
        if done {
            *sweep = None;
        }
        if sweep.is_some() {
            window.request_animation_frame();
        }
        sweep.is_some()
    }

    pub(super) fn content(
        &self,
        header: AnyElement,
        body: AnyElement,
        window: &Window,
        cx: &mut App,
    ) -> AnyElement {
        let column = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(header);
        let sweep = self.drawer.sweep.borrow();
        let Some(s) = sweep.as_ref() else {
            let body = div().flex_1().min_h_0().child(body);
            return column.child(body).into_any_element();
        };
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(s.start);
        let t = ease_out_quint()((elapsed.as_secs_f32() / SWEEP.as_secs_f32()).min(1.));
        let width = s.from + (s.to - s.from) * t;
        let full = s.from.max(s.to);
        let kept = self.body_of(&s.kept, cx);
        let (page, note) = if self.on_page() {
            (body, kept)
        } else {
            (kept, body)
        };
        let radius = super::chrome::inner_radius(window);
        let corner = (radius - (full - width)).clamp(0., radius);
        let note = div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .left(px(s.note_left))
            .child(note);
        let mark = gpui::canvas(
            |_, _, _| {},
            move |b, _, _, cx| ui_kit::probe::record(cx, |c| c.papers.push((b, corner))),
        );
        let page = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(px(width))
            .overflow_hidden()
            .bg(style::paper())
            .rounded_br(px(corner))
            .when(width < full - 2., |d| {
                d.border_r_1().border_color(style::edge())
            })
            .child(div().h_full().w(px(full)).child(page))
            .child(mark.absolute().top_0().left_0().size_full())
            .probe("sweep");
        let bodies = div().relative().flex_1().min_h_0().child(note).child(page);
        column.child(bodies).into_any_element()
    }
}
