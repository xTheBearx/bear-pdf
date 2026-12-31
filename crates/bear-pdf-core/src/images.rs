//! Turns pictures into PDF image objects.

use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};
use image::RgbaImage;
use lopdf::{Document, ObjectId, Stream, dictionary};

use crate::Result;

fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

fn image_object(
    doc: &mut Document,
    size: (u32, u32),
    space: &str,
    data: &[u8],
    mask: Option<ObjectId>,
) -> Result<ObjectId> {
    let mut dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => size.0 as i64,
        "Height" => size.1 as i64,
        "ColorSpace" => space,
        "BitsPerComponent" => 8,
        "Filter" => "FlateDecode",
    };
    if let Some(mask) = mask {
        dict.set("SMask", mask);
    }
    Ok(doc.add_object(Stream::new(dict, deflate(data)?).with_compression(false)))
}

/// Adds a picture, keeping its transparency.
pub fn add(doc: &mut Document, picture: &RgbaImage) -> Result<ObjectId> {
    let size = picture.dimensions();
    let rgb: Vec<u8> = picture.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let alpha: Vec<u8> = picture.pixels().map(|p| p[3]).collect();
    let mask = if alpha.iter().any(|&a| a != 255) {
        Some(image_object(doc, size, "DeviceGray", &alpha, None)?)
    } else {
        None
    };
    image_object(doc, size, "DeviceRGB", &rgb, mask)
}
