//! What a file says about itself (its title, author, dates and the like), and removing it.

use lopdf::{Document, Object};

use crate::Result;

/// The entries of the information dictionary that are shown, under plain names.
const ENTRIES: [(&[u8], &str); 8] = [
    (b"Title", "Title"),
    (b"Author", "Author"),
    (b"Subject", "Subject"),
    (b"Keywords", "Keywords"),
    (b"Creator", "Made with"),
    (b"Producer", "Written by"),
    (b"CreationDate", "Created"),
    (b"ModDate", "Changed"),
];
/// Where else a file keeps word of how it was made.
const HIDDEN: [&[u8]; 2] = [b"Metadata", b"PieceInfo"];
/// A value longer than this is shown cut short.
const SHOWN: usize = 200;

/// A text string of a file: UTF-16 or UTF-8 when marked so, else one byte a letter.
fn decode(bytes: &[u8]) -> String {
    let text = if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let (units, _) = rest.as_chunks::<2>();
        let units: Vec<u16> = units.iter().map(|&p| u16::from_be_bytes(p)).collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        bytes.iter().map(|&b| char::from(b)).collect()
    };
    text.chars()
        .filter(|c| !c.is_control())
        .take(SHOWN)
        .collect()
}

/// A date of the file, `D:YYYYMMDDHHmm…`, as people write it; anything else is left alone.
fn date(text: &str) -> String {
    let digits = text.strip_prefix("D:").and_then(|t| t.get(..12));
    match digits.filter(|d| d.bytes().all(|b| b.is_ascii_digit())) {
        Some(d) => format!(
            "{}-{}-{} {}:{}",
            &d[..4],
            &d[4..6],
            &d[6..8],
            &d[8..10],
            &d[10..]
        ),
        None => text.to_string(),
    }
}

fn has_hidden(object: &Object) -> bool {
    let dict = match object {
        Object::Dictionary(dict) => dict,
        Object::Stream(stream) => &stream.dict,
        _ => return false,
    };
    HIDDEN.iter().any(|key| dict.has(key))
}

/// Each thing the file says about itself, as a name and its value.
pub fn read(doc: &Document) -> Vec<(&'static str, String)> {
    let info = doc.trailer.get(b"Info").ok();
    let info = info.and_then(|o| doc.dereference(o).ok());
    let info = info.and_then(|(_, o)| o.as_dict().ok());
    let mut found = Vec::new();
    for (key, name) in ENTRIES {
        let value = info.and_then(|d| d.get(key).ok());
        let value = value.and_then(|o| doc.dereference(o).ok());
        if let Some(Ok(bytes)) = value.map(|(_, o)| o.as_str()) {
            let mut words = decode(bytes);
            if key.ends_with(b"Date") {
                words = date(&words);
            }
            if !words.is_empty() {
                found.push((name, words));
            }
        }
    }
    if doc.objects.values().any(has_hidden) {
        let words = "Further details are stored inside the file".to_string();
        found.push(("Hidden", words));
    }
    found
}

/// Takes all of it out. The writer then drops what nothing points to any more.
pub fn remove(doc: &mut Document) -> Result<()> {
    doc.trailer.remove(b"Info");
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &mut stream.dict,
            _ => continue,
        };
        for key in HIDDEN {
            dict.remove(key);
        }
    }
    Ok(())
}
