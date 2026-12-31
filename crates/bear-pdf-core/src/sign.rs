//! Signs a file with a certificate. The signature is added after the file's own bytes, so
//! that everything signed before stays as it was.

use std::time::{SystemTime, UNIX_EPOCH};

use lopdf::{
    Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream, StringFormat, dictionary,
};

use crate::appearance::{helvetica, hex, numbers, win_ansi};
use crate::certificate::Identity;
use crate::geometry::{PageGeometry, Point, Rect};
use crate::pdf::{array_at, dict_at, load, page_id};
use crate::render::Source;
use crate::{Error, Result, cms_build};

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

/// The words shown in the signature's box, upright however the page is turned.
fn appearance(
    doc: &mut Document,
    g: PageGeometry,
    area: Rect,
    lines: &[String],
) -> Result<ObjectId> {
    let (w, h) = (area.width(), area.height());
    let size = (h / (lines.len() as f32 * 1.3))
        .min(w / 16.0)
        .clamp(4.0, 14.0);
    let mut commands = format!(
        "q 0.7 0.15 0.12 RG 1 w 0.5 0.5 {} {} re S Q\n",
        w - 1.0,
        h - 1.0
    );
    for (i, line) in lines.iter().enumerate() {
        let y = h - size * 1.25 * (i as f32 + 1.0);
        let text = hex(&win_ansi(line).unwrap_or_else(|_| b"(signed)".to_vec()));
        commands += &format!("BT /Helv {size} Tf 0 g 4 {y} Td {text} Tj ET\n");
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
    let font = helvetica(doc);
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "BBox" => numbers(&[0.0, 0.0, w, h]),
        "Matrix" => numbers(&turn),
        "Resources" => dictionary! { "Font" => dictionary! { "Helv" => font } },
    };
    Ok(doc.add_object(Stream::new(dict, commands.into_bytes())))
}

fn signature_dictionary(name: &str, reason: &str) -> Dictionary {
    let [y, mo, d, h, mi, s] = now();
    let mut dict = dictionary! {
        "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached",
        "ByteRange" => vec![0.into(), HOLE.into(), HOLE.into(), HOLE.into()],
        "Contents" => Object::String(vec![0; ROOM], StringFormat::Hexadecimal),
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
    let mut lines = vec![
        format!("Signed by {name}"),
        format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02} UTC"),
    ];
    if !place.reason.trim().is_empty() {
        lines.push(place.reason.clone());
    }
    let look = appearance(doc, g, place.area, &lines)?;
    let value = doc.add_object(signature_dictionary(&name, &place.reason));
    let widget = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig",
        "T" => Object::string_literal(format!("Signature{}", count + 1)),
        "V" => value, "P" => page, "F" => 132,
        "Rect" => numbers(&g.rect_to_file(place.area)),
        "AP" => dictionary! { "N" => look },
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
fn fill(out: &mut [u8], after: usize, identity: &Identity) -> Result<()> {
    let zeros = vec![b'0'; ROOM * 2];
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
    let signature = cms_build::detached(identity, &content)?;
    if signature.len() > ROOM {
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
    fill(&mut out, bytes.len(), identity)?;
    Ok(out)
}
