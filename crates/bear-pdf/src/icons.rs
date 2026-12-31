//! The line icons of the views bar, on the design's 16 by 16 grid.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

use crate::tools::View;

/// Strokes of an icon as lists of grid points.
pub type Strokes = &'static [&'static [(f32, f32)]];

/// The cross that closes a dialog.
pub const CLOSE: Strokes = &[&[(4.0, 4.0), (12.0, 12.0)], &[(12.0, 4.0), (4.0, 12.0)]];

pub fn view(view: View) -> Strokes {
    match view {
        View::Read => &[
            &[
                (3.0, 2.0),
                (13.0, 2.0),
                (13.0, 14.0),
                (3.0, 14.0),
                (3.0, 2.0),
            ],
            &[(5.5, 5.5), (10.5, 5.5)],
            &[(5.5, 8.0), (10.5, 8.0)],
            &[(5.5, 10.5), (9.0, 10.5)],
        ],
        View::Edit => &[
            &[
                (3.0, 13.0),
                (4.0, 9.5),
                (11.0, 2.5),
                (13.5, 5.0),
                (6.5, 12.0),
                (3.0, 13.0),
            ],
            &[(9.5, 4.0), (12.0, 6.5)],
        ],
        View::Pages => &[
            &[(2.0, 2.0), (7.0, 2.0), (7.0, 7.0), (2.0, 7.0), (2.0, 2.0)],
            &[(9.0, 2.0), (14.0, 2.0), (14.0, 7.0), (9.0, 7.0), (9.0, 2.0)],
            &[(2.0, 9.0), (7.0, 9.0), (7.0, 14.0), (2.0, 14.0), (2.0, 9.0)],
            &[
                (9.0, 9.0),
                (14.0, 9.0),
                (14.0, 14.0),
                (9.0, 14.0),
                (9.0, 9.0),
            ],
        ],
        View::Forms => &[
            &[
                (2.0, 2.0),
                (14.0, 2.0),
                (14.0, 14.0),
                (2.0, 14.0),
                (2.0, 2.0),
            ],
            &[(4.5, 8.0), (7.0, 10.5), (11.5, 5.5)],
        ],
        View::Sign => &[
            &[
                (2.0, 10.0),
                (5.0, 5.0),
                (6.5, 11.0),
                (9.0, 7.0),
                (10.5, 10.0),
                (14.0, 8.5),
            ],
            &[(2.0, 14.0), (14.0, 14.0)],
        ],
        View::Redline => &[
            &[(8.0, 2.0), (14.0, 13.0), (2.0, 13.0), (8.0, 2.0)],
            &[(8.0, 6.5), (8.0, 9.0)],
            &[(8.0, 10.5), (8.0, 11.0)],
        ],
    }
}

pub fn paint(painter: &Painter, area: Rect, strokes: Strokes, color: Color32) {
    let unit = area.width() / 16.0;
    let stroke = Stroke::new(1.3 * unit, color);
    for line in strokes {
        let points: Vec<Pos2> = line
            .iter()
            .map(|&(x, y)| pos2(area.left() + x * unit, area.top() + y * unit))
            .collect();
        painter.add(Shape::line(points, stroke));
    }
}
