//! Checks structural limits on small PDFs and ordinary page trees.

use std::time::Duration;

use lopdf::{Document, Object, dictionary};

use super::*;
use crate::budget::limited;
use crate::tests::common::file;

fn document() -> Document {
    Document::load_mem(&file(&["First", "Second"])).unwrap()
}

fn root(doc: &Document) -> ObjectId {
    doc.catalog()
        .unwrap()
        .get(b"Pages")
        .unwrap()
        .as_reference()
        .unwrap()
}

fn limited_pages() -> Limits {
    Limits { pages: 1, ..MOBILE }
}

#[test]
fn ordinary_forms_and_reused_resources_are_accepted() {
    let input = file(&["Text", "Second"]);
    preflight(&input).unwrap();
    let doc = Document::load_mem(&input).unwrap();
    validate(&doc).unwrap();
    let at_count = Limits { pages: 2, ..MOBILE };
    scan(&input, at_count).unwrap();
    validate_with(&doc, at_count).unwrap();
    assert_eq!(scan(&input, limited_pages()).unwrap_err(), PAGES);
    assert_eq!(validate_with(&doc, limited_pages()).unwrap_err(), PAGES);
}

#[test]
fn whitespace_strings_and_stream_contents_are_not_structure() {
    let limits = Limits {
        objects: 1,
        depth: 2,
        ..MOBILE
    };
    let comment = b"% a [[[[ comment\r\n";
    let string = b"(one \\( or (two) \\) /Type /Page) <64323a>";
    scan(comment, limits).unwrap();
    scan(string, limits).unwrap();
    let content = "(a sample endstream with [[[]]] obj)";
    for length in [content.len().to_string(), "1 0 R".into()] {
        let header = format!("1 0 obj<</Length {length}>>stream");
        let stream = format!("{header}\r\n{content}\nendstream\nendobj");
        scan(stream.as_bytes(), limits).unwrap();
    }
}

#[test]
fn scan_limits_plain_and_declared_object_counts() {
    let limits = Limits {
        objects: 2,
        ..MOBILE
    };
    let plain = b"1 0 obj 0 endobj 2 0 obj 10 endobj 3 0 obj 20 endobj";
    assert_eq!(scan(plain, limits).unwrap_err(), OBJECTS);
    let packed = b"1 0 obj<</N 2/Type/ObjStm>>endobj";
    assert_eq!(scan(packed, limits).unwrap_err(), OBJECTS);
    assert_eq!(
        scan(b"<</Type/Pages/Count 2>>", limited_pages()).unwrap_err(),
        PAGES
    );
}

#[test]
fn scan_limits_depth_before_parsing() {
    let limits = Limits { depth: 2, ..MOBILE };
    scan(b"[<< /Name (A) >>]", limits).unwrap();
    let deep = b"[<< /Name [(A)] >>]";
    assert_eq!(scan(deep, limits).unwrap_err(), DEPTH);
    assert_eq!(scan(b"(one(two(three)))", limits).unwrap_err(), DEPTH);
}

#[test]
fn direct_values_and_indirect_objects_have_separate_limits() {
    let doc = document();
    let objects = doc.objects.len() - 1;
    let few_objects = Limits { objects, ..MOBILE };
    assert_eq!(validate_with(&doc, few_objects).unwrap_err(), OBJECTS);
    let few_values = Limits {
        values: 8,
        ..MOBILE
    };
    assert_eq!(validate_with(&doc, few_values).unwrap_err(), VALUES);
}

#[test]
fn repeated_subtrees_retain_their_height() {
    let mut doc = document();
    let mut id = doc.add_object(1_i64);
    for _ in 0..8 {
        id = doc.add_object(vec![Object::Reference(id)]);
    }
    validate(&doc).unwrap();
    let limits = Limits { depth: 8, ..MOBILE };
    assert_eq!(validate_with(&doc, limits).unwrap_err(), DEPTH);
}

#[test]
fn page_count_comes_from_the_actual_tree_too() {
    let mut doc = document();
    let pages = root(&doc);
    let first = doc.get_pages()[&1];
    let second = doc.get_pages()[&2];
    let extra = doc.add_object(doc.get_dictionary(first).unwrap().clone());
    let branch = doc.add_object(dictionary! {
        "Type" => "Pages", "Parent" => pages, "Count" => 2,
        "Kids" => vec![first.into(), second.into()],
    });
    for page in [first, second] {
        doc.get_dictionary_mut(page).unwrap().set("Parent", branch);
    }
    let children = vec![branch.into(), extra.into()];
    doc.get_dictionary_mut(pages).unwrap().set("Kids", children);
    let limits = Limits { pages: 2, ..MOBILE };
    assert_eq!(validate_with(&doc, limits).unwrap_err(), PAGES);
}

#[test]
fn page_tree_depth_is_counted_independently() {
    let mut doc = document();
    let mut pages = root(&doc);
    for _ in 0..8 {
        let parent = doc.add_object(dictionary! {
            "Type" => "Pages", "Count" => 2, "Kids" => vec![pages.into()],
        });
        doc.get_dictionary_mut(pages).unwrap().set("Parent", parent);
        pages = parent;
    }
    doc.catalog_mut().unwrap().set("Pages", pages);
    validate(&doc).unwrap();
    let limits = Limits { depth: 8, ..MOBILE };
    assert_eq!(validate_with(&doc, limits).unwrap_err(), DEPTH);
}

#[test]
fn repeated_page_tree_nodes_are_rejected() {
    let mut doc = document();
    let pages = root(&doc);
    let first = doc.get_pages()[&1];
    for id in [pages, first] {
        let children = vec![first.into(), id.into()];
        doc.get_dictionary_mut(pages).unwrap().set("Kids", children);
        assert_eq!(validate(&doc).unwrap_err(), CYCLE);
    }
}

#[test]
fn circular_resource_links_are_rejected() {
    let mut doc = document();
    let id = doc.new_object_id();
    doc.set_object(id, dictionary! { "Resources" => id });
    assert_eq!(validate(&doc).unwrap_err(), CYCLE);
}

#[test]
fn each_phase_checks_its_deadline() {
    let doc = document();
    limited(usize::MAX, Duration::ZERO, || {
        assert!(preflight(b"%PDF").is_err());
        assert!(validate(&doc).is_err());
    });
}

#[test]
fn packaged_reportlab_sample_passes_both_checks() {
    let input = include_bytes!("../../../../../integration/sample.pdf");
    preflight(input).unwrap();
    let document = Document::load_mem(input).unwrap();
    validate(&document).unwrap();
}

#[test]
fn keep_brotli_out_of_eager_parser_decodes() {
    for declaration in [
        "<</Type/XRef/Filter/BrotliDecode>>",
        "<</Type/ObjStm/Filter[/ASCII85Decode/BrotliDecode]>>",
        "<</Filter[/Br#6ftliDecode]/Ty#70e/X#52ef>>",
    ] {
        let message = preflight(declaration.as_bytes()).unwrap_err();
        assert!(message.contains("Brotli"));
    }
    preflight(b"<</Type/XRef/Filter/FlateDecode>>").unwrap();
    preflight(b"<</Subtype/Image/Filter/BrotliDecode>>").unwrap();
}
