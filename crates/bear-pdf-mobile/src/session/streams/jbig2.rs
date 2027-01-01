//! Decode embedded JBIG2 pages with one bounded global cache per document.

use std::collections::HashMap;

use hayro_jbig2::{CancelHandle, DecodeSettings, Globals, Page, PageBitmap};
use lopdf::{ObjectId, Stream};

use super::{Check, FILTER, IMAGE, Picture, TOO_LARGE, budget, decoded};

const GLOBAL_MEMORY: usize = 4 << 20;
const PAGE_MEMORY: usize = 16 << 20;
const MAX_GLOBALS: usize = 8;
const MAX_SEGMENTS: usize = 4096;
const INVALID: &str = "This JBIG2 scan is incomplete or unsupported.";

#[derive(Default)]
pub(super) struct Ledger {
    globals: HashMap<ObjectId, Globals>,
    segments: usize,
    symbols: usize,
}

fn settings(limit: usize) -> DecodeSettings {
    DecodeSettings {
        strict: true,
        memory_limit: Some(limit),
        cancel: Some(CancelHandle::new(budget::cancellation())),
    }
}

impl Ledger {
    pub(super) fn decode(&mut self, pic: &Picture<'_>, stream: &Stream) -> Check<Vec<u8>> {
        let stride = pic.mono(stream)?;
        self.count(&stream.content)?;
        budget::reserve(PAGE_MEMORY + stride * pic.height as usize)?;
        let globals = self.shared(pic)?;
        budget::reserve(PAGE_MEMORY + stride * pic.height as usize)?;
        let page = decoded(Page::new_embedded(
            &stream.content,
            globals,
            &settings(PAGE_MEMORY),
        ))?;
        if (page.width(), page.height()) != (pic.width, pic.height) {
            return Err(IMAGE.into());
        }
        packed(decoded(page.decode())?, pic, stride)
    }

    fn shared(&mut self, pic: &Picture<'_>) -> Check<Option<&Globals>> {
        let Ok(reference) = pic.options.get(b"JBIG2Globals") else {
            return Ok(None);
        };
        let (id, object) = pic.doc.dereference(reference).map_err(|_| FILTER)?;
        let id = id.ok_or(FILTER)?;
        if !self.globals.contains_key(&id) {
            let stream = object.as_stream().map_err(|_| FILTER)?;
            if stream.dict.has(b"Filter") || stream.dict.has(b"Subtype") {
                return Err(FILTER.into());
            }
            if self.globals.len() >= MAX_GLOBALS || stream.content.len() > GLOBAL_MEMORY {
                return Err(TOO_LARGE.into());
            }
            self.count(&stream.content)?;
            budget::reserve(GLOBAL_MEMORY)?;
            let globals = Globals::new(&stream.content, &settings(GLOBAL_MEMORY));
            self.globals.insert(id, decoded(globals)?);
        }
        Ok(self.globals.get(&id))
    }

    // Bound segment metadata before asking the decoder to allocate it.
    // Embedded sequential segments must declare a finite payload length.
    fn count(&mut self, mut data: &[u8]) -> Check {
        let mut count = 0;
        while !data.is_empty() {
            budget::checkpoint()?;
            count += 1;
            self.segments += 1;
            if count > MAX_SEGMENTS || self.segments > 16_384 {
                return Err(TOO_LARGE.into());
            }
            let (kind, payload) = segment(&mut data)?;
            if kind == 0 {
                self.symbols += dictionary_size(payload)?;
            } else if kind == 16 {
                // A pattern dictionary declares its last gray-level index.
                self.symbols += read_u32(&mut payload.get(3..).ok_or(INVALID)?)? as usize + 1;
            }
            if self.symbols > 65_536 {
                return Err(TOO_LARGE.into());
            }
        }
        Ok(())
    }
}

fn take<'a>(data: &mut &'a [u8], count: usize) -> Check<&'a [u8]> {
    let (head, rest) = data.split_at_checked(count).ok_or(INVALID)?;
    *data = rest;
    Ok(head)
}

fn read_u32(data: &mut &[u8]) -> Check<u32> {
    let bytes = take(data, 4)?.try_into().map_err(|_| INVALID)?;
    Ok(u32::from_be_bytes(bytes))
}

fn segment<'a>(data: &mut &'a [u8]) -> Check<(u8, &'a [u8])> {
    let number = read_u32(data)?;
    let flags = take(data, 1)?[0];
    let references = match data.first().ok_or(INVALID)? >> 5 {
        7 => {
            let count = (read_u32(data)? & 0x1fff_ffff) as usize;
            take(data, (count + 1).div_ceil(8))?;
            count
        }
        5 | 6 => return Err(INVALID.into()),
        count => {
            take(data, 1)?;
            count as usize
        }
    };
    if references > MAX_SEGMENTS {
        return Err(TOO_LARGE.into());
    }
    let width = match number {
        0..=256 => 1,
        257..=65_536 => 2,
        _ => 4,
    };
    let page = if flags & 0x40 == 0 { 1 } else { 4 };
    take(data, references * width + page)?;
    let length = read_u32(data)? as usize;
    Ok((flags & 0x3f, take(data, length)?))
}

fn dictionary_size(mut payload: &[u8]) -> Check<usize> {
    let bytes = take(&mut payload, 2)?.try_into().map_err(|_| INVALID)?;
    let flags = u16::from_be_bytes(bytes);
    // Skip adaptive pixels for arithmetic and refinement templates.
    if flags & 1 == 0 {
        take(&mut payload, if flags & 0xc00 == 0 { 8 } else { 2 })?;
    }
    if flags & 0x1002 == 2 {
        take(&mut payload, 4)?;
    }
    let exported = read_u32(&mut payload)?;
    let new = read_u32(&mut payload)?;
    Ok(exported.max(new) as usize)
}

fn packed(bitmap: PageBitmap, pic: &Picture<'_>, stride: usize) -> Check<Vec<u8>> {
    if (bitmap.width(), bitmap.height()) != (pic.width, pic.height) {
        return Err(IMAGE.into());
    }
    let mut bytes = Vec::with_capacity(stride * pic.height as usize);
    for row in bitmap.rows() {
        budget::checkpoint()?;
        // JBIG2 uses set bits for black. PDF grayscale uses zero.
        bytes.extend(row.iter().flat_map(|w| (!w).to_be_bytes()).take(stride));
        *bytes.last_mut().ok_or(IMAGE)? &= 0xff << ((8 - pic.width % 8) % 8);
    }
    if bytes.len() != stride * pic.height as usize {
        return Err(IMAGE.into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_shared_and_headers_must_be_complete() {
        let mut ledger = Ledger {
            segments: 16_383,
            ..Default::default()
        };
        let end = [0, 0, 0, 1, 49, 0, 1, 0, 0, 0, 0];
        ledger.count(&end).unwrap();
        assert_eq!(ledger.count(&end).unwrap_err(), TOO_LARGE);
        assert!(Ledger::default().count(&end[..9]).is_err());
        assert_eq!(dictionary_size(&[0, 1, 0, 0, 0, 3, 0, 0, 0, 5]).unwrap(), 5);
    }

    #[test]
    fn shared_dictionaries_are_charged_only_once() {
        use crate::session::codec_samples::{GLOBALS, HALFTONE};
        use lopdf::{Document, dictionary};
        let mut doc = Document::new();
        let id = doc.add_object(Stream::new(dictionary! {}, GLOBALS.to_vec()));
        let options = dictionary! {"JBIG2Globals" => id};
        let pic = Picture {
            doc: &doc,
            options: &options,
            width: 64,
            height: 32,
            limit: 256,
        };
        let stream = Stream::new(dictionary! {"ColorSpace"=>"DeviceGray"}, HALFTONE.to_vec());
        let mut ledger = Ledger::default();
        let page = ledger.decode(&pic, &stream).unwrap();
        assert_eq!(ledger.symbols, 2);
        assert_eq!(ledger.decode(&pic, &stream).unwrap(), page);
        assert_eq!(
            (ledger.symbols, ledger.segments, ledger.globals.len()),
            (2, 5, 1)
        );
        let mut full = Ledger {
            symbols: 65_535,
            ..Default::default()
        };
        assert_eq!(full.count(GLOBALS).unwrap_err(), TOO_LARGE);
    }
}
