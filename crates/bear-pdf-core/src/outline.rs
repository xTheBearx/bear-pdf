//! A file's table of contents (its bookmarks): reading it, and changing one bookmark
//! without touching the others.

use std::collections::{BTreeMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::links::{page_numbers, page_of};
use crate::pdf::{dict_at, page_id, resolve};
use crate::{Error, Result};

/// How deep and how long a table of contents is followed, so that a loop in it ends.
const MAX_DEPTH: usize = 32;
const MAX_ITEMS: usize = 10_000;

/// One heading and the page (from 0) it leads to.
#[derive(Debug, Clone)]
pub struct Heading {
    pub level: usize,
    pub title: String,
    pub page: usize,
    pub id: ObjectId,
}

fn link(item: &Dictionary, key: &[u8]) -> Option<ObjectId> {
    item.get(key).and_then(Object::as_reference).ok()
}

/// Where a bookmark leads, if that is a page of the file.
fn leads_to(doc: &Document, item: &Dictionary, pages: &BTreeMap<ObjectId, usize>) -> Option<usize> {
    if let Ok(dest) = item.get(b"Dest") {
        return page_of(doc, dest, pages);
    }
    let action = dict_at(doc, item, b"A");
    match action.get(b"S").and_then(Object::as_name).ok()? {
        b"GoTo" => page_of(doc, action.get(b"D").ok()?, pages),
        _ => None,
    }
}

struct Walk<'a> {
    doc: &'a Document,
    pages: &'a BTreeMap<ObjectId, usize>,
    seen: HashSet<ObjectId>,
    found: Vec<Heading>,
}

impl Walk<'_> {
    /// Takes in the bookmarks from `next` on, and those under each.
    fn from(&mut self, mut next: Option<ObjectId>, level: usize) {
        while let Some(id) = next {
            if level >= MAX_DEPTH || self.seen.len() >= MAX_ITEMS || !self.seen.insert(id) {
                return;
            }
            let Ok(item) = self.doc.get_dictionary(id) else {
                return;
            };
            if let Some(page) = leads_to(self.doc, item, self.pages) {
                let title = item.get(b"Title").map(|o| resolve(self.doc, o));
                let title = title.ok().and_then(|o| lopdf::decode_text_string(o).ok());
                self.found.push(Heading {
                    level,
                    title: title.unwrap_or_default(),
                    page,
                    id,
                });
            }
            self.from(link(item, b"First"), level + 1);
            next = link(item, b"Next");
        }
    }
}

pub(crate) fn headings(doc: &Document, pages: &BTreeMap<ObjectId, usize>) -> Vec<Heading> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let root = dict_at(doc, catalog, b"Outlines");
    let mut walk = Walk {
        doc,
        pages,
        seen: HashSet::new(),
        found: Vec::new(),
    };
    walk.from(link(&root, b"First"), 0);
    walk.found
}

/// The headings in order; empty when the file has none.
pub fn read(bytes: &[u8]) -> Vec<Heading> {
    crate::pdf::load(bytes).map_or_else(|_| Vec::new(), |doc| headings(&doc, &page_numbers(&doc)))
}

/// The top of the table of contents, made if the file has none.
fn root(doc: &mut Document) -> Result<ObjectId> {
    let held = doc.catalog()?.get(b"Outlines").ok().cloned();
    if let Some(Object::Reference(id)) = held {
        return Ok(id);
    }
    let dict = match held {
        Some(Object::Dictionary(dict)) => dict,
        _ => dictionary! { "Type" => "Outlines" },
    };
    let id = doc.add_object(dict);
    doc.catalog_mut()?.set("Outlines", id);
    Ok(id)
}

/// How many bookmarks show under `item` when it is open, setting the count of each on the
/// way. A closed one keeps its count below nothing.
fn recount(doc: &mut Document, item: ObjectId, depth: usize, seen: &mut HashSet<ObjectId>) -> i64 {
    let mut shown = 0;
    let mut next = doc
        .get_dictionary(item)
        .ok()
        .and_then(|d| link(d, b"First"));
    while let Some(id) = next {
        if depth >= MAX_DEPTH || seen.len() >= MAX_ITEMS || !seen.insert(id) {
            break;
        }
        let under = recount(doc, id, depth + 1, seen);
        let Ok(child) = doc.get_dictionary(id) else {
            break;
        };
        let open = child.get(b"Count").and_then(Object::as_i64).unwrap_or(0) > 0;
        shown += 1 + if open { under } else { 0 };
        next = link(child, b"Next");
    }
    if let Ok(dict) = doc.get_dictionary_mut(item) {
        let closed = dict.get(b"Count").and_then(Object::as_i64).unwrap_or(0) < 0;
        match (shown, closed && depth > 0) {
            (0, _) => {
                dict.remove(b"Count");
            }
            (n, true) => dict.set("Count", -n),
            (n, false) => dict.set("Count", n),
        }
    }
    shown
}

/// Adds a bookmark to `page` (from 0) at the end of the table of contents.
pub fn add(doc: &mut Document, page: usize, title: &str) -> Result<()> {
    if title.trim().is_empty() {
        return Err(Error::Refused("Give the bookmark a name."));
    }
    let target = page_id(doc, page)?;
    let root = root(doc)?;
    let last = link(doc.get_dictionary(root)?, b"Last");
    let mut item = dictionary! {
        "Title" => lopdf::text_string(title.trim()),
        "Parent" => root,
        "Dest" => vec![target.into(), "Fit".into()],
    };
    if let Some(last) = last {
        item.set("Prev", last);
    }
    let id = doc.add_object(item);
    match last {
        Some(last) => doc.get_dictionary_mut(last)?.set("Next", id),
        None => doc.get_dictionary_mut(root)?.set("First", id),
    }
    doc.get_dictionary_mut(root)?.set("Last", id);
    recount(doc, root, 0, &mut HashSet::new());
    Ok(())
}

pub fn rename(doc: &mut Document, id: ObjectId, title: &str) -> Result<()> {
    if title.trim().is_empty() {
        return Err(Error::Refused("Give the bookmark a name."));
    }
    let item = doc.get_dictionary_mut(id)?;
    item.set("Title", lopdf::text_string(title.trim()));
    Ok(())
}

/// Sets `key` of the object to `value`, or takes it away.
fn point(doc: &mut Document, at: ObjectId, key: &str, value: Option<ObjectId>) -> Result<()> {
    let dict = doc.get_dictionary_mut(at)?;
    match value {
        Some(id) => dict.set(key, id),
        None => {
            dict.remove(key.as_bytes());
        }
    }
    Ok(())
}

/// Removes a bookmark and those under it.
pub fn remove(doc: &mut Document, id: ObjectId) -> Result<()> {
    let item = doc.get_dictionary(id)?;
    let (before, after) = (link(item, b"Prev"), link(item, b"Next"));
    let parent = link(item, b"Parent").ok_or(Error::Refused("This bookmark cannot be removed."))?;
    match before {
        Some(before) => point(doc, before, "Next", after)?,
        None => point(doc, parent, "First", after)?,
    }
    match after {
        Some(after) => point(doc, after, "Prev", before)?,
        None => point(doc, parent, "Last", before)?,
    }
    let root = root(doc)?;
    recount(doc, root, 0, &mut HashSet::new());
    Ok(())
}
