//! What leaves the program about its markups: a flattened copy of a file, and the list of
//! markups as a table.

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::Result;
use crate::annotate::Listed;
use crate::pdf::{add_resource, array_at, dict_at, draw_on_page, load, resolve, save, settle_page};

const HIDDEN: i64 = 2;
const NO_VIEW: i64 = 32;

/// The drawing of an annotation as it is shown now.
fn look_of(doc: &Document, annot: &Dictionary) -> Option<ObjectId> {
    let looks = dict_at(doc, annot, b"AP");
    let normal = looks.get(b"N").ok()?;
    let id = normal.as_reference().ok();
    match resolve(doc, normal) {
        Object::Stream(_) => id,
        Object::Dictionary(states) => {
            let state = annot.get(b"AS").and_then(Object::as_name).ok()?;
            states.get(state).and_then(Object::as_reference).ok()
        }
        _ => None,
    }
}

fn numbers_at<const N: usize>(doc: &Document, from: &Dictionary, key: &[u8]) -> Option<[f32; N]> {
    let values: Vec<f32> = array_at(doc, from, key)
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    values.try_into().ok()
}

/// The kind of field a box belongs to, its own or from the field above it.
fn field_kind(doc: &Document, widget: &Dictionary) -> Vec<u8> {
    let mut dict = widget.clone();
    for _ in 0..32 {
        if let Ok(kind) = dict.get(b"FT").and_then(Object::as_name) {
            return kind.to_vec();
        }
        dict = dict_at(doc, &dict, b"Parent");
    }
    Vec::new()
}

/// Gives the fields that have words but no drawing of them one, so that none is lost.
fn draw_fields(doc: &mut Document) -> Result<()> {
    let catalog = doc.catalog()?;
    let form = dict_at(doc, catalog, b"AcroForm");
    let stale = form
        .get(b"NeedAppearances")
        .and_then(Object::as_bool)
        .unwrap_or(false);
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let mut wanted = Vec::new();
    for page in pages {
        for mark in array_at(doc, doc.get_dictionary(page)?, b"Annots") {
            let Ok(id) = mark.as_reference() else {
                continue;
            };
            let Ok(dict) = doc.get_dictionary(id) else {
                continue;
            };
            let kind = field_kind(doc, dict);
            if (kind == b"Tx" || kind == b"Ch") && (stale || look_of(doc, dict).is_none()) {
                wanted.push(id);
            }
        }
    }
    for id in wanted {
        let value = crate::forms::value(doc, id);
        if !value.is_empty() {
            crate::forms::set(doc, id, &value)?;
        }
    }
    Ok(())
}

/// Forgets the fields that are no longer on any page.
fn drop_fields(doc: &mut Document, fixed: &[ObjectId]) -> Result<()> {
    let catalog = doc.catalog()?;
    let mut form = dict_at(doc, catalog, b"AcroForm");
    let gone = |doc: &Document, field: &Object| {
        let Ok(id) = field.as_reference() else {
            return false;
        };
        let Ok(dict) = doc.get_dictionary(id) else {
            return false;
        };
        let kids = array_at(doc, dict, b"Kids");
        let gone = |o: &Object| o.as_reference().is_ok_and(|k| fixed.contains(&k));
        fixed.contains(&id) || !kids.is_empty() && kids.iter().all(gone)
    };
    let mut fields = array_at(doc, &form, b"Fields");
    fields.retain(|f| !gone(doc, f));
    if fields.is_empty() {
        doc.catalog_mut()?.remove(b"AcroForm");
    } else {
        form.set("Fields", fields);
        form.remove(b"NeedAppearances");
        form.remove(b"XFA");
        doc.catalog_mut()?.set("AcroForm", form);
    }
    Ok(())
}

/// The `cm` command that lays a drawing over the annotation's rectangle.
fn placing(doc: &Document, look: ObjectId, rect: [f32; 4]) -> Option<String> {
    let dict = &doc.get_object(look).ok()?.as_stream().ok()?.dict;
    let [x0, y0, x1, y1] = numbers_at::<4>(doc, dict, b"BBox")?;
    let [a, b, c, d, e, f] =
        numbers_at::<6>(doc, dict, b"Matrix").unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
    let turned = corners.map(|(x, y)| (a * x + c * y + e, b * x + d * y + f));
    let low = |i: fn(&(f32, f32)) -> f32| turned.iter().map(i).fold(f32::MAX, f32::min);
    let high = |i: fn(&(f32, f32)) -> f32| turned.iter().map(i).fold(f32::MIN, f32::max);
    let (left, bottom) = (low(|p| p.0), low(|p| p.1));
    let (wide, tall) = (high(|p| p.0) - left, high(|p| p.1) - bottom);
    if wide <= 0.0 || tall <= 0.0 {
        return None;
    }
    let sx = (rect[2] - rect[0]).abs() / wide;
    let sy = (rect[3] - rect[1]).abs() / tall;
    let tx = rect[0].min(rect[2]) - sx * left;
    let ty = rect[1].min(rect[3]) - sy * bottom;
    Some(format!("q {sx} 0 0 {sy} {tx} {ty} cm"))
}

/// Draws a markup into the page. Fields, links and what has no drawing stay as they are.
fn fix(doc: &mut Document, page: ObjectId, annot: &Object) -> Result<bool> {
    let Ok(dict) = resolve(doc, annot).as_dict() else {
        return Ok(false);
    };
    let kind = dict
        .get(b"Subtype")
        .and_then(Object::as_name)
        .unwrap_or(b"");
    let flags = dict.get(b"F").and_then(Object::as_i64).unwrap_or(0);
    let signature = kind == b"Widget" && field_kind(doc, dict) == b"Sig";
    if matches!(kind, b"Link" | b"Popup") || signature || flags & (HIDDEN | NO_VIEW) != 0 {
        return Ok(false);
    }
    let Some((look, rect)) = look_of(doc, dict).zip(numbers_at::<4>(doc, dict, b"Rect")) else {
        return Ok(false);
    };
    let Some(place) = placing(doc, look, rect) else {
        return Ok(false);
    };
    let name = add_resource(doc, page, "XObject", look.into())?;
    draw_on_page(doc, page, format!("{place} /{name} Do Q").into_bytes())?;
    Ok(true)
}

/// Whether this is an unsigned box with nothing drawn in it.
fn blank_field(doc: &Document, annot: &Object) -> bool {
    let Ok(dict) = resolve(doc, annot).as_dict() else {
        return false;
    };
    let kind = dict.get(b"Subtype").and_then(Object::as_name);
    kind.is_ok_and(|k| k == b"Widget")
        && field_kind(doc, dict) != b"Sig"
        && look_of(doc, dict).is_none()
}

/// A copy of the file in which the markups and the filled fields are part of the pages and
/// can no longer be moved, removed or changed. Links and signature fields stay as they are.
pub fn flatten(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut doc = load(bytes)?;
    draw_fields(&mut doc)?;
    let mut gone = Vec::new();
    for page in doc.get_pages().into_values() {
        settle_page(&mut doc, page)?;
        let annots = array_at(&doc, doc.get_dictionary(page)?, b"Annots");
        let mut kept = Vec::new();
        let mut fixed = Vec::new();
        for annot in annots {
            // A field with no drawing shows nothing, and goes with the rest.
            if fix(&mut doc, page, &annot)? || blank_field(&doc, &annot) {
                fixed.extend(annot.as_reference().ok());
            } else {
                kept.push(annot);
            }
        }
        // The pop-up windows of fixed markups go with them.
        kept.retain(|a| {
            let parent = resolve(&doc, a)
                .as_dict()
                .and_then(|d| d.get(b"Parent"))
                .and_then(Object::as_reference);
            !parent.is_ok_and(|p| fixed.contains(&p))
        });
        doc.get_dictionary_mut(page)?.set("Annots", kept);
        gone.extend(fixed);
    }
    drop_fields(&mut doc, &gone)?;
    save(doc)
}

/// One cell of a CSV row. A leading sign is defused, so that a spreadsheet does not run it.
fn cell(text: &str) -> String {
    let safe = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}

/// The markups as CSV, with a mark that tells spreadsheets it is UTF-8.
pub fn csv(markups: &[Listed]) -> String {
    let mut out = "\u{feff}Page,Type,Author,Date,Text\r\n".to_string();
    for m in markups {
        let page = (m.page + 1).to_string();
        let row = [&page, &m.kind, &m.author, &m.date, &m.text];
        out += &row.map(|c| cell(c)).join(",");
        out += "\r\n";
    }
    out
}
