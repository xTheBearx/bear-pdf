//! Does with a file everything that showing it would do, so that a throwaway process can find
//! out whether that is safe. A file built to exhaust memory, hang or break a reader does it
//! there, under that process's limits, and never reaches the window.

use std::sync::Arc;
use std::time::{Duration, Instant};

use lopdf::{Dictionary, Document, Object};

use crate::history::Bytes;
use crate::render::Source;
use crate::{Error, Result, annotate, forms, links, outline, protect, text, verify};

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
    drop(verify::signatures(doc, bytes));
    let _ = annotate::stamp_size(doc);
    drop(crate::details::read(doc));
    drop(crate::revisions::rows(doc));
    drop(crate::scale::read(doc));
    let numbers = links::page_numbers(doc);
    for (page, &geometry) in source.geometries().iter().enumerate() {
        drop(annotate::list(doc, geometry, page));
        drop(forms::list(doc, geometry, page));
        drop(links::list(doc, geometry, page, &numbers));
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
    drop(outline::read(&bytes));
    if let Ok(doc) = Document::load_mem(&bytes) {
        unpack(&doc)?;
        details(&doc, &source, &bytes);
    }
    pages(&source);
    Ok(())
}
