use crate::binder::{FOOT, Place, Tab, button, crisp, fall, label, outline};
use crate::probe::{Edge, Foot, Painted, record};
use crate::shape::{Corner, corner, reach, smooth, smooth_line};
use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, Styled, Window, canvas, div,
    point, px,
};

const APPROACH: f32 = 2.7 * FOOT;

#[derive(Clone)]
pub struct Opening {
    pub tab: Tab,
    pub place: Place,
    pub width: f32,
    pub open: f32,
    pub paper: Hsla,
    pub line: Hsla,
}

#[derive(IntoElement)]
pub struct EdgeLine {
    x: f32,
    openings: Vec<Opening>,
    line: Hsla,
    ink: Hsla,
    font: &'static [u8],
}

pub fn edge(
    x: f32,
    openings: Vec<Opening>,
    (line, ink): (Hsla, Hsla),
    font: &'static [u8],
) -> EdgeLine {
    EdgeLine {
        x,
        openings,
        line,
        ink,
        font,
    }
}

impl RenderOnce for EdgeLine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (x, line, ink) = (self.x, self.line, self.ink);
        let openings = self.openings.clone();
        let paint = canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, cx| {
                let (l, top) = (f32::from(b.left()) + x, f32::from(b.top()));
                let bottom = f32::from(b.bottom());
                let mut spans: Vec<Span> = openings.iter().map(|o| grown(top, o)).collect();
                let trace = trace(l, (top, bottom), &mut spans);
                let mut pen = Pen { l, window, cx };
                for piece in &trace.edge {
                    pen.stroke(piece, line, 1.);
                }
                for ((o, s), shape) in openings.iter().zip(&spans).zip(&trace.shapes) {
                    if s.open >= 1. {
                        let body = outline(l, s.top, s.w, s.bottom - s.top, false);
                        fall(&body, o.place.lift(o.width), ink, pen.window);
                    }
                    pen.fill(shape, o.paper, *s, &o.tab);
                    pen.stroke(shape, o.line, s.open);
                }
            },
        );
        let buttons: Vec<_> = self
            .openings
            .iter()
            .map(|o| {
                button(&o.tab, o.place, o.width)
                    .left(px(x - o.width))
                    .child(label(&o.tab, o.place, self.font))
            })
            .collect();
        div()
            .absolute()
            .size_full()
            .child(paint.absolute().size_full())
            .children(buttons)
    }
}

struct Pen<'a> {
    l: f32,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Pen<'_> {
    fn on(&self, c: &Corner) -> bool {
        (f32::from(c.at.x) - self.l).abs() < 0.01
    }

    fn stroke(&mut self, line: &[Corner], color: Hsla, open: f32) {
        if color.a <= 0. {
            return;
        }
        if let Some(path) = smooth_line(&crisp(line), 1.) {
            self.window.paint_path(path, color);
        }
        let mut runs = Vec::new();
        for w in line.windows(2).filter(|w| self.on(&w[0]) && self.on(&w[1])) {
            let (a, b) = (f32::from(w[0].at.y), f32::from(w[1].at.y));
            runs.push(Edge::Line {
                from: a.min(b),
                to: a.max(b),
                alpha: color.a,
            });
        }
        let feet: Vec<_> = (1..line.len().saturating_sub(1))
            .filter(|&i| line[i].radius > 0. && self.on(&line[i]))
            .map(|i| foot(line[i - 1], line[i], line[i + 1], open))
            .collect();
        let ends: Vec<_> = [&line[0], &line[line.len() - 1]].map(hundredths).to_vec();
        record(self.cx, |c| {
            c.edge.extend(runs);
            c.feet.extend(feet);
            c.ends.extend(ends);
        });
    }

    fn fill(&mut self, shape: &[Corner], paper: Hsla, span: Span, tab: &Tab) {
        if let Some(path) = smooth(shape, None) {
            self.window.paint_path(path, paper);
        }
        let n = shape.len();
        let feet: Vec<_> = (0..n)
            .filter(|&i| shape[i].radius > 0. && self.on(&shape[i]))
            .map(|i| {
                foot(
                    shape[(i + n - 1) % n],
                    shape[i],
                    shape[(i + 1) % n],
                    span.open,
                )
            })
            .collect();
        let id = tab.id.clone();
        record(self.cx, |c| {
            c.edge.push(Edge::Fill {
                from: span.top,
                to: span.bottom,
                open: span.open,
                paper,
            });
            c.filled_feet.extend(feet);
            c.tabs.push((id.clone(), true));
            if span.open >= 1. {
                c.full.push(id.clone());
            }
            c.painted.push((id, Painted::Shape));
        });
    }
}

fn hundredths(c: &Corner) -> (i32, i32) {
    let at = |v: Pixels| (f32::from(v) * 100.).round() as i32;
    (at(c.at.x), at(c.at.y))
}

#[derive(Clone, Copy, Debug)]
struct Span {
    top: f32,
    bottom: f32,
    w: f32,
    open: f32,
}

fn grown(top: f32, o: &Opening) -> Span {
    let middle = top + o.place.top + o.place.length / 2.;
    let half = o.open * o.place.length / 2.;
    Span {
        top: middle - half,
        bottom: middle + half,
        w: o.width * o.open,
        open: o.open,
    }
}

struct Trace {
    edge: Vec<Vec<Corner>>,
    shapes: Vec<Vec<Corner>>,
}

fn trace(l: f32, (from, to): (f32, f32), spans: &mut [Span]) -> Trace {
    let on = |y: f32| corner(point(px(l), px(y)), 0.);
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].top.total_cmp(&spans[*b].top));
    for k in 1..order.len() {
        let (a, b) = (order[k - 1], order[k]);
        if spans[b].top < spans[a].bottom {
            let meet = (spans[a].bottom + spans[b].top) / 2.;
            (spans[a].bottom, spans[b].top) = (meet, meet);
        }
    }
    let room = |s: &Span| APPROACH * s.open;
    let mut ends = vec![(from, to); spans.len()];
    for k in 1..order.len() {
        let (a, b) = (spans[order[k - 1]], spans[order[k]]);
        let gap = b.top - a.bottom;
        let (ra, rb) = (room(&a), room(&b));
        let meet = match ra + rb > gap {
            true => a.bottom + gap * ra / (ra + rb).max(f32::EPSILON),
            false => a.bottom + ra,
        };
        ends[order[k - 1]].1 = meet;
        ends[order[k]].0 = if ra + rb > gap { meet } else { b.top - rb };
    }
    let mut edge = Vec::new();
    let mut shapes = vec![Vec::new(); spans.len()];
    let mut above = from;
    for &i in &order {
        let s = spans[i];
        let start = (s.top - room(&s)).max(ends[i].0).max(from);
        let end = (s.bottom + room(&s)).min(ends[i].1).min(to);
        if start > above {
            edge.push(vec![on(above), on(start)]);
        }
        let mut shape = vec![on(start)];
        shape.extend(
            outline(l, s.top, s.w, s.bottom - s.top, true)
                .into_iter()
                .rev(),
        );
        shape.push(on(end));
        shapes[i] = shape;
        above = end;
    }
    if to > above {
        edge.push(vec![on(above), on(to)]);
    }
    Trace { edge, shapes }
}

fn foot(prev: Corner, c: Corner, next: Corner, open: f32) -> Foot {
    let hundredths = |v: f32| (v * 100.).round() as i32;
    let side = |to: Corner| {
        let (dx, dy) = (f32::from(to.at.x - c.at.x), f32::from(to.at.y - c.at.y));
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        (hundredths(dx / len), hundredths(dy / len))
    };
    let mut sides = [side(prev), side(next)];
    sides.sort();
    Foot {
        at: (hundredths(f32::from(c.at.x)), hundredths(f32::from(c.at.y))),
        reach: hundredths(reach(prev, c, next)),
        open: hundredths(open),
        sides,
    }
}
