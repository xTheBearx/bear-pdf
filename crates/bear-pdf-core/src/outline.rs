//! Reads a file's table of contents.

/// One heading and the page (from 0) it leads to.
#[derive(Debug, Clone)]
pub struct Heading {
    pub level: usize,
    pub title: String,
    pub page: usize,
}

/// The headings in order; empty when the file has none.
pub fn read(bytes: &[u8]) -> Vec<Heading> {
    let Ok(doc) = crate::pdf::load(bytes) else {
        return Vec::new();
    };
    let Ok(contents) = doc.get_toc() else {
        return Vec::new();
    };
    contents
        .toc
        .into_iter()
        .map(|t| Heading {
            level: t.level.saturating_sub(1),
            title: t.title,
            page: t.page.saturating_sub(1),
        })
        .collect()
}
