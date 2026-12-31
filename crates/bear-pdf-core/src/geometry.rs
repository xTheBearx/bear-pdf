//! Where things are on a page: view coordinates and their link to the file's own coordinates.
//!
//! View coordinates are what is seen: the page cropped and turned, in points, with the origin
//! at the top left. All positions passed into or out of this crate are view coordinates.

use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, Point as KPoint};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// An upright rectangle with `x0 <= x1` and `y0 <= y1`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    /// The rectangle spanned by two opposite corners, in either order.
    pub fn from_corners(a: Point, b: Point) -> Self {
        Self {
            x0: a.x.min(b.x),
            y0: a.y.min(b.y),
            x1: a.x.max(b.x),
            y1: a.y.max(b.y),
        }
    }

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x0 && p.x <= self.x1 && p.y >= self.y0 && p.y <= self.y1
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x0 < other.x1 && other.x0 < self.x1 && self.y0 < other.y1 && other.y0 < self.y1
    }

    pub fn union(&self, other: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// The size of a page as seen, and the mapping from the file's coordinates to the view.
#[derive(Debug, Clone, Copy)]
pub struct PageGeometry {
    pub width: f32,
    pub height: f32,
    to_view: Affine,
}

impl PageGeometry {
    pub(crate) fn of(page: &Page) -> Self {
        let (width, height) = page.render_dimensions();
        let c = page.initial_transform(true).as_coeffs();
        Self {
            width,
            height,
            to_view: Affine::new(c),
        }
    }

    pub(crate) fn to_view(self) -> Affine {
        self.to_view
    }

    /// A view position in the file's own coordinates.
    pub(crate) fn to_file(self, p: Point) -> (f32, f32) {
        let q = self.to_view.inverse() * KPoint::new(p.x as f64, p.y as f64);
        (q.x as f32, q.y as f32)
    }

    /// A view rectangle as `[x0, y0, x1, y1]` in the file's coordinates.
    pub(crate) fn rect_to_file(self, r: Rect) -> [f32; 4] {
        let a = self.to_file(Point::new(r.x0, r.y0));
        let b = self.to_file(Point::new(r.x1, r.y1));
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }

    /// A file rectangle given by two corners, as a view rectangle.
    pub(crate) fn rect_to_view(self, r: [f32; 4]) -> Rect {
        let at = |x: f32, y: f32| {
            let q = self.to_view * KPoint::new(x as f64, y as f64);
            Point::new(q.x as f32, q.y as f32)
        };
        Rect::from_corners(at(r[0], r[1]), at(r[2], r[3]))
    }
}
