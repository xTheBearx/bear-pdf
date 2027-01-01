//! Decode each stage once and charge intermediate results as well as output.

use std::io::Cursor;

use image::{ImageFormat, ImageReader};

use super::*;

const MAX_STAGES: usize = 4;

impl Meter {
    pub(super) fn pipeline(&mut self, doc: &Document, stream: &mut Stream, size: Size) -> Check {
        let filters = stream.dict.remove(b"Filter").ok_or(FILTER)?;
        let options = stream.dict.remove(b"DecodeParms").unwrap_or(Object::Null);
        let names = filter_names(doc, &filters)?;
        let empty = Dictionary::new();
        let params = parameters(doc, &options, names.len(), &empty)?;
        for (index, (&name, opts)) in names.iter().zip(params).enumerate() {
            let last = index + 1 == names.len();
            budget::checkpoint()?;
            if last && matches!(name, b"DCTDecode" | b"DCT") {
                return jpeg(doc, stream, opts, size, self.available());
            }
            if last
                && matches!(
                    name,
                    b"CCITTFaxDecode" | b"CCF" | b"JBIG2Decode" | b"JPXDecode"
                )
            {
                let (width, height) = size.ok_or(IMAGE)?;
                let pic = Picture {
                    doc,
                    width,
                    height,
                    options: opts,
                    limit: self.available(),
                };
                return self.scan(name, &pic, stream);
            }
            let raw = self.unpack(doc, name, opts, &stream.content)?;
            if !last {
                self.charge(raw.len())?;
            }
            stream.set_plain_content(raw);
        }
        Ok(())
    }

    fn scan(&mut self, name: &[u8], picture: &Picture<'_>, stream: &mut Stream) -> Check {
        let raw = match name {
            b"JPXDecode" => return jpx::decode(picture, stream),
            b"JBIG2Decode" => self.jbig.decode(picture, stream)?,
            _ => fax::decode(picture, stream)?,
        };
        stream.dict.set("BitsPerComponent", 1);
        stream.set_plain_content(raw);
        Ok(())
    }

    fn unpack(
        &mut self,
        doc: &Document,
        name: &[u8],
        opts: &Dictionary,
        bytes: &[u8],
    ) -> Check<Vec<u8>> {
        let limit = self.available();
        let mut raw = match name {
            b"LZW" | b"LZWDecode" => {
                let early = predict::integer(doc, opts, b"EarlyChange", 1)?;
                lzw::decode(bytes, limit, early)?
            }
            b"Fl" | b"FlateDecode" => flate::inflate(bytes, limit)?,
            b"BrotliDecode" => brotli::decode(bytes, limit, opts)?,
            _ if opts.is_empty() => return simple::decode(name, bytes, limit),
            _ => return Err(FILTER.into()),
        };
        let size = raw.len();
        predict::apply(doc, opts, &mut raw)?;
        // PNG row selectors disappear in place, but still count as decoded data.
        self.charge(size - raw.len())?;
        budget::checkpoint()?;
        Ok(raw)
    }
}

fn filter_names<'a>(doc: &'a Document, value: &'a Object) -> Check<Vec<&'a [u8]>> {
    let (_, value) = doc.dereference(value).map_err(|_| FILTER)?;
    let items = match value {
        Object::Name(_) => std::slice::from_ref(value),
        Object::Array(items) if (1..=MAX_STAGES).contains(&items.len()) => items,
        _ => return Err(FILTER.into()),
    };
    items
        .iter()
        .map(|item| {
            let (_, entry) = doc.dereference(item).map_err(|_| FILTER)?;
            entry.as_name().map_err(|_| FILTER.into())
        })
        .collect()
}

fn parameters<'a>(
    doc: &'a Document,
    options: &'a Object,
    count: usize,
    empty: &'a Dictionary,
) -> Check<Vec<&'a Dictionary>> {
    let (_, value) = doc.dereference(options).map_err(|_| FILTER)?;
    match value {
        Object::Null => Ok(vec![empty; count]),
        Object::Dictionary(d) if count == 1 => Ok(vec![d]),
        Object::Array(items) if items.len() == count => items
            .iter()
            .map(|item| match doc.dereference(item).map_err(|_| FILTER)?.1 {
                Object::Null => Ok(empty),
                Object::Dictionary(d) => Ok(d),
                _ => Err(FILTER.into()),
            })
            .collect(),
        _ => Err(FILTER.into()),
    }
}

// Strip wrappers before giving the renderer the JPEG and its color transform.
fn jpeg(doc: &Document, stream: &mut Stream, opts: &Dictionary, size: Size, limit: usize) -> Check {
    let expected = size.ok_or(IMAGE)?;
    if stream.content.len() > limit {
        return Err(TOO_LARGE.into());
    }
    budget::reserve(stream.content.len())?;
    let cursor = Cursor::new(&stream.content);
    let reader = ImageReader::with_format(cursor, ImageFormat::Jpeg);
    if reader.into_dimensions().map_err(|_| IMAGE)? != expected {
        return Err(IMAGE.into());
    }
    stream.dict.set("Filter", "DCTDecode");
    if opts.has(b"ColorTransform") {
        let value = predict::integer(doc, opts, b"ColorTransform", 0)?;
        if !matches!(value, 0 | 1) {
            return Err(FILTER.into());
        }
        let mut params = Dictionary::new();
        params.set("ColorTransform", value);
        stream.dict.set("DecodeParms", params);
    }
    Ok(())
}
