//! Words as they go into a drawing. Western European text uses the standard Helvetica, which
//! every reader has; other scripts use Inter, which is then kept in the file.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use lopdf::{Document, Object, ObjectId, Stream, StringFormat, dictionary};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::appearance::{helvetica, hex, text_width, win_ansi};
use crate::{Error, Result};

const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
/// Marks the font this program put in a file, so that it is put there once.
const MARK: &[u8] = b"BearFont";

/// Text ready to be written with one of the two fonts.
pub struct Words {
    /// The name the drawing calls the font by: `Helv` or `Uni`.
    pub font: &'static str,
    bytes: Vec<u8>,
    /// How wide it is at size 1.
    pub width: f32,
}

impl Words {
    /// The codes of the text's letters in its font.
    pub fn bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// The text as a string of a drawing command.
    pub fn hex(&self) -> String {
        hex(&self.bytes)
    }

    pub fn wide(&self) -> bool {
        self.font == "Uni"
    }
}

fn face() -> Result<FontRef<'static>> {
    FontRef::new(INTER).map_err(|_| Error::Refused("The built-in font cannot be read."))
}

/// Inter's glyph numbers for the text, or the characters it has none for.
fn inter(text: &str) -> Result<Words> {
    let face = face()?;
    let glyphs = face.charmap();
    let widths = face.glyph_metrics(Size::new(1.0), LocationRef::default());
    let mut bytes = Vec::with_capacity(text.len() * 2);
    let (mut width, mut missing) = (0.0, String::new());
    for c in text.chars() {
        let glyph = glyphs.map(c).and_then(|g| u16::try_from(g.to_u32()).ok());
        match glyph {
            Some(glyph) => {
                bytes.extend(glyph.to_be_bytes());
                width += widths.advance_width(GlyphId::from(glyph)).unwrap_or(0.5);
            }
            None => missing.push(c),
        }
    }
    if !missing.is_empty() {
        return Err(Error::Letters(missing));
    }
    Ok(Words {
        font: "Uni",
        bytes,
        width,
    })
}

pub fn words(text: &str) -> Result<Words> {
    match win_ansi(text) {
        Ok(bytes) => Ok(Words {
            font: "Helv",
            width: text_width(&bytes),
            bytes,
        }),
        Err(_) => inter(text),
    }
}

/// Whether the text can be written at all.
pub fn writable(text: &str) -> bool {
    words(text).is_ok()
}

fn packed(data: &[u8]) -> Result<Stream> {
    let mut pack = ZlibEncoder::new(Vec::new(), Compression::default());
    pack.write_all(data)?;
    let dict = dictionary! { "Filter" => "FlateDecode" };
    Ok(Stream::new(dict, pack.finish()?))
}

/// The table that lets a reader turn glyph numbers back into text.
fn to_unicode(pairs: &[(u16, u32)]) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
         /CMapName /BearInter def /CMapType 2 def\n\
         1 begincodespacerange <0000> <FFFF> endcodespacerange\n",
    );
    for block in pairs.chunks(100) {
        out += &format!("{} beginbfchar\n", block.len());
        for &(glyph, code) in block {
            let mut units = [0u16; 2];
            let Some(c) = char::from_u32(code) else {
                continue;
            };
            let text: String = c
                .encode_utf16(&mut units)
                .iter()
                .map(|u| format!("{u:04X}"))
                .collect();
            out += &format!("<{glyph:04X}> <{text}>\n");
        }
        out += "endbfchar\n";
    }
    out + "endcmap CMapName currentdict /CMap defineresource pop end end\n"
}

fn descriptor(doc: &mut Document, face: &FontRef) -> Result<ObjectId> {
    let m = face.metrics(Size::new(1000.0), LocationRef::default());
    let b = m.bounds.unwrap_or_default();
    let mut file = packed(INTER)?;
    file.dict.set("Length1", INTER.len() as i64);
    let file = doc.add_object(file);
    let whole = |v: f32| Object::Integer(v.round() as i64);
    Ok(doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "Inter-Regular", "Flags" => 32,
        "FontBBox" => vec![whole(b.x_min), whole(b.y_min), whole(b.x_max), whole(b.y_max)],
        "ItalicAngle" => 0, "Ascent" => whole(m.ascent), "Descent" => whole(m.descent),
        "CapHeight" => whole(m.cap_height.unwrap_or(m.ascent)), "StemV" => 80,
        "FontFile2" => file,
    }))
}

/// Inter as a font of the file, made on first use.
fn embedded(doc: &mut Document) -> Result<ObjectId> {
    let held = doc.objects.iter().find(|(_, o)| {
        o.as_dict()
            .is_ok_and(|d| d.has(MARK) && d.has(b"DescendantFonts"))
    });
    if let Some((&id, _)) = held {
        return Ok(id);
    }
    let face = face()?;
    let mut pairs: Vec<(u16, u32)> = face
        .charmap()
        .mappings()
        .filter_map(|(code, glyph)| Some((u16::try_from(glyph.to_u32()).ok()?, code)))
        .collect();
    pairs.sort_unstable();
    pairs.dedup_by_key(|p| p.0);
    let widths = face.glyph_metrics(Size::new(1000.0), LocationRef::default());
    let each: Vec<Object> = pairs
        .iter()
        .flat_map(|&(glyph, _)| {
            let wide = widths.advance_width(GlyphId::from(glyph)).unwrap_or(500.0);
            let wide = Object::Integer(wide.round() as i64);
            [Object::Integer(glyph.into()), vec![wide].into()]
        })
        .collect();
    let describe = descriptor(doc, &face)?;
    let ordering = |s: &str| Object::String(s.into(), StringFormat::Literal);
    let glyphs = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "Inter-Regular",
        "CIDSystemInfo" => dictionary! {
            "Registry" => ordering("Adobe"), "Ordering" => ordering("Identity"), "Supplement" => 0,
        },
        "FontDescriptor" => describe, "W" => each, "CIDToGIDMap" => "Identity",
    });
    let map = doc.add_object(packed(to_unicode(&pairs).as_bytes())?);
    let mut font = dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "Inter-Regular",
        "Encoding" => "Identity-H", "DescendantFonts" => vec![glyphs.into()],
        "ToUnicode" => map,
    };
    font.set("BearFont", true);
    Ok(doc.add_object(font))
}

/// The font `words` are to be written with.
pub fn font(doc: &mut Document, words: &Words) -> Result<ObjectId> {
    if words.wide() {
        embedded(doc)
    } else {
        Ok(helvetica(doc))
    }
}

/// The font resources of a drawing made of `commands`.
pub fn fonts(doc: &mut Document, commands: &str) -> Result<lopdf::Dictionary> {
    let mut fonts = dictionary! { "Helv" => helvetica(doc) };
    if commands.contains("/Uni ") {
        fonts.set("Uni", embedded(doc)?);
    }
    Ok(fonts)
}
