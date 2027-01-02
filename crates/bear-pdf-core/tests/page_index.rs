//! Page order, annotation slots and inspection in an indexed document.

#[allow(dead_code)]
mod common;

use std::cell::Cell;

use bear_pdf_core::links::Target;
use bear_pdf_core::page_index::PageIndex;
use bear_pdf_core::{
    Document, ObjectId, annotate, forms, inspect, links, load, outline, revisions,
};
use common::{Bytes, file, source};
use lopdf::{Object, dictionary};

/// Nest the first two pages after the last. Object order now differs
/// from both the display order and the destination numbers.
fn reorder(doc: &mut Document, pages: &[ObjectId]) {
    let root = doc
        .catalog()
        .unwrap()
        .get(b"Pages")
        .unwrap()
        .as_reference()
        .unwrap();
    let branch = doc.add_object(dictionary! {
        "Type" => "Pages", "Count" => 2, "Parent" => root,
        "Kids" => vec![pages[0].into(), pages[1].into()],
    });
    for &id in &pages[..2] {
        doc.get_dictionary_mut(id).unwrap().set("Parent", branch);
    }
    doc.get_dictionary_mut(root)
        .unwrap()
        .set("Kids", vec![pages[2].into(), branch.into()]);
}

fn sample() -> Bytes {
    let mut doc = load(&file(&["widgets", "target", "marks"])).unwrap();
    let pages: Vec<_> = doc.page_iter().collect();
    reorder(&mut doc, &pages);
    let dest = vec![pages[1].into(), "Fit".into()];
    let chapter = doc.add_object(dictionary! {
        "Dest" => dest.clone(), "Title" => Object::string_literal("Chapter"),
    });
    doc.catalog_mut()
        .unwrap()
        .set("Outlines", dictionary! { "First" => chapter });
    let rect = vec![15.into(), 20.into(), 80.into(), 60.into()];
    let link = dictionary! { "Subtype" => "Link", "Rect" => rect.clone(), "Dest" => dest };
    let row = Object::Array(vec![Object::string_literal("R1")]);
    let stamp = doc.add_object(dictionary! {
        "Subtype" => "Stamp", "Rect" => rect, "BearSize" => 12,
        "BearRows" => vec![row], "Contents" => Object::string_literal("Issued"),
    });
    let entries = doc.add_object(Object::Array(vec![link.into(), stamp.into()]));
    doc.get_dictionary_mut(pages[2])
        .unwrap()
        .set("Annots", entries);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes.into()
}

#[test]
fn nested_pages_keep_original_slots_and_destinations() {
    let bytes = sample();
    let doc = load(&bytes).unwrap();
    let index = PageIndex::new(&doc);
    let sizes = source(&bytes).geometries();
    let first = index.page(0, sizes[0]);
    let note = &first.notes()[0];
    assert_eq!(
        (note.page, note.index, note.text.as_str()),
        (0, 1, "Issued")
    );
    assert_eq!(first.links()[0].target, Target::Page(2));
    assert_eq!(index.headings()[0].page, 2);
    assert_eq!(index.headings()[0].title, "Chapter");
    assert_eq!(index.stamp_size(), Some(12.0));
    assert_eq!(index.revisions()[0].revision, "R1");
    assert_eq!(index.page(1, sizes[1]).fields().len(), 2);
    for page in [2, 3] {
        let empty = index.page(page, sizes[2]);
        assert!(empty.notes().is_empty());
        assert!(empty.fields().is_empty());
        assert!(empty.links().is_empty());
    }
}

#[test]
fn indexed_readers_agree_with_single_page_operations() {
    let bytes = sample();
    let doc = load(&bytes).unwrap();
    let index = PageIndex::new(&doc);
    let numbers = links::page_numbers(&doc);
    let sizes = source(&bytes).geometries();
    for (n, geometry) in sizes.into_iter().enumerate().rev() {
        let page = index.page(n, geometry);
        let fields = |list: Vec<forms::Field>| list.into_iter().map(|f| f.id).collect::<Vec<_>>();
        let notes = |list: Vec<annotate::Listed>| {
            list.into_iter()
                .map(|a| (a.index, a.rect))
                .collect::<Vec<_>>()
        };
        let links = |list: Vec<links::Link>| {
            list.into_iter()
                .map(|l| (l.rect, l.target))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            fields(page.fields()),
            fields(forms::list(&doc, geometry, n))
        );
        assert_eq!(
            notes(page.notes()),
            notes(annotate::list(&doc, geometry, n))
        );
        assert_eq!(
            links(page.links()),
            links(links::list(&doc, geometry, n, &numbers))
        );
    }
    assert_eq!(index.stamp_size(), annotate::stamp_size(&doc));
    assert_eq!(index.revisions(), revisions::rows(&doc));
    assert_eq!(index.headings()[0].id, outline::read(&bytes)[0].id);
}

#[test]
fn both_inspectors_accept_nested_pages_and_mobile_keeps_every_checkpoint() {
    let bytes = sample();
    inspect::inspect(bytes.as_ref().clone(), None).unwrap();
    let doc = load(&bytes).unwrap();
    let source = source(&bytes);
    let calls = Cell::new(0);
    let count = || calls.set(calls.get() + 1);
    inspect::mobile(&doc, &source, || {
        count();
        Ok(())
    })
    .unwrap();
    assert_eq!(calls.get(), source.page_count() * 3 + 1);
    calls.set(0);
    let result = inspect::mobile(&doc, &source, || {
        count();
        if calls.get() == 4 {
            return Err("stop".into());
        }
        Ok(())
    });
    assert_eq!(result, Err("stop".into()));
    assert_eq!(calls.get(), 4);
}
