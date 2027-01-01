//! Commands for whole files: recognition, size, passwords, comparison and batches.

use std::path::PathBuf;

use bear_pdf_core::compare::Change;
use bear_pdf_core::edit::Edit;
use bear_pdf_core::protect::Protection;
use bear_pdf_core::publish;

use crate::app::{App, SideTab};
use crate::command::Command;
use crate::dialogs::Dialog;
use crate::jobs::Pick;
use crate::marking::What;
use crate::recovery;
use crate::sheets::{self, Sheet};
use crate::tab::Revision;

impl App {
    pub(crate) fn run_extra(&mut self, command: Command) {
        match command {
            Command::Recognise => self.apply(Edit::Recognise),
            Command::Reduce => self.document_sheet(Sheet::Reduce),
            Command::Password => self.password_command(),
            Command::Compare => {
                if let Some(tab) = self.tab() {
                    self.jobs.pick(Pick::Compare(tab.revision()));
                }
            }
            Command::Batch => self.dialog = Some(Dialog::Form(Sheet::Batch)),
            _ => {}
        }
    }

    pub(crate) fn run_marking(&mut self, command: Command) {
        self.mark_dialog(match command {
            Command::PageNumbers => What::Numbers,
            Command::Watermark => What::Watermark,
            Command::Crop => What::Crop,
            _ => What::Size,
        });
    }

    pub(crate) fn run_export(&mut self, command: Command) {
        match command {
            Command::ExportMarkups => self.export_markups(),
            Command::ExportPictures => self.export_pictures(),
            Command::ExportText => self.export_text(),
            _ => self.show_details(),
        }
    }

    /// Writes a copy in which the markups are fixed in the pages.
    pub(crate) fn publish(&mut self) {
        if let Some(tab) = self.tab() {
            let name = format!("{}-published.pdf", tab.name().trim_end_matches(".pdf"));
            let bytes = tab.history.current().clone();
            self.jobs.pick_flat(bytes, tab.password.clone(), name);
        }
    }

    pub(crate) fn export_markups(&mut self) {
        let Some(tab) = self.tab() else {
            return;
        };
        if tab.password.is_some() {
            let why = "The list would not be protected, so it is not written for a protected file.";
            return self.dialog = Some(Dialog::Error(why.to_string()));
        }
        let name = format!("{}-markups.csv", tab.name().trim_end_matches(".pdf"));
        self.jobs.pick_csv(publish::csv(&tab.info.notes), name);
    }

    /// Unlocks a file that can only be read, or else sets the password it is saved with.
    fn password_command(&mut self) {
        let Some(tab) = self.tab() else {
            return;
        };
        let sheet = if tab.info.locked.is_some() {
            Sheet::unlock(tab.path.clone(), None, false)
        } else if tab.info.signatures.is_empty() {
            Sheet::protect(tab.password.as_ref())
        } else {
            let why = "A signed file cannot be given a password without spoiling its signature.";
            return self.dialog = Some(Dialog::Error(why.to_string()));
        };
        self.document_sheet(sheet);
    }

    /// Sets or, with `None`, removes the password of the open file.
    pub(crate) fn set_password(&mut self, password: Option<Protection>) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if tab.working() {
            return;
        }
        tab.version += 1;
        tab.password = password;
        tab.history.mark_unsaved();
        let kept = recovery::keep(&tab.path, tab.history.current(), tab.password.as_ref());
        self.message = match kept {
            Ok(()) => "✓ Save the file to put this into effect".to_string(),
            Err(e) => format!("× No recovery copy could be written: {e}"),
        };
    }

    /// Asks for the password of the next file that is waiting for one.
    pub(crate) fn ask_password(&mut self) {
        if self.dialog.is_none()
            && let Some((path, from, wrong)) = self.locked.pop()
        {
            self.dialog = Some(Dialog::Form(Sheet::unlock(path, from, wrong)));
        }
    }

    pub(crate) fn picked_extra(&mut self, what: Pick, paths: Vec<PathBuf>) {
        match what {
            Pick::Compare(target) if self.at_revision(target) => {
                if let (Some(other), Some(tab)) = (paths.into_iter().next(), self.tab()) {
                    let current = tab.history.current().clone();
                    let id = tab.revision();
                    let watch = self.watch(self.jobs.ctx(), "Comparing", "step");
                    self.jobs.compare(id, other, current, watch);
                    self.message = "Ready".to_string();
                }
            }
            Pick::BatchFiles => {
                if !paths.is_empty() {
                    self.batch.files = paths;
                }
                self.dialog = Some(Dialog::Form(Sheet::Batch));
            }
            Pick::Pictures => {
                self.from_pictures.extend(paths);
                self.pictures_dialog();
            }
            Pick::Folder => {
                if let Some(folder) = paths.into_iter().next() {
                    self.batch.folder = Some(folder);
                }
                self.dialog = Some(Dialog::Form(Sheet::Batch));
            }
            _ => {}
        }
    }

    pub(crate) fn compared(&mut self, id: Revision, result: Result<Vec<Change>, String>) {
        let active = self.tab().is_some_and(|t| t.id == id.tab);
        let Some(tab) = self.tabs.iter_mut().find(|t| t.revision() == id && !t.busy) else {
            return;
        };
        match result {
            Ok(changes) if !active => tab.changes = Some(changes),
            Ok(changes) if changes.is_empty() => {
                tab.changes = Some(changes);
                self.message = "✓ No differences".to_string();
                self.dialog = Some(sheets::note(
                    "No differences",
                    "The two files have the same words and look the same.".to_string(),
                ));
            }
            Ok(changes) => {
                self.message = format!("✓ {} differences", changes.len());
                tab.changes = Some(changes);
                self.side_tab = SideTab::Changes;
                self.side_open = true;
            }
            Err(e) => self.dialog = Some(Dialog::Error(e)),
        }
    }
}
