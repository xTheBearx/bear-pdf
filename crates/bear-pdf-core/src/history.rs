//! Holds the versions of an open file for undo, redo and knowing what is unsaved.

use std::sync::Arc;

/// The most versions kept, and the most bytes they may take together.
const MAX_VERSIONS: usize = 100;
const MAX_BYTES: usize = 512 * 1024 * 1024;

pub type Bytes = Arc<Vec<u8>>;

pub struct History {
    past: Vec<Bytes>,
    current: Bytes,
    future: Vec<Bytes>,
    saved: Option<Bytes>,
}

impl History {
    /// A file as it was opened from disk.
    pub fn opened(bytes: Bytes) -> Self {
        Self {
            past: Vec::new(),
            saved: Some(bytes.clone()),
            current: bytes,
            future: Vec::new(),
        }
    }

    pub fn current(&self) -> &Bytes {
        &self.current
    }

    pub fn push(&mut self, next: Vec<u8>) {
        let previous = std::mem::replace(&mut self.current, Arc::new(next));
        self.past.push(previous);
        self.future.clear();
        self.trim();
    }

    fn trim(&mut self) {
        let mut total: usize = self.past.iter().map(|v| v.len()).sum();
        while self.past.len() > 1 && (self.past.len() > MAX_VERSIONS || total > MAX_BYTES) {
            total -= self.past.remove(0).len();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.past.pop() {
            self.future
                .push(std::mem::replace(&mut self.current, previous));
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.current, next));
        }
    }

    pub fn is_unsaved(&self) -> bool {
        self.saved
            .as_ref()
            .is_none_or(|s| !Arc::ptr_eq(s, &self.current))
    }

    /// Records that `bytes` are now what is on disk.
    pub fn mark_saved(&mut self, bytes: &Bytes) {
        self.saved = Some(bytes.clone());
    }

    /// Marks the current version as not being on disk, as after recovery.
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }
}
