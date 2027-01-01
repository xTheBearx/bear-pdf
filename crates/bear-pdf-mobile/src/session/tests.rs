//! Exercises real PDFs through the same operations used by both mobile hosts.

use std::sync::Arc;

use crate::tests::common::{file, holds, source, words};
use base64::prelude::*;
use bear_pdf_core::protect::{self, Protection};
use bear_pdf_core::{annotate, forms, load};
use lopdf::{Document, Object, Stream, dictionary};
use serde_json::{Value, json};

use super::{Session, guard};

fn write(mut doc: Document) -> Vec<u8> {
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn open(bytes: &[u8]) -> Session {
    let mut session = Session::default();
    let state = session.open(bytes.to_vec(), "Alpine.pdf").unwrap();
    assert_eq!(state["name"], "Alpine.pdf");
    assert_eq!(state["page"], 0);
    assert_eq!(state["dirty"], false);
    session
}

fn call(session: &mut Session, request: Value) -> Value {
    session.request(&request).unwrap()
}

fn render(session: &mut Session, width: usize) -> image::DynamicImage {
    let request = json!({"op":"render","page":0,"width":width});
    let page = call(session, request);
    let url = page["image"].as_str().unwrap();
    let data = url.strip_prefix("data:image/png;base64,").unwrap();
    image::load_from_memory(&BASE64_STANDARD.decode(data).unwrap()).unwrap()
}

#[test]
fn page_image_and_thumbnail_keep_the_aspect_ratio_and_bound_large_requests() {
    let mut s = open(&file(&["View"]));
    let small = render(&mut s, 120);
    assert_eq!(small.width(), 120);
    assert!(small.height().abs_diff(170) <= 1);
    let large = render(&mut s, 42_000);
    assert!(large.width() * large.height() < 2_004_000);
    assert!(large.height() > 1500);
    assert!(
        s.request(&json!({"op":"render","page":0,"width":0}))
            .is_err()
    );
}

#[test]
fn search_and_thumbnails_do_not_change_the_selected_page() {
    let mut s = open(&file(&["Hills", "Sea", "Hills and sea"]));
    call(&mut s, json!({"op":"go","page":1}));
    let search = call(&mut s, json!({"op":"search","query":"HILLS"}));
    assert_eq!(search["matches"], json!([0, 2]));
    assert!(s.request(&json!({"op":"search","query":"  "})).is_err());
    assert_eq!(call(&mut s, json!({"op":"text","page":0}))["text"], "Hills");
    render(&mut s, 72);
    assert_eq!(call(&mut s, json!({"op":"state"}))["page"], 1);
}

#[test]
fn moving_a_page_and_undoing_returns_to_the_same_content() {
    let bytes = file(&["One", "Two"]);
    let mut s = open(&bytes);
    let moved = call(&mut s, json!({"op":"move","to":1}));
    assert_eq!(moved["page"], 1);
    assert_eq!(moved["undo"], true);
    assert_eq!(words(&Arc::new(s.bytes().unwrap().to_vec()), 1), "One");
    let undone = call(&mut s, json!({"op":"undo"}));
    assert_eq!(undone["page"], 0);
    assert_eq!(undone["dirty"], false);
    assert_eq!(s.bytes().unwrap(), bytes.as_slice());
    assert_eq!(call(&mut s, json!({"op":"redo"}))["page"], 1);
    call(&mut s, json!({"op":"undo"}));
    call(&mut s, json!({"op":"rotate","turns":1}));
    assert!(s.request(&json!({"op":"redo"})).is_err());
}

#[test]
fn delete_requires_confirmation_and_keeps_at_least_one_page() {
    let mut s = open(&file(&["Keep", "Discard"]));
    call(&mut s, json!({"op":"go","page":1}));
    assert!(s.request(&json!({"op":"delete"})).is_err());
    let delete = json!({"op":"delete","confirmed":true});
    let changed = call(&mut s, delete.clone());
    assert_eq!(changed["page"], 0);
    assert_eq!(changed["pages"], 1);
    assert!(s.request(&delete).is_err());
    assert!(!holds(&Arc::new(s.bytes().unwrap().to_vec()), "Discard"));
    assert_eq!(call(&mut s, json!({"op":"undo"}))["pages"], 2);
}

#[test]
fn confirming_a_copy_after_a_new_edit_does_not_clear_the_new_edit() {
    let mut s = open(&file(&["Save"]));
    let rotate = json!({"op":"rotate","turns":1});
    call(&mut s, rotate.clone());
    let copy = s.preparing_save().unwrap().to_vec();
    assert_eq!(call(&mut s, json!({"op":"state"}))["dirty"], true);
    call(&mut s, rotate);
    assert_eq!(call(&mut s, json!({"op":"saved"}))["dirty"], true);
    assert!(s.request(&json!({"op":"saved"})).is_err());
    assert_eq!(call(&mut s, json!({"op":"undo"}))["dirty"], false);
    assert_eq!(s.bytes().unwrap(), copy);
    assert_eq!(call(&mut s, json!({"op":"recovered"}))["dirty"], true);
}

#[test]
fn losing_an_old_revision_to_the_mobile_limit_does_not_mark_the_file_clean() {
    let mut s = open(&file(&["Revisions"]));
    for _ in 0..27 {
        call(&mut s, json!({"op":"rotate","turns":1}));
    }
    for _ in 0..24 {
        call(&mut s, json!({"op":"undo"}));
    }
    assert!(s.request(&json!({"op":"undo"})).is_err());
    assert_eq!(call(&mut s, json!({"op":"state"}))["dirty"], true);
}

#[test]
fn rejected_edits_preserve_original_bytes_and_history() {
    let bytes = file(&["Untouched"]);
    let mut s = open(&bytes);
    let mark = json!({
        "op":"mark","kind":"ellipse","x":0.9,"y":0.1,"w":0.2,"h":0.1
    });
    for req in [
        mark,
        json!({"op":"mark","kind":"note","x":0.4,"y":-0.1,"text":"Note"}),
        json!({"op":"mark","kind":"text","x":0.99,"y":0.5,"text":"Clipped"}),
        json!({"op":"rotate","turns":5}),
        json!({"op":"go","page":-1}),
        json!({"op":"move","to":1}),
        json!({"op":"move","to":0}),
        json!({"op":"unknown"}),
    ] {
        assert!(s.request(&req).is_err());
    }
    assert_eq!(s.bytes().unwrap(), bytes.as_slice());
    assert_eq!(call(&mut s, json!({"op":"state"}))["undo"], false);
}

#[test]
fn marks_are_drawn_on_the_rotated_page_and_persist_after_reopening() {
    let mut s = open(&file(&["Drawing"]));
    call(&mut s, json!({"op":"rotate","turns":-1}));
    let before = render(&mut s, 420);
    assert!(before.width() > before.height());
    for kind in ["rectangle", "ellipse", "highlight", "note", "text"] {
        let mark = json!({
            "op":"mark", "kind":kind, "text":"Review",
            "x":0.25, "y":0.5, "w":0.2, "h":0.1,
        });
        call(&mut s, mark);
    }
    let bytes = Arc::new(s.bytes().unwrap().to_vec());
    let mut other = open(&bytes);
    assert!(before != render(&mut other, 420));
    let g = source(&bytes).geometry(0).unwrap();
    let marks = annotate::list(&load(&bytes).unwrap(), g, 0);
    assert_eq!(marks.len(), 5);
    let bounds = marks[0].shape.as_ref().unwrap().bounds();
    assert!((bounds.x0 - g.width * 0.25).abs() < 0.05);
    assert!((bounds.y0 - g.height * 0.5).abs() < 0.05);
    let notes = call(&mut other, json!({"op":"notes"}));
    assert_eq!(notes["notes"][3]["text"], "Review");
}

#[test]
fn fields_are_page_local_and_written_to_the_pdf() {
    let mut s = open(&file(&["Form", "Blank"]));
    let fields = call(&mut s, json!({"op":"forms"}));
    let name = &fields["fields"][0]["id"];
    let tick = &fields["fields"][1]["id"];
    let fill = json!({"op":"fill","id":name,"value":"Ada"});
    call(&mut s, json!({"op":"go","page":1}));
    assert!(s.request(&fill).is_err());
    call(&mut s, json!({"op":"go","page":0}));
    call(&mut s, fill);
    call(&mut s, json!({"op":"fill","id":tick,"value":"on"}));
    let mut other = open(s.bytes().unwrap());
    let result = call(&mut other, json!({"op":"forms"}));
    assert_eq!(result["fields"][0]["value"], "Ada");
    assert_eq!(result["fields"][1]["value"], "on");
}

#[test]
fn duplicate_choice_labels_keep_their_original_option_indices() {
    let bytes = file(&["Choices"]);
    let mut doc = load(&bytes).unwrap();
    let g = source(&bytes).geometry(0).unwrap();
    let id = forms::list(&doc, g, 0)[0].id;
    let field = doc.get_dictionary_mut(id).unwrap();
    field.set("FT", "Ch");
    let same = lopdf::text_string("Same");
    field.set("Opt", vec![same.clone(), Object::Null, same]);
    let mut s = open(&write(doc));
    let fields = call(&mut s, json!({"op":"forms"}));
    let choice = &fields["fields"][0];
    assert_eq!(choice["choices"][1]["index"], 2);
    let mut fill = json!({"op":"fill","id":choice["id"],"index":1});
    assert!(s.request(&fill).is_err());
    fill["index"] = json!(2);
    call(&mut s, fill);
    let result = call(&mut s, json!({"op":"forms"}));
    assert_eq!(result["fields"][0]["selected"], 2);
}

#[test]
fn even_an_unverified_signature_makes_the_file_read_only() {
    let mut doc = load(&file(&["Signed"])).unwrap();
    doc.add_object(dictionary! {
        "Type" => "Sig", "ByteRange" => vec![0.into(), 1.into()],
        "Contents" => lopdf::text_string("Unknown"),
    });
    let bytes = write(doc);
    let mut s = open(&bytes);
    assert_eq!(call(&mut s, json!({"op":"state"}))["readOnly"], true);
    assert!(s.request(&json!({"op":"rotate","turns":1})).is_err());
    assert_eq!(s.bytes().unwrap(), bytes);
}

#[test]
fn rejected_import_preserves_the_previous_unsaved_work() {
    let initial = file(&["First"]);
    let mut s = open(&initial);
    call(&mut s, json!({"op":"rotate","turns":1}));
    let original = s.bytes().unwrap().to_vec();
    let lock = Protection::new("password");
    let encrypted = protect::protect(&initial, &lock).unwrap();
    let mut doc = load(&initial).unwrap();
    let huge = dictionary! {
        "Subtype" => "Image", "Width" => 100_000, "Height" => 100_000,
    };
    doc.add_object(Stream::new(huge, Vec::new()));
    for refused in [b"Unreadable".to_vec(), encrypted, write(doc)] {
        assert!(s.open(refused, "Refused.pdf").is_err());
        assert_eq!(s.bytes().unwrap(), original);
    }
    assert!(guard::check_size(32 * 1024 * 1024 + 1).is_err());
    assert!(guard::check_size(32 * 1024 * 1024).is_ok());
    let state = call(&mut s, json!({"op":"state"}));
    assert_eq!(state["dirty"], true);
    assert_eq!(state["name"], "Alpine.pdf");
}

#[test]
fn unsupported_page_dimensions_leave_the_first_document_intact() {
    let initial = file(&["First"]);
    let mut s = open(&initial);
    let mut doc = load(&initial).unwrap();
    let page = doc.get_pages()[&1];
    let media = vec![0.into(), 0.into(), 1_000_001.into(), 1_000.into()];
    doc.get_dictionary_mut(page).unwrap().set("MediaBox", media);
    assert!(s.open(write(doc), "Wide.pdf").is_err());
    assert_eq!(s.bytes().unwrap(), initial.as_slice());
}

#[test]
fn refusal_during_open_render_edit_or_undo_preserves_the_revision() {
    use crate::budget::limited;
    use std::time::Duration;

    let mut s = open(&file(&["Keep"]));
    let rotate = json!({"op":"rotate","turns":1});
    let prior = call(&mut s, rotate.clone());
    let bytes = s.bytes().unwrap().to_vec();
    let other = file(&["Replacement"]).to_vec();
    let budgets = [(1, Duration::from_secs(1)), (usize::MAX, Duration::ZERO)];
    for (ram, time) in budgets {
        limited(ram, time, || {
            assert!(s.open(other.clone(), "Other.pdf").is_err());
            for op in [
                rotate.clone(),
                json!({"op":"render","page":0,"width":320}),
                json!({"op":"search","query":"Keep"}),
                json!({"op":"undo"}),
                json!({"op":"forms"}),
            ] {
                assert!(s.request(&op).is_err(), "{op}");
            }
        });
        assert_eq!(s.bytes().unwrap(), bytes);
        assert_eq!(call(&mut s, json!({"op":"state"})), prior);
    }
    assert_eq!(call(&mut s, json!({"op":"undo"}))["dirty"], false);
}

#[test]
fn text_collection_stops_before_returning_partial_page_data() {
    use bear_pdf_core::text::bounded_letters;
    let data = file(&["Page"]);
    let source = source(&data);
    assert!(bounded_letters(&source, 0, 1).is_err());
    assert_eq!(bounded_letters(&source, 0, 1024).unwrap().len(), 4);
}

fn brotli_page(complete: bool) -> Vec<u8> {
    let mut doc = bear_pdf_core::load_mobile(&file(&["High country"])).unwrap();
    doc.version = "2.0".into();
    let page = doc.get_pages()[&1];
    let id = doc.get_page_contents(page)[0];
    let stream = doc.get_object_mut(id).unwrap().as_stream_mut().unwrap();
    let plain = stream.get_plain_content_with_limit(4096).unwrap();
    let mut data = super::codec_samples::compressed(&plain);
    if !complete {
        data.pop();
    }
    stream.set_plain_content(data);
    stream.dict.set("Filter", "BrotliDecode");
    write(doc)
}

#[test]
fn brotli_page_is_searchable_and_an_interrupted_import_keeps_unsaved_edits() {
    let mut session = open(&brotli_page(true));
    let search = call(&mut session, json!({"op":"search","query":"country"}));
    assert_eq!(search["matches"], json!([0]));
    let before = call(&mut session, json!({"op":"rotate","turns":1}));
    let bytes = session.bytes().unwrap().to_vec();
    assert!(session.open(brotli_page(false), "Other.pdf").is_err());
    assert_eq!(call(&mut session, json!({"op":"state"})), before);
    assert_eq!(session.bytes().unwrap(), bytes);
    assert_eq!(render(&mut session, 144).width(), 144);
    let mut reopened = open(&bytes);
    call(&mut reopened, json!({"op":"rotate","turns":-1}));
    let page = call(&mut reopened, json!({"op":"text","page":0}));
    assert_eq!(page["text"], "High country");
}
