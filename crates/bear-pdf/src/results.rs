//! Takes in what the background jobs finished: files read, changes made, things saved.

use std::path::PathBuf;

use bear_pdf_core::Error;
use bear_pdf_core::edit::Edit;
use bear_pdf_core::geometry::Rect;
use bear_pdf_core::history::Bytes;
use bear_pdf_core::protect::Protection;

use crate::app::App;
use crate::diagnostics;
use crate::dialogs::Dialog;
use crate::doc::DocInfo;
use crate::find::Searched;
use crate::jobs::{Done, Pick};
use crate::pick;
use crate::sheets;
use crate::tab::Tab;
use crate::tools::Chosen;
use crate::tools::Editing;

impl App {
    pub(crate) fn take_done(&mut self, done: Done) {
        match done {
            Done::Read {
                path,
                result,
                recovered,
                password,
            } => self.opened(path, result, recovered, password),
            done @ (Done::Locked { .. }
            | Done::Compared { .. }
            | Done::Batched(..)
            | Done::Written(..)
            | Done::Keys(_)
            | Done::IdentityMade(_)
            | Done::Cancelled) => {
                self.take_file_done(done);
            }
            Done::Changed {
                tab,
                base,
                change,
                result,
            } => self.changed(tab, &base, change, result),
            Done::Reread { tab, bytes, result } => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab)
                    && std::sync::Arc::ptr_eq(t.history.current(), &bytes)
                {
                    t.busy = false;
                    let success = result.is_ok();
                    match result {
                        Ok(info) => t.refresh(info),
                        Err(e) => self.dialog = Some(Dialog::Error(e)),
                    }
                    self.edited(tab, success);
                }
            }
            Done::Saved {
                tab,
                path,
                bytes,
                result,
            } => self.saved(tab, path, bytes, result),
            Done::Picked { what, paths } => self.picked(what, paths),
            Done::SaveAs { tab, path } => self.save_to(tab, path),
            Done::ExportTo {
                bytes,
                pages,
                path,
                password,
            } => {
                self.jobs.export(bytes, pages, path, password);
            }
            Done::Exported(result) => self.exported(result),
            Done::Printed(result) => self.report(result, "✓ Sent to the printer", "Not printed"),
            Done::Found { wanted, hits } => self.found(wanted, hits),
            Done::RunFound { tab, page, result } => match result {
                Ok(run) if self.at_revision(tab) => {
                    let text = run.text.clone();
                    self.tools.editing = Some(Editing { page, run, text });
                }
                Ok(_) => {}
                Err(e) => self.message = format!("× {e}"),
            },
        }
    }

    /// What the jobs on whole files finished.
    fn take_file_done(&mut self, done: Done) {
        match done {
            Done::Locked { path, from, wrong } => self.locked.push((path, from, wrong)),
            Done::Compared { tab, result } => self.compared(tab, result),
            Done::Keys(search) => self.keys.finished(search),
            Done::IdentityMade(made) => self.identity_made(made),
            Done::Cancelled => self.message = "Ready".to_string(),
            Done::Written(result, folder) => self.files_written(result, folder),
            Done::Batched(report, folder) => {
                self.wrote("✓ Done", folder);
                self.dialog = Some(sheets::note("Finished", report));
            }
            _ => {}
        }
    }

    fn exported(&mut self, result: Result<Option<PathBuf>, String>) {
        match result {
            Ok(Some(path)) => self.wrote("✓ Saved", path),
            result => self.report(result.map(drop), "✓ Done", "Not saved"),
        }
    }

    pub(crate) fn report(&mut self, result: Result<(), String>, good: &str, bad: &str) {
        match result {
            Ok(()) => self.message = good.to_string(),
            Err(e) => {
                diagnostics::record("file", bad);
                self.message = format!("× {bad}");
                self.dialog = Some(Dialog::Error(e));
            }
        }
    }

    fn opened(
        &mut self,
        path: PathBuf,
        result: Result<(Bytes, DocInfo), String>,
        recovered: bool,
        password: Option<Protection>,
    ) {
        match result {
            Ok((bytes, info)) => {
                let path = if recovered || path.is_absolute() {
                    path
                } else {
                    match std::path::absolute(&path) {
                        Ok(path) => path,
                        Err(e) => return self.dialog = Some(Dialog::Error(e.to_string())),
                    }
                };
                if let Some(index) = self.tabs.iter().position(|t| t.path == path) {
                    // The file is open already. Recovered work takes the place of a tab
                    // with nothing to lose; otherwise the open tab is shown.
                    // So does a file unlocked with its password.
                    let unlocked = password.is_some() && self.tabs[index].info.locked.is_some();
                    if !(recovered || unlocked)
                        || self.needs_attention(&self.tabs[index])
                        || self.dialog.is_some()
                    {
                        if self.dialog.is_none() {
                            self.choose_tab(index);
                        }
                        return;
                    }
                    self.pictures.forget(self.tabs.remove(index).id);
                    if index < self.active {
                        self.active -= 1;
                    } else if index == self.active {
                        self.tools.clear();
                        self.find.forget();
                        self.active = self.active.min(self.tabs.len().saturating_sub(1));
                    }
                }
                // Save As may have reserved the destination while reading.
                if self.in_use(&path, self.next_tab) {
                    self.message = "Save in progress. Open the file again when it finishes.".into();
                    return;
                }
                eprintln!("bear-pdf: opened {}", path.display());
                let mut tab = Tab::new(self.next_tab, path, bytes, info);
                tab.password = password;
                if recovered {
                    tab.history.mark_unsaved();
                }
                // Read on from where the file was left.
                let count = tab.info.pages.len();
                if let Some(page) = self.recent.page_of(&tab.path) {
                    tab.go_to(page);
                }
                self.recent.add(&tab.path, tab.page, count);
                self.next_tab += 1;
                self.tabs.push(tab);
                if self.dialog.is_none() {
                    self.choose_tab(self.tabs.len() - 1);
                }
                self.message = "Ready".to_string();
            }
            Err(e) => {
                diagnostics::record("open", "a file could not be opened");
                let text = format!("{} could not be opened.\n{e}", path.display());
                self.dialog = Some(Dialog::Error(text));
            }
        }
    }

    fn changed(
        &mut self,
        id: u64,
        base: &Bytes,
        change: Edit,
        result: Result<(Vec<u8>, DocInfo), Error>,
    ) {
        let active = self.tab().is_some_and(|t| t.id == id);
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if !std::sync::Arc::ptr_eq(tab.history.current(), base) {
            return;
        }
        tab.busy = false;
        let success = result.is_ok();
        match result {
            Ok((bytes, info)) => {
                tab.history.push(bytes);
                tab.refresh(info);
                if let Edit::FillField { id: field, value } = &change {
                    let key = (id, *field);
                    if self.typed.get(&key) == Some(value) {
                        self.typed.remove(&key);
                    }
                }
                if matches!(change, Edit::PageSize { .. }) {
                    tab.scale = None;
                }
                if active {
                    // A mark that was moved or changed stays chosen.
                    let kept = self.tools.picked.take();
                    self.tools.clear();
                    self.tools.picked = kept.filter(|_| pick::keeps_numbering(&change));
                    self.message = "✓ Done".to_string();
                }
            }
            Err(Error::Letters(letters))
                if active
                    && self.dialog.is_none()
                    && matches!(
                        change,
                        Edit::ReplaceText {
                            standard_font: false,
                            ..
                        }
                    ) =>
            {
                self.message = "× Not changed".to_string();
                self.dialog = Some(Dialog::OtherFont(tab.revision(), letters, change));
            }
            // Cancelled work shows nothing.
            Err(Error::Cancelled) => self.message = "Ready".to_string(),
            Err(e) => {
                self.message = "× Not changed".to_string();
                self.dialog = Some(Dialog::Error(e.to_string()));
            }
        }
        self.edited(id, success);
    }

    fn picked(&mut self, what: Pick, paths: Vec<PathBuf>) {
        match what {
            Pick::Open => {
                for path in paths {
                    self.jobs.read(path, None);
                }
                return;
            }
            Pick::BatchFiles | Pick::Folder | Pick::Compare(_) | Pick::Pictures => {
                return self.picked_extra(what, paths);
            }
            _ => {}
        }
        let Some(path) = paths.first() else {
            return;
        };
        let data = match std::fs::read(path) {
            Ok(data) => std::sync::Arc::new(data),
            Err(e) => return self.dialog = Some(Dialog::Error(e.to_string())),
        };
        match what {
            Pick::Picture => self.tools.picture = Some(data),
            Pick::Signature => self.tools.signature = Some(data),
            Pick::InsertFile(target, at) => {
                if self.at_revision(target) {
                    self.apply(Edit::Insert { data, at });
                } else {
                    self.message = "The document changed. Choose Insert again.".into();
                }
            }
            Pick::Certificate => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.tools.certificate = Some(Chosen::File(name.into_owned(), data));
            }
            Pick::Open | Pick::Compare(_) | Pick::BatchFiles | Pick::Folder | Pick::Pictures => {}
        }
    }

    fn found(&mut self, wanted: Searched, hits: Vec<(usize, Rect)>) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        let (query, match_case, tab, version) = &wanted;
        if t.id != *tab
            || t.version != *version
            || t.busy
            || *query != self.find.query
            || *match_case != self.find.match_case
        {
            return;
        }
        self.message = match hits.len() {
            0 => format!("“{query}” was not found"),
            n => format!("1 of {n} found"),
        };
        if let Some(&(page, _)) = hits.first() {
            t.go_to(page);
        }
        self.find.hits = hits;
        self.find.current = 0;
        self.find.searched = Some(wanted);
    }
}
