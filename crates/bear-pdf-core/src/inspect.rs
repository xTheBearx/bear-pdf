//! Exercises PDF features used by each reader before a document opens.

use std::sync::Arc;
use std::time::{Duration, Instant};

use lopdf::{Dictionary, Document, Object};

use crate::history::Bytes;
use crate::page_index::PageIndex;
use crate::render::Source;
use crate::{Error, Result, annotate, forms, pdf, protect, text, verify};

/// The most pixels a picture in a file may claim: an E-size sheet scanned at 600 dpi has 540
/// million. A larger one would need more memory than the computer can be asked for.
const MAX_PIXELS: i64 = 600_000_000;
/// How long pages are drawn to try them. Reading them is never cut short.
const DRAWING: Duration = Duration::from_secs(2);
/// The size pages are tried at. Pictures are decoded whole whatever the size.
const SMALL: f32 = 0.1;

fn number(doc: &Document, from: &Dictionary, key: &[u8]) -> i64 {
    let value = from.get(key).ok().and_then(|o| doc.dereference(o).ok());
    value.and_then(|(_, o)| o.as_i64().ok()).unwrap_or(0)
}

/// Unpacks every packed part once and looks at the size every picture claims.
fn unpack(doc: &Document) -> Result<()> {
    for stream in doc.objects.values().filter_map(|o| o.as_stream().ok()) {
        let dict = &stream.dict;
        let picture = dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Image");
        let pixels = number(doc, dict, b"Width").saturating_mul(number(doc, dict, b"Height"));
        if picture && pixels > MAX_PIXELS {
            return Err(Error::Refused("A picture in this file is too large."));
        }
        // Filters for pictures cannot be undone here; drawing the pages tries those.
        drop(stream.decompressed_content());
    }
    Ok(())
}

/// What the window reads of a file besides its pages.
fn details(doc: &Document, source: &Source, bytes: &Bytes) {
    let index = PageIndex::new(doc);
    // As in pdf::load, the window cannot show bookmarks of a locked file.
    if !doc.is_encrypted() && !doc.was_encrypted() {
        drop(index.headings());
    }
    drop(verify::signatures(doc, bytes));
    let _ = index.stamp_size();
    drop(crate::details::read(doc));
    drop(index.revisions());
    drop(crate::scale::read(doc));
    for (page, &geometry) in source.geometries().iter().enumerate() {
        let entries = index.page(page, geometry);
        drop(entries.notes());
        drop(entries.fields());
        drop(entries.links());
    }
}

fn pages(source: &Source) {
    for page in 0..source.page_count() {
        drop(text::letters(source, page));
    }
    let start = Instant::now();
    for page in 0..source.page_count() {
        if start.elapsed() > DRAWING {
            return;
        }
        drop(source.render(page, SMALL));
    }
}

/// Reads all of a file as the window would. A file that needs a password is only looked at
/// once the password is given. It returns, or it ends the process.
pub fn inspect(bytes: Vec<u8>, password: Option<&str>) -> Result<()> {
    let mut bytes = Arc::new(bytes);
    if protect::needs_password(&bytes) {
        let Some(password) = password else {
            return Ok(());
        };
        // A wrong password is for the window to say.
        let Ok(open) = protect::unlock(&bytes, password) else {
            return Ok(());
        };
        bytes = Arc::new(open);
    }
    let source = Source::new(bytes.clone())?;
    if let Ok(doc) = Document::load_mem(&bytes) {
        unpack(&doc)?;
        details(&doc, &source, &bytes);
    }
    pages(&source);
    Ok(())
}

/// Mobile uses only these page features. Its caller has already validated
/// stream sizes, geometry and structure with the stricter mobile policy.
pub fn mobile(
    doc: &Document,
    source: &Source,
    checkpoint: impl Fn() -> std::result::Result<(), String>,
) -> std::result::Result<(), String> {
    let start = Instant::now();
    let mut ids = doc.page_iter();
    for (page, geometry) in source.geometries().into_iter().enumerate() {
        checkpoint()?;
        let entries = pdf::annotations(doc, ids.next());
        drop(annotate::from_annotations(doc, geometry, page, entries));
        drop(forms::from_annotations(doc, geometry, entries));
        checkpoint()?;
        let glyphs = text::bounded_letters(source, page, MOBILE_TEXT_BYTES);
        drop(glyphs.map_err(|e| e.to_string())?);
        checkpoint()?;
        if start.elapsed() <= DRAWING {
            let scale = SMALL.min(256.0 / geometry.width.max(geometry.height));
            drop(source.render(page, scale).map_err(|e| e.to_string())?);
        }
    }
    checkpoint()
}

/// Maximum storage for glyph records and their text per mobile page.
pub const MOBILE_TEXT_BYTES: usize = 8 << 20;
