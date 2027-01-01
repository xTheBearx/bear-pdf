//! Inspect the same inline images the renderer encounters in each drawing
//! program. The surrounding streams have already been decoded and metered.

#[cfg(test)]
mod tests;

use hayro_syntax::content::{TypedIter, ops::TypedInstruction};
use hayro_syntax::object::{Dict, Object as Value, Stream as Image};
use lopdf::{Dictionary, Document, Object, Stream};

use super::{Check, FILTER, IMAGE, Meter, PIXELS, TOO_LARGE, TOTAL, flate, simple};
use crate::budget;

pub(super) fn check(doc: &Document, meter: &mut Meter) -> Check {
    let mut scan = Scan {
        doc,
        meter,
        left: TOTAL,
    };
    for object in doc.objects.values() {
        budget::checkpoint()?;
        scan.visit(object)?;
    }
    budget::checkpoint()
}

struct Scan<'a> {
    doc: &'a Document,
    meter: &'a mut Meter,
    // Bound repeated use of the same program through indirect references.
    left: usize,
}

impl Scan<'_> {
    // Walk direct children only. Every indirect object is visited separately.
    // The document complexity check has already bounded nesting.
    fn visit(&mut self, object: &Object) -> Check {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Array(items) => return items.iter().try_for_each(|item| self.visit(item)),
            Object::Stream(stream) => {
                if drawing_program(&stream.dict, self.doc) {
                    self.program(plain(stream)?)?;
                }
                &stream.dict
            }
            _ => return Ok(()),
        };
        if let Ok(contents) = dict.get_deref(b"Contents", self.doc) {
            match contents {
                Object::Stream(stream) => self.program(plain(stream)?)?,
                Object::Array(items) => self.page_array(items)?,
                _ => {} // Annotation contents may be ordinary text.
            }
        }
        if dict.has(b"CharProcs") {
            let glyphs = dict
                .get_deref(b"CharProcs", self.doc)
                .and_then(Object::as_dict)
                .map_err(|_| FILTER)?;
            for (_, glyph) in glyphs.iter() {
                self.program(reference(self.doc, glyph)?)?;
            }
        }
        dict.iter().try_for_each(|(_, child)| self.visit(child))
    }

    // Hayro joins a page's content streams with a space, including after
    // the last one. A BI dictionary can cross a stream boundary.
    fn page_array(&mut self, items: &[Object]) -> Check {
        let mut length = 0usize;
        for item in items {
            budget::checkpoint()?;
            let data = reference(self.doc, item)?;
            length = length.checked_add(data.len() + 1).ok_or(TOO_LARGE)?;
            if length > self.meter.available() {
                return Err(TOO_LARGE.into());
            }
        }
        self.meter.charge(length)?;
        budget::reserve(length)?;
        let mut joined = Vec::new();
        joined.try_reserve_exact(length).map_err(|_| TOO_LARGE)?;
        for item in items {
            budget::checkpoint()?;
            joined.extend_from_slice(reference(self.doc, item)?);
            joined.push(b' ');
        }
        self.program(&joined)
    }

    fn program(&mut self, data: &[u8]) -> Check {
        budget::checkpoint()?;
        self.left = self.left.checked_sub(data.len()).ok_or(TOO_LARGE)?;
        let mut ops = TypedIter::new(data);
        while let Some(op) = ops.next() {
            budget::checkpoint()?;
            if let TypedInstruction::InlineImage(image) = op {
                inspect(image.0, self.meter)?;
            }
        }
        Ok(())
    }
}

fn drawing_program(dict: &Dictionary, doc: &Document) -> bool {
    // Appearance and soft-mask forms can omit Subtype. They need a BBox.
    dict.has(b"BBox")
        || dict.has(b"PatternType")
        || dict
            .get_deref(b"Subtype", doc)
            .and_then(Object::as_name)
            .ok()
            == Some(b"Form")
}

fn reference<'a>(doc: &'a Document, value: &'a Object) -> Check<&'a [u8]> {
    let (_, object) = doc.dereference(value).map_err(|_| FILTER)?;
    plain(object.as_stream().map_err(|_| FILTER)?)
}

fn plain(stream: &Stream) -> Check<&[u8]> {
    if stream.dict.has(b"Filter") || stream.dict.has(b"F") {
        return Err(FILTER.into());
    }
    Ok(&stream.content)
}

fn field<'a>(dict: &Dict<'a>, short: &[u8], full: &[u8]) -> Check<Option<Value<'a>>> {
    let key = match (dict.contains_key(short), dict.contains_key(full)) {
        (true, false) => short,
        (false, true) => full,
        (false, false) => return Ok(None),
        (true, true) => return Err(IMAGE.into()),
    };
    dict.get::<Value<'_>>(key)
        .map(Some)
        .ok_or_else(|| IMAGE.into())
}

fn number(entry: Option<Value<'_>>) -> Check<usize> {
    let n = entry.and_then(Value::into_number).ok_or(IMAGE)?.as_f64();
    if n.fract() != 0.0 || !(1.0..=16_384.0).contains(&n) {
        return Err(IMAGE.into());
    }
    Ok(n as usize)
}

fn pixel_bits(dict: &Dict<'_>) -> Check<usize> {
    let stencil = match field(dict, b"IM", b"ImageMask")? {
        Some(value) => value.into_bool().ok_or(IMAGE)?,
        None => false,
    };
    let depth = field(dict, b"BPC", b"BitsPerComponent")?;
    if stencil {
        if depth.is_some() && number(depth)? != 1 {
            return Err(IMAGE.into());
        }
        return Ok(1);
    }
    let bits = number(depth)?;
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return Err(IMAGE.into());
    }
    let color = field(dict, b"CS", b"ColorSpace")?
        .and_then(Value::into_name)
        .ok_or(IMAGE)?;
    match color.as_ref() {
        b"G" | b"DeviceGray" => Ok(bits),
        b"RGB" | b"DeviceRGB" => Ok(3 * bits),
        b"CMYK" | b"DeviceCMYK" => Ok(4 * bits),
        _ => Err(IMAGE.into()),
    }
}

fn inspect(image: &Image<'_>, meter: &mut Meter) -> Check {
    let dict = image.dict();
    let w = number(field(dict, b"W", b"Width")?)?;
    let h = number(field(dict, b"H", b"Height")?)?;
    if w * h > PIXELS {
        return Err(IMAGE.into());
    }
    let samples = (w * pixel_bits(dict)?).div_ceil(8) * h;
    if samples > meter.available() {
        return Err(TOO_LARGE.into());
    }
    meter.charge(samples.max(w * h * 4))?;
    budget::reserve(samples)?;
    let bytes = image.raw_data();
    match field(dict, b"DP", b"DecodeParms")? {
        None | Some(Value::Null(_)) => {}
        Some(Value::Dict(d)) if d.is_empty() => {}
        _ => return Err(FILTER.into()),
    }
    match field(dict, b"F", b"Filter")? {
        None => {
            let tail = bytes
                .get(samples..)
                .filter(|t| !t.is_empty())
                .ok_or(IMAGE)?;
            flate::check_tail(tail)
        }
        // Image codecs need a normalized replacement in the display copy.
        // Only accept the simple byte filters inside an unchanged program.
        Some(Value::Name(name)) => {
            if simple::decode(name.as_ref(), &bytes, samples)?.len() != samples {
                return Err(IMAGE.into());
            }
            Ok(())
        }
        _ => Err(FILTER.into()),
    }
}
