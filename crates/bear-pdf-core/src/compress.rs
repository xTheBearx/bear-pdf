//! Makes a file smaller: pictures are sampled down and packed harder, and so is the rest.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, RgbImage};
use lopdf::{Document, Object, Stream};

use crate::pdf::load;
use crate::{Error, Result};

/// How much picture quality is given up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    /// Pictures stay as sharp as print needs.
    Light,
    /// Pictures are good enough for a screen.
    Strong,
}

impl Level {
    /// The longest side a picture keeps, and its JPEG quality.
    fn limits(self) -> (u32, u8) {
        match self {
            Level::Light => (2400, 82),
            Level::Strong => (1400, 60),
        }
    }
}

fn name_of<'a>(stream: &'a Stream, key: &[u8]) -> Option<&'a [u8]> {
    match stream.dict.get(key).ok()? {
        Object::Name(name) => Some(name),
        Object::Array(list) if list.len() == 1 => list[0].as_name().ok(),
        _ => None,
    }
}

fn number(stream: &Stream, key: &[u8]) -> Option<u32> {
    u32::try_from(stream.dict.get(key).ok()?.as_i64().ok()?).ok()
}

/// The picture of an image object, for the plain kinds that can safely be written anew.
fn decode(stream: &Stream) -> Option<DynamicImage> {
    let plain = name_of(stream, b"Subtype") == Some(b"Image")
        && number(stream, b"BitsPerComponent") == Some(8)
        && !stream.dict.has(b"Decode")
        && !stream.dict.has(b"Mask")
        && !stream.dict.has(b"ImageMask");
    if !plain {
        return None;
    }
    let channels = match name_of(stream, b"ColorSpace")? {
        b"DeviceRGB" => 3,
        b"DeviceGray" => 1,
        _ => return None,
    };
    let (w, h) = (number(stream, b"Width")?, number(stream, b"Height")?);
    let picture = if name_of(stream, b"Filter") == Some(b"DCTDecode") {
        image::load_from_memory(&stream.content).ok()?
    } else {
        // Flate, alone or wrapped in a text encoding.
        let filters = stream.filters().ok()?;
        let lossless = |f: &&[u8]| matches!(*f, b"FlateDecode" | b"ASCII85Decode");
        if !filters.iter().all(lossless) {
            return None;
        }
        let data = stream.decompressed_content().ok()?;
        if channels == 3 {
            RgbImage::from_raw(w, h, data)?.into()
        } else {
            GrayImage::from_raw(w, h, data)?.into()
        }
    };
    let same = picture.color().channel_count() == channels;
    (same && (picture.width(), picture.height()) == (w, h)).then_some(picture)
}

/// The image object written smaller, if that saves at least a tenth.
fn shrink(stream: &Stream, level: Level) -> Option<Stream> {
    let (longest, quality) = level.limits();
    let mut picture = decode(stream)?;
    if picture.width().max(picture.height()) > longest {
        picture = picture.resize(longest, longest, FilterType::Triangle);
    }
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, quality)
        .encode_image(&picture)
        .ok()?;
    if data.len() * 10 > stream.content.len() * 9 {
        return None;
    }
    let mut dict = stream.dict.clone();
    dict.set("Width", i64::from(picture.width()));
    dict.set("Height", i64::from(picture.height()));
    dict.set("Filter", "DCTDecode");
    dict.remove(b"DecodeParms");
    Some(Stream::new(dict, data).with_compression(false))
}

fn shrink_pictures(doc: &mut Document, level: Level) {
    for object in doc.objects.values_mut() {
        if let Object::Stream(stream) = object
            && let Some(smaller) = shrink(stream, level)
        {
            *stream = smaller;
        }
    }
}

/// The file made smaller, or a refusal if that cannot be done.
pub fn compress(bytes: &[u8], level: Level) -> Result<Vec<u8>> {
    let mut doc = load(bytes)?;
    shrink_pictures(&mut doc, level);
    doc.prune_objects();
    doc.compress();
    let mut out = Vec::new();
    doc.save_modern(&mut out)?;
    if out.len() >= bytes.len() {
        return Err(Error::Refused(
            "This file is already as small as it can be made.",
        ));
    }
    Ok(out)
}
