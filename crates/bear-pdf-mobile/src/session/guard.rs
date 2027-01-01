//! Preflight untrusted files before creating a renderer or changing state.

use bear_pdf_core::{Document, inspect, load_mobile, verify};
use bear_pdf_core::{history::Bytes, render::Source};

use super::{MAX_BYTES, complexity, source, streams};
use crate::budget;

pub(super) fn check_size(size: usize) -> Result<(), String> {
    if size > MAX_BYTES {
        return Err("Use a PDF of 32 MiB or less on this device.".into());
    }
    Ok(())
}

fn validated_document(bytes: &Bytes) -> Result<Document, String> {
    check_size(bytes.len())?;
    budget::reserve(bytes.len())?;
    complexity::preflight(bytes)?;
    budget::checkpoint()?;
    let reason = "Use a readable, unprotected PDF within the mobile limits.";
    let doc = load_mobile(bytes).map_err(|_| reason)?;
    budget::checkpoint()?;
    complexity::validate(&doc)?;

    budget::checkpoint()?;
    Ok(doc)
}

/// Edits produce a new PDF. Check it before committing an undo revision.
pub(super) fn validated_source(bytes: &Bytes) -> Result<Source, String> {
    display(&mut validated_document(bytes)?)
}

/// Reuse the inspected source. No second parse between inspection and use.
pub(super) fn check(bytes: &Bytes) -> Result<(Source, bool), String> {
    let mut doc = validated_document(bytes)?;
    let signed = !verify::signatures(&doc, bytes).is_empty();
    let source = display(&mut doc)?;
    inspect::mobile(&doc, &source, budget::checkpoint)?;
    Ok((source, signed))
}

/// Serialize only the temporary view. Signed data, provider exports and
/// history retain their own bytes. No unchecked fallback to the input PDF.
fn display(doc: &mut Document) -> Result<Source, String> {
    streams::prepare(doc)?;
    let mut copy = ViewBytes(Vec::new());
    doc.save_to(&mut copy)
        .map_err(|_| "Could not prepare this PDF for display.")?;
    budget::checkpoint()?;
    source(&std::sync::Arc::new(copy.0))
}

struct ViewBytes(Vec<u8>);

impl std::io::Write for ViewBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        const MAX_VIEW: usize = MAX_BYTES + (64 << 20);
        if bytes.len() > MAX_VIEW - self.0.len() {
            return Err(std::io::Error::other("Display copy is too large"));
        }
        if self.0.capacity() - self.0.len() < bytes.len() {
            let more = bytes.len().max(256 << 10).min(MAX_VIEW - self.0.len());
            budget::reserve(more).map_err(std::io::Error::other)?;
            self.0
                .try_reserve_exact(more)
                .map_err(std::io::Error::other)?;
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
