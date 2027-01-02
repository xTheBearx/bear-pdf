//! Page order, destinations and annotations for one read of a document.

use std::collections::BTreeMap;

use lopdf::{Document, Object, ObjectId};

use crate::geometry::PageGeometry;
use crate::{annotate, forms, links, outline, pdf, revisions};

/// The document stays borrowed so an edit cannot invalidate the index.
pub struct PageIndex<'a> {
    doc: &'a Document,
    ids: Vec<ObjectId>,
    numbers: BTreeMap<ObjectId, usize>,
}

impl<'a> PageIndex<'a> {
    /// Walk the page tree once. Use actual entries for allocation because
    /// the iterator's size hint includes counts supplied by the file.
    pub fn new(doc: &'a Document) -> Self {
        let mut ids = Vec::new();
        let mut numbers = BTreeMap::new();
        for id in doc.page_iter() {
            numbers.insert(id, ids.len());
            ids.push(id);
        }
        Self { doc, ids, numbers }
    }

    /// Read the page in display order, starting at zero. Missing page
    /// dictionaries have no annotations and keep their place in the file.
    pub fn page(&self, number: usize, geometry: PageGeometry) -> Page<'_> {
        Page {
            doc: self.doc,
            numbers: &self.numbers,
            annotations: pdf::annotations(self.doc, self.ids.get(number).copied()),
            number,
            geometry,
        }
    }

    pub fn headings(&self) -> Vec<outline::Heading> {
        outline::headings(self.doc, &self.numbers)
    }

    pub fn stamp_size(&self) -> Option<f32> {
        annotate::stamp_size_in(self.doc, self.ids.iter().copied())
    }

    pub fn revisions(&self) -> Vec<revisions::Row> {
        revisions::rows_in(self.doc, self.ids.iter().copied())
    }
}

/// Each reader sees the same original annotation slots. Reading them
/// separately lets inspection release each result before reading the next.
pub struct Page<'a> {
    doc: &'a Document,
    numbers: &'a BTreeMap<ObjectId, usize>,
    annotations: &'a [Object],
    number: usize,
    geometry: PageGeometry,
}

impl Page<'_> {
    pub fn notes(&self) -> Vec<annotate::Listed> {
        annotate::from_annotations(self.doc, self.geometry, self.number, self.annotations)
    }

    pub fn fields(&self) -> Vec<forms::Field> {
        forms::from_annotations(self.doc, self.geometry, self.annotations)
    }

    pub fn links(&self) -> Vec<links::Link> {
        links::from_annotations(self.doc, self.geometry, self.annotations, self.numbers)
    }
}

#[test]
fn indexed_lookups_need_no_second_page_tree_walk() {
    use lopdf::dictionary;

    let bytes = include_bytes!("../../../integration/sample.pdf").to_vec();
    let source = crate::render::Source::new(bytes.into()).unwrap();
    let g = source.geometry(0).unwrap();
    // Give the readers the indexed objects without a tree to walk. Any
    // lookup that re-enumerates the document would see no pages at all.
    let mut doc = Document::new();
    let id = doc.new_object_id();
    let link = dictionary! {
        "Subtype" => "Link", "Dest" => vec![id.into(), "Fit".into()],
        "Rect" => vec![10.into(), 10.into(), 20.into(), 20.into()],
        "BearSize" => 14,
    };
    let page = dictionary! { "Type" => "Page", "Annots" => vec![link.into()] };
    doc.objects.insert(id, page.into());
    let index = PageIndex {
        doc: &doc,
        ids: vec![(999, 0), id],
        numbers: BTreeMap::from([(id, 1)]),
    };
    assert!(index.page(0, g).links().is_empty());
    assert_eq!(index.page(1, g).links()[0].target, links::Target::Page(1));
    assert_eq!(index.stamp_size(), Some(14.0));
}
