//! Bounds undo memory and remembers each revision’s last page.

use std::sync::{Arc, Weak};

use bear_pdf_core::{history::Bytes, render::Source};

const MAX_UNDO: usize = 24;
const MAX_BYTES: usize = 64 * 1024 * 1024;

pub(super) struct Revision {
    pub bytes: Bytes,
    pub page: usize,
}

pub(super) struct Versions {
    entries: Vec<Revision>,
    index: usize,
    saved: Weak<Vec<u8>>,
    exporting: Option<Weak<Vec<u8>>>,
}

impl Versions {
    pub fn new(bytes: Bytes) -> Self {
        let saved = Arc::downgrade(&bytes);
        Self {
            entries: vec![Revision { bytes, page: 0 }],
            index: 0,
            saved,
            exporting: None,
        }
    }

    pub fn current(&self) -> &Revision {
        &self.entries[self.index]
    }

    pub fn select(&mut self, page: usize) {
        self.entries[self.index].page = page;
    }

    pub fn dirty(&self) -> bool {
        !self.saved.ptr_eq(&Arc::downgrade(&self.current().bytes))
    }

    pub fn recovered(&mut self) {
        self.saved = Weak::new();
    }

    // The system's export sheet can outlive a page change or edit.
    pub fn prepare_save(&mut self) {
        self.exporting = Some(Arc::downgrade(&self.current().bytes));
    }

    pub fn cancel_save(&mut self) {
        self.exporting = None;
    }

    pub fn saved(&mut self) -> Result<(), String> {
        self.saved = self.exporting.take().ok_or("No copy is being saved.")?;
        Ok(())
    }

    pub fn push(&mut self, bytes: Bytes, page: usize) {
        self.entries.truncate(self.index + 1);
        self.entries.push(Revision { bytes, page });
        let mut total: usize = self.entries.iter().map(|v| v.bytes.len()).sum();
        // A single version is always at most half the total budget.
        while self.entries.len() > MAX_UNDO + 1 || total > MAX_BYTES {
            total -= self.entries.remove(0).bytes.len();
        }
        self.index = self.entries.len() - 1;
    }

    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    pub fn can_redo(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    pub fn step(&mut self, by: isize) -> Result<Source, String> {
        let index = self
            .index
            .checked_add_signed(by)
            .filter(|&index| index < self.entries.len())
            .ok_or("That version is unavailable.")?;
        let source = super::guard::validated_source(&self.entries[index].bytes)?;
        crate::budget::checkpoint()?;
        self.index = index;
        Ok(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_limit_can_evict_versions_before_the_count_limit() {
        // Reuse a buffer so the test need not consume the entire budget.
        let revision = Arc::new(vec![0; MAX_BYTES / 16]);
        let mut versions = Versions::new(revision.clone());
        for page in 1..=18 {
            versions.push(revision.clone(), page);
        }
        assert_eq!(versions.entries.len(), 16);
        assert_eq!(versions.entries[0].page, 3);
        assert_eq!(versions.current().page, 18);
    }
}
