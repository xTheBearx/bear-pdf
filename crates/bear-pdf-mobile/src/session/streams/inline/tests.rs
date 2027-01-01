//! Exercise the same display-copy preparation used before rendering.

use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};
use lopdf::dictionary;

use super::super::{prepare, prepare_with};
use super::*;

const RGB: &[u8] = b"q BI /W 1 /H 1 /BPC 8 /CS /RGB ID abc EI Q";
const PHOTO: &[u8] = b"BI /W 1 /H 1 /BPC 8 /CS /G /F /JPXDecode ID x EI";

fn content(data: &[u8]) -> Stream {
    Stream::new(dictionary! {}, data.to_vec())
}

fn page(data: &[u8]) -> Document {
    let mut doc = Document::new();
    let id = doc.add_object(content(data));
    doc.add_object(dictionary! {"Type" => "Page", "Contents" => id});
    doc
}

#[test]
fn page_charges_the_surface_in_addition_to_the_program() {
    prepare_with(&mut page(RGB), RGB.len(), RGB.len() + 4).unwrap();
    assert_eq!(
        prepare_with(&mut page(RGB), RGB.len(), RGB.len() + 3).unwrap_err(),
        TOO_LARGE
    );
    let mask = b"BI /Width 9 /Height 2 /ImageMask true ID abcd EI";
    prepare(&mut page(mask)).unwrap();
}

#[test]
fn names_in_text_and_comments_are_not_image_operators() {
    let text = b"BT (BI /F /JPXDecode ID xx EI) Tj ET % BI /W 99999\nQ";
    prepare(&mut page(text)).unwrap();
}

#[test]
fn dimensions_and_packed_row_lengths_must_agree() {
    for data in [
        &b"BI /W 4096 /H 4096 /IM true ID x EI"[..],
        b"BI /W 16385 /H 1 /IM true ID x EI",
        b"BI /W 1 /Width 1 /H 1 /IM true ID x EI",
        b"BI /W 1 /H 1 /IM true /BPC 8 ID x EI",
        b"BI /W 9 /H 2 /IM true ID ab EI",
        b"BI /W 1 /H 1 /BPC 8 /CS /RGB ID ab EI",
        b"BI /W 1 /H 1 /BPC 8 /CS /RGB ID abcd EI",
        b"BI /W 1 /H 1 /BPC 8 /CS /Unknown ID a EI",
    ] {
        assert!(prepare(&mut page(data)).is_err(), "{data:?}");
    }
}

#[test]
fn ascii_and_run_length_are_checked_to_the_end_marker() {
    for suffix in [
        &b"/AHx ID 61626364> EI"[..],
        b"/ASCII85Decode ID z~> EI",
        b"/RL ID \xfd\x7f\x80 EI",
        b"/RunLengthDecode ID \x03abcd\x80 EI",
    ] {
        let data = [b"BI /W 4 /H 1 /BPC 8 /CS /G /F ", suffix].concat();
        prepare(&mut page(&data)).unwrap();
    }
    for suffix in [
        &b"/AHx ID 61626364 EI"[..],
        b"/A85 ID zz~> EI",
        b"/RL ID \xfd\x7f EI",
        b"/RL ID \xfd\x7f\x80x EI",
        b"/RL ID \xfc\x7f\x80 EI",
    ] {
        let data = [b"BI /W 4 /H 1 /BPC 8 /CS /G /F ", suffix].concat();
        assert!(prepare(&mut page(&data)).is_err(), "{suffix:?}");
    }
}

#[test]
fn flate_samples_must_fit_exactly_and_have_a_complete_checksum() {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(b"four").unwrap();
    let payload = encoder.finish().unwrap();
    let image = |width: u8, bytes: &[u8]| {
        let dict = format!("BI /W {width} /H 1 /BPC 8 /CS /G /F /Fl ID ");
        prepare(&mut page(&[dict.as_bytes(), bytes, b" EI"].concat()))
    };
    image(4, &payload).unwrap();
    assert!(image(3, &payload).is_err());
    assert!(image(5, &payload).is_err());
    assert!(image(4, &payload[..payload.len() - 2]).is_err());
}

#[test]
fn unsupported_inline_decoders_and_options_are_rejected() {
    for params in [
        "/F /CCF",
        "/Filter /DCTDecode",
        "/F /JBIG2Decode",
        "/F#69lter /JPXDecode",
        "/F [/A85 /Fl]",
        "/F /Fl /DP << /Predictor 12 >>",
    ] {
        let data = format!("BI /W 1 /H 1 /BPC 8 /CS /G {params} ID x EI");
        assert_eq!(prepare(&mut page(data.as_bytes())).unwrap_err(), FILTER);
    }
}

#[test]
fn split_page_program_is_checked_after_outer_decompression() {
    let mut doc = Document::new();
    let mut first = content(&[&[b' '; 512][..], b"q BI /W 1 /H 1"].concat());
    first.compress().unwrap();
    assert!(first.dict.has(b"Filter"));
    let a = doc.add_object(first);
    let b = doc.add_object(content(b"/BPC 8 /CS /G /F /JPXDecode ID x EI Q"));
    let parts = doc.add_object(vec![Object::from(a), Object::from(b)]);
    doc.add_object(dictionary! {"Type" => "Page", "Contents" => parts});
    assert_eq!(prepare(&mut doc).unwrap_err(), FILTER);
}

#[test]
fn forms_patterns_and_type_three_glyphs_use_the_same_checks() {
    for dict in [
        dictionary! {"Subtype" => "Form"},
        dictionary! {"PatternType" => 1},
        dictionary! {"BBox" => vec![0.into(), 0.into(), 10.into(), 10.into()]},
    ] {
        let mut doc = Document::new();
        doc.add_object(Stream::new(dict, PHOTO.to_vec()));
        assert_eq!(prepare(&mut doc).unwrap_err(), FILTER);
    }
    let mut doc = Document::new();
    let glyph = doc.add_object(content(PHOTO));
    let procs = doc.add_object(dictionary! {"A" => glyph});
    let font = dictionary! {"Subtype" => "Type3", "CharProcs" => procs};
    doc.add_object(dictionary! {"Font" => dictionary! {"F1" => font}});
    assert_eq!(prepare(&mut doc).unwrap_err(), FILTER);
}
