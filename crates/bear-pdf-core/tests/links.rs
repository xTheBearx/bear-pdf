//! Which of a file's links are offered, and where they lead.

#[allow(dead_code)]
mod common;

use bear_pdf_core::links::{self, Target};
use common::file;
use lopdf::{Document, Object, dictionary};

#[test]
fn links_go_to_pages_and_web_addresses_and_nowhere_else() {
    let mut doc = Document::load_mem(&file(&["one", "two"])).unwrap();
    let pages: Vec<_> = doc.get_pages().into_values().collect();
    let second = vec![pages[1].into(), "Fit".into()];
    let actions = [
        dictionary! { "S" => "URI", "URI" => Object::string_literal("https://example.com") },
        dictionary! { "S" => "GoTo", "D" => second },
        dictionary! { "S" => "GoTo", "D" => Object::string_literal("chapter") },
        dictionary! { "S" => "Launch", "F" => Object::string_literal("cmd.exe") },
        dictionary! { "S" => "JavaScript", "JS" => Object::string_literal("app.alert(1)") },
        dictionary! { "S" => "URI", "URI" => Object::string_literal("file:///etc/passwd") },
    ];
    let annots: Vec<Object> = actions
        .into_iter()
        .map(|action| {
            let rect = vec![10.into(), 10.into(), 60.into(), 30.into()];
            let link = dictionary! { "Subtype" => "Link", "Rect" => rect, "A" => action };
            doc.add_object(link).into()
        })
        .collect();
    doc.get_dictionary_mut(pages[0])
        .unwrap()
        .set("Annots", annots);
    let named = dictionary! { "chapter" => vec![pages[1].into(), "Fit".into()] };
    doc.catalog_mut().unwrap().set("Dests", named);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();

    let source = bear_pdf_core::render::Source::new(bytes.clone().into()).unwrap();
    let doc = bear_pdf_core::load(&bytes).unwrap();
    let numbers = links::page_numbers(&doc);
    let found = links::list(&doc, source.geometry(0).unwrap(), 0, &numbers);
    let targets: Vec<_> = found.into_iter().map(|l| l.target).collect();
    assert_eq!(
        targets,
        [
            Target::Web("https://example.com".into()),
            Target::Page(1),
            Target::Page(1),
        ]
    );
}
