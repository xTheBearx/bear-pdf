//! Meter decoded PDF streams and image surfaces before page interpretation.

#[cfg(test)]
mod tests;

use std::io::Cursor;

use bear_pdf_core::MOBILE_STREAM_BYTES;
use image::{ImageFormat, ImageReader};
use lopdf::{Document, Object, Stream, dictionary};

use crate::budget;

type Check<T = ()> = Result<T, String>;
type Size = Option<(u32, u32)>;

const TOTAL: usize = 64 << 20;
const PIXELS: usize = 12_000_000;
const TOO_LARGE: &str = "The decoded PDF data exceeds the mobile limits.";
const FILTER: &str = "This PDF uses compression that mobile cannot check.";
const IMAGE: &str = "This image is too large or has inconsistent dimensions.";

const SUPPORTED: &[&[u8]] = &[
    b"FlateDecode",
    b"Fl",
    b"LZWDecode",
    b"LZW",
    b"ASCII85Decode",
    b"A85",
    b"ASCIIHexDecode",
    b"AHx",
    b"RunLengthDecode",
    b"RL",
];

pub(super) fn check(doc: &Document) -> Check {
    check_with(doc, MOBILE_STREAM_BYTES, TOTAL)
}

fn check_with(doc: &Document, limit: usize, left: usize) -> Check {
    let mut meter = Meter { limit, left };
    for object in doc.objects.values() {
        let Object::Stream(stream) = object else {
            continue;
        };
        budget::checkpoint()?;
        let dimensions = image_size(doc, stream)?;
        let surface = dimensions.map_or(0, |(w, h)| (w * h) as usize * 4);
        if surface > meter.left {
            return Err(TOO_LARGE.into());
        }
        let size = meter.decoded_size(stream, dimensions)?;
        meter.charge(size.max(surface))?;
    }
    budget::checkpoint()
}

struct Meter {
    limit: usize,
    left: usize,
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

    fn decoded_size(&mut self, stream: &Stream, size: Size) -> Check<usize> {
        if !stream.dict.has(b"Filter") {
            return (stream.content.len() <= self.available())
                .then_some(stream.content.len())
                .ok_or_else(|| TOO_LARGE.into());
        }
        let filters = stream.filters().map_err(|_| FILTER)?;
        match filters.as_slice() {
            [filter] => self.decode(stream, filter, size),
            // Common ASCII wrappers. Count both intermediate and final data.
            [b"ASCII85Decode" | b"A85" | b"ASCIIHexDecode" | b"AHx", last] => {
                let inner = self.unwrap_ascii(stream, &filters)?;
                self.charge(inner.content.len())?;
                self.decode(&inner, last, size)
            }
            _ => Err(FILTER.into()),
        }
    }

    fn unwrap_ascii(&self, stream: &Stream, names: &[&[u8]]) -> Check<Stream> {
        let [wrapper, filter] = names else {
            return Err(FILTER.into());
        };
        budget::reserve(stream.content.len())?;
        let first = Object::Name(wrapper.to_vec());
        let prefix = dictionary! { "Filter" => first };
        let prefix = Stream::new(prefix, stream.content.clone());
        let data = unpack(&prefix, self.available())?;
        let next = Object::Name(filter.to_vec());
        let mut dict = dictionary! { "Filter" => next };
        if let Ok(params) = stream.dict.get(b"DecodeParms") {
            let last = params
                .as_array()
                .map_err(|_| FILTER)?
                .get(1)
                .ok_or(FILTER)?;
            dict.set("DecodeParms", last.clone());
        }
        Ok(Stream::new(dict, data))
    }

    fn decode(&self, data: &Stream, name: &[u8], size: Size) -> Check<usize> {
        let limit = self.available();
        if matches!(name, b"DCTDecode" | b"DCT") {
            let expected = size.ok_or(IMAGE)?;
            if data.content.len() > limit {
                return Err(TOO_LARGE.into());
            }
            budget::reserve(data.content.len())?;
            let cursor = Cursor::new(&data.content);
            let reader = ImageReader::with_format(cursor, ImageFormat::Jpeg);
            if reader.into_dimensions().map_err(|_| IMAGE)? != expected {
                return Err(IMAGE.into());
            }
            return Ok(data.content.len());
        }
        if !SUPPORTED.contains(&name) {
            return Err(FILTER.into());
        }
        Ok(unpack(data, limit)?.len())
    }
}

fn unpack(stream: &Stream, limit: usize) -> Result<Vec<u8>, String> {
    budget::reserve(limit)?;
    let data = stream
        .decompressed_content_with_limit(limit)
        .map_err(|_| TOO_LARGE)?;
    budget::checkpoint()?;
    Ok(data)
}
