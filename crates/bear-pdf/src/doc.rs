//! What the window needs to know about one version of a file, read in the background.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use bear_pdf_core::annotate::Listed;
use bear_pdf_core::forms::Field;
use bear_pdf_core::geometry::PageGeometry;
use bear_pdf_core::history::Bytes;
use bear_pdf_core::links::Link;
use bear_pdf_core::outline::Heading;
use bear_pdf_core::page_index::PageIndex;
use bear_pdf_core::render::Source;
use bear_pdf_core::revisions::Row;
use bear_pdf_core::text::{self, Line};
use bear_pdf_core::verify::{self, Signature};

pub struct DocInfo {
    pub source: Arc<Source>,
    pub pages: Vec<PageGeometry>,
    pub headings: Vec<Heading>,
    pub notes: Vec<Listed>,
    /// The lettering size the file's stamps and signatures use, if it has any.
    pub stamp_size: Option<f32>,
    /// The measuring scale the file keeps.
    pub scale: Option<(f32, String)>,
    /// The rows of the file's revision table.
    pub revisions: Vec<Row>,
    pub fields: Vec<(usize, Field)>,
    pub signatures: Vec<Signature>,
    pub links: Vec<(usize, Link)>,
    pub version: String,
    /// What the file says about itself, as names and values.
    pub details: Vec<(&'static str, String)>,
    /// Why the file cannot be changed, if it cannot.
    pub locked: Option<String>,
    lines: RefCell<HashMap<usize, Arc<Vec<Line>>>>,
}

/// The version written in the file's first line.
fn pdf_version(bytes: &[u8]) -> String {
    bytes
        .windows(5)
        .take(1024)
        .position(|w| w == b"%PDF-")
        .and_then(|at| bytes.get(at + 5..at + 8))
        .map(|v| String::from_utf8_lossy(v).into_owned())
        .unwrap_or_default()
}

impl DocInfo {
    pub fn read(bytes: &Bytes) -> bear_pdf_core::Result<Self> {
        let source = Arc::new(Source::new(bytes.clone())?);
        let pages = source.geometries();
        let mut headings = Vec::new();
        let mut notes = Vec::new();
        let mut fields = Vec::new();
        let mut signatures = Vec::new();
        let mut stamp_size = None;
        let mut found = Vec::new();
        let mut details = Vec::new();
        let (mut scale, mut revisions) = (None, Vec::new());
        let loaded = bear_pdf_core::load(bytes);
        if let Ok(doc) = &loaded {
            let index = PageIndex::new(doc);
            headings = index.headings();
            signatures = verify::signatures(doc, bytes);
            stamp_size = index.stamp_size();
            details = bear_pdf_core::details::read(doc);
            scale = bear_pdf_core::scale::read(doc);
            revisions = index.revisions();
            for (page, &g) in pages.iter().enumerate() {
                let entries = index.page(page, g);
                found.extend(entries.links().into_iter().map(|l| (page, l)));
                notes.extend(entries.notes());
                fields.extend(entries.fields().into_iter().map(|f| (page, f)));
            }
        }
        Ok(Self {
            headings,
            locked: loaded.err().map(|e| e.to_string()),
            version: pdf_version(bytes),
            source,
            pages,
            notes,
            stamp_size,
            scale,
            revisions,
            fields,
            signatures,
            links: found,
            details,
            lines: RefCell::default(),
        })
    }

    /// The lines of text of a page, found once.
    pub fn lines(&self, page: usize) -> Arc<Vec<Line>> {
        self.lines
            .borrow_mut()
            .entry(page)
            .or_insert_with(|| {
                let letters = text::letters(&self.source, page).unwrap_or_default();
                Arc::new(text::lines(letters))
            })
            .clone()
    }
}
