//! Signs a file with a certificate. The signature is added after the file's own bytes, so
//! that everything signed before stays as it was.

use std::time::{SystemTime, UNIX_EPOCH};

use lopdf::{
    Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream, StringFormat, dictionary,
};

use crate::appearance::numbers;
use crate::certificate::Identity;
use crate::geometry::{PageGeometry, Point, Rect};
use crate::lettering;
use crate::pdf::{array_at, dict_at, load, page_id};
use crate::render::Source;
use crate::timestamp::Stamper;
use crate::{Error, Result, cms_build, images, markup};

/// Room for the signature, in bytes.
const ROOM: usize = 16 * 1024;
/// Stands where each number of the signed range is written afterwards.
const HOLE: i64 = 1_000_000_000;

/// The date and time in UTC, as year, month, day, hour, minute and second.
fn now() -> [u64; 6] {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Howard Hinnant's days-to-date method.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    [year, month, day, rest / 3600, rest / 60 % 60, rest % 60]
}

/// The words shown in the signature's box, upright however the page is turned. `room` is
/// the most the box may take; it closes round what it shows.
fn appearance(
    doc: &mut Document,
    g: PageGeometry,
    room: Rect,
    lines: &[String],
    picture: Option<&[u8]>,
    fixed: Option<f32>,
) -> Result<(ObjectId, Rect, f32)> {
    let image = match picture {
        Some(data) => Some(image::load_from_memory(data)?.to_rgba8()),
        None => None,
    };
    let inside = room.width() - 8.0;
    // A picture of a signature takes the upper part.
    let (pw, ph) = image.as_ref().map_or((0.0, 0.0), |i| {
        let (iw, ih) = (i.width() as f32, i.height() as f32);
        let scale = match fixed {
            Some(size) => size * 4.0 / ih,
            None => (inside / iw).min((room.height() / 2.0 - 4.0) / ih),
        };
        (iw * scale, ih * scale)
    });
    let texts = lines
        .iter()
        .map(|line| lettering::words(line).or_else(|_| lettering::words("(signed)")))
        .collect::<Result<Vec<_>>>()?;
    let widest = texts.iter().map(|t| t.width).fold(0.1, f32::max);
    let rows = 1.25 * texts.len() as f32 + 0.3;
    let fitting = ((room.height() - ph - 4.0) / rows)
        .min(inside / widest)
        .max(4.0);
    let size = fixed.unwrap_or(fitting);
    let text_height = size * rows + 4.0;
    let (w, h) = ((widest * size).max(pw) + 8.0, text_height + ph);
    let mut commands = format!(
        "q 0.7 0.15 0.12 RG 1 w 0.5 0.5 {} {} re S Q\n",
        w - 1.0,
        h - 1.0
    );
    for (i, text) in texts.iter().enumerate() {
        let y = text_height - 2.0 - size * 1.25 * (i as f32 + 1.0);
        let (font, text) = (text.font, text.hex());
        commands += &format!("BT /{font} {size} Tf 0 g 4 {y} Td {text} Tj ET\n");
    }
    let origin = g.to_file(Point::new(0.0, 0.0));
    let right = g.to_file(Point::new(1.0, 0.0));
    let down = g.to_file(Point::new(0.0, 1.0));
    let turn = [
        right.0 - origin.0,
        right.1 - origin.1,
        origin.0 - down.0,
        origin.1 - down.1,
        0.0,
        0.0,
    ];
    let mut pictures = Dictionary::new();
    if let Some(image) = image {
        commands += &format!("q {pw} 0 0 {ph} 4 {} cm /Sig Do Q\n", text_height - 2.0);
        pictures.set("Sig", images::add(doc, &image)?);
    }
    let fonts = lettering::fonts(doc, &commands)?;
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "BBox" => numbers(&[0.0, 0.0, w, h]),
        "Matrix" => numbers(&turn),
        "Resources" => dictionary! {
            "Font" => fonts,
            "XObject" => pictures,
        },
    };
    let used = Rect {
        x0: room.x0,
        y0: room.y0,
        x1: room.x0 + w,
        y1: room.y0 + h,
    };
    Ok((
        doc.add_object(Stream::new(dict, commands.into_bytes())),
        used,
        size,
    ))
}

fn signature_dictionary(name: &str, reason: &str, room: usize) -> Dictionary {
    let [y, mo, d, h, mi, s] = now();
    let mut dict = dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached",
        "ByteRange" => vec![0.into(), HOLE.into(), HOLE.into(), HOLE.into()],
        "Contents" => Object::String(vec![0; room], StringFormat::Hexadecimal),
        "Name" => lopdf::text_string(name),
        "M" => Object::string_literal(format!("D:{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z")),
    };
    if !reason.trim().is_empty() {
        dict.set("Reason", lopdf::text_string(reason));
    }
    dict
}

/// Where and why to sign.
pub struct Place {
    pub page: usize,
    pub area: Rect,
    pub reason: String,
    /// The signer's role, or nothing.
    pub role: String,
    /// The local time to show, or nothing for the time in UTC.
    pub time: String,
    /// A picture of a signature to show with the words.
    pub picture: Option<std::sync::Arc<Vec<u8>>>,
    /// The size of the lettering, or nothing to fill `area`.
    pub size: Option<f32>,
    /// Asks a time server to stamp the signature, if one is set.
    pub stamper: Option<Stamper>,
}

impl Place {
    /// The space left in the file for the signature.
    fn room(&self) -> usize {
        ROOM * if self.stamper.is_some() { 3 } else { 1 }
    }
}

/// Adds the signature's objects, with holes for what depends on the finished file.
fn prepare(
    update: &mut IncrementalDocument,
    g: PageGeometry,
    identity: &Identity,
    place: &Place,
) -> Result<()> {
    let prev = update.get_prev_documents();
    let page = page_id(prev, place.page)?;
    let root = prev.trailer.get(b"Root").and_then(Object::as_reference)?;
    let mut form = dict_at(prev, prev.catalog()?, b"AcroForm");
    let mut fields = array_at(prev, &form, b"Fields");
    let mut annots = array_at(prev, prev.get_dictionary(page)?, b"Annots");
    let count = fields.len();
    update.opt_clone_object_to_new_document(root)?;
    update.opt_clone_object_to_new_document(page)?;
    let doc = &mut update.new_document;
    let name = identity.name();
    let [y, mo, d, h, mi, _] = now();
    let time = if place.time.is_empty() {
        format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02} UTC")
    } else {
        place.time.clone()
    };
    let mut lines = vec![format!("Signed by {name}"), time];
    if !place.role.trim().is_empty() {
        lines.insert(1, place.role.clone());
    }
    if !place.reason.trim().is_empty() {
        lines.push(place.reason.clone());
    }
    let picture = place.picture.as_ref().map(|p| p.as_slice());
    let (look, area, size) = appearance(doc, g, place.area, &lines, picture, place.size)?;
    let value = doc.add_object(signature_dictionary(&name, &place.reason, place.room()));
    let widget = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig",
        "T" => Object::string_literal(format!("Signature{}", count + 1)),
        "V" => value, "P" => page, "F" => 132,
        "Rect" => numbers(&g.rect_to_file(area)),
        "AP" => dictionary! { "N" => look },
        markup::SIZE_KEY => Object::Real(size.into()),
    });
    fields.push(widget.into());
    annots.push(widget.into());
    form.set("Fields", fields);
    form.set("SigFlags", 3);
    doc.get_dictionary_mut(root)?.set("AcroForm", form);
    doc.get_dictionary_mut(page)?.set("Annots", annots);
    Ok(())
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Result<usize> {
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|at| at + from)
        .ok_or(Error::Refused(
            "The signature could not be placed in the file.",
        ))
}

/// Writes the signed range and then the signature into the holes left for them.
fn fill(out: &mut [u8], after: usize, identity: &Identity, place: &Place) -> Result<()> {
    let zeros = vec![b'0'; place.room() * 2];
    let start = find(out, &zeros, after)? - 1;
    let end = start + zeros.len() + 2;
    let at = find(out, b"/ByteRange", after)?;
    let open = find(out, b"[", at)?;
    let close = find(out, b"]", open)?;
    let range = format!("0 {start} {end} {}", out.len() - end);
    let room = close - open - 1;
    if range.len() > room {
        return Err(Error::Refused("This file is too large to sign."));
    }
    out[open + 1..close].copy_from_slice(format!("{range:<room$}").as_bytes());
    let mut content = out[..start].to_vec();
    content.extend_from_slice(&out[end..]);
    let signature = cms_build::detached(identity, &content, place.stamper.as_ref())?;
    if signature.len() > place.room() {
        return Err(Error::Refused("The certificate chain is too long to fit."));
    }
    let digits: String = signature.iter().map(|b| format!("{b:02X}")).collect();
    out[start + 1..start + 1 + digits.len()].copy_from_slice(digits.as_bytes());
    Ok(())
}

/// The file's bytes with a signature by `identity` added.
pub fn sign(bytes: &[u8], identity: &Identity, place: &Place) -> Result<Vec<u8>> {
    let doc = load(bytes)?;
    let g = Source::new(std::sync::Arc::new(bytes.to_vec()))?.geometry(place.page)?;
    let mut update = IncrementalDocument::create_from(bytes.to_vec(), doc);
    prepare(&mut update, g, identity, place)?;
    let mut out = Vec::new();
    update.save_to(&mut out)?;
    fill(&mut out, bytes.len(), identity, place)?;
    Ok(out)
}
