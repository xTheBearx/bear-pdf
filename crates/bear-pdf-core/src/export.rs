//! Pages as pictures, and the words of a file as plain text.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::render::Source;
use crate::{Error, Result, Step, text};

/// One page as a PNG, or as a JPEG, at `dots` to the inch.
pub fn picture(source: &Source, page: usize, dots: f32, jpeg: bool) -> Result<Vec<u8>> {
    let drawn = source.render(page, dots / 72.0)?;
    let (width, height) = (drawn.width as u32, drawn.height as u32);
    let image = RgbaImage::from_raw(width, height, drawn.rgba.clone())
        .ok_or(Error::Refused("The page could not be drawn."))?;
    let mut image = DynamicImage::ImageRgba8(image);
    let format = if jpeg {
        image = DynamicImage::ImageRgb8(image.to_rgb8());
        ImageFormat::Jpeg
    } else {
        ImageFormat::Png
    };
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format)?;
    Ok(out.into_inner())
}

/// The words of every page, each page after the one before it with a blank line between.
pub fn words(source: &Source, step: Step) -> Result<String> {
    let count = source.page_count();
    let mut out = String::new();
    for page in 0..count {
        if !step(page, count) {
            return Err(Error::Cancelled);
        }
        if page > 0 {
            out.push('\n');
        }
        for line in text::lines(text::letters(source, page)?) {
            out.push_str(&line.text());
            out.push('\n');
        }
    }
    Ok(out)
}
