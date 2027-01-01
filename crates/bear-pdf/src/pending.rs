//! Coordinates field drafts, background edits, saves and closing documents.

use std::path::{Path, PathBuf};

use bear_pdf_core::edit::Edit;
use bear_pdf_core::history::Bytes;

use crate::app::App;
use crate::command::Command;
use crate::dialogs::Dialog;
use crate::recovery;
use crate::tab::{Revision, Tab};

/// The tab owns the continuation, so moving it cannot retarget the command.
#[derive(Clone, Copy)]
pub(crate) enum AfterEdit {
    Close,
    Switch(u64),
    Save { choose: bool, close: bool },
    Run(Command),
}

pub(crate) struct Saving {
    revision: Revision,
    /// None while choosing a destination.
    path: Option<PathBuf>,
    close: bool,
}

impl Saving {
    pub(crate) fn new(revision: Revision, close: bool) -> Self {
        Self {
            revision,
            path: None,
            close,
        }
    }
}

impl App {
    pub(crate) fn has_draft(&self, tab: u64) -> bool {
        self.typed.keys().any(|&(owner, _)| owner == tab)
    }

    pub(crate) fn at_revision(&self, revision: Revision) -> bool {
        self.tab()
            .is_some_and(|t| t.revision() == revision && !t.working())
    }

    pub(crate) fn needs_attention(&self, tab: &Tab) -> bool {
        tab.working() || tab.history.is_unsaved() || self.has_draft(tab.id)
    }

    /// Commit text before the command can hide it or read the previous bytes.
    pub(crate) fn defer(&mut self, index: usize, action: AfterEdit) -> bool {
        let Some(tab) = self.tabs.get(index) else {
            return true;
        };
        if tab.saving.is_some() {
            if matches!(action, AfterEdit::Close)
                && let Some(request) = &mut self.tabs[index].saving
            {
                request.close = true;
            }
            return true;
        }
        if tab.busy {
            self.tabs[index].after_edit = Some(action);
            self.message = "Waiting for the change to finish…".into();
            return true;
        }
        let draft = self.typed.iter().find(|&(&(owner, _), _)| owner == tab.id);
        let Some((&(_, id), text)) = draft else {
            return false;
        };
        if index != self.active || !self.can_change() {
            self.message = "Finish editing the form field first".into();
            return true;
        }
        let value = text.clone();
        self.tabs[index].after_edit = Some(action);
        self.apply(Edit::FillField { id, value });
        true
    }

    /// Resume only after the new bytes and their page and field data agree.
    pub(crate) fn edited(&mut self, id: u64, success: bool) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let next = self.tabs[index].after_edit.take();
        if !success {
            self.quit_requested = false;
            return;
        }
        if self.active == index {
            self.find.forget();
        }
        match next {
            Some(AfterEdit::Save { choose, close }) => {
                self.save_tab(id, choose, close);
            }
            Some(AfterEdit::Close) => self.ask_close(index),
            Some(AfterEdit::Switch(dest)) if index == self.active => {
                if let Some(to) = self.tabs.iter().position(|t| t.id == dest) {
                    self.choose_tab(to);
                }
            }
            Some(AfterEdit::Run(command)) if index == self.active => {
                self.run(&self.jobs.ctx(), command);
            }
            _ => {}
        }
    }

    /// Every save, including Save All, goes through the same checks.
    pub(crate) fn save_tab(&mut self, id: u64, choose: bool, close: bool) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        if self.defer(index, AfterEdit::Save { choose, close }) {
            return;
        }
        let t = &mut self.tabs[index];
        t.saving = Some(Saving::new(t.revision(), close));
        // Old recovery records can lack the original working directory.
        if choose || !t.path.is_absolute() {
            self.jobs.pick_save(id, t.name());
        } else {
            let path = t.path.clone();
            self.save_to(id, Some(path));
        }
    }

    pub(crate) fn in_use(&self, path: &Path, except: u64) -> bool {
        self.tabs.iter().any(|t| {
            let writing = t.saving.as_ref().and_then(|s| s.path.as_deref());
            t.id != except && (t.path == path || writing == Some(path))
        })
    }

    fn cancel_save(&mut self, index: usize) {
        self.tabs[index].saving = None;
        self.quitting = false;
        self.quit_requested = false;
    }

    pub(crate) fn save_to(&mut self, id: u64, path: Option<PathBuf>) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let t = &self.tabs[index];
        let Some(request) = &t.saving else { return };
        if request.path.is_some() {
            return;
        }
        let Some(path) = path else {
            self.cancel_save(index);
            self.message = "Save cancelled".into();
            return;
        };
        if !path.is_absolute() || self.in_use(&path, id) || request.revision != t.revision() {
            self.cancel_save(index);
            self.dialog = Some(Dialog::Error(
                "Choose a full path that is not in use by another tab.".into(),
            ));
            return;
        }
        let t = &mut self.tabs[index];
        if let Some(request) = &mut t.saving {
            request.path = Some(path.clone());
            self.message = "◐ Saving…".into();
            let bytes = t.history.current().clone();
            self.jobs.save(id, path, bytes, t.password.clone());
        }
    }

    pub(crate) fn saved(
        &mut self,
        id: u64,
        path: PathBuf,
        bytes: Bytes,
        result: Result<(), String>,
    ) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let tab = &self.tabs[index];
        let Some(request) = &tab.saving else { return };
        if request.path.as_ref() != Some(&path) {
            return;
        }
        let close = request.close;
        let current = request.revision == tab.revision()
            && std::sync::Arc::ptr_eq(&bytes, tab.history.current());
        if let Err(e) = result {
            self.cancel_save(index);
            return self.report(Err(e), "", "Not saved");
        }
        if !current || tab.busy || self.has_draft(id) {
            self.cancel_save(index);
            self.tabs[index].history.mark_unsaved();
            self.message = "Newer changes still need saving".into();
            return;
        }
        self.finish_save(index, path, &bytes, close);
    }

    fn finish_save(&mut self, index: usize, path: PathBuf, bytes: &Bytes, close: bool) {
        let tab = &mut self.tabs[index];
        tab.saving = None;
        if tab.history.is_unsaved() {
            recovery::drop_copy(&tab.path);
        }
        tab.path = path.clone();
        tab.history.mark_saved(bytes);
        self.recent.add(&path, tab.page, tab.info.pages.len());
        self.wrote("✓ Saved", path);
        if close {
            self.close(index);
        }
    }

    pub(crate) fn finish_close(&mut self, target: Revision, save: bool) {
        let index = self.tabs.iter().position(|t| t.revision() == target);
        let Some(index) = index else {
            return;
        };
        if self.tabs[index].working() || self.has_draft(target.tab) {
            return;
        }
        if save {
            self.save_tab(target.tab, false, true);
        } else {
            self.close(index);
        }
    }

    pub(crate) fn finish_quit(&mut self, ctx: &egui::Context, save: bool) {
        if self
            .tabs
            .iter()
            .any(|t| t.working() || self.has_draft(t.id))
        {
            self.message = "Finish the pending changes before quitting.".into();
            return;
        }
        self.quitting = true;
        if !save {
            for index in (0..self.tabs.len()).rev() {
                self.close(index);
            }
        }
        self.handle_close(ctx);
    }

    /// Save one file at a time, as legacy paths may each need a picker.
    fn continue_quit(&mut self, ctx: &egui::Context, requested: bool) {
        let working = self.tabs.iter().any(Tab::working);
        let dirty = self.tabs.iter().find(|t| t.history.is_unsaved());
        if requested && (working || dirty.is_some()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if working {
            return;
        }
        if let Some(t) = dirty {
            self.save_tab(t.id, false, false);
        } else if !requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Called each frame, including after the last worker wakes the window.
    pub(crate) fn handle_close(&mut self, ctx: &egui::Context) {
        let requested = ctx.input(|i| i.viewport().close_requested());
        if self.quitting {
            return self.continue_quit(ctx, requested);
        }
        if requested {
            let pending = self.tabs.iter().any(|t| self.needs_attention(t));
            if !pending && self.tools.typing.is_none() {
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.dialog.is_some() || self.hold_for_typing() {
                return;
            }
            self.quit_requested = true;
        }
        if self.quit_requested && !self.tabs.iter().any(Tab::working) {
            self.quit_requested = false;
            self.ask_quit(ctx);
        }
    }

    fn ask_quit(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() {
            return;
        }
        if let Some(t) = self.tab()
            && self.has_draft(t.id)
        {
            self.defer(self.active, AfterEdit::Run(Command::Quit));
        } else if self.tabs.iter().any(|t| t.history.is_unsaved()) {
            self.dialog = Some(Dialog::ConfirmQuit);
        } else if self.typed.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
