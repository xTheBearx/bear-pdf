//! Use small ordinary streams with reduced limits to exercise both budgets.

use super::*;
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
