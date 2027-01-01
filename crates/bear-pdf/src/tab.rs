//! One open file: its versions, what has been read from it and where the person is in it.

use std::path::PathBuf;

use bear_pdf_core::compare::Change;
use bear_pdf_core::history::{Bytes, History};
use bear_pdf_core::protect::Protection;

use crate::doc::DocInfo;
use crate::pending::{AfterEdit, Saving};

/// Identifies one reading of one tab, even if the tabs move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision {
    pub tab: u64,
    pub version: u64,
}

/// How the size of the pages follows the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    /// The person has chosen a zoom.
    No,
    /// As a file opens: whole across, never larger than it is.
    Opening,
    Width,
    Page,
}

pub struct Tab {
    /// Tells tabs apart however they are moved or closed.
    pub id: u64,
    pub path: PathBuf,
    pub history: History,
    pub info: DocInfo,
    /// Counts the changes, so that pictures of older versions are not shown as current.
    pub version: u64,
    /// A change is being made in the background.
    pub busy: bool,
    pub(crate) after_edit: Option<AfterEdit>,
    pub(crate) saving: Option<Saving>,
    pub zoom: f32,
    pub page: usize,
    pub scroll_to: Option<usize>,
    pub fit: Fit,
    /// Quarter turns clockwise the pages are looked at with. The file is not changed.
    pub turn: u8,
    /// The pages chosen in the Pages view.
    pub chosen_pages: Vec<usize>,
    /// How the file is protected when saved.
    pub password: Option<Protection>,
    /// What differs from the file last compared with.
    pub changes: Option<Vec<Change>>,
    /// The person has agreed to changes that end the signatures' validity.
    pub may_break: bool,
    /// Points on the page to a unit of the drawing, and the unit, for measuring. Set here
    /// only where the file cannot keep it.
    pub scale: Option<(f32, String)>,
}

impl Tab {
    /// The measuring scale in use.
    pub fn measure(&self) -> Option<&(f32, String)> {
        self.scale.as_ref().or(self.info.scale.as_ref())
    }

    pub fn new(id: u64, path: PathBuf, bytes: Bytes, info: DocInfo) -> Self {
        Self {
            id,
            path,
            history: History::opened(bytes),
            info,
            version: 0,
            busy: false,
            after_edit: None,
            saving: None,
            zoom: 1.0,
            page: 0,
            scroll_to: None,
            fit: Fit::Opening,
            turn: 0,
            chosen_pages: Vec::new(),
            password: None,
            changes: None,
            may_break: false,
            scale: None,
        }
    }

    pub fn revision(&self) -> Revision {
        Revision {
            tab: self.id,
            version: self.version,
        }
    }

    pub fn working(&self) -> bool {
        self.busy || self.saving.is_some()
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled.pdf".to_string())
    }

    pub fn go_to(&mut self, page: usize) {
        let last = self.info.pages.len().saturating_sub(1);
        self.page = page.min(last);
        self.scroll_to = Some(self.page);
    }

    /// Takes a new reading of the current version.
    pub fn refresh(&mut self, info: DocInfo) {
        self.info = info;
        self.changes = None;
        self.version += 1;
        let count = self.info.pages.len();
        self.page = self.page.min(count.saturating_sub(1));
        self.chosen_pages.retain(|&p| p < count);
    }
}
