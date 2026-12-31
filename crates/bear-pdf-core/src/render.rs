//! Draws pages into pixels with `hayro`.
//!
//! [`Source`] is a parsed, read-only view of the file's bytes.

use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::geometry::PageGeometry;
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
        Ok(Image {
            width: pixmap.width() as usize,
            height: pixmap.height() as usize,
            rgba: pixmap.data_as_u8_slice().to_vec(),
        })
    }
}
