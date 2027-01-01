//! Use small ordinary streams with reduced limits to exercise both budgets.

use super::*;
use lopdf::dictionary;

fn check_with(doc: &Document, limit: usize, left: usize) -> Check {
    prepare_with(&mut doc.clone(), limit, left)
}

fn check(doc: &Document) -> Check {
    prepare(&mut doc.clone())
}
use image::{ExtendedColorType, codecs::jpeg::JpegEncoder};

fn text_stream() -> Stream {
    let text = b"Field notes ".repeat(24);
    let mut stream = Stream::new(dictionary! {}, text);
    stream.compress().unwrap();
    assert_eq!(stream.filters().unwrap(), [b"FlateDecode"]);
    stream
}

#[test]
fn flate_output_is_capped_per_stream_and_across_the_file() {
    let mut doc = Document::new();
    let data = text_stream();
    let size = data.decompressed_content_with_limit(512).unwrap().len();
    doc.add_object(data.clone());
    doc.add_object(data);
    check_with(&doc, size, size * 2).unwrap();
    assert_eq!(check_with(&doc, size - 1, size * 2).unwrap_err(), TOO_LARGE);
    assert_eq!(check_with(&doc, size, size * 2 - 1).unwrap_err(), TOO_LARGE);
}

#[test]
fn raw_streams_and_intermediate_filter_outputs_count_too() {
    let mut doc = Document::new();
    doc.add_object(Stream::new(dictionary! {}, b"abc".to_vec()));
    check_with(&doc, 3, 3).unwrap();
    assert!(check_with(&doc, 2, 3).is_err());
    let text = text_stream();
    let filters: Vec<Object> = vec!["AHx".into(), "FlateDecode".into()];
    let dict = dictionary! {"Filter" => filters};
    let mut data = String::new();
    for byte in &text.content {
        use std::fmt::Write;
        write!(&mut data, "{byte:02X}").unwrap();
    }
    data.push('>');
    doc.add_object(Stream::new(dict, data.into_bytes()));
    let total = 3 + text.content.len() + b"Field notes ".len() * 24;
    check_with(&doc, 512, total).unwrap();
    assert!(check_with(&doc, 512, total - 1).is_err());
}

#[test]
fn reject_unmetered_filters_or_unresolved_filter_names() {
    for filter in [Object::from("Unknown"), Object::Integer(1)] {
        let mut doc = Document::new();
        let dict = dictionary! {"Filter" => filter};
        doc.add_object(Stream::new(dict, b"Data".to_vec()));
        assert_eq!(check(&doc).unwrap_err(), FILTER);
    }
}

#[test]
fn jpeg_header_and_pdf_image_size_must_agree() {
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .encode(&[180; 32 * 32 * 3], 32, 32, ExtendedColorType::Rgb8)
        .unwrap();
    let mut doc = Document::new();
    let dict = dictionary! {
        "Subtype" => "Image", "Filter" => "DCTDecode",
        "Width" => 32, "Height" => 32,
    };
    let id = doc.add_object(Stream::new(dict, jpeg));
    check_with(&doc, 4096, 4096).unwrap();
    assert!(check_with(&doc, 4096, 4095).is_err());
    let image = doc.get_object_mut(id).unwrap().as_stream_mut().unwrap();
    image.dict.set("Width", 33);
    assert_eq!(check(&doc).unwrap_err(), IMAGE);
}

#[test]
fn charge_all_four_stages_and_apply_only_the_matching_parameters() {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&[1, 5, 7]).unwrap();
    let zipped = encoder.finish().unwrap();
    let mut run = vec![zipped.len() as u8 - 1];
    run.extend_from_slice(&zipped);
    run.push(128);
    let hex = |bytes: &[u8]| {
        let mut out = Vec::new();
        for byte in bytes {
            write!(out, "{byte:02X}").unwrap();
        }
        out.push(b'>');
        out
    };
    let inner = hex(&run);
    let cost = inner.len() + run.len() + zipped.len() + 3;
    let mut doc = Document::new();
    let predictor = doc.add_object(dictionary! {"Columns"=>2,"Predictor"=>15});
    let flate = doc.add_object(Object::from("FlateDecode"));
    let filters = doc.add_object(Object::Array(vec![
        "AHx".into(),
        "AHx".into(),
        "RL".into(),
        flate.into(),
    ]));
    let opts = vec![Object::Null, Object::Null, Object::Null, predictor.into()];
    let dict = dictionary! {"Filter"=>filters, "DecodeParms"=>opts};
    let id = doc.add_object(Stream::new(dict, hex(&inner)));
    check_with(&doc, inner.len(), cost).unwrap();
    assert!(check_with(&doc, inner.len(), cost - 1).is_err());
    assert!(check_with(&doc, inner.len() - 1, cost).is_err());
    prepare(&mut doc).unwrap();
    let stream = doc.get_object(id).unwrap().as_stream().unwrap();
    assert_eq!(stream.content, [5, 12]);
    assert!(!stream.dict.has(b"DecodeParms") && !stream.dict.has(b"Filter"));
}

#[test]
fn reject_empty_excessive_misordered_and_unpaired_filter_stages() {
    for (names, opts) in [
        (vec![], Object::Null),
        (vec!["AHx"; 5], Object::Null),
        (vec!["JPXDecode", "Fl"], Object::Null),
        (vec!["DCT", "RL"], Object::Null),
        (vec!["Fl", "CCF"], Object::Dictionary(Dictionary::new())),
        (vec!["AHx", "RL"], Object::Array(vec![Object::Null])),
        (vec!["AHx"], Object::Array(vec![Object::Integer(5)])),
    ] {
        let filters: Vec<Object> = names.into_iter().map(Object::from).collect();
        let dict = dictionary! {"Filter"=>filters, "DecodeParms"=>opts};
        let mut doc = Document::new();
        doc.add_object(Stream::new(dict, b"80>".to_vec()));
        assert_eq!(check(&doc).unwrap_err(), FILTER);
    }
}

#[test]
fn brotli_wrapped_flate_is_charged_at_both_stages() {
    use crate::session::codec_samples::compressed;
    let text = text_stream();
    let filters = vec![Object::from("BrotliDecode"), "FlateDecode".into()];
    let dict = dictionary! {"Filter"=>filters};
    let mut doc = Document::new();
    let id = doc.add_object(Stream::new(dict, compressed(&text.content)));
    let expected = b"Field notes ".repeat(24);
    let total = text.content.len() + expected.len();
    check_with(&doc, expected.len(), total).unwrap();
    assert!(check_with(&doc, expected.len(), total - 1).is_err());
    prepare(&mut doc).unwrap();
    assert_eq!(
        doc.get_object(id).unwrap().as_stream().unwrap().content,
        expected
    );
}

#[test]
fn jpeg2000_does_not_reinterpret_masks_as_plain_device_samples() {
    use crate::session::codec_samples::jp2;
    for (key, value) in [
        ("SMaskInData", Object::Integer(1)),
        ("ImageMask", Object::Boolean(true)),
        ("SMask", Object::Reference((7, 0))),
        ("Mask", Object::Array(vec![0.into(), 1.into()])),
    ] {
        let mut doc = Document::new();
        let mut dict = dictionary! {
            "Subtype"=>"Image","Width"=>64,"Height"=>32,"Filter"=>"JPXDecode",
        };
        dict.set(key, value);
        doc.add_object(Stream::new(dict, jp2()));
        assert_eq!(check(&doc).unwrap_err(), FILTER);
    }
}

#[test]
fn compressed_scan_still_needs_the_original_pixel_budget() {
    use crate::session::codec_samples::GENERIC;
    let dict = dictionary! {
        "Subtype"=>"Image","Width"=>64,"Height"=>32,"Filter"=>"JBIG2Decode",
        "BitsPerComponent"=>1,"ColorSpace"=>"DeviceGray",
    };
    let mut doc = Document::new();
    doc.add_object(Stream::new(dict, GENERIC.to_vec()));
    check_with(&doc, 256, 8192).unwrap();
    assert_eq!(check_with(&doc, 255, 8192).unwrap_err(), TOO_LARGE);
    assert_eq!(check_with(&doc, 256, 8191).unwrap_err(), TOO_LARGE);
}
