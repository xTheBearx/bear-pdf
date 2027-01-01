//! Exercise scanned pages through the same mobile commands as the native hosts.

use std::fmt::Write;

use base64::prelude::*;
use lopdf::{Document, Object, Stream, dictionary};
use serde_json::json;

use super::Session;
use Layout::{Clockwise, Original};

// Lossless red and blue bands, made with ImageMagick and OpenJPEG 2.5.3.
// magick -size 32x32 xc:red xc:blue +append -depth 8 -quality 100 \
//   -define jp2:number-resolutions=3 jp2:- | base64
pub(super) fn jp2() -> Vec<u8> {
    let data = concat!(
        "AAAADGpQICANCocKAAAAFGZ0eXBqcDIgAAAAAGpwMiAAAAAtanAyaAAAABZpaGRy",
        "AAAAIAAAAEAAAwcHAAAAAAAPY29scgEAAAAAABAAAAFFanAyY/9P/1EALwAAAAAA",
        "QAAAACAAAAAAAAAAAAAAAEAAAAAgAAAAAAAAAAAAAwcBAQcBAQcBAf9SAAwAAAAB",
        "AQIEBAAB/1wACkBASEhQSEhQ/2QAJQABQ3JlYXRlZCBieSBPcGVuSlBFRyB2ZXJz",
        "aW9uIDIuNS4z/5AACgAAAAAAxwAB/5PPtDwRUFSup3VP8AAAAAAwkJf/GZhA4Cmw",
        "/CVKmbpgGEQVhlAa3IZx7UKAITGF9e73vX5sK2C3gVvp7J2PH8PvePsfyTg7Hj//",
        "GcA2niww+QMSpFxNnhIS+umUI+5V1kg+qAZ8wJSAAgTh/0sAYLulZAI/8sAiFOIW",
        "/1K1X7qMihzs64DPwEA18j2wXMDmIru7JgBIPsUXz8AoNp4/sFywPbG+94DH2g4A",
        "XvrFMS7/f8/AGF+mxz/vt//Z",
    );
    BASE64_STANDARD.decode(data).unwrap()
}

// Hand-built embedded JBIG2 segments (ITU-T T.88). Both regions use the
// same MMR strip. Confirmed the output colors with MuPDF and Poppler.
// magick -size 32x32 xc:black xc:white +append -type bilevel group4:-
pub(super) const GENERIC: &[u8] = &[
    // Page information, 64 by 32.
    0, 0, 0, 1, 48, 0, 1, 0, 0, 0, 19, 0, 0, 0, 64, 0, 0, 0, 32,
    // Default resolution, lossless, no striping.
    0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0,
    // Lossless generic region, covering the whole page at the origin.
    0, 0, 0, 2, 39, 0, 1, 0, 0, 0, 32, 0, 0, 0, 64, 0, 0, 0, 32,
    // Origin at (0,0), OR with background, MMR encoding.
    0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
    // MMR data with a white band on the left and black on the right.
    35, 96, 213, 255, 255, 255, 255, 255, 255, 255, 248, 0, 128, 8,
];

// Global segment 0 contains two single-pixel patterns, black then white.
// magick -size 1x1 xc:white xc:black +append -type bilevel group4:-
pub(super) const GLOBALS: &[u8] = &[
    0, 0, 0, 0, 16, 1, 0, 0, 0, 0, 12, 1, 1, 1, 0, 0, 0, 1, 9, 64, 4, 0, 64,
];

pub(super) const HALFTONE: &[u8] = &[
    // Page information, 64 by 32.
    0, 0, 0, 1, 48, 0, 1, 0, 0, 0, 19, 0, 0, 0, 64, 0, 0, 0, 32,
    // Default resolution, lossless, no striping.
    0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0,
    // Lossless halftone region referring to segment 0, MMR encoding.
    0, 0, 0, 2, 23, 32, 0, 1, 0, 0, 0, 52, 0, 0, 0, 64, 0, 0, 0, 32,
    // Origin at (0,0), OR with background, MMR encoding.
    0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
    // 64 by 32 grid. The two global patterns reverse the band colors.
    0, 0, 0, 64, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0,
    // Black band on the left, white on the right.
    35, 96, 213, 255, 255, 255, 255, 255, 255, 255, 248, 0, 128, 8,
];

type Bands = [[u8; 3]; 2];

const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
const RED_BLUE: Bands = [[255, 0, 0], [0, 0, 255]];

fn scan(filter: &str, bytes: Vec<u8>) -> Stream {
    let dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Filter" => filter,
        "Width" => 64, "Height" => 32,
    };
    Stream::new(dict, bytes)
}

fn monochrome(filter: &str, data: &[u8]) -> Stream {
    let mut image = scan(filter, data.to_vec());
    image.dict.set("BitsPerComponent", 1);
    image.dict.set("ColorSpace", "DeviceGray");
    image
}

fn pdf(mut doc: Document, image: &Stream) -> Vec<u8> {
    let pages = doc.new_object_id();
    let id = doc.add_object(image.clone());
    let paint = b"q 64 0 0 32 0 0 cm /Scan Do Q".to_vec();
    let content = doc.add_object(Stream::new(dictionary! {}, paint));
    let images = dictionary! { "Scan" => id };
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "MediaBox" => vec![0.into(), 0.into(), 64.into(), 32.into()],
        "Resources" => dictionary! { "XObject" => images },
    });
    let tree = dictionary! {
        "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
    };
    doc.set_object(pages, tree);
    let root = dictionary! { "Type" => "Catalog", "Pages" => pages };
    let catalog = doc.add_object(root);
    doc.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn check_export(bytes: &[u8], original: &Stream) {
    let doc = bear_pdf_core::load_mobile(bytes).unwrap();
    let image = doc
        .objects
        .values()
        .filter_map(|obj| obj.as_stream().ok())
        .find(|s| s.dict.has(b"Width"))
        .unwrap();
    assert_eq!(image.filters().unwrap(), original.filters().unwrap());
    assert_eq!(image.content, original.content);
}

const THUMB: u32 = 180;
const FULL: u32 = 384;

enum Layout {
    Original,
    Clockwise,
}

fn render(session: &mut Session, bands: Bands, layout: Layout, width: u32) {
    let preview = width == THUMB;
    let request = json!({
        "op": "render", "page": 0, "width": width, "preview": preview,
    });
    let page = session.request(&request).unwrap();
    let url = page["image"].as_str().unwrap();
    let data = url.strip_prefix("data:image/png;base64,").unwrap();
    let png = BASE64_STANDARD.decode(data).unwrap();
    let pixels = image::load_from_memory(&png).unwrap().into_rgb8();
    // Sample the center of each band, away from the resampled edges.
    let (height, positions) = match layout {
        Original => (width / 2, [(1, 2), (3, 2)]),
        Clockwise => (width * 2, [(2, 1), (2, 3)]),
    };
    assert_eq!(pixels.dimensions(), (width, height));
    for ((x, y), expected) in positions.into_iter().zip(bands) {
        assert_eq!(pixels.get_pixel(width * x / 4, height * y / 4).0, expected);
    }
}

fn open(bytes: Vec<u8>) -> Session {
    let mut session = Session::default();
    let state = session.open(bytes, "Scan.pdf").unwrap();
    assert_eq!(state["pages"], 1);
    assert_eq!(state["dirty"], false);
    session
}

fn round_trip(doc: Document, image: Stream, bands: Bands) {
    let bytes = pdf(doc, &image);
    let mut session = open(bytes.clone());
    render(&mut session, bands, Original, FULL);
    render(&mut session, bands, Original, THUMB);
    assert_eq!(session.bytes().unwrap(), bytes);
    let rotate = json!({"op":"rotate", "turns":1});
    assert_eq!(session.request(&rotate).unwrap()["dirty"], true);
    render(&mut session, bands, Clockwise, FULL);
    let undone = session.request(&json!({"op":"undo"})).unwrap();
    assert_eq!(undone["dirty"], false);
    assert_eq!(session.bytes().unwrap(), bytes);
    render(&mut session, bands, Original, THUMB);
    session.request(&json!({"op":"redo"})).unwrap();
    render(&mut session, bands, Clockwise, THUMB);
    let copy = session.preparing_save().unwrap().to_vec();
    let saved = session.request(&json!({"op":"saved"})).unwrap();
    assert_eq!(saved["dirty"], false);
    check_export(&copy, &image);
    let mut reopened = open(copy);
    render(&mut reopened, bands, Clockwise, FULL);
    render(&mut reopened, bands, Clockwise, THUMB);
}

#[test]
fn jp2_uses_the_embedded_color_space_and_depth() {
    round_trip(
        Document::with_version("1.7"),
        scan("JPXDecode", jp2()),
        RED_BLUE,
    );
}

fn rgb(bytes: Vec<u8>) -> Stream {
    let mut image = scan("JPXDecode", bytes);
    image.dict.set("ColorSpace", "DeviceRGB");
    image.dict.set("BitsPerComponent", 8);
    image
}

#[test]
fn jp2_with_explicit_rgb_preserves_colors_and_compression() {
    round_trip(Document::with_version("1.7"), rgb(jp2()), RED_BLUE);
}

#[test]
fn jpeg2000_codestream_uses_the_pdf_color_space() {
    // This sample's final JP2 box is contiguous codestream data.
    let boxed = jp2();
    let offset = boxed.windows(4).position(|tag| tag == b"jp2c").unwrap();
    let raw = boxed[offset + 4..].to_vec();
    assert!(raw.starts_with(&[0xff, 0x4f]));
    round_trip(Document::with_version("1.7"), rgb(raw), RED_BLUE);
}

#[test]
fn jbig2_generic_region_renders_white_then_black() {
    let image = monochrome("JBIG2Decode", GENERIC);
    round_trip(Document::with_version("1.7"), image, [WHITE, BLACK]);
}

#[test]
fn jbig2_halftone_uses_the_shared_global_dictionary() {
    let mut doc = Document::with_version("1.7");
    let id = doc.add_object(Stream::new(dictionary! {}, GLOBALS.to_vec()));
    let mut image = monochrome("JBIG2Decode", HALFTONE);
    image
        .dict
        .set("DecodeParms", dictionary! { "JBIG2Globals" => id });
    round_trip(doc, image, [BLACK, WHITE]);
}

fn wrapped_jbig2() -> (Document, Stream) {
    let mut doc = Document::with_version("1.7");
    let id = doc.add_object(Stream::new(dictionary! {}, GLOBALS.to_vec()));
    let params = doc.add_object(dictionary! { "JBIG2Globals" => id });
    let mut data = String::new();
    for byte in HALFTONE {
        write!(&mut data, "{byte:02X}").unwrap();
    }
    data.push('>');
    let mut image = monochrome("JBIG2Decode", data.as_bytes());
    let filters = vec![Object::from("ASCIIHexDecode"), "JBIG2Decode".into()];
    image.dict.set("Filter", filters);
    image
        .dict
        .set("DecodeParms", vec![Object::Null, params.into()]);
    (doc, image)
}

#[test]
fn wrapped_jbig2_uses_the_parameters_of_the_second_filter() {
    let (doc, image) = wrapped_jbig2();
    round_trip(doc, image, [BLACK, WHITE]);
}

fn fax(k: i32, encoded: &[u8]) {
    let mut image = monochrome("CCITTFaxDecode", encoded);
    image.dict.set("Width", 8);
    image.dict.set("Height", 1);
    let params = dictionary! {
        "K" => k, "Columns" => 8, "Rows" => 1, "EndOfBlock" => false,
    };
    image.dict.set("DecodeParms", params);
    round_trip(Document::with_version("1.7"), image, [BLACK, BLACK]);
}

#[test]
fn ccitt_group_3_black_row() {
    // White run of zero followed by eight black pixels.
    fax(0, &[0x35, 0x14]);
}

#[test]
fn ccitt_group_4_black_row() {
    // Horizontal mode, the same two runs, then byte padding.
    fax(-1, &[0x26, 0xa2, 0x80]);
}

fn reject_wrong_dimensions(doc: Document, mut image: Stream) {
    let scan = monochrome("JBIG2Decode", GENERIC);
    let original = pdf(Document::with_version("1.7"), &scan);
    let mut session = open(original.clone());
    let rotate = json!({"op":"rotate", "turns":1});
    let undo = json!({"op":"undo"});
    session.request(&rotate).unwrap();
    let first = session.bytes().unwrap().to_vec();
    session.request(&rotate).unwrap();
    let second = session.bytes().unwrap().to_vec();
    let before = session.request(&undo).unwrap();
    assert_eq!(before["dirty"], true);
    assert_eq!(before["undo"], true);
    assert_eq!(before["redo"], true);

    // Leave the ordinary 64 by 32 scan intact. Only the PDF height is off.
    image.dict.set("Height", 33);
    assert!(session.open(pdf(doc, &image), "Other.pdf").is_err());
    let after = session.request(&json!({"op":"state"})).unwrap();
    assert_eq!(after, before);
    assert_eq!(session.bytes().unwrap(), first);
    render(&mut session, [WHITE, BLACK], Clockwise, THUMB);
    session.request(&json!({"op":"redo"})).unwrap();
    assert_eq!(session.bytes().unwrap(), second);
    session.request(&undo).unwrap();
    session.request(&undo).unwrap();
    assert_eq!(session.bytes().unwrap(), original);
}

#[test]
fn inconsistent_jp2_height_keeps_the_edited_file_and_history() {
    reject_wrong_dimensions(Document::with_version("1.7"), rgb(jp2()));
}

#[test]
fn inconsistent_wrapped_jbig2_height_keeps_the_edited_file_and_history() {
    let (doc, image) = wrapped_jbig2();
    reject_wrong_dimensions(doc, image);
}

#[test]
fn ascii_flate_jpeg2000_preserves_the_entire_chain() {
    use std::io::Write as _;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&jp2()).unwrap();
    let mut data = String::new();
    for byte in encoder.finish().unwrap() {
        write!(&mut data, "{byte:02x}").unwrap();
    }
    data.push('>');
    let mut image = rgb(data.into_bytes());
    let filters = vec![
        Object::from("ASCIIHexDecode"),
        "FlateDecode".into(),
        "JPXDecode".into(),
    ];
    image.dict.set("Filter", filters);
    round_trip(Document::with_version("1.7"), image, RED_BLUE);
}

pub(super) fn compressed(plain: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut bytes = Vec::new();
    {
        let mut encoder = brotli::CompressorWriter::new(&mut bytes, 4096, 4, 20);
        encoder.write_all(plain).unwrap();
    }
    bytes
}

#[test]
fn brotli_with_row_prediction_round_trips_a_color_scan() {
    let mut row = vec![0];
    row.extend([255, 0, 0].repeat(32));
    row.extend([0, 0, 255].repeat(32));
    let mut image = scan("BrotliDecode", compressed(&row.repeat(32)));
    image.dict.set("ColorSpace", "DeviceRGB");
    image.dict.set("BitsPerComponent", 8);
    let options = dictionary! {"Predictor"=>15,"Columns"=>64,"Colors"=>3};
    image.dict.set("DecodeParms", options);
    round_trip(Document::with_version("2.0"), image, RED_BLUE);
}

// Pillow, Image.new("RGB", (4096, 2048), "red"), lossless JPEG 2000.
// The full RGB buffer is 24 MiB. Only the reduced view fits a stream.
pub(crate) fn large_scan() -> (Vec<u8>, Vec<u8>) {
    let data = concat!(
        "AAAADGpQICANCocKAAAAFGZ0eXBqcDIgAAAAAGpwMiAAAAAtanAyaAAAABZpaGRy",
        "AAAIAAAAEAAAAwcHAAAAAAAPY29scgEAAAAAABAAAADwanAyY/9P/1EALwAAAAAQ",
        "AAAACAAAAAAAAAAAAAAAEAAAAAgAAAAAAAAAAAAAAwcBAQcBAQcBAf9SAAwAAAAB",
        "AAUEBAAB/1wAE0BASEhQSEhQSEhQSEhQSEhQ/2QAJQABQ3JlYXRlZCBieSBPcGVu",
        "SlBFRyB2ZXJzaW9uIDIuNS40/5AACgAAAAAAaQAB/5Pn7Qn9oSAUAFyv/3++g4AU",
        "AFyv/3++g4Dv4BX8AoARUFSv/3/piWB/EVBUr/9/6Ylgf+/gFfwCgBFQVK//f+mJ",
        "YH8RUFSv/3/piWB/gICAgICAgICAgICAgICA/9k=",
    );
    let bytes = BASE64_STANDARD.decode(data).unwrap();
    let mut image = rgb(bytes.clone());
    image.dict.set("Width", 4096);
    image.dict.set("Height", 2048);
    (pdf(Document::with_version("1.7"), &image), bytes)
}
