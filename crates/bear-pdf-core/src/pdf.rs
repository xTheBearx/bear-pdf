//! Small shared steps on the file's object tree: loading, saving, pages and their entries.

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::{Error, Result};

/// Entries a page may take from the tree above it.
const INHERITED: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];
/// How many parents are followed before a page tree is taken to be a loop.
const MAX_DEPTH: usize = 64;

pub fn load(bytes: &[u8]) -> Result<Document> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    return load_mobile(bytes);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    unprotected(Document::load_mem(bytes))
}

/// Keep the bound in force on every reload, including the edit pipeline.
pub const MOBILE_STREAM_BYTES: usize = 16 << 20;

pub fn load_mobile(bytes: &[u8]) -> Result<Document> {
    let options = lopdf::LoadOptions {
        strict: true,
        max_decompressed_size: Some(MOBILE_STREAM_BYTES),
        ..Default::default()
    };
    unprotected(Document::load_mem_with_options(bytes, options))
}

fn unprotected(result: lopdf::Result<Document>) -> Result<Document> {
    let doc = result.map_err(|e| Error::Unreadable(e.to_string()))?;
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err(Error::Encrypted);
    }
    Ok(doc)
}

/// Writes the whole file anew, leaving out what nothing refers to.
pub fn save(mut doc: Document) -> Result<Vec<u8>> {
    doc.prune_objects();
    let mut out = Vec::new();
    doc.save_to(&mut out)?;
    Ok(out)
}

/// The object of page `page` (from 0).
pub fn page_id(doc: &Document, page: usize) -> Result<ObjectId> {
    doc.get_pages()
        .get(&(page as u32 + 1))
        .copied()
        .ok_or(Error::NoSuchPage(page + 1))
}

/// Borrow the original array, including any entries a reader might skip.
pub(crate) fn annotations(doc: &Document, id: Option<ObjectId>) -> &[Object] {
    id.and_then(|id| doc.get_dictionary(id).ok())
        .and_then(|page| page.get(b"Annots").ok())
        .and_then(|value| resolve(doc, value).as_array().ok())
        .map_or(&[], Vec::as_slice)
}

/// A page's entry, its own or inherited.
pub fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut node = doc.get_dictionary(page).ok()?;
    for _ in 0..MAX_DEPTH {
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
        let parent = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        node = doc.get_dictionary(parent).ok()?;
    }
    None
}

/// Copies inherited entries onto the page, so that it can be moved on its own.
pub fn settle_page(doc: &mut Document, page: ObjectId) -> Result<()> {
    for key in INHERITED {
        if let Some(value) = inherited(doc, page, key) {
            doc.get_dictionary_mut(page)?.set(key, value);
        }
    }
    Ok(())
}

/// Follows a reference, if `object` is one.
pub fn resolve<'a>(doc: &'a Document, object: &'a Object) -> &'a Object {
    doc.dereference(object).map(|d| d.1).unwrap_or(object)
}

/// A copy of the dictionary under `key`, direct or referred to; empty if there is none.
pub fn dict_at(doc: &Document, from: &Dictionary, key: &[u8]) -> Dictionary {
    from.get(key)
        .ok()
        .and_then(|o| resolve(doc, o).as_dict().ok())
        .cloned()
        .unwrap_or_default()
}

/// A copy of the array under `key`, direct or referred to; empty if there is none.
pub fn array_at(doc: &Document, from: &Dictionary, key: &[u8]) -> Vec<Object> {
    from.get(key)
        .ok()
        .and_then(|o| resolve(doc, o).as_array().ok())
        .cloned()
        .unwrap_or_default()
}

/// Adds `value` to the page's resources under `kind` and returns the name to use it by.
pub fn add_resource(
    doc: &mut Document,
    page: ObjectId,
    kind: &str,
    value: Object,
) -> Result<String> {
    let mut resources = inherited(doc, page, b"Resources")
        .and_then(|o| resolve(doc, &o).as_dict().ok().cloned())
        .unwrap_or_default();
    let mut entries = dict_at(doc, &resources, kind.as_bytes());
    let name = (1..)
        .map(|n| format!("Bear{n}"))
        .find(|name| !entries.has(name.as_bytes()))
        .unwrap_or_default();
    entries.set(name.as_str(), value);
    resources.set(kind, Object::Dictionary(entries));
    doc.get_dictionary_mut(page)?
        .set("Resources", Object::Dictionary(resources));
    Ok(name)
}

/// Appends drawing commands to a page, shielded from the state its own content leaves behind.
pub fn draw_on_page(doc: &mut Document, page: ObjectId, commands: Vec<u8>) -> Result<()> {
    let old = doc.get_page_content(page);
    let mut all = b"q\n".to_vec();
    all.extend(old);
    all.extend_from_slice(b"\nQ\nq\n");
    all.extend(commands);
    all.extend_from_slice(b"\nQ\n");
    set_content(doc, page, all)
}

pub fn set_content(doc: &mut Document, page: ObjectId, content: Vec<u8>) -> Result<()> {
    let mut stream = lopdf::Stream::new(Dictionary::new(), content);
    stream.compress()?;
    let id = doc.add_object(stream);
    doc.get_dictionary_mut(page)?.set("Contents", id);
    Ok(())
}
