//! The files opened lately, with the page each was left at. Only their places on this
//! computer are kept, never anything in them, and the person can clear or switch off the list.

use std::path::{Path, PathBuf};

const MOST: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// The page last read, from 0.
    pub page: usize,
    pub pages: usize,
    /// The file was not there when last looked for.
    pub missing: bool,
}

pub struct Recent {
    pub on: bool,
    /// The newest first.
    pub files: Vec<Entry>,
}

impl Recent {
    /// Reads what `stored` wrote. Nothing is kept while the list is off.
    pub fn read(on: bool, stored: Option<&str>) -> Self {
        let values: Vec<(PathBuf, usize, usize)> = stored
            .filter(|_| on)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let files = values
            .into_iter()
            .filter(|(path, _, _)| path.is_absolute())
            .take(MOST)
            .map(|(path, page, pages)| Entry {
                missing: !path.exists(),
                path,
                page,
                pages,
            })
            .collect();
        Self { on, files }
    }

    pub fn stored(&self) -> String {
        let values: Vec<_> = self
            .files
            .iter()
            .map(|e| (&e.path, e.page, e.pages))
            .collect();
        // A path that is not text cannot be written down: the list is then left empty.
        serde_json::to_string(&values).unwrap_or_default()
    }

    /// The page a file was left at.
    pub fn page_of(&self, path: &Path) -> Option<usize> {
        let entry = self.files.iter().find(|e| e.path == path)?;
        Some(entry.page)
    }

    /// Puts a file at the head of the list.
    pub fn add(&mut self, path: &Path, page: usize, pages: usize) {
        if !self.on || !path.is_absolute() {
            return;
        }
        self.files.retain(|e| e.path != path);
        self.files.insert(
            0,
            Entry {
                path: path.to_path_buf(),
                page,
                pages,
                missing: false,
            },
        );
        self.files.truncate(MOST);
    }

    /// Notes where a file is left, without moving it in the list.
    pub fn leave(&mut self, path: &Path, page: usize, pages: usize) {
        if let Some(entry) = self.files.iter_mut().find(|e| e.path == path) {
            entry.page = page;
            entry.pages = pages;
            entry.missing = !path.exists();
        }
    }

    pub fn switch(&mut self) {
        self.on = !self.on;
        if !self.on {
            self.files.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_comes_first_and_the_list_stays_short() {
        let mut recent = Recent::read(true, None);
        for n in 0..12 {
            recent.add(&std::env::temp_dir().join(format!("a/{n}.pdf")), n, 20);
        }
        let fifth = std::env::temp_dir().join("a/5.pdf");
        recent.add(&fifth, 7, 20);
        assert_eq!(recent.files.len(), MOST);
        assert_eq!(recent.files[0].path, fifth.as_path());
        let again = Recent::read(true, Some(&recent.stored()));
        assert_eq!(again.page_of(fifth.as_path()), Some(7));
        assert!(again.files[0].missing);
    }

    #[test]
    fn switching_off_forgets_and_keeps_nothing() {
        let mut recent = Recent::read(true, None);
        recent.add(Path::new("/a.pdf"), 0, 1);
        recent.switch();
        recent.add(Path::new("/b.pdf"), 0, 1);
        assert!(recent.files.is_empty());
    }
}
