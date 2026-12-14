use crate::binder::{FOOT, Place, Tab, button, crisp, fall, label, outline};
use crate::probe::{Edge, Foot, Painted, record};
use crate::shape::{Corner, corner, reach, smooth, smooth_line};
use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, Pixels, Point, RenderOnce, Styled, Window,
    canvas, div, point, px,
};

#[derive(Clone)]
pub struct Opening {
    pub tab: Tab,
    pub place: Place,
    pub width: f32,
    pub paper: Hsla,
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
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (x, line, ink) = (self.x, self.line, self.ink);
        let openings = self.openings.clone();
        let paint = canvas(
            |_, _, _| {},
            move |b: Bounds<Pixels>, _, window, cx| {
                let (l, top) = (f32::from(b.left()) + x, f32::from(b.top()));
                let spans: Vec<Span> = openings
                    .iter()
                    .map(|o| Span {
                        top: top + o.place.top,
                        length: o.place.length,
                        w: o.width,
                    })
                    .collect();
                let trace = trace(l, (top, f32::from(b.bottom())), &spans);
                for ((o, s), fill) in openings.iter().zip(&spans).zip(&trace.fills) {
                    fall(
                        &outline(l, s.top, s.w, s.length, false),
                        o.place.lift(s.w),
                        ink,
                        window,
                    );
                    if let Some(path) = smooth(fill, None) {
                        window.paint_path(path, o.paper);
                    }
                }
                if let Some(path) = smooth_line(&crisp(&trace.line), 1.) {
                    window.paint_path(path, line);
                }
                note(cx, l, &trace, &spans, &openings);
            },
        );
        let buttons: Vec<_> = self
            .openings
            .iter()
            .map(|o| {
                button(&o.tab, o.place, o.width, cx)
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

#[derive(Clone, Copy, Debug)]
struct Span {
    top: f32,
    length: f32,
    w: f32,
}

impl Span {
    fn bottom(&self) -> f32 {
        self.top + self.length
    }
}

struct Trace {
    line: Vec<Corner>,
    fills: Vec<Vec<Corner>>,
}

fn trace(l: f32, (from, to): (f32, f32), spans: &[Span]) -> Trace {
    let on = |y: f32| corner(point(px(l), px(y)), 0.);
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].top.total_cmp(&spans[*b].top));
    let overlaps = |a: usize, b: usize| spans[b].top < spans[a].bottom();
    let mut line = vec![on(from)];
    let mut fills = vec![Vec::new(); spans.len()];
    for (k, &i) in order.iter().enumerate() {
        let s = spans[i];
        let [low_foot, low, high, high_foot] = outline(l, s.top, s.w, s.length, true);
        let before = k.checked_sub(1).map(|j| order[j]);
        let after = order.get(k + 1).copied();
        let mut fill = Vec::new();
        match before.filter(|&j| overlaps(j, i)) {
            Some(_) => fill.push(on(s.top)),
            None => {
                let above = line.last().map_or(from, |c| f32::from(c.at.y));
                fill.extend([on(above), high_foot]);
                line.push(high_foot);
            }
        }
        line.extend([high, low]);
        fill.extend([high, low]);
        match after.filter(|&j| overlaps(i, j)) {
            Some(j) => {
                line.push(corner(cross(l, s, spans[j]), 0.));
                fill.push(on(s.bottom()));
            }
            None => {
                line.push(low_foot);
                let below = after.map_or(to, |j| spans[j].top);
                fill.extend([low_foot, on(below)]);
            }
        }
        fills[i] = fill;
    }
    line.push(on(to));
    Trace { line, fills }
}

fn cross(l: f32, a: Span, b: Span) -> Point<Pixels> {
    let (sa, sb) = (Place::slope(a.w), Place::slope(b.w));
    let (p, q) = ((l - a.w, a.bottom() - sa), (l, a.bottom()));
    let (r, u) = ((l, b.top), (l - b.w, b.top + sb));
    let (d1, d2) = ((q.0 - p.0, q.1 - p.1), (u.0 - r.0, u.1 - r.1));
    let den = d1.0 * d2.1 - d1.1 * d2.0;
    let t = if den.abs() < 1e-6 {
        0.5
    } else {
        ((r.0 - p.0) * d2.1 - (r.1 - p.1) * d2.0) / den
    };
    point(px(p.0 + t * d1.0), px(p.1 + t * d1.1))
}

fn note(cx: &mut App, l: f32, trace: &Trace, spans: &[Span], openings: &[Opening]) {
    if !crate::probe::ON {
        return;
    }
    let line = &trace.line;
    let on = |c: &Corner| (f32::from(c.at.x) - l).abs() < 0.01;
    let runs: Vec<Edge> = line
        .windows(2)
        .filter(|w| on(&w[0]) && on(&w[1]))
        .map(|w| {
            let (a, b) = (f32::from(w[0].at.y), f32::from(w[1].at.y));
            Edge::Line {
                from: a.min(b),
                to: a.max(b),
            }
        })
        .collect();
    let feet = (1..line.len() - 1)
        .filter(|&i| line[i].radius == FOOT)
        .map(|i| foot(line[i - 1], line[i], line[i + 1]))
        .collect::<Vec<_>>();
    let mut filled = Vec::new();
    for fill in &trace.fills {
        let n = fill.len();
        for i in (0..n).filter(|&i| fill[i].radius == FOOT) {
            filled.push(foot(fill[(i + n - 1) % n], fill[i], fill[(i + 1) % n]));
        }
    }
    let fills = spans.iter().map(|s| Edge::Fill {
        from: s.top,
        to: s.bottom(),
    });
    let shapes = openings.iter().map(|o| (o.tab.id.clone(), Painted::Shape));
    record(cx, |c| {
        c.edge.extend(runs.into_iter().chain(fills));
        c.feet.extend(feet);
        c.filled_feet.extend(filled);
        c.painted.extend(shapes);
    });
}

fn foot(prev: Corner, c: Corner, next: Corner) -> Foot {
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
        sides,
    }
}
