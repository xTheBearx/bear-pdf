//! Build a bounded display copy. Keep original filters in saved revisions.

mod brotli;
mod fax;
mod flate;
mod inline;
mod jbig2;
mod jpx;
mod lzw;
mod pipeline;
mod predict;
mod simple;
#[cfg(test)]
mod tests;

use bear_pdf_core::MOBILE_STREAM_BYTES;
use lopdf::{Dictionary, Document, Object, Stream};

use crate::budget;

type Check<T = ()> = Result<T, String>;
type Size = Option<(u32, u32)>;

const TOTAL: usize = 64 << 20;
const PIXELS: usize = 12_000_000;
const TOO_LARGE: &str = "The decoded PDF data exceeds the mobile limits.";
const FILTER: &str = "This PDF uses compression that mobile cannot check.";
const IMAGE: &str = "This image is too large or has inconsistent dimensions.";

struct Meter {
    limit: usize,
    left: usize,
    jbig: jbig2::Ledger,
}

pub(super) fn prepare(doc: &mut Document) -> Check {
    prepare_with(doc, MOBILE_STREAM_BYTES, TOTAL)
}

fn prepare_with(doc: &mut Document, limit: usize, left: usize) -> Check {
    let mut meter = Meter {
        limit,
        left,
        jbig: Default::default(),
    };
    let mut data = Vec::new();
    let mut images = Vec::new();
    for (&id, object) in &doc.objects {
        if let Object::Stream(stream) = object {
            budget::checkpoint()?;
            let size = image_size(doc, stream)?;
            if size.is_some() {
                images.push((id, size));
            } else {
                data.push((id, size));
            }
        }
    }
    // Resolve shared resources once before any dependent images.
    for (id, size) in data.into_iter().chain(images) {
        let Some(Object::Stream(mut stream)) = doc.objects.remove(&id) else {
            return Err(FILTER.into());
        };
        meter.normalize(doc, &mut stream, size)?;
        doc.objects.insert(id, Object::Stream(stream));
    }
    inline::check(doc, &mut meter)?;
    budget::checkpoint()
}

fn image_size(doc: &Document, stream: &Stream) -> Check<Size> {
    let dict = &stream.dict;
    if !dict.has(b"Subtype") {
        return Ok(None);
    }
    let kind = dict.get_deref(b"Subtype", doc).and_then(Object::as_name);
    if kind.map_err(|_| IMAGE)? != b"Image" {
        return Ok(None);
    }
    let side = |key: &[u8]| {
        dict.get_deref(key, doc)
            .and_then(Object::as_i64)
            .ok()
            .filter(|n| (1..=16_384).contains(n))
            .map(|n| n as u32)
            .ok_or(IMAGE)
    };
    let (w, h) = (side(b"Width")?, side(b"Height")?);
    if w as usize * h as usize > PIXELS {
        return Err(IMAGE.into());
    }
    Ok(Some((w, h)))
}

impl Meter {
    fn charge(&mut self, bytes: usize) -> Check {
        self.left = self.left.checked_sub(bytes).ok_or(TOO_LARGE)?;
        Ok(())
    }

    fn available(&self) -> usize {
        self.limit.min(self.left)
    }

    fn normalize(&mut self, doc: &Document, stream: &mut Stream, size: Size) -> Check {
        budget::checkpoint()?;
        let surface = size.map_or(0, |(w, h)| (w * h) as usize * 4);
        if surface > self.left {
            return Err(TOO_LARGE.into());
        }
        if stream.dict.has(b"F") {
            return Err(FILTER.into());
        }
        if stream.dict.has(b"Filter") {
            self.pipeline(doc, stream, size)?;
        }
        if stream.content.len() > self.available() {
            return Err(TOO_LARGE.into());
        }
        self.charge(stream.content.len().max(surface))?;
        budget::checkpoint()
    }
}

struct Picture<'a> {
    doc: &'a Document,
    options: &'a Dictionary,
    width: u32,
    height: u32,
    limit: usize,
}

impl Picture<'_> {
    fn mono(&self, stream: &Stream) -> Check<usize> {
        let dict = &stream.dict;
        if predict::integer(self.doc, dict, b"BitsPerComponent", 1)? != 1 {
            return Err(IMAGE.into());
        }
        let stencil = match dict.get_deref(b"ImageMask", self.doc) {
            Ok(Object::Boolean(value)) => *value,
            _ if !dict.has(b"ImageMask") => false,
            _ => return Err(IMAGE.into()),
        };
        if !stencil {
            let color = dict.get_deref(b"ColorSpace", self.doc).map_err(|_| IMAGE)?;
            let space = match color {
                Object::Array(items) => items.first().ok_or(IMAGE)?,
                name => name,
            };
            if !matches!(space.as_name(), Ok(b"DeviceGray" | b"CalGray" | b"Indexed")) {
                return Err(IMAGE.into());
            }
        }
        let stride = self.width.div_ceil(8) as usize;
        let bytes = stride * self.height as usize;
        if bytes > self.limit {
            return Err(TOO_LARGE.into());
        }
        budget::reserve(bytes)?;
        Ok(stride)
    }
}

fn decoded<T, E>(result: Result<T, E>) -> Check<T> {
    budget::checkpoint()?;
    result.map_err(|_| "The compressed image could not be decoded.".into())
}
