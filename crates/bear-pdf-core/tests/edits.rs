//! Changes files as the program does and reads the results back.

mod common;

use std::sync::Arc;

use bear_pdf_core::annotate::{self, Annotation, Shape};
use bear_pdf_core::edit::{Edit, apply, extract};
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::{Error, forms, text, textedit};
use common::{Bytes, file, holds, source, words};

fn changed(bytes: &Bytes, edit: Edit) -> Bytes {
    Arc::new(apply(bytes, &edit).unwrap())
}

/// Whether any pixel inside `area` (view points) is darker than mid grey.
fn has_ink(bytes: &Bytes, page: usize, area: Rect) -> bool {
    let image = source(bytes).render(page, 1.0).unwrap();
    (area.y0 as usize..area.y1 as usize).any(|y| {
        (area.x0 as usize..area.x1 as usize).any(|x| {
            let at = (y * image.width + x) * 4;
            image.rgba[at..at + 3]
                .iter()
                .map(|&v| v as u32)
                .sum::<u32>()
                < 384
        })
    })
}

fn title_area(bytes: &Bytes) -> Rect {
    let letters = text::letters(&source(bytes), 0).unwrap();
    text::lines(letters)[0].rect()
}

#[test]
fn reads_and_finds_words_where_they_are_drawn() {
    let bytes = file(&["Hello World", "Second page"]);
    assert_eq!(words(&bytes, 0), "Hello World");
    let lines = text::lines(text::letters(&source(&bytes), 0).unwrap());
    let found = text::search(&lines, "world", false);
    assert!(text::search(&lines, "WoRlD", true).is_empty());
    assert_eq!(found.len(), 1);
    assert!((found[0].y1 - 145.6).abs() < 1.0, "{found:?}");
    assert!(has_ink(&bytes, 0, found[0]));
}

#[test]
fn rotates_moves_deletes_and_extracts_pages() {
    let bytes = file(&["one", "two", "three"]);
    let turned = changed(
        &bytes,
        Edit::Rotate {
            pages: vec![0],
            degrees: 90,
        },
    );
    assert_eq!(source(&turned).geometry(0).unwrap().width, 842.0);
    let moved = changed(&bytes, Edit::MovePage { from: 2, to: 0 });
    assert_eq!(words(&moved, 0), "three");
    assert_eq!(words(&moved, 1), "one");
    let fewer = changed(&bytes, Edit::DeletePages { pages: vec![1] });
    assert_eq!(source(&fewer).page_count(), 2);
    assert!(!holds(&fewer, "(two)"));
    let part = Arc::new(extract(&bytes, &[2, 1]).unwrap());
    assert_eq!(words(&part, 0), "three");
    assert_eq!(source(&part).page_count(), 2);
}

#[test]
fn keeps_at_least_one_page() {
    let bytes = file(&["only"]);
    let refused = apply(&bytes, &Edit::DeletePages { pages: vec![0] });
    assert!(matches!(refused, Err(Error::LastPage)));
}

#[test]
fn merges_another_file_where_asked() {
    let bytes = file(&["a", "b"]);
    let other = file(&["x"]);
    let merged = changed(&bytes, Edit::Insert { data: other, at: 1 });
    let all: Vec<String> = (0..3).map(|p| words(&merged, p)).collect();
    assert_eq!(all, ["a", "x", "b"]);
}

#[test]
fn adds_lists_and_removes_annotations() {
    let bytes = file(&["Hello"]);
    let note = Annotation {
        author: String::new(),
        date: String::new(),
        shape: Shape::Note {
            at: Point::new(300.0, 300.0),
            text: "Check".into(),
        },
        color: [255, 230, 100],
        width: 1.0,
    };
    let noted = changed(
        &bytes,
        Edit::Annotate {
            page: 0,
            annotation: note,
        },
    );
    let g = source(&noted).geometry(0).unwrap();
    let doc = lopdf::Document::load_mem(&noted).unwrap();
    let listed = annotate::list(&doc, g, 0);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].text, "Check");
    assert!((listed[0].rect.x0 - 300.0).abs() < 0.5);
    assert!(has_ink(&noted, 0, listed[0].rect));
    let index = listed[0].index;
    let cleared = changed(&noted, Edit::RemoveAnnotation { page: 0, index });
    assert!(!has_ink(&cleared, 0, listed[0].rect));
}

#[test]
fn draws_added_text_where_asked_also_on_a_turned_page() {
    let bytes = file(&["x"]);
    let turned = changed(
        &bytes,
        Edit::Rotate {
            pages: vec![0],
            degrees: 90,
        },
    );
    for start in [bytes, turned] {
        let at = Point::new(100.0, 300.0);
        let edit = Edit::AddText {
            page: 0,
            at,
            text: "New".into(),
            size: 20.0,
            color: [0, 0, 0],
        };
        let added = changed(&start, edit);
        assert!(has_ink(
            &added,
            0,
            Rect {
                x0: 100.0,
                y0: 300.0,
                x1: 140.0,
                y1: 325.0
            }
        ));
    }
}

#[test]
fn adds_a_picture() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 2, image::Rgba([0, 0, 0, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let area = Rect {
        x0: 100.0,
        y0: 400.0,
        x1: 200.0,
        y1: 450.0,
    };
    let data = Arc::new(png.into_inner());
    let added = changed(
        &file(&["x"]),
        Edit::AddImage {
            page: 0,
            area,
            data,
        },
    );
    assert!(has_ink(&added, 0, area));
}

#[test]
fn replaces_a_run_of_text() {
    let bytes = file(&["Old title"]);
    let at = title_area(&bytes);
    let middle = Point::new(at.x0 + 2.0, (at.y0 + at.y1) / 2.0);
    let run = textedit::run_at(&bytes, &source(&bytes), 0, middle).unwrap();
    assert_eq!(run.text, "Old title");
    let edit = Edit::ReplaceText {
        page: 0,
        glyph: run.glyph,
        text: "New heading".into(),
        standard_font: false,
    };
    assert_eq!(words(&changed(&bytes, edit), 0), "New heading");
}

#[test]
fn refuses_letters_the_font_cannot_write() {
    let edit = Edit::ReplaceText {
        page: 0,
        glyph: 0,
        text: "λ".into(),
        standard_font: false,
    };
    let refused = apply(&file(&["abc"]), &edit);
    assert!(matches!(refused, Err(Error::Letters(l)) if l == "λ"));
}

#[test]
fn redaction_leaves_no_trace_of_the_words_or_field_values() {
    let bytes = file(&["TOPSECRET", "kept"]);
    let doc = lopdf::Document::load_mem(&bytes).unwrap();
    let g = source(&bytes).geometry(0).unwrap();
    let field = forms::list(&doc, g, 0)[0].id;
    let filled = changed(
        &bytes,
        Edit::FillField {
            id: field,
            value: "HIDDENVALUE".into(),
        },
    );
    assert!(holds(&filled, "TOPSECRET") && holds(&filled, "HIDDENVALUE"));
    let area = title_area(&filled);
    let redacted = changed(
        &filled,
        Edit::Redact {
            areas: vec![(0, area)],
        },
    );
    assert!(!holds(&redacted, "TOPSECRET"));
    assert!(!holds(&redacted, "HIDDENVALUE"));
    assert_eq!(words(&redacted, 0), "");
    assert_eq!(words(&redacted, 1), "kept");
    assert!(has_ink(&redacted, 0, area));
}

#[test]
fn fills_in_a_form() {
    let bytes = file(&["x"]);
    let read = |bytes: &Bytes| {
        let doc = lopdf::Document::load_mem(bytes).unwrap();
        forms::list(&doc, source(bytes).geometry(0).unwrap(), 0)
    };
    let fields = read(&bytes);
    let text = changed(
        &bytes,
        Edit::FillField {
            id: fields[0].id,
            value: "Ada".into(),
        },
    );
    assert!(has_ink(&text, 0, fields[0].rect));
    let ticked = changed(
        &text,
        Edit::FillField {
            id: fields[1].id,
            value: "on".into(),
        },
    );
    let after = read(&ticked);
    assert_eq!(after[0].value, "Ada");
    assert_eq!(after[1].value, "on");
}

#[test]
fn several_pages_move_together() {
    let five = file(&["a", "b", "c", "d", "e"]);
    let moved = |pages: &[usize], from, to| {
        let edit = Edit::MovePages {
            pages: pages.to_vec(),
            from,
            to,
        };
        let out = changed(&five, edit);
        (0..5).map(|page| words(&out, page)).collect::<String>()
    };
    assert_eq!(moved(&[0, 2], 0, 3), "bdace");
    assert_eq!(moved(&[3, 4], 4, 1), "adebc");
    assert_eq!(moved(&[1, 2], 1, 2), "abcde");
}

#[test]
fn review_compare_finds_an_extra_scanned_page() {
    use bear_pdf_core::{compare, pictures};
    let png = include_bytes!("../../../packaging/bear-pdf-64.png").to_vec();
    let one = Arc::new(pictures::to_pdf(std::slice::from_ref(&png)).unwrap());
    let two = Arc::new(pictures::to_pdf(&[png.clone(), png]).unwrap());
    assert_eq!(source(&two).page_count(), 2);
    let differences = compare::compare(&one, &two, &|_, _| true).unwrap();
    assert!(!differences.is_empty(), "a whole image page was added");
}

#[test]
fn review_extract_omits_fields_belonging_only_to_removed_pages() {
    let pdf = file(&["First", "Second"]);
    let doc = lopdf::Document::load_mem(&pdf).unwrap();
    let name = forms::list(&doc, source(&pdf).geometry(0).unwrap(), 0)[0].id;
    let filled = changed(
        &pdf,
        Edit::FillField {
            id: name,
            value: "Eleanor".into(),
        },
    );
    let part = Arc::new(extract(&filled, &[1]).unwrap());
    assert_eq!(words(&part, 0), "Second");
    let doc = lopdf::Document::load_mem(&part).unwrap();
    let fields = doc
        .catalog()
        .unwrap()
        .get(b"AcroForm")
        .and_then(|o| doc.dereference(o))
        .and_then(|(_, o)| o.as_dict())
        .and_then(|f| f.get(b"Fields"))
        .and_then(|o| doc.dereference(o))
        .and_then(|(_, o)| o.as_array());
    if let Ok(fields) = fields {
        let values: Vec<_> = fields
            .iter()
            .filter_map(|f| doc.dereference(f).ok()?.1.as_dict().ok()?.get(b"V").ok())
            .collect();
        assert!(
            fields.is_empty(),
            "found {} fields from removed page with values {values:?}",
            fields.len()
        );
    }
}

#[test]
fn review_resize_replaces_inherited_crop() {
    let mut doc = lopdf::Document::load_mem(&file(&["Plan"])).unwrap();
    let root = doc
        .catalog()
        .unwrap()
        .get(b"Pages")
        .unwrap()
        .as_reference()
        .unwrap();
    doc.get_dictionary_mut(root)
        .unwrap()
        .set("CropBox", vec![0.into(), 0.into(), 400.into(), 600.into()]);
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    let input = Arc::new(data);
    let g = source(&input).geometry(0).unwrap();
    assert_eq!((g.width, g.height), (400.0, 600.0));
    let out = changed(
        &input,
        Edit::PageSize {
            pages: vec![0],
            width: 600.,
            height: 900.,
        },
    );
    let g = source(&out).geometry(0).unwrap();
    assert_eq!((g.width, g.height), (600.0, 900.0));
}

#[test]
fn review_flatten_preserves_a_checked_box_without_an_appearance() {
    let input = file(&["Review"]);
    let fields = |data: &Bytes| {
        let doc = lopdf::Document::load_mem(data).unwrap();
        forms::list(&doc, source(data).geometry(0).unwrap(), 0)
    };
    let field = fields(&input)[1].clone();
    let filled = changed(
        &input,
        Edit::FillField {
            id: field.id,
            value: "on".into(),
        },
    );
    assert_eq!(fields(&filled)[1].value, "on");
    if let Ok(flat) = bear_pdf_core::publish::flatten(&filled) {
        let out = Arc::new(flat);
        assert!(fields(&out).is_empty());
        assert!(
            has_ink(&out, 0, field.rect),
            "published page has no check mark"
        );
    }
}

#[test]
fn review_rotation_keeps_words_searchable() {
    let pdf = file(&["Hello World"]);
    let hits = |bytes: &Bytes| {
        text::search(
            &text::lines(text::letters(&source(bytes), 0).unwrap()),
            "Hello",
            false,
        )
    };
    assert!(!hits(&pdf).is_empty());
    let turned = changed(
        &pdf,
        Edit::Rotate {
            pages: vec![0],
            degrees: 90,
        },
    );
    assert!(
        !hits(&turned).is_empty(),
        "read back {:?}",
        words(&turned, 0)
    );
}

#[test]
fn review_form_dropdown_preserves_export_code() {
    use lopdf::Object;
    let pdf = file(&["States"]);
    let g = source(&pdf).geometry(0).unwrap();
    let mut doc = lopdf::Document::load_mem(&pdf).unwrap();
    let id = forms::list(&doc, g, 0)[0].id;
    let choice = doc.get_dictionary_mut(id).unwrap();
    choice.set("FT", "Ch");
    let pair = |a: &str, b: &str| {
        Object::Array(vec![Object::string_literal(a), Object::string_literal(b)])
    };
    choice.set(
        "Opt",
        vec![pair("WA", "Washington"), pair("CA", "California")],
    );
    choice.set("V", Object::string_literal("WA"));
    choice.set("I", vec![0.into()]);
    let choices = forms::list(&doc, g, 0);
    let forms::Kind::Choice(labels) = &choices[0].kind else {
        panic!("expected options")
    };
    assert_eq!(labels[1], "California");
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    let out = changed(
        &Arc::new(data),
        Edit::FillField {
            id,
            value: labels[1].clone(),
        },
    );
    let saved = lopdf::Document::load_mem(&out).unwrap();
    let field = saved.get_dictionary(id).unwrap();
    assert_eq!(
        lopdf::decode_text_string(field.get(b"V").unwrap()).unwrap(),
        "CA"
    );
    if let Ok(index) = field.get(b"I") {
        assert_eq!(index.as_array().unwrap()[0].as_i64().unwrap(), 1);
    }
}

#[test]
fn full_page_regions_match_desktop_rendering_after_crop_and_rotation() {
    let cropped = changed(
        &file(&["Asymmetric text near the top left"]),
        Edit::Crop {
            pages: vec![0],
            margins: [17., 31., 21., 8.],
        },
    );
    for degrees in [0, 90, 180, 270] {
        let turned = changed(
            &cropped,
            Edit::Rotate {
                pages: vec![0],
                degrees,
            },
        );
        let page = source(&turned);
        let g = page.geometry(0).unwrap();
        let area = Rect::from_corners(Point::default(), Point::new(g.width, g.height));
        let desktop = page.render(0, 1.).unwrap();
        let pixels = (desktop.width as u16, desktop.height as u16);
        let region = page.render_region(0, area, pixels).unwrap();
        assert!(
            desktop.rgba.iter().any(|value| *value < 128),
            "no text at {degrees}"
        );
        assert_eq!(
            (region.width, region.height),
            (desktop.width, desktop.height)
        );
        assert!(
            region.rgba == desktop.rgba,
            "pixels differ at {degrees} degrees"
        );
    }
}
