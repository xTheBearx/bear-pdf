//! A file made from pictures, and the pictures taken out of a file.

use std::collections::HashSet;
use std::io::Cursor;

use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};
use lopdf::{Document, Object, ObjectId, Stream, dictionary};

use crate::pdf::{array_at, dict_at, inherited, load, resolve, save};
use crate::{Error, Result, images};

/// The dots to the inch a picture is taken to have.
const DOTS: f32 = 150.0;
/// The largest side a page may have, in points.
const LARGEST: f32 = 14400.0;
/// How deep drawings within drawings are followed.
const DEPTH: usize = 8;

/// A file with one page for each picture, sized to it.
pub fn to_pdf(pictures: &[Vec<u8>]) -> Result<Vec<u8>> {
    if pictures.is_empty() {
        return Err(Error::Refused("Choose at least one picture."));
    }
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for data in pictures {
        let picture = image::load_from_memory(data)?.to_rgba8();
        let (w, h) = picture.dimensions();
        let (w, h) = (w as f32 * 72.0 / DOTS, h as f32 * 72.0 / DOTS);
        let fit = (LARGEST / w.max(h)).min(1.0);
        let (w, h) = (w * fit, h * fit);
        let object = images::add(&mut doc, &picture)?;
        let content = format!("q {w} 0 0 {h} 0 0 cm /Picture Do Q").into_bytes();
        let content = doc.add_object(Stream::new(dictionary! {}, content));
        let resources = dictionary! { "XObject" => dictionary! { "Picture" => object } };
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => root, "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), w.into(), h.into()],
            "Resources" => resources,
        });
        kids.push(page.into());
    }
    let count = kids.len() as i64;
    let tree = dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count };
    doc.objects.insert(root, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);
    save(doc)
}

/// The pictures of a file as whole picture files, with their kind, and how many there were
/// that are stored in a way that is not taken out.
pub struct Taken {
    pub pictures: Vec<(Vec<u8>, &'static str)>,
    pub left: usize,
}

/// The filters a picture's data is packed with.
fn filters(doc: &Document, stream: &Stream) -> Vec<Vec<u8>> {
    match stream.dict.get(b"Filter").map(|o| resolve(doc, o)) {
        Ok(Object::Name(name)) => vec![name.clone()],
        Ok(Object::Array(list)) => list
            .iter()
            .filter_map(|o| resolve(doc, o).as_name().ok().map(<[u8]>::to_vec))
            .collect(),
        _ => Vec::new(),
    }
}

/// How many parts each dot of a picture has: 1 for grey, 3 for colour.
fn parts(doc: &Document, stream: &Stream) -> Option<usize> {
    let space = resolve(doc, stream.dict.get(b"ColorSpace").ok()?);
    match space {
        Object::Name(name) if name == b"DeviceGray" => Some(1),
        Object::Name(name) if name == b"DeviceRGB" => Some(3),
        Object::Array(list) if list.first()?.as_name().ok()? == b"ICCBased" => {
            let profile = resolve(doc, list.get(1)?).as_stream().ok()?;
            let n = profile.dict.get(b"N").and_then(Object::as_i64).ok()?;
            (n == 1 || n == 3).then_some(n as usize)
        }
        _ => None,
    }
}

fn number(doc: &Document, stream: &Stream, key: &[u8]) -> Option<u32> {
    let value = resolve(doc, stream.dict.get(key).ok()?).as_i64().ok()?;
    u32::try_from(value).ok()
}

/// A picture stored as plain dots, made into a PNG.
fn plain(doc: &Document, stream: &Stream) -> Option<Vec<u8>> {
    if number(doc, stream, b"BitsPerComponent")? != 8 || stream.dict.has(b"Decode") {
        return None;
    }
    let (w, h) = (
        number(doc, stream, b"Width")?,
        number(doc, stream, b"Height")?,
    );
    let parts = parts(doc, stream)?;
    let data = if stream.dict.has(b"Filter") {
        stream.decompressed_content().ok()?
    } else {
        stream.content.clone()
    };
    let length = (w as usize).checked_mul(h as usize)?.checked_mul(parts)?;
    let data = data.get(..length)?.to_vec();
    let picture = if parts == 1 {
        DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, data)?)
    } else {
        DynamicImage::ImageRgb8(RgbImage::from_raw(w, h, data)?)
    };
    let mut out = Cursor::new(Vec::new());
    picture.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn take(doc: &Document, stream: &Stream) -> Option<(Vec<u8>, &'static str)> {
    match filters(doc, stream).as_slice() {
        // A JPEG is stored as the file it is.
        [one] if one == b"DCTDecode" => Some((stream.content.clone(), "jpg")),
        [] => plain(doc, stream).map(|png| (png, "png")),
        [one] if one == b"FlateDecode" => plain(doc, stream).map(|png| (png, "png")),
        _ => None,
    }
}

/// The pictures drawn by `resources`, and by the drawings in them, each once.
fn walk(
    doc: &Document,
    resources: &lopdf::Dictionary,
    depth: usize,
    seen: &mut HashSet<ObjectId>,
    found: &mut Taken,
) {
    for (_, value) in dict_at(doc, resources, b"XObject").iter() {
        let Ok(id) = value.as_reference() else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        let Ok(stream) = doc.get_object(id).and_then(Object::as_stream) else {
            continue;
        };
        match stream.dict.get(b"Subtype").and_then(Object::as_name) {
            Ok(b"Image") => match take(doc, stream) {
                Some(picture) => found.pictures.push(picture),
                None => found.left += 1,
            },
            Ok(b"Form") if depth < DEPTH => {
                let inner = dict_at(doc, &stream.dict, b"Resources");
                walk(doc, &inner, depth + 1, seen, found);
            }
            _ => {}
        }
    }
}

/// Every picture the pages show.
pub fn take_out(bytes: &[u8]) -> Result<Taken> {
    let doc = load(bytes)?;
    let mut seen = HashSet::new();
    let mut found = Taken {
        pictures: Vec::new(),
        left: 0,
    };
    for page in doc.get_pages().into_values() {
        let resources = inherited(&doc, page, b"Resources");
        if let Some(resources) = resources.and_then(|o| resolve(&doc, &o).as_dict().ok().cloned()) {
            walk(&doc, &resources, 0, &mut seen, &mut found);
        }
        // Stamps and placed pictures are marks with drawings of their own.
        for mark in array_at(&doc, doc.get_dictionary(page)?, b"Annots") {
            let Ok(mark) = resolve(&doc, &mark).as_dict() else {
                continue;
            };
            let looks = dict_at(&doc, mark, b"AP");
            if let Ok(look) = looks.get(b"N").map(|o| resolve(&doc, o))
                && let Ok(look) = look.as_stream()
            {
                let inner = dict_at(&doc, &look.dict, b"Resources");
                walk(&doc, &inner, 1, &mut seen, &mut found);
            }
        }
    }
    Ok(found)
}
