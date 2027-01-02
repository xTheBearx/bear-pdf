//! Bounded page tiles in the cropped, rotated coordinates of the PDF renderer.

use bear_pdf_core::geometry::{PageGeometry, Rect};

// A landscape tile covers a typical reading pane in one 3 MiB upload.
// Render whole pages up to three tiles in area to avoid repeating work.
const WIDTH: u16 = 1024;
const HEIGHT: u16 = 768;
const WHOLE_PIXELS: u32 = 3 * WIDTH as u32 * HEIGHT as u32;
// Match Source::render even when the requested zoom exceeds the page limit.
const MAX_SIDE: u16 = 8000;

/// Integer pixel edges keep the cache key independent of the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tile {
    x: u16,
    y: u16,
    page_width: u16,
    page_height: u16,
}

impl Tile {
    pub fn pixels(self) -> (u16, u16) {
        let width = (self.page_width - self.x).min(WIDTH);
        let height = (self.page_height - self.y).min(HEIGHT);
        (width, height)
    }

    /// Compute both sides from absolute edges, so neighbours share the
    /// exact same boundary even on a fractional page or at a partial tile.
    pub fn area(self, g: PageGeometry) -> Rect {
        let (width, height) = self.pixels();
        let x = |p| f32::from(p) / f32::from(self.page_width) * g.width;
        let y = |p| f32::from(p) / f32::from(self.page_height) * g.height;
        Rect {
            x0: x(self.x),
            y0: y(self.y),
            x1: x(self.x + width),
            y1: y(self.y + height),
        }
    }

    /// The whole-page renderer truncates the raster dimensions but keeps
    /// the requested scale when positioning ink. Apply that same scale to
    /// the source rectangle before stretching the final image to fit.
    pub fn sample_area(self, g: PageGeometry, scale: u32) -> Rect {
        let factor = render_scale(g, scale);
        let (width, height) = self.pixels();
        Rect {
            x0: f32::from(self.x) / factor,
            y0: f32::from(self.y) / factor,
            x1: (f32::from(self.x + width) / factor).min(g.width),
            y1: (f32::from(self.y + height) / factor).min(g.height),
        }
    }
}

fn render_scale(g: PageGeometry, scale: u32) -> f32 {
    let limit = f32::from(MAX_SIDE) / g.width.max(g.height).max(1.0);
    (scale as f32 / 1000.0).min(limit)
}

fn raster(g: PageGeometry, scale: u32) -> (u16, u16) {
    if !g.width.is_finite() || !g.height.is_finite() || g.width <= 0.0 || g.height <= 0.0 {
        return (0, 0);
    }
    let factor = render_scale(g, scale);
    // hayro truncates the scaled dimensions before drawing a whole page.
    let pixels = |points: f32| ((points * factor) as u16).min(MAX_SIDE);
    (pixels(g.width), pixels(g.height))
}

/// Scale is in thousandths of a pixel per point. None selects a whole
/// page. An empty iterator skips invalid or zero-pixel geometry.
pub fn tiles(g: PageGeometry, scale: u32) -> Option<impl Iterator<Item = Tile>> {
    let (page_width, page_height) = raster(g, scale);
    let pixels = u32::from(page_width) * u32::from(page_height);
    if (1..=WHOLE_PIXELS).contains(&pixels) {
        return None;
    }
    Some(
        (0..page_height)
            .step_by(usize::from(HEIGHT))
            .flat_map(move |y| {
                (0..page_width)
                    .step_by(usize::from(WIDTH))
                    .map(move |x| Tile {
                        x,
                        y,
                        page_width,
                        page_height,
                    })
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bear_pdf_core::edit::{Edit, apply};
    use bear_pdf_core::history::Bytes;
    use bear_pdf_core::render::Source;

    fn sample() -> Bytes {
        include_bytes!("../../../../integration/sample.pdf")
            .to_vec()
            .into()
    }

    fn geometry() -> PageGeometry {
        Source::new(sample()).unwrap().geometry(0).unwrap()
    }

    #[test]
    fn threshold_depends_on_area_and_includes_the_last_whole_pixel() {
        let mut g = geometry();
        assert!(tiles(g, 1000).is_none());
        g.width = 3072.0;
        g.height = 768.0;
        assert!(tiles(g, 1000).is_none());
        g.width += 1.0;
        let grid: Vec<_> = tiles(g, 1000).unwrap().collect();
        assert_eq!(grid.len(), 4);
        assert_eq!(grid[3].pixels(), (1, 768));
        assert_eq!(grid[3].area(g).x1, g.width);
    }

    #[test]
    fn fractional_page_has_matching_edges_and_no_extra_pixels() {
        let mut g = geometry();
        g.width = 300.0625;
        g.height = 200.03125;
        let grid: Vec<_> = tiles(g, 10000).unwrap().collect();
        assert_eq!(grid.len(), 9);
        assert_eq!(grid[8].pixels(), (952, 464));
        assert_eq!(grid[0].area(g).x0, 0.0);
        assert_eq!(grid[0].area(g).y0, 0.0);
        assert_eq!(grid[8].area(g).x1, g.width);
        assert_eq!(grid[8].area(g).y1, g.height);
        let last = grid[8].sample_area(g, 10000);
        assert_eq!((last.x1, last.y1), (300.0, 200.0));
        let mut count = 0;
        for (i, tile) in grid.iter().enumerate() {
            let r = tile.area(g);
            assert!(r.width() > 0.0 && r.x0 >= 0.0 && r.x1 <= g.width);
            assert!(r.height() > 0.0 && r.y0 >= 0.0 && r.y1 <= g.height);
            if i % 3 != 0 {
                assert_eq!(grid[i - 1].area(g).x1, r.x0);
            }
            if i >= 3 {
                assert_eq!(grid[i - 3].area(g).y1, r.y0);
            }
            let (width, height) = tile.pixels();
            count += u32::from(width) * u32::from(height);
        }
        assert_eq!(count, 3000 * 2000);
    }

    #[test]
    fn the_largest_grid_is_bounded_and_invalid_sizes_never_draw() {
        let mut g = geometry();
        assert_eq!(tiles(g, 0).unwrap().count(), 0);
        for width in [f32::NAN, f32::INFINITY, 0.0, -1.0, f32::MIN_POSITIVE] {
            g.width = width;
            assert_eq!(tiles(g, 1000).unwrap().count(), 0);
        }
        g.width = 2048.0;
        g.height = 2048.0;
        assert_eq!(raster(g, u32::MAX), (8000, 8000));
        assert_eq!(tiles(g, u32::MAX).unwrap().count(), 88);
        g.width = f32::MAX;
        g.height = f32::MAX;
        let grid: Vec<_> = tiles(g, u32::MAX).unwrap().collect();
        assert_eq!(grid.len(), 88);
        for tile in grid {
            let (w, h) = tile.pixels();
            assert!(w > 0 && w <= 1024 && h > 0 && h <= HEIGHT);
            let r = tile.area(g);
            assert!(r.x1.is_finite() && r.y1.is_finite());
        }
    }

    #[test]
    fn off_origin_tile_matches_the_same_text_on_a_rotated_page() {
        let rotate = Edit::Rotate {
            pages: vec![0],
            degrees: 90,
        };
        let source = Source::new(apply(&sample(), &rotate).unwrap().into()).unwrap();
        let g = source.geometry(0).unwrap();
        let whole = source.render(0, 9.0).unwrap();
        let tile = tiles(g, 9000)
            .unwrap()
            .find(|tile| tile.x == 1024 && tile.y == 768)
            .unwrap();
        let part = source
            .render_region(0, tile.sample_area(g, 9000), tile.pixels())
            .unwrap();
        assert_eq!((part.width, part.height), (776, 768));
        let mut ink = 0_u64;
        let mut difference = 0_u64;
        for (y, row) in part.rgba.chunks_exact(part.width * 4).enumerate() {
            let at = ((y + 768) * whole.width + 1024) * 4;
            for (&a, &b) in row.iter().zip(&whole.rgba[at..at + row.len()]) {
                ink += u64::from(255 - b);
                difference += u64::from(a.abs_diff(b));
            }
        }
        // Permit small variations in antialiasing at a translated origin.
        assert!(ink > 255 * 1000);
        assert!(
            difference * 100 < ink,
            "{difference} difference for {ink} ink"
        );
    }
}
