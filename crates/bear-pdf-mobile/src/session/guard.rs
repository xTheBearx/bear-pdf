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
    streams::check(&doc)?;
    budget::checkpoint()?;
    Ok(doc)
}

/// Edits produce a new PDF. Check it before committing an undo revision.
pub(super) fn validated_source(bytes: &Bytes) -> Result<Source, String> {
    drop(validated_document(bytes)?);
    source(bytes)
}

/// Reuse the inspected source. No second parse between inspection and use.
pub(super) fn check(bytes: &Bytes) -> Result<(Source, bool), String> {
    let doc = validated_document(bytes)?;
    let source = source(bytes)?;
    let signed = !verify::signatures(&doc, bytes).is_empty();
    inspect::mobile(&doc, &source, budget::checkpoint)?;
    Ok((source, signed))
}
