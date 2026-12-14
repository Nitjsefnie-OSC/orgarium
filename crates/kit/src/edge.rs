use crate::binder::{FOOT, Place, Tab, button, crisp, fall, label, outline};
use crate::probe::{Edge, Foot, Painted, record};
use crate::shape::{Corner, corner, reach, smooth, smooth_line};
use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, Pixels, Point, RenderOnce, SharedString, Styled,
    Window, canvas, div, point, px,
};

const APPROACH: f32 = 2.7 * FOOT;

#[derive(Clone)]
pub struct Opening {
    pub tab: Tab,
    pub place: Place,
    pub width: f32,
    pub open: f32,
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
                        open: o.open,
                    })
                    .collect();
                let trace = trace(l, (top, f32::from(b.bottom())), &spans);
                let mut pen = Pen { l, window, cx };
                for piece in &trace.edge {
                    pen.stroke(piece, line);
                }
                for ((o, s), part) in openings.iter().zip(&spans).zip(&trace.parts) {
                    let shape = outline(l, s.top, s.w, s.length, false);
                    fall(&shape, o.place.lift(s.w), ink, pen.window);
                    let paper = o.tab.tint.1.blend(o.paper.opacity(s.open));
                    pen.fill(&part.outline, paper, (s.top, s.bottom(), s.open), &o.tab.id);
                    pen.stroke(&part.root, line.opacity(1. - s.open));
                    pen.stroke(&part.outline, line.opacity(s.open));
                }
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

struct Pen<'a> {
    l: f32,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Pen<'_> {
    fn stroke(&mut self, line: &[Corner], color: Hsla) {
        if color.a <= 0. {
            return;
        }
        if let Some(path) = smooth_line(&crisp(line), 1.) {
            self.window.paint_path(path, color);
        }
        let (l, open) = (self.l, color.a);
        let on = |c: &Corner| (f32::from(c.at.x) - l).abs() < 0.01;
        let runs = line.windows(2).filter(|w| on(&w[0]) && on(&w[1])).map(|w| {
            let (a, b) = (f32::from(w[0].at.y), f32::from(w[1].at.y));
            Edge::Line {
                from: a.min(b),
                to: a.max(b),
                alpha: color.a,
            }
        });
        let feet = (1..line.len().saturating_sub(1))
            .filter(|&i| line[i].radius > 0. && on(&line[i]))
            .map(|i| foot(line[i - 1], line[i], line[i + 1], open));
        let (runs, feet): (Vec<_>, Vec<_>) = (runs.collect(), feet.collect());
        record(self.cx, |c| {
            c.edge.extend(runs);
            c.feet.extend(feet);
        });
    }

    fn fill(
        &mut self,
        shape: &[Corner],
        paper: Hsla,
        (from, to, open): (f32, f32, f32),
        id: &SharedString,
    ) {
        if let Some(path) = smooth(shape, None) {
            self.window.paint_path(path, paper);
        }
        let l = self.l;
        let n = shape.len();
        let feet: Vec<_> = (0..n)
            .filter(|&i| shape[i].radius > 0. && (f32::from(shape[i].at.x) - l).abs() < 0.01)
            .map(|i| foot(shape[(i + n - 1) % n], shape[i], shape[(i + 1) % n], open))
            .collect();
        let id = id.clone();
        record(self.cx, |c| {
            c.edge.push(Edge::Fill { from, to, open });
            c.filled_feet.extend(feet);
            c.painted.push((id, Painted::Shape));
        });
    }
}

#[derive(Clone, Copy, Debug)]
struct Span {
    top: f32,
    length: f32,
    w: f32,
    open: f32,
}

impl Span {
    fn bottom(&self) -> f32 {
        self.top + self.length
    }
}

#[derive(Clone, Default)]
struct Part {
    outline: Vec<Corner>,
    root: Vec<Corner>,
}

struct Trace {
    edge: Vec<Vec<Corner>>,
    parts: Vec<Part>,
}

fn trace(l: f32, (from, to): (f32, f32), spans: &[Span]) -> Trace {
    let on = |y: f32| corner(point(px(l), px(y)), 0.);
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].top.total_cmp(&spans[*b].top));
    let mut edge = Vec::new();
    let mut parts = vec![Part::default(); spans.len()];
    let mut above = from;
    for (k, &i) in order.iter().enumerate() {
        let s = spans[i];
        let next = order.get(k + 1).map(|&j| spans[j]);
        let overlapped = k > 0 && spans[order[k - 1]].bottom() > s.top;
        let [mut low_foot, low, high, mut high_foot] = outline(l, s.top, s.w, s.length, true);
        (low_foot.radius, high_foot.radius) = (FOOT * s.open, FOOT * s.open);
        let mut out = Vec::new();
        let start = match overlapped {
            true => s.top,
            false => {
                let start = (s.top - APPROACH).max((above + s.top) / 2.).max(from);
                if start > above {
                    edge.push(vec![on(above), on(start)]);
                }
                out.extend([on(start), high_foot]);
                start
            }
        };
        out.extend([high, low]);
        let end = match next.filter(|n| n.top < s.bottom()) {
            Some(n) => {
                out.push(corner(cross(l, s, n), 0.));
                s.bottom()
            }
            None => {
                let room = next.map_or(to, |n| (s.bottom() + n.top) / 2.);
                let end = (s.bottom() + APPROACH).min(room).min(to);
                out.extend([low_foot, on(end)]);
                end
            }
        };
        above = end;
        parts[i] = Part {
            outline: out,
            root: vec![on(start), on(end)],
        };
    }
    if to > above {
        edge.push(vec![on(above), on(to)]);
    }
    Trace { edge, parts }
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
