//! The measuring scale, kept in the file so that lengths read the same the next time.

use lopdf::{Document, Object};

use crate::pdf::resolve;
use crate::{Error, Result};

/// The catalog's entry for the scale: points on the page to a unit, and the unit.
const KEY: &[u8] = b"BearScale";

/// The file's scale, if it keeps a usable one.
pub fn read(doc: &Document) -> Option<(f32, String)> {
    let entry = resolve(doc, doc.catalog().ok()?.get(KEY).ok()?);
    let entry = entry.as_array().ok()?;
    let per_unit = resolve(doc, entry.first()?).as_float().ok()?;
    let unit = lopdf::decode_text_string(resolve(doc, entry.get(1)?)).ok()?;
    (per_unit.is_finite() && per_unit > 0.0).then_some((per_unit, unit))
}

pub fn set(doc: &mut Document, per_unit: f32, unit: &str) -> Result<()> {
    if !(per_unit.is_finite() && per_unit > 0.0) {
        return Err(Error::Refused("Trace a longer line to set the scale."));
    }
    let entry: Vec<Object> = vec![per_unit.into(), lopdf::text_string(unit)];
    doc.catalog_mut()?.set("BearScale", entry);
    Ok(())
}
