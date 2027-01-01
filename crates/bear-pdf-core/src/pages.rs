//! Changes which pages a file has, in what order and how they are turned.

use std::collections::HashSet;

use lopdf::{Document, Object, ObjectId, dictionary};

use crate::pdf::{array_at, page_id, settle_page};
use crate::{Error, Result};

/// Turns a page by a multiple of 90 degrees, clockwise.
pub fn rotate(doc: &mut Document, page: usize, degrees: i64) -> Result<()> {
    let id = page_id(doc, page)?;
    let old = crate::pdf::inherited(doc, id, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    let new = (old + degrees).rem_euclid(360);
    doc.get_dictionary_mut(id)?.set("Rotate", new);
    Ok(())
}

/// Puts exactly `pages`, in that order, under one root. The pages must belong to `doc`.
pub fn set_order(doc: &mut Document, pages: &[ObjectId]) -> Result<()> {
    if pages.is_empty() {
        return Err(Error::LastPage);
    }
    for &page in pages {
        settle_page(doc, page)?;
    }
    let count = pages.len() as i64;
    let kids: Vec<Object> = pages.iter().map(|&p| p.into()).collect();
    let root = doc.add_object(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count });
    for &page in pages {
        doc.get_dictionary_mut(page)?.set("Parent", root);
    }
    doc.catalog_mut()?.set("Pages", root);
    Ok(())
}

fn all(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

pub fn delete(doc: &mut Document, pages: &[usize]) -> Result<()> {
    for &page in pages {
        page_id(doc, page)?;
    }
    let kept: Vec<usize> = (0..all(doc).len()).filter(|p| !pages.contains(p)).collect();
    if kept.is_empty() {
        return Err(Error::LastPage);
    }
    keep(doc, &kept)
}

/// Moves page `from` so that it becomes page `to`.
pub fn move_page(doc: &mut Document, from: usize, to: usize) -> Result<()> {
    let mut order = all(doc);
    if from >= order.len() || to >= order.len() {
        return Err(Error::NoSuchPage(from.max(to) + 1));
    }
    let page = order.remove(from);
    order.insert(to, page);
    set_order(doc, &order)
}

/// Moves `pages` together, keeping their order, to where page `to` is: after it when they
/// were dragged forwards from page `from`, before it when backwards.
pub fn move_pages(doc: &mut Document, pages: &[usize], from: usize, to: usize) -> Result<()> {
    let order = all(doc);
    let last = pages.iter().copied().chain([from, to]).max().unwrap_or(0);
    if last >= order.len() {
        return Err(Error::NoSuchPage(last + 1));
    }
    if pages.contains(&to) {
        return Ok(());
    }
    let mut sorted = pages.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let moved: Vec<ObjectId> = sorted.iter().map(|&p| order[p]).collect();
    let mut rest: Vec<ObjectId> = order
        .iter()
        .copied()
        .filter(|id| !moved.contains(id))
        .collect();
    let target = rest.iter().position(|&id| id == order[to]).unwrap_or(0);
    let at = target + usize::from(from < to);
    rest.splice(at..at, moved);
    set_order(doc, &rest)
}

/// A widget may omit its page pointer, so use the pages' annotation lists first.
fn prune_fields(doc: &mut Document, kept: &[ObjectId]) -> Result<()> {
    if !doc.catalog()?.has(b"AcroForm") {
        return Ok(());
    }
    let kept: HashSet<_> = kept.iter().copied().collect();
    let mut removed_pages = HashSet::new();
    let mut remaining = HashSet::new();
    let mut removed = HashSet::new();
    for page in all(doc) {
        let annotations = if kept.contains(&page) {
            &mut remaining
        } else {
            removed_pages.insert(page);
            &mut removed
        };
        annotations.extend(
            array_at(doc, doc.get_dictionary(page)?, b"Annots")
                .iter()
                .filter_map(|obj| obj.as_reference().ok()),
        );
    }
    crate::fields::prune(doc, |id, field| {
        let page = field.get(b"P").and_then(Object::as_reference);
        !remaining.contains(&id)
            && (removed.contains(&id) || page.is_ok_and(|p| removed_pages.contains(&p)))
    })
}

/// Keeps only the pages `keep`, in the order given.
pub fn keep(doc: &mut Document, keep: &[usize]) -> Result<()> {
    let ids = keep
        .iter()
        .map(|&p| page_id(doc, p))
        .collect::<Result<Vec<_>>>()?;
    let dropped: Vec<u32> = (0..all(doc).len())
        .filter(|p| !keep.contains(p))
        .map(|p| p as u32 + 1)
        .collect();
    for &id in &ids {
        settle_page(doc, id)?;
    }
    if !dropped.is_empty() {
        prune_fields(doc, &ids)?;
        doc.delete_pages(&dropped);
    }
    set_order(doc, &ids)
}
