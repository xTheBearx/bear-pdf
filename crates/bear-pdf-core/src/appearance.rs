//! Writes PDF drawing commands: colours, the standard font and self-contained drawings.

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::{Error, Result};

/// An opaque colour as red, green and blue, each 0 to 255.
pub type Color = [u8; 3];

pub fn fill(c: Color) -> String {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    format!("{r:.3} {g:.3} {b:.3} rg\n")
}

pub fn stroke(c: Color) -> String {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    format!("{r:.3} {g:.3} {b:.3} RG\n")
}

pub fn color_array(c: Color) -> Object {
    Object::Array(
        c.iter()
            .map(|&v| Object::Real((v as f32 / 255.0).into()))
            .collect(),
    )
}

pub fn numbers(values: &[f32]) -> Object {
    Object::Array(values.iter().map(|&v| Object::Real(v.into())).collect())
}

/// The standard Helvetica, which every reader has.
pub fn helvetica(doc: &mut Document) -> ObjectId {
    doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    })
}

/// The characters WinAnsi gives to the codes 128 to 159, with a space where it has none.
const HIGH: [char; 32] = [
    '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
];

fn win_ansi_code(c: char) -> Option<u8> {
    match c as u32 {
        code @ (32..127 | 160..256) => Some(code as u8),
        _ => HIGH
            .iter()
            .position(|&h| h == c && h != ' ')
            .map(|i| 128 + i as u8),
    }
}

/// Text as WinAnsi bytes, or the characters that have none.
pub fn win_ansi(text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut missing = String::new();
    for c in text.chars() {
        match win_ansi_code(c) {
            Some(byte) => out.push(byte),
            None => missing.push(c),
        }
    }
    if missing.is_empty() {
        Ok(out)
    } else {
        Err(Error::Letters(missing))
    }
}

/// Bytes as a PDF hexadecimal string, safe inside drawing commands.
pub fn hex(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    format!("<{digits}>")
}

/// A drawing with its own coordinates, used as the appearance of a note or field.
pub fn form(
    doc: &mut Document,
    bbox: [f32; 4],
    resources: Dictionary,
    commands: String,
) -> ObjectId {
    let dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => numbers(&bbox),
        "Resources" => resources,
    };
    doc.add_object(Stream::new(dict, commands.into_bytes()))
}
