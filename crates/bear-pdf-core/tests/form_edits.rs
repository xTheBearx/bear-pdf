//! Form fields that survive a page edit or become part of a published page.

mod common;

use std::sync::Arc;

use bear_pdf_core::edit::{Edit, apply, extract};
use bear_pdf_core::{forms, lettering, load, publish};
use common::{Bytes, file, holds, source, words};
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

fn save(mut doc: Document) -> Bytes {
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    Arc::new(data)
}

fn references(dict: &Dictionary, key: &[u8]) -> Vec<ObjectId> {
    dict.get(key)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item.as_reference().unwrap())
        .collect()
}

/// Two boxes on different pages that belong to one field.
fn shared_field(doc: &mut Document, root: ObjectId, one: ObjectId) -> ObjectId {
    let two = doc.add_object(doc.get_dictionary(one).unwrap().clone());
    let kids = doc.add_object(vec![one.into(), two.into()]);
    let shared = doc.add_object(dictionary! {
        "Parent" => root, "Kids" => kids, "FT" => "Tx",
        "T" => lopdf::text_string("City"), "V" => lopdf::text_string("Oslo"),
    });
    for id in [one, two] {
        let widget = doc.get_dictionary_mut(id).unwrap();
        widget.remove(b"T");
        widget.remove(b"FT");
        widget.set("Parent", shared);
    }
    let second = doc.get_pages()[&2];
    doc.get_dictionary_mut(second)
        .unwrap()
        .set("Annots", vec![two.into()]);
    shared
}

fn nested_form() -> Bytes {
    let mut doc = load(&file(&["First", "Second"])).unwrap();
    let root = doc.new_object_id();
    let first = doc.get_dictionary(doc.get_pages()[&1]).unwrap();
    let widgets = references(first, b"Annots");
    let shared = shared_field(&mut doc, root, widgets[0]);
    let private = widgets[1];
    let branch = doc.add_object(dictionary! {
        "Parent" => root, "Kids" => vec![private.into()],
        "T" => lopdf::text_string("Other"),
    });
    let dict = doc.get_dictionary_mut(private).unwrap();
    dict.set("Parent", branch);
    dict.set("FT", "Tx");
    dict.set("V", lopdf::text_string("FirstPageOnly"));
    doc.set_object(
        root,
        dictionary! {
            "T" => lopdf::text_string("Details"),
            "Kids" => vec![shared.into(), branch.into()],
        },
    );
    let form = doc.add_object(dictionary! {
        "Fields" => vec![root.into()],
        "CO" => vec![private.into(), shared.into()],
    });
    doc.catalog_mut().unwrap().set("AcroForm", form);
    save(doc)
}

#[test]
fn removing_a_page_trims_nested_fields_and_keeps_a_shared_value() {
    let data = nested_form();
    assert!(holds(&data, "FirstPageOnly"));
    let delete = Edit::DeletePages { pages: vec![0] };
    for part in [
        extract(&data, &[1]).unwrap(),
        apply(&data, &delete).unwrap(),
    ] {
        let part = Arc::new(part);
        assert_eq!(words(&part, 0), "Second");
        assert!(!holds(&part, "FirstPageOnly"));
        let doc = load(&part).unwrap();
        let form = doc.catalog().unwrap().get(b"AcroForm").unwrap();
        let form = doc.dereference(form).unwrap().1.as_dict().unwrap();
        let root = references(form, b"Fields")[0];
        let root = doc.get_dictionary(root).unwrap();
        let remaining = references(root, b"Kids");
        assert_eq!(remaining.len(), 1);
        assert_eq!(references(form, b"CO"), remaining);
        let shared = doc.get_dictionary(remaining[0]).unwrap();
        let fields = forms::list(&doc, source(&part).geometry(0).unwrap(), 0);
        assert_eq!(fields.len(), 1);
        assert_eq!(references(shared, b"Kids"), [fields[0].id]);
        assert_eq!(fields[0].value, "Oslo");
        assert_eq!(fields[0].name, "City");
    }
}

#[test]
fn a_kept_annotation_outweighs_an_old_page_pointer() {
    let mut doc = load(&file(&["First", "Second"])).unwrap();
    let pages = doc.get_pages();
    let first = doc.get_dictionary_mut(pages[&1]).unwrap();
    let widgets = references(first, b"Annots");
    let (shared, private) = (widgets[0], widgets[1]);
    first.set("Annots", vec![shared.into()]);
    for id in widgets {
        doc.get_dictionary_mut(id).unwrap().set("P", pages[&1]);
    }
    doc.get_dictionary_mut(pages[&2])
        .unwrap()
        .set("Annots", vec![shared.into()]);
    let part = Arc::new(extract(&save(doc), &[1]).unwrap());
    let doc = load(&part).unwrap();
    assert!(!doc.objects.contains_key(&private));
    let fields = forms::list(&doc, source(&part).geometry(0).unwrap(), 0);
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].id, shared);
}

#[test]
fn publishing_draws_a_check_inside_the_box_even_without_a_state() {
    let data = file(&["Form"]);
    let mut doc = load(&data).unwrap();
    let geometry = source(&data).geometry(0).unwrap();
    let field = forms::list(&doc, geometry, 0)[1].clone();
    let dict = doc.get_dictionary_mut(field.id).unwrap();
    dict.set("V", "Agreed");
    dict.set("Ff", 1); // Read-only
    let flat = Arc::new(publish::flatten(&save(doc)).unwrap());
    assert!(!load(&flat).unwrap().catalog().unwrap().has(b"AcroForm"));
    let image = source(&flat).render(0, 1.0).unwrap();
    let area = field.rect;
    let dark = (area.y0 as usize + 3..area.y1 as usize - 3).any(|y| {
        (area.x0 as usize + 3..area.x1 as usize - 3)
            .any(|x| image.rgba[(y * image.width + x) * 4] < 100)
    });
    assert!(dark, "a box outline alone is not a check mark");
}

#[test]
fn a_choice_uses_the_index_when_export_values_repeat() {
    let bytes = file(&["Cities"]);
    let mut doc = load(&bytes).unwrap();
    let g = source(&bytes).geometry(0).unwrap();
    let id = forms::list(&doc, g, 0)[0].id;
    let code = doc.add_object(lopdf::text_string("NO"));
    let pair = |s| Object::Array(vec![code.into(), lopdf::text_string(s)]);
    let other = lopdf::text_string("Other");
    let list = doc.add_object(vec![pair("Oslo"), pair("Bergen"), other]);
    let field = doc.get_dictionary_mut(id).unwrap();
    field.set("FT", "Ch");
    field.set("Opt", list);
    field.set("V", code);
    field.set("I", vec![1.into()]);
    let label = |doc: &Document| forms::list(doc, g, 0)[0].value.clone();
    assert_eq!(label(&doc), "Bergen");
    let flat = publish::flatten(&save(doc.clone())).unwrap();
    assert!(holds(&flat, &lettering::words("Bergen").unwrap().hex()));
    forms::set(&mut doc, id, "Other").unwrap();
    assert_eq!(label(&doc), "Other");
    forms::set(&mut doc, id, "Oslo").unwrap();
    let saved = load(&save(doc)).unwrap();
    assert_eq!(label(&saved), "Oslo");
    let raw = saved.get_dictionary(id).unwrap().get(b"V").unwrap();
    assert_eq!(lopdf::decode_text_string(raw).unwrap(), "NO");
}

#[test]
fn identical_labels_select_by_pdf_index_and_draw_only_the_label() {
    let bytes = file(&["Choices"]);
    let mut doc = load(&bytes).unwrap();
    let g = source(&bytes).geometry(0).unwrap();
    let id = forms::list(&doc, g, 0)[0].id;
    let pair = |code| Object::Array(vec![lopdf::text_string(code), lopdf::text_string("Main")]);
    let field = doc.get_dictionary_mut(id).unwrap();
    field.set("FT", "Ch");
    let other = lopdf::text_string("Other");
    field.set("Opt", vec![pair("A"), Object::Null, pair("B"), other]);
    field.set("V", lopdf::text_string("A"));
    let before = &forms::list(&doc, g, 0)[0];
    assert_eq!(before.selected, Some(0));
    assert_eq!(
        before.choice_rows(),
        [
            (0, "Main (option 1)".into()),
            (2, "Main (option 3)".into()),
            (3, "Other".into())
        ]
    );
    assert!(forms::set(&mut doc, id, "Main").is_err());
    let bytes = save(doc);
    assert!(apply(&bytes, &Edit::SelectChoice { id, index: 1 }).is_err());
    let out = apply(&bytes, &Edit::SelectChoice { id, index: 2 }).unwrap();
    let doc = load(&out).unwrap();
    let selected = &forms::list(&doc, g, 0)[0];
    assert_eq!(selected.selected, Some(2));
    assert_eq!(selected.value, "Main");
    let raw = doc.get_dictionary(id).unwrap().get(b"V").unwrap();
    assert_eq!(lopdf::decode_text_string(raw).unwrap(), "B");
    let flat = publish::flatten(&out).unwrap();
    assert!(holds(&flat, &lettering::words("Main").unwrap().hex()));
}
