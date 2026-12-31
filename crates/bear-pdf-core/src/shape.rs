//! The geometry of a mark: what it covers, where it can be taken hold of, and how it changes
//! when dragged.

use crate::annotate::Shape;
use crate::geometry::{Point, Rect};
use crate::markup;

/// Where a mark is taken hold of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// The mark itself, to move it.
    Whole,
    /// A callout's box, which moves while what it points at stays.
    Box,
    /// One of the points of `handles`.
    Handle(usize),
}

fn corners(r: Rect) -> [Point; 4] {
    [
        Point::new(r.x0, r.y0),
        Point::new(r.x1, r.y0),
        Point::new(r.x1, r.y1),
        Point::new(r.x0, r.y1),
    ]
}

fn around(r: Rect) -> Vec<Point> {
    let c = corners(r);
    vec![c[0], c[1], c[2], c[3], c[0]]
}

fn oval(r: Rect) -> Vec<Point> {
    let (cx, cy) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    (0..=32)
        .map(|i| {
            let a = i as f32 / 32.0 * std::f32::consts::TAU;
            Point::new(
                cx + r.width() / 2.0 * a.cos(),
                cy + r.height() / 2.0 * a.sin(),
            )
        })
        .collect()
}

fn to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let long = dx * dx + dy * dy;
    let t = if long > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

fn shifted(p: Point, by: Point) -> Point {
    Point::new(p.x + by.x, p.y + by.y)
}

/// The box a callout's or text's words take, from its top left.
fn words_box(at: Point, text: &str, size: f32) -> Rect {
    markup::text_box(at, text, size)
}

/// The point of a callout's box that its leader leaves from.
pub fn leader_from(tip: Point, area: Rect) -> Point {
    let x = if tip.x < (area.x0 + area.x1) / 2.0 {
        area.x0
    } else {
        area.x1
    };
    Point::new(x, (area.y0 + area.y1) / 2.0)
}

impl Shape {
    /// The area of a mark that is taken hold of anywhere inside it.
    fn solid(&self) -> Option<Rect> {
        match self {
            Shape::Text { at, text, size } | Shape::Callout { at, text, size, .. } => {
                Some(words_box(*at, text, *size))
            }
            Shape::Stamp { area, .. } | Shape::Picture { area, .. } => Some(*area),
            Shape::Note { at, .. } => Some(Rect::from_corners(
                *at,
                Point::new(at.x + 20.0, at.y + 20.0),
            )),
            Shape::Revision { at, .. } => Some(Rect::from_corners(
                Point::new(at.x - 12.0, at.y - 13.0),
                Point::new(at.x + 12.0, at.y + 9.0),
            )),
            _ => None,
        }
    }

    /// The lines that show where a mark is, as polylines.
    pub fn outline(&self) -> Vec<Vec<Point>> {
        match self {
            Shape::Highlight(rects) | Shape::StrikeOut(rects) => {
                rects.iter().map(|&r| around(r)).collect()
            }
            Shape::Ink(points) => vec![points.clone()],
            Shape::Rectangle(r) | Shape::Cloud(r) => vec![around(*r)],
            Shape::Ellipse(r) => vec![oval(*r)],
            Shape::Arrow { from, to } | Shape::Measure { from, to, .. } => vec![vec![*from, *to]],
            Shape::Callout { tip, .. } => {
                let area = self.solid().unwrap_or_default();
                vec![around(area), vec![leader_from(*tip, area), *tip]]
            }
            _ => self.solid().map(around).into_iter().collect(),
        }
    }

    /// The smallest upright rectangle round the mark.
    pub fn bounds(&self) -> Rect {
        let mut points = self.outline().into_iter().flatten();
        let first = points.next().unwrap_or_default();
        points.fold(Rect::from_corners(first, first), |r, p| {
            r.union(&Rect::from_corners(p, p))
        })
    }

    /// The points that can be dragged to reshape the mark.
    pub fn handles(&self) -> Vec<Point> {
        match self {
            Shape::Rectangle(r) | Shape::Ellipse(r) | Shape::Cloud(r) => corners(*r).to_vec(),
            Shape::Stamp { area, .. } | Shape::Picture { area, .. } => corners(*area).to_vec(),
            Shape::Arrow { from, to } | Shape::Measure { from, to, .. } => vec![*from, *to],
            Shape::Callout { tip, .. } => vec![*tip],
            _ => Vec::new(),
        }
    }

    /// Whether dragging can move the mark: marks on words stay on their words.
    pub fn movable(&self) -> bool {
        !matches!(self, Shape::Highlight(_) | Shape::StrikeOut(_))
    }

    /// What is under `p`, taking `reach` as how near counts.
    pub fn part_at(&self, p: Point, reach: f32) -> Option<Part> {
        let near = |a: &Point| (a.x - p.x).hypot(a.y - p.y) <= reach;
        if let Some(i) = self.handles().iter().position(near) {
            return Some(Part::Handle(i));
        }
        let inside = self.solid().is_some_and(|r| r.contains(p));
        let on_line = || {
            let lines = self.outline();
            lines
                .iter()
                .any(|l| l.windows(2).any(|s| to_segment(p, s[0], s[1]) <= reach))
        };
        match self {
            Shape::Callout { .. } if inside => Some(Part::Box),
            Shape::Highlight(rects) | Shape::StrikeOut(rects) => {
                rects.iter().any(|r| r.contains(p)).then_some(Part::Whole)
            }
            _ => (inside || on_line()).then_some(Part::Whole),
        }
    }

    /// The mark with every point moved.
    pub fn moved(&self, by: Point) -> Shape {
        let at_box = |r: Rect| {
            Rect::from_corners(
                shifted(Point::new(r.x0, r.y0), by),
                shifted(Point::new(r.x1, r.y1), by),
            )
        };
        let mut new = self.clone();
        match &mut new {
            Shape::Highlight(rects) | Shape::StrikeOut(rects) => {
                rects.iter_mut().for_each(|r| *r = at_box(*r));
            }
            Shape::Ink(points) => points.iter_mut().for_each(|p| *p = shifted(*p, by)),
            Shape::Rectangle(r) | Shape::Ellipse(r) | Shape::Cloud(r) => *r = at_box(*r),
            Shape::Stamp { area, .. } | Shape::Picture { area, .. } => *area = at_box(*area),
            Shape::Arrow { from, to } | Shape::Measure { from, to, .. } => {
                (*from, *to) = (shifted(*from, by), shifted(*to, by));
            }
            Shape::Callout { tip, at, .. } => (*tip, *at) = (shifted(*tip, by), shifted(*at, by)),
            Shape::Note { at, .. } | Shape::Text { at, .. } | Shape::Revision { at, .. } => {
                *at = shifted(*at, by);
            }
        }
        new
    }

    /// The mark after `part` is dragged from `from` to `to`.
    pub fn dragged(&self, part: Part, from: Point, to: Point) -> Shape {
        let by = Point::new(to.x - from.x, to.y - from.y);
        match (part, self.clone()) {
            (Part::Whole, _) => self.moved(by),
            (
                Part::Box,
                Shape::Callout {
                    tip,
                    at,
                    text,
                    size,
                },
            ) => Shape::Callout {
                tip,
                at: shifted(at, by),
                text,
                size,
            },
            (Part::Handle(i), _) => self.reshaped(i, to),
            (Part::Box, _) => self.moved(by),
        }
    }

    /// The mark with handle `i` put at `to`.
    fn reshaped(&self, i: usize, to: Point) -> Shape {
        // A corner is dragged while the opposite one stays.
        let stretched = |r: Rect| Rect::from_corners(corners(r)[(i + 2) % 4], to);
        let mut new = self.clone();
        match &mut new {
            Shape::Rectangle(r) | Shape::Ellipse(r) | Shape::Cloud(r) => *r = stretched(*r),
            Shape::Stamp { area, size, .. } => {
                // The lettering grows or shrinks to fill the new box.
                (*area, *size) = (stretched(*area), None);
            }
            Shape::Picture { area, .. } => *area = stretched(*area),
            Shape::Arrow { from, to: end } | Shape::Measure { from, to: end, .. } => {
                if i == 0 {
                    *from = to;
                } else {
                    *end = to;
                }
            }
            Shape::Callout { tip, .. } => *tip = to,
            _ => {}
        }
        new
    }

    /// The words written on the page by the mark, if it has any that can be typed over.
    pub fn words(&self) -> Option<String> {
        match self {
            Shape::Text { text, .. } | Shape::Callout { text, .. } | Shape::Note { text, .. } => {
                Some(text.clone())
            }
            Shape::Stamp { title, lines, .. } => {
                let mut all = vec![title.clone()];
                all.extend(lines.iter().cloned());
                Some(all.join("\n"))
            }
            Shape::Revision { label, .. } | Shape::Measure { label, .. } => Some(label.clone()),
            _ => None,
        }
    }

    /// The mark saying `words` instead.
    pub fn with_words(&self, words: &str) -> Shape {
        let mut new = self.clone();
        match &mut new {
            Shape::Text { text, .. } | Shape::Callout { text, .. } | Shape::Note { text, .. } => {
                *text = words.to_string()
            }
            Shape::Stamp { title, lines, .. } => {
                let mut all = words.lines().map(String::from);
                *title = all.next().unwrap_or_default();
                *lines = all.collect();
            }
            Shape::Revision { label, .. } | Shape::Measure { label, .. } => {
                *label = words.trim().to_string();
            }
            _ => {}
        }
        new
    }
}
