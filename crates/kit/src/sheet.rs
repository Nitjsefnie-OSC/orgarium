use crate::binder::crisp;
use crate::shape::{corner, smooth, smooth_line};
use gpui::{
    AnyElement, App, Bounds, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, Styled, Window, canvas, div, point, px,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub bottom: f32,
}

#[derive(IntoElement)]
pub struct Sheet {
    card: Card,
    floating: bool,
    paper: Hsla,
    line: Hsla,
    ink: Hsla,
    reveal: f32,
    lift: f32,
    content: Option<AnyElement>,
}

const ROUND: f32 = 9.;
const CAST: f32 = 8.;

pub fn sheet(card: Card, floating: bool, (paper, line, ink): (Hsla, Hsla, Hsla)) -> Sheet {
    Sheet {
        card,
        floating,
        paper,
        line,
        ink,
        reveal: 1.,
        lift: 1.,
        content: None,
    }
}

impl Sheet {
    pub fn reveal(mut self, part: f32) -> Self {
        self.reveal = part.clamp(0., 1.);
        self
    }

    pub fn lift(mut self, lift: f32) -> Self {
        self.lift = lift.clamp(0., 1.);
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
}

impl RenderOnce for Sheet {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (card, ink, reveal, lift) = (self.card, self.ink, self.reveal, self.lift);
        let round = if self.floating { ROUND * lift } else { 0. };
        let out = card.width * reveal;
        let (paper, line) = (self.paper, self.line);
        let paint = canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, cx| {
                if out < 1. {
                    return;
                }
                crate::probe::record(cx, |c| c.sheets.push(paper));
                let l = f32::from(b.left()) + card.left;
                let (t, bot) = (
                    f32::from(b.top()) + card.top,
                    f32::from(b.bottom()) - card.bottom,
                );
                let r = l + out;
                let corners = [
                    corner(point(px(l), px(t)), 0.),
                    corner(point(px(r), px(t)), round),
                    corner(point(px(r), px(bot)), round),
                    corner(point(px(l), px(bot)), 0.),
                ];
                if let Some(path) = smooth(&corners, None) {
                    window.paint_path(path, paper);
                }
                if let Some(path) = smooth_line(&crisp(&corners), 1.) {
                    window.paint_path(path, line.opacity(reveal));
                }
            },
        );
        let place = |d: gpui::Div| {
            d.absolute()
                .left(px(card.left))
                .top(px(card.top))
                .bottom(px(card.bottom))
                .w(px(out))
                .rounded_tr(px(round))
                .rounded_br(px(round))
        };
        let shadow = (self.floating && out >= 1.).then(|| {
            place(div()).shadow(vec![gpui::BoxShadow {
                color: ink.opacity(0.12 * reveal * reveal * lift),
                offset: point(px(3.), px(6.)),
                blur_radius: px(20.),
                spread_radius: px(0.),
                inset: false,
            }])
        });
        let cast = self.floating.then(|| {
            let clear = gpui::linear_color_stop(ink.opacity(0.), 0.);
            let shade = gpui::linear_color_stop(ink.opacity(0.07 * reveal * lift), 1.);
            div()
                .absolute()
                .left(px(card.left - CAST))
                .top(px(card.top))
                .bottom(px(card.bottom))
                .w(px(CAST))
                .bg(gpui::linear_gradient(90., clear, shade))
        });
        let held = div()
            .relative()
            .h_full()
            .w(px(card.width))
            .opacity(0.5 + 0.5 * reveal);
        let content = place(div())
            .overflow_hidden()
            .occlude()
            .child(held.children(self.content));
        div()
            .absolute()
            .size_full()
            .children(shadow)
            .children(cast)
            .child(paint.absolute().size_full())
            .child(content)
    }
}
