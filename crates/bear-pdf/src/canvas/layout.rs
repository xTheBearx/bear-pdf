//! Page measurements shared by fitting, scrolling and hit testing.

use super::{Fit, GAP, PIXELS_PER_POINT, Tab};
use crate::tab::Revision;
use egui::{Vec2, vec2};

/// Keep only the active view. Scrolling and pointer motion change neither
/// the document dimensions nor their scale.
#[derive(Default)]
pub(crate) struct Layout {
    source: Option<(Revision, u8, usize)>,
    points: Vec<Vec2>,
    width: f32,
    scale: f32,
    pub(super) sizes: Vec<Vec2>,
    pub(super) widest: f32,
    pub(super) rows: crate::rows::Rows,
}

fn width(pages: &[Vec2]) -> f32 {
    pages.iter().map(|size| size.x).sum()
}

pub(super) fn row_width(pages: &[Vec2]) -> f32 {
    width(pages) + GAP * (pages.len() - 1) as f32
}

impl Layout {
    fn measure(&mut self, tab: &Tab, across: usize) {
        let source = (tab.revision(), tab.turn, across);
        if self.source == Some(source) {
            return;
        }
        self.points = tab
            .info
            .pages
            .iter()
            .map(|g| {
                if tab.turn % 2 == 1 {
                    vec2(g.height, g.width)
                } else {
                    vec2(g.width, g.height)
                }
            })
            .collect();
        self.width = self.points.chunks(across).map(width).fold(1., f32::max);
        self.source = Some(source);
        self.scale = 0.;
    }

    fn fitted(&self, tab: &Tab, across: usize, room: Vec2) -> Option<f32> {
        let spare = 48. + GAP * (across - 1) as f32;
        let wide = (room.x - spare) / (self.width * PIXELS_PER_POINT);
        let zoom = match tab.fit {
            Fit::No => return None,
            Fit::Opening => wide.min(1.),
            Fit::Width => wide,
            Fit::Page => {
                let pages = self.points.chunks(across).nth(tab.page / across)?;
                let height = pages.iter().map(|s| s.y).fold(1., f32::max);
                let across = (room.x - spare) / (width(pages) * PIXELS_PER_POINT);
                across.min((room.y - 32.) / (height * PIXELS_PER_POINT))
            }
        };
        Some(zoom.clamp(0.25, 6.))
    }

    pub(super) fn update(&mut self, tab: &mut Tab, across: usize, room: Vec2) {
        self.measure(tab, across);
        if let Some(zoom) = self.fitted(tab, across, room)
            && (zoom - tab.zoom).abs() > 0.001
        {
            tab.zoom = zoom;
            tab.scroll_to.get_or_insert(tab.page);
        }
        let scale = tab.zoom * PIXELS_PER_POINT;
        if self.scale != scale {
            self.scale = scale;
            self.sizes = self.points.iter().map(|&s| s * scale).collect();
            self.widest = self.sizes.chunks(across).map(row_width).fold(0., f32::max);
        }
    }
}
