//! Limit JPEG 2000 before converting the display copy to raw samples.

mod header;

use hayro_jpeg2000::{CancelHandle, DecodeSettings, DecoderContext, Image};
use lopdf::{Dictionary, Object, Stream};

use super::{Check, FILTER, IMAGE, Picture, TOO_LARGE, budget, decoded};

pub(super) fn decode(pic: &Picture<'_>, stream: &mut Stream) -> Check {
    let data = &stream.content;
    budget::checkpoint()?;
    let channels = header::validate(data, pic.width, pic.height)?;
    if data.starts_with(&[0xff, 0x4f]) && channels == 4 && !stream.dict.has(b"ColorSpace") {
        return Err(IMAGE.into());
    }
    let color = color_space(pic, &stream.dict, channels)?;
    budget::reserve(data.len())?;
    let image = open(pic, data, channels)?;
    let (width, height) = (image.width(), image.height());
    if width == 0 || width > pic.width || height == 0 || height > pic.height {
        return Err(IMAGE.into());
    }
    let raw = samples(&image, channels, pic.limit)?;
    stream.dict.set("ColorSpace", color);
    stream.dict.set("Width", i64::from(width));
    stream.dict.set("Height", i64::from(height));
    stream.dict.set("BitsPerComponent", 8);
    // PDF ignores Decode on JPX images except for image masks.
    stream.dict.remove(b"Decode");
    stream.dict.remove(b"SMaskInData");
    stream.set_plain_content(raw);
    Ok(())
}

fn open<'a>(pic: &Picture<'_>, data: &'a [u8], channels: u8) -> Check<Image<'a>> {
    // Request only the resolution needed by the largest mobile page.
    // The hint is optional for the decoder. Check its actual sizes too.
    let side = pic.width.max(pic.height).max(2048);
    let target = |n: u32| (n * 2048).div_ceil(side);
    let settings = DecodeSettings {
        strict: true,
        cancel: Some(CancelHandle::new(budget::cancellation())),
        target_resolution: Some((target(pic.width), target(pic.height))),
        resolve_palette_indices: false,
    };
    let image = if data.starts_with(&[0xff, 0x4f]) {
        Image::from_codestream(data, channels, &settings)
    } else {
        Image::new(data, &settings)
    };
    let image = decoded(image)?;
    if image.has_alpha() || image.color_space().num_channels() != channels {
        return Err(IMAGE.into());
    }
    Ok(image)
}

fn color_space(pic: &Picture<'_>, dict: &Dictionary, channels: u8) -> Check<Object> {
    // Colour keys and external masks can depend on the source precision
    // and geometry. Avoid changing their meaning in an 8-bit preview.
    if dict.has(b"Mask") || dict.has(b"SMask") {
        return Err(FILTER.into());
    }
    if super::predict::integer(pic.doc, dict, b"SMaskInData", 0)? != 0 {
        return Err(FILTER.into());
    }
    if dict.has(b"ImageMask")
        && !matches!(
            dict.get_deref(b"ImageMask", pic.doc),
            Ok(Object::Boolean(false))
        )
    {
        return Err(FILTER.into());
    }
    let expected = match channels {
        1 => "DeviceGray",
        3 => "DeviceRGB",
        4 => "DeviceCMYK",
        _ => return Err(IMAGE.into()),
    };
    if dict.has(b"ColorSpace") {
        let space = dict.get_deref(b"ColorSpace", pic.doc).map_err(|_| IMAGE)?;
        if space.as_name().ok() != Some(expected.as_bytes()) {
            return Err(IMAGE.into());
        }
    }
    Ok(Object::from(expected))
}

fn samples(image: &Image<'_>, channels: u8, limit: usize) -> Check<Vec<u8>> {
    let area = image.width() as usize * image.height() as usize;
    let size = area * channels as usize;
    if size > limit {
        return Err(TOO_LARGE.into());
    }
    // Float component planes, transform scratch, interleaved bytes and
    // tile overhead. Reserve separately from the document output budget.
    budget::reserve(size * 12 + (4 << 20))?;
    let mut context = DecoderContext::default();
    let decoded_image = decoded(image.decode(&mut context))?;
    let components = decoded_image.components();
    if components.len() != channels as usize
        || components
            .iter()
            .any(|c| c.samples().len() != area || !(1..=16).contains(&c.bit_depth()))
    {
        return Err(IMAGE.into());
    }
    budget::reserve(size)?;
    let mut out = vec![0; size];
    decoded(decoded_image.store_u8_into(&mut out))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::session::codec_samples::jp2;

    #[test]
    fn output_scratch_and_deadline_are_checked_before_decode() {
        let data = jp2();
        let doc = lopdf::Document::new();
        let pic = Picture {
            doc: &doc,
            options: &Dictionary::new(),
            width: 64,
            height: 32,
            limit: 64 * 32 * 3,
        };
        let image = open(&pic, &data, 3).unwrap();
        assert_eq!(samples(&image, 3, pic.limit - 1).unwrap_err(), TOO_LARGE);
        let decode = || samples(&image, 3, pic.limit);
        assert!(budget::limited(4 << 20, Duration::from_secs(1), decode).is_err());
        assert!(budget::limited(256 << 20, Duration::ZERO, decode).is_err());
        assert_eq!(decode().unwrap().len(), pic.limit);
    }
}
