//! The links on a page: to a web address, or to another page of the same file. Every other
//! action a link may carry, such as starting a program or running a script, is left out.

use std::collections::BTreeMap;

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::geometry::{PageGeometry, Rect};
use crate::pdf::{annotations, array_at, dict_at, resolve};

/// The longest address that is offered.
const MAX_ADDRESS: usize = 2000;
/// How deep and how wide a tree of named places is searched, so that a loop in it ends.
const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 10_000;
/// The flag of an annotation that is not to be shown or used.
const HIDDEN: i64 = 2;

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// An `http` or `https` address, in plain ASCII.
    Web(String),
    /// A page of this file, from 0.
    Page(usize),
}

#[derive(Debug, Clone)]
pub struct Link {
    pub rect: Rect,
    pub target: Target,
}

/// The address as it may be offered: a web address with everything that is not plain ASCII
/// written as `%` codes, so that no letter can pass for another and nothing reorders it.
pub fn web_address(raw: &[u8]) -> Option<String> {
    let mut out = String::new();
    for &byte in raw {
        match byte {
            b'!'..=b'~' => out.push(char::from(byte)),
            0x80.. => out.push_str(&format!("%{byte:02X}")),
            _ => return None,
        }
    }
    let lower = out.to_ascii_lowercase();
    let web = lower.starts_with("http://") || lower.starts_with("https://");
    (web && out.len() <= MAX_ADDRESS && !site(&out).is_empty()).then_some(out)
}

/// The computer a web address leads to, as a browser reads it: after any name before an `@`.
pub fn site(address: &str) -> &str {
    let rest = address.split_once("://").map_or("", |(_, rest)| rest);
    // A browser takes a backslash for a slash.
    let host = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    host.rsplit('@').next().unwrap_or_default()
}

/// Looks a name up in a tree of named places.
fn in_tree(doc: &Document, root: Dictionary, name: &[u8]) -> Option<Object> {
    let mut nodes = vec![(root, 0)];
    let mut seen = 0;
    while let Some((node, depth)) = nodes.pop() {
        seen += 1;
        let names = array_at(doc, &node, b"Names");
        let found = names
            .chunks(2)
            .find(|pair| resolve(doc, &pair[0]).as_str().ok() == Some(name));
        if let Some([_, place]) = found {
            return Some(place.clone());
        }
        if depth < MAX_DEPTH && seen < MAX_NODES {
            let kids = array_at(doc, &node, b"Kids");
            let kids = kids.iter().take(MAX_NODES);
            nodes.extend(
                kids.filter_map(|k| resolve(doc, k).as_dict().ok())
                    .map(|k| (k.clone(), depth + 1)),
            );
        }
    }
    None
}

fn named(doc: &Document, name: &[u8]) -> Option<Object> {
    let catalog = doc.catalog().ok()?;
    if let Ok(place) = dict_at(doc, catalog, b"Dests").get(name) {
        return Some(place.clone());
    }
    let names = dict_at(doc, catalog, b"Names");
    in_tree(doc, dict_at(doc, &names, b"Dests"), name)
}

/// The page a destination leads to.
pub(crate) fn page_of(
    doc: &Document,
    dest: &Object,
    pages: &BTreeMap<ObjectId, usize>,
) -> Option<usize> {
    let dest = resolve(doc, dest);
    let place = match dest {
        Object::Name(name) | Object::String(name, _) => named(doc, name)?,
        other => other.clone(),
    };
    let place = resolve(doc, &place);
    let place = match place.as_dict() {
        Ok(dict) => resolve(doc, dict.get(b"D").ok()?),
        Err(_) => place,
    };
    let first = place.as_array().ok()?.first()?;
    pages.get(&first.as_reference().ok()?).copied()
}

fn target(doc: &Document, link: &Dictionary, pages: &BTreeMap<ObjectId, usize>) -> Option<Target> {
    if let Ok(dest) = link.get(b"Dest") {
        return page_of(doc, dest, pages).map(Target::Page);
    }
    let action = dict_at(doc, link, b"A");
    match action.get(b"S").and_then(Object::as_name).ok()? {
        b"GoTo" => page_of(doc, action.get(b"D").ok()?, pages).map(Target::Page),
        b"URI" => {
            let raw = resolve(doc, action.get(b"URI").ok()?).as_str().ok()?;
            web_address(raw).map(Target::Web)
        }
        _ => None,
    }
}

fn link(
    doc: &Document,
    g: PageGeometry,
    object: &Object,
    pages: &BTreeMap<ObjectId, usize>,
) -> Option<Link> {
    let dict = resolve(doc, object).as_dict().ok()?;
    let kind = dict.get(b"Subtype").and_then(Object::as_name).ok()?;
    let flags = dict.get(b"F").and_then(Object::as_i64).unwrap_or(0);
    if kind != b"Link" || flags & HIDDEN != 0 {
        return None;
    }
    let corners: Vec<f32> = array_at(doc, dict, b"Rect")
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    Some(Link {
        rect: g.rect_to_view(corners.try_into().ok()?),
        target: target(doc, dict, pages)?,
    })
}

/// The number of every page by its object, for `list`.
pub fn page_numbers(doc: &Document) -> BTreeMap<ObjectId, usize> {
    let pages = doc.get_pages().into_iter();
    pages.map(|(n, id)| (id, n as usize - 1)).collect()
}

/// The links of page `page` (from 0) that lead somewhere this program goes.
pub fn list(
    doc: &Document,
    g: PageGeometry,
    page: usize,
    pages: &BTreeMap<ObjectId, usize>,
) -> Vec<Link> {
    let entries = annotations(doc, doc.page_iter().nth(page));
    from_annotations(doc, g, entries, pages)
}

pub(crate) fn from_annotations(
    doc: &Document,
    g: PageGeometry,
    entries: &[Object],
    pages: &BTreeMap<ObjectId, usize>,
) -> Vec<Link> {
    entries
        .iter()
        .filter_map(|a| link(doc, g, a, pages))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_offered_and_in_plain_letters() {
        assert_eq!(
            web_address(b"https://example.com/a?b=1").as_deref(),
            Some("https://example.com/a?b=1")
        );
        // A Cyrillic letter that looks like a Latin one shows as codes.
        assert_eq!(
            web_address("https://ex\u{430}mple.com".as_bytes()).as_deref(),
            Some("https://ex%D0%B0mple.com")
        );
        for no in [
            &b"file:///etc/passwd"[..],
            b"javascript:alert(1)",
            b"mailto:a@b.c",
            b"https://",
            b"https://a.com/\r\nx",
            b"https://a.com/ x",
        ] {
            assert_eq!(web_address(no), None, "{no:?}");
        }
    }

    #[test]
    fn the_site_is_the_one_a_browser_goes_to() {
        assert_eq!(site("https://bank.com@evil.test/x"), "evil.test");
        assert_eq!(site("https://evil.test\\@bank.com"), "evil.test");
        assert_eq!(site("http://a.test:80?q=@b"), "a.test:80");
    }
}
