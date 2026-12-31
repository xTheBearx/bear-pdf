//! Builds the small files the tests work on.

use std::sync::Arc;

use bear_pdf_core::render::Source;
use bear_pdf_core::text;
use lopdf::{Document, Object, Stream, dictionary};

pub type Bytes = Arc<Vec<u8>>;

/// A file with one page per text, each written in Helvetica near the top left, and on the
/// first page a text field and a tick box.
pub fn file(pages: &[&str]) -> Bytes {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    let mut kids: Vec<Object> = Vec::new();
    for text in pages {
        let content = format!("BT /F1 18 Tf 72 700 Td ({text}) Tj ET");
        let content = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => root, "Contents" => content,
        });
        kids.push(page.into());
    }
    let field = |doc: &mut Document, kind: &str, name: &str, y: i64| {
        doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "FT" => kind,
            "T" => Object::string_literal(name),
            "Rect" => vec![72.into(), y.into(), 272.into(), (y + 20).into()],
        })
    };
    let name = field(&mut doc, "Tx", "name", 600);
    let agree = field(&mut doc, "Btn", "agree", 560);
    let first = kids[0].as_reference().unwrap();
    doc.get_dictionary_mut(first)
        .unwrap()
        .set("Annots", vec![name.into(), agree.into()]);
    let count = kids.len() as i64;
    doc.objects.insert(
        root,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => count,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        }),
    );
    let catalog = doc.add_object(dictionary! {
        "Type" => "Catalog", "Pages" => root,
        "AcroForm" => dictionary! { "Fields" => vec![name.into(), agree.into()] },
    });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    Arc::new(out)
}

pub fn source(bytes: &Bytes) -> Source {
    Source::new(bytes.clone()).unwrap()
}

/// The words of a page, lines joined by new lines.
pub fn words(bytes: &Bytes, page: usize) -> String {
    let letters = text::letters(&source(bytes), page).unwrap();
    let lines: Vec<String> = text::lines(letters).iter().map(|l| l.text()).collect();
    lines.join("\n")
}

/// Whether `needle` stands anywhere in the file, compressed or not.
pub fn holds(bytes: &[u8], needle: &str) -> bool {
    let found = |hay: &[u8]| hay.windows(needle.len()).any(|w| w == needle.as_bytes());
    let doc = Document::load_mem(bytes).unwrap();
    found(bytes)
        || doc.objects.values().any(|o| match o {
            Object::Stream(s) => s.decompressed_content().is_ok_and(|d| found(&d)),
            other => found(format!("{other:?}").as_bytes()),
        })
}
