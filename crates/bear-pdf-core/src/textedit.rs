//! Changes one run of a page's existing text: the letters written by one text command.
//!
//! The command is found by counting drawn letters, and checked by reading its bytes with the
//! font: where the two disagree the text is refused rather than guessed at.

use std::collections::HashSet;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Encoding, Object, ObjectId, StringFormat};

use crate::geometry::{Point, Rect};
use crate::lettering;
use crate::pdf::{add_resource, dict_at, inherited, page_id, resolve, set_content};
use crate::render::Source;
use crate::text::{self, Letter};
use crate::{Error, Result};

const MAX_FORM_DEPTH: usize = 8;

/// A run of text that can be changed.
#[derive(Debug, Clone)]
pub struct Run {
    /// The drawing-order number of its first letter.
    pub glyph: usize,
    pub text: String,
    pub rect: Rect,
    /// The font's name as the file gives it.
    pub font: String,
    pub size: f32,
}

/// One text command of the page's own content.
struct Show {
    op: usize,
    first: usize,
    count: usize,
    bytes: Vec<u8>,
    font: Vec<u8>,
    size: f32,
}

struct Walk<'a> {
    doc: &'a Document,
    letters: usize,
    shows: Vec<Show>,
}

impl Walk<'_> {
    /// Counts the letters of `ops`, noting the commands at depth 0.
    fn run(&mut self, ops: &[Operation], resources: &Dictionary, depth: usize) -> Result<()> {
        let fonts = dict_at(self.doc, resources, b"Font");
        let mut font: (Vec<u8>, f32) = (Vec::new(), 0.0);
        let mut saved = Vec::new();
        for (index, op) in ops.iter().enumerate() {
            match op.operator.as_str() {
                "q" => saved.push(font.clone()),
                "Q" => font = saved.pop().unwrap_or_default(),
                "Tf" => font = font_choice(op),
                "Do" => self.form(op, resources, depth)?,
                "Tj" | "TJ" | "'" | "\"" => {
                    let bytes = shown_bytes(op);
                    let width = code_width(self.doc, &fonts, &font.0)?;
                    let count = bytes.len() / width;
                    if depth == 0 {
                        self.shows.push(Show {
                            op: index,
                            first: self.letters,
                            count,
                            bytes,
                            font: font.0.clone(),
                            size: font.1,
                        });
                    }
                    self.letters += count;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn form(&mut self, op: &Operation, resources: &Dictionary, depth: usize) -> Result<()> {
        let objects = dict_at(self.doc, resources, b"XObject");
        let found = op
            .operands
            .first()
            .and_then(|o| o.as_name().ok())
            .and_then(|name| objects.get(name).ok())
            .and_then(|o| resolve(self.doc, o).as_stream().ok());
        let Some(stream) = found else {
            return Ok(());
        };
        if stream.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form") {
            return Ok(());
        }
        if depth >= MAX_FORM_DEPTH {
            return Err(Error::NotEditable("the page is nested too deeply"));
        }
        let data = stream
            .decompressed_content()
            .unwrap_or_else(|_| stream.content.clone());
        let inner = Content::decode(&data)?;
        let own = if stream.dict.has(b"Resources") {
            dict_at(self.doc, &stream.dict, b"Resources")
        } else {
            resources.clone()
        };
        self.run(&inner.operations, &own, depth + 1)
    }
}

fn font_choice(op: &Operation) -> (Vec<u8>, f32) {
    let name = op.operands.first().and_then(|o| o.as_name().ok());
    let size = op.operands.get(1).and_then(|o| o.as_float().ok());
    (name.unwrap_or_default().to_vec(), size.unwrap_or(0.0))
}

fn shown_bytes(op: &Operation) -> Vec<u8> {
    let mut out = Vec::new();
    for operand in &op.operands {
        match operand {
            Object::String(bytes, _) => out.extend(bytes),
            Object::Array(parts) => {
                for part in parts {
                    if let Object::String(bytes, _) = part {
                        out.extend(bytes);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn font_dict<'a>(doc: &'a Document, fonts: &'a Dictionary, name: &[u8]) -> Result<&'a Dictionary> {
    fonts
        .get(name)
        .ok()
        .and_then(|o| resolve(doc, o).as_dict().ok())
        .ok_or(Error::NotEditable("a font of this page is missing"))
}

/// How many bytes make one character code in a font.
fn code_width(doc: &Document, fonts: &Dictionary, name: &[u8]) -> Result<usize> {
    let font = font_dict(doc, fonts, name)?;
    if font.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Type0") {
        return Ok(1);
    }
    match font.get(b"Encoding").and_then(Object::as_name) {
        Ok(b"Identity-H" | b"Identity-V") => Ok(2),
        _ => Err(Error::NotEditable(
            "this page uses a kind of font not yet supported",
        )),
    }
}

/// The page's commands and resources with its counted text commands.
struct Parsed<'a> {
    content: Content,
    fonts: Dictionary,
    shows: Vec<Show>,
    letters: Vec<Letter>,
    doc: &'a Document,
}

fn parse<'a>(doc: &'a Document, source: &Source, page: usize) -> Result<Parsed<'a>> {
    let id: ObjectId = page_id(doc, page)?;
    let resources = inherited(doc, id, b"Resources")
        .and_then(|o| resolve(doc, &o).as_dict().ok().cloned())
        .unwrap_or_default();
    let content = Content::decode(&doc.get_page_content(id))?;
    let mut walk = Walk {
        doc,
        letters: 0,
        shows: Vec::new(),
    };
    walk.run(&content.operations, &resources, 0)?;
    let letters = text::letters(source, page)?;
    if walk.letters != letters.len() {
        return Err(Error::NotEditable(
            "its letters cannot be matched to the file",
        ));
    }
    Ok(Parsed {
        content,
        fonts: dict_at(doc, &resources, b"Font"),
        shows: walk.shows,
        letters,
        doc,
    })
}

impl Parsed<'_> {
    fn encoding(&self, show: &Show) -> Result<Encoding<'_>> {
        font_dict(self.doc, &self.fonts, &show.font)?
            .get_font_encoding(self.doc)
            .map_err(|_| Error::NotEditable("its font does not say which letters it holds"))
    }

    fn name(&self, show: &Show) -> String {
        font_dict(self.doc, &self.fonts, &show.font)
            .ok()
            .and_then(|f| f.get(b"BaseFont").and_then(Object::as_name).ok())
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .unwrap_or_default()
    }

    /// The run for a text command, if its bytes read back as what was drawn.
    fn checked(&self, show: &Show) -> Result<Run> {
        let drawn = &self.letters[show.first..show.first + show.count];
        let text: String = drawn.iter().map(|l| l.text.as_str()).collect();
        let read = Document::decode_text(&self.encoding(show)?, &show.bytes)?;
        if read != text {
            return Err(Error::NotEditable("its letters cannot be read reliably"));
        }
        let rect = drawn
            .iter()
            .map(|l| l.rect)
            .reduce(|a, b| a.union(&b))
            .ok_or(Error::NotEditable("it is empty"))?;
        Ok(Run {
            glyph: show.first,
            text,
            rect,
            font: self.name(show),
            size: show.size,
        })
    }

    fn show_of(&self, glyph: usize) -> Result<&Show> {
        self.shows
            .iter()
            .find(|s| (s.first..s.first + s.count).contains(&glyph))
            .ok_or(Error::NotEditable(
                "it is part of a drawing that is used as a whole",
            ))
    }

    /// The new text in the font's own codes, if the file's copy of the font can show it.
    fn encode(&self, show: &Show, new: &str) -> Result<Vec<u8>> {
        let encoding = self.encoding(show)?;
        let mut used = HashSet::new();
        for other in self.shows.iter().filter(|s| s.font == show.font) {
            if let Ok(read) = Document::decode_text(&encoding, &other.bytes) {
                used.extend(read.chars());
            }
        }
        // A subset ("ABCDEF+Name") holds only the letters the file already shows.
        let name = self.name(show);
        let subset = name.as_bytes().get(6) == Some(&b'+');
        let mut missing: String = new
            .chars()
            .filter(|&c| {
                let one = c.to_string();
                let bytes = Document::encode_text(&encoding, &one);
                let back = Document::decode_text(&encoding, &bytes).unwrap_or_default();
                back != one || (subset && !used.contains(&c))
            })
            .collect();
        if missing.is_empty() {
            Ok(Document::encode_text(&encoding, new))
        } else {
            let mut seen = HashSet::new();
            missing.retain(|c| seen.insert(c));
            Err(Error::Letters(missing))
        }
    }
}

/// The run of text under `at`.
pub fn run_at(bytes: &[u8], source: &Source, page: usize, at: Point) -> Result<Run> {
    let doc = crate::pdf::load(bytes)?;
    let parsed = parse(&doc, source, page)?;
    let glyph = parsed
        .letters
        .iter()
        .find(|l| l.rect.contains(at))
        .and_then(|l| l.glyph)
        .ok_or(Error::Refused("There is no text here."))?;
    let show = parsed.show_of(glyph)?;
    parsed.checked(show)
}

fn string(bytes: Vec<u8>) -> Object {
    Object::String(bytes, StringFormat::Hexadecimal)
}

/// The commands that take the place of `old`, keeping its effect on the lines after it.
fn replacement(old: &Operation, bytes: Vec<u8>) -> Vec<Operation> {
    let show = Operation::new("Tj", vec![string(bytes)]);
    let spacing = |name: &str, i: usize| Operation::new(name, vec![old.operands[i].clone()]);
    match old.operator.as_str() {
        "'" => vec![Operation::new("T*", vec![]), show],
        "\"" if old.operands.len() == 3 => vec![
            spacing("Tw", 0),
            spacing("Tc", 1),
            Operation::new("T*", vec![]),
            show,
        ],
        _ => vec![show],
    }
}

/// Replaces the run starting at letter `glyph`. With `standard_font` the new text is written in
/// Helvetica or Inter, for when the file's font lacks a letter.
pub fn replace(
    doc: &mut Document,
    source: &Source,
    page: usize,
    glyph: usize,
    new: &str,
    standard_font: bool,
) -> Result<()> {
    let id = page_id(doc, page)?;
    let other = standard_font.then(|| lettering::words(new)).transpose()?;
    let (mut content, op, bytes, font, size) = {
        let parsed = parse(doc, source, page)?;
        let show = parsed.show_of(glyph)?;
        parsed.checked(show)?;
        let bytes = match &other {
            Some(words) => words.bytes(),
            None => parsed.encode(show, new)?,
        };
        let found = (show.op, bytes, show.font.clone(), show.size);
        let (op, bytes, font, size) = found;
        (parsed.content, op, bytes, font, size)
    };
    let mut ops = replacement(&content.operations[op], bytes);
    if let Some(words) = &other {
        let added = lettering::font(doc, words)?;
        let name = add_resource(doc, id, "Font", added.into())?;
        let choose = |name: Vec<u8>| Operation::new("Tf", vec![Object::Name(name), size.into()]);
        ops.insert(ops.len() - 1, choose(name.into_bytes()));
        ops.push(choose(font));
    }
    content.operations.splice(op..=op, ops);
    set_content(doc, id, content.encode()?)
}
