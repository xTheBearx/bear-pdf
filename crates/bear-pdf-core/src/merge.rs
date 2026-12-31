//! Adds the pages of another file, with their form fields.

use lopdf::{Document, Object, dictionary};

use crate::pdf::{array_at, dict_at, settle_page};
use crate::{Result, pages};

/// Puts all pages of `other` into `doc` before page `at` (from 0; past the end appends).
pub fn insert(doc: &mut Document, mut other: Document, at: usize) -> Result<()> {
    other.renumber_objects_with(doc.max_id + 1);
    let added: Vec<_> = other.get_pages().into_values().collect();
    for &page in &added {
        settle_page(&mut other, page)?;
    }
    let fields = field_list(&other);
    doc.max_id = doc.max_id.max(other.max_id);
    doc.objects.extend(other.objects);
    let mut order: Vec<_> = doc.get_pages().into_values().collect();
    let at = at.min(order.len());
    order.splice(at..at, added);
    pages::set_order(doc, &order)?;
    add_fields(doc, fields)
}

fn field_list(doc: &Document) -> Vec<Object> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let form = dict_at(doc, catalog, b"AcroForm");
    array_at(doc, &form, b"Fields")
}

fn add_fields(doc: &mut Document, added: Vec<Object>) -> Result<()> {
    if added.is_empty() {
        return Ok(());
    }
    let catalog = doc.catalog()?;
    let mut form = dict_at(doc, catalog, b"AcroForm");
    let mut fields = array_at(doc, &form, b"Fields");
    fields.extend(added);
    form.set("Fields", fields);
    let id = doc.add_object(if form.has(b"DA") {
        form
    } else {
        let mut with_default = dictionary! { "DA" => Object::string_literal("/Helv 0 Tf 0 g") };
        with_default.extend(&form);
        with_default
    });
    doc.catalog_mut()?.set("AcroForm", id);
    Ok(())
}
