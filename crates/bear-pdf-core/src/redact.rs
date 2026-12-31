//! Removes what lies under marked areas, for good.
//!
//! A redacted page is replaced by a picture of itself with the areas blacked out, so that no
//! hidden text, drawing or annotation can survive under them. Its words can no longer be
//! selected.

use std::collections::BTreeSet;

use hayro::kurbo::Rect as KRect;
use image::{Rgba, RgbaImage};
use lopdf::{Document, Object, ObjectId, dictionary};

use crate::geometry::Rect;
use crate::images;
use crate::pdf::{array_at, dict_at, page_id, set_content};
use crate::render::Source;
use crate::{Error, Result};

/// Pixels per point of the replacement picture: 200 dots per inch.
const SCALE: f32 = 200.0 / 72.0;

/// Entries of a page that could still tell what was on it.
const TELLING: [&str; 8] = [
    "Annots",
    "Thumb",
    "PieceInfo",
    "Metadata",
    "CropBox",
    "Rotate",
    "StructParents",
    "AA",
];

fn blacked(source: &Source, page: usize, areas: &[Rect]) -> Result<RgbaImage> {
    let drawn = source.render(page, SCALE)?;
    let geometry = source.geometry(page)?;
    let scale = drawn.width as f64 / geometry.width as f64;
    let mut picture = RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.rgba)
        .ok_or(Error::Refused("The page could not be drawn."))?;
    for a in areas {
        let area = KRect::new(a.x0 as f64, a.y0 as f64, a.x1 as f64, a.y1 as f64)
            .scale_from_origin(scale)
            .expand();
        let x_range = (area.x0.max(0.0) as u32)..(area.x1.max(0.0) as u32).min(picture.width());
        for y in (area.y0.max(0.0) as u32)..(area.y1.max(0.0) as u32).min(picture.height()) {
            for x in x_range.clone() {
                picture.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
    }
    Ok(picture)
}

/// Takes form fields off the file's list if their boxes were on the page: their values would
/// otherwise stay in the file.
fn drop_fields(doc: &mut Document, annots: &[ObjectId]) -> Result<()> {
    let Ok(catalog) = doc.catalog() else {
        return Ok(());
    };
    if !catalog.has(b"AcroForm") {
        return Ok(());
    }
    let mut form = dict_at(doc, catalog, b"AcroForm");
    let mut gone = annots.to_vec();
    // A field above a removed box holds its value too.
    let mut at = 0;
    while at < gone.len() {
        let parent = doc
            .get_dictionary(gone[at])
            .and_then(|d| d.get(b"Parent"))
            .and_then(Object::as_reference);
        if let Ok(parent) = parent
            && !gone.contains(&parent)
        {
            gone.push(parent);
        }
        at += 1;
    }
    for id in &gone {
        if let Ok(field) = doc.get_dictionary_mut(*id) {
            for key in ["V", "DV", "RV", "AP"] {
                field.remove(key.as_bytes());
            }
        }
    }
    let mut fields = array_at(doc, &form, b"Fields");
    fields.retain(|f| {
        f.as_reference()
            .map(|id| !gone.contains(&id))
            .unwrap_or(true)
    });
    form.set("Fields", fields);
    form.remove(b"XFA");
    doc.catalog_mut()?.set("AcroForm", form);
    Ok(())
}

/// Replaces page `page` with a picture of itself in which `areas` are black.
fn replace_page(doc: &mut Document, source: &Source, page: usize, areas: &[Rect]) -> Result<()> {
    let id = page_id(doc, page)?;
    let geometry = source.geometry(page)?;
    let (width, height) = (geometry.width, geometry.height);
    let picture = blacked(source, page, areas)?;
    let image = images::add(doc, &picture)?;

    let annots: Vec<ObjectId> = array_at(doc, doc.get_dictionary(id)?, b"Annots")
        .iter()
        .filter_map(|a| a.as_reference().ok())
        .collect();
    drop_fields(doc, &annots)?;

    let media = vec![
        0.into(),
        0.into(),
        Object::Real(width.into()),
        Object::Real(height.into()),
    ];
    let dict = doc.get_dictionary_mut(id)?;
    for key in TELLING {
        dict.remove(key.as_bytes());
    }
    dict.set("MediaBox", media);
    dict.set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "Page" => image } },
    );
    // Both are set here so that nothing is inherited from above.
    dict.set("Rotate", 0);
    set_content(
        doc,
        id,
        format!("q {width} 0 0 {height} 0 0 cm /Page Do Q").into_bytes(),
    )?;

    // The tagging tree can repeat the page's words as descriptions.
    let catalog = doc.catalog_mut()?;
    catalog.remove(b"StructTreeRoot");
    catalog.remove(b"MarkInfo");
    Ok(())
}

/// Blacks out the marked areas, each given with its page.
pub fn redact(doc: &mut Document, source: &Source, areas: &[(usize, Rect)]) -> Result<()> {
    if areas.is_empty() {
        return Err(Error::Refused("Mark at least one area to redact."));
    }
    let pages: BTreeSet<usize> = areas.iter().map(|a| a.0).collect();
    for page in pages {
        let here: Vec<Rect> = areas.iter().filter(|a| a.0 == page).map(|a| a.1).collect();
        replace_page(doc, source, page, &here)?;
    }
    Ok(())
}
