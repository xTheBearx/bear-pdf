//! Draws pages into pixels with `hayro`.
//!
//! [`Source`] is a parsed, read-only view of the file's bytes.

use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::geometry::{PageGeometry, Rect};
use crate::{Error, Result};

/// The most pixels a side of a drawn page may have.
const MAX_SIDE: f32 = 8000.0;

/// The pixels of a page: `width * height` RGBA values, row by row.
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// A parsed file, ready to be drawn and searched.
pub struct Source {
    pub(crate) pdf: Pdf,
}

impl Source {
    pub fn new(bytes: Arc<Vec<u8>>) -> Result<Self> {
        let pdf = Pdf::new(bytes).map_err(|e| Error::Unreadable(format!("{e:?}")))?;
        Ok(Self { pdf })
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// The sizes of all pages, in order.
    pub fn geometries(&self) -> Vec<PageGeometry> {
        self.pdf.pages().iter().map(PageGeometry::of).collect()
    }

    pub fn geometry(&self, page: usize) -> Result<PageGeometry> {
        let pages = self.pdf.pages();
        pages
            .get(page)
            .map(PageGeometry::of)
            .ok_or(Error::NoSuchPage(page + 1))
    }

    /// Draws page `page` (from 0) on white at `scale` pixels per point.
    pub fn render(&self, page: usize, scale: f32) -> Result<Image> {
        let pages = self.pdf.pages();
        let found = pages.get(page).ok_or(Error::NoSuchPage(page + 1))?;
        let (width, height) = found.render_dimensions();
        let scale = scale.min(MAX_SIDE / width.max(height).max(1.0));
        let pixmap = hayro::render(
            found,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        Ok(Image::from_pixmap(&pixmap))
    }

    /// Draws only a visible rectangle in cropped, rotated view coordinates.
    /// The output raster fits the caller's pixel budget even at high zoom.
    pub fn render_region(&self, page: usize, area: Rect, pixels: (u16, u16)) -> Result<Image> {
        let pages = self.pdf.pages();
        let found = pages.get(page).ok_or(Error::NoSuchPage(page + 1))?;
        let geometry = PageGeometry::of(found);
        let transform = region_transform(geometry, area, pixels)?;
        let mut ctx = RenderContext::new(pixels.0, pixels.1);
        hayro::render_into(
            found,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut ctx,
            transform,
        );
        ctx.flush();
        let mut pixmap = Pixmap::new(pixels.0, pixels.1);
        let settings = RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        };
        ctx.render_with(&mut pixmap, &mut Resources::default(), settings);
        Ok(Image::from_pixmap(&pixmap))
    }
}

fn region_transform(g: PageGeometry, area: Rect, pixels: (u16, u16)) -> Result<Affine> {
    let valid = |start: f32, end: f32, extent: f32, pixels: u16| {
        start >= 0.0
            && end > start
            && end <= extent
            && extent.is_finite()
            && pixels > 0
            && f32::from(pixels) <= MAX_SIDE
    };
    if !valid(area.x0, area.x1, g.width, pixels.0) || !valid(area.y0, area.y1, g.height, pixels.1) {
        return Err(Error::Refused("Choose a visible part of the page."));
    }
    // Scaling the output axes independently absorbs integer pixel rounding.
    // The caller displays the result at the exact bounds of the view area.
    let scale = Affine::scale_non_uniform(
        f64::from(pixels.0) / f64::from(area.width()),
        f64::from(pixels.1) / f64::from(area.height()),
    );
    let offset = Affine::translate((-f64::from(area.x0), -f64::from(area.y0)));
    Ok(scale * offset * g.to_view())
}

impl Image {
    fn from_pixmap(pixmap: &Pixmap) -> Self {
        Self {
            width: pixmap.width() as usize,
            height: pixmap.height() as usize,
            rgba: pixmap.data_as_u8_slice().to_vec(),
        }
    }
}
