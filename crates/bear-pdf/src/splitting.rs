//! Splitting the open file into several new ones, by ranges or every so many pages.

use std::path::PathBuf;

use bear_pdf_core::history::Bytes;
use bear_pdf_core::{Result, edit, split};
use egui::{TextEdit, Ui};

use crate::app::App;
use crate::dialogs::Dialog;
use crate::jobs::{Done, unused, write_protected};
use crate::progress::Running;
use crate::sheets::Sheet;

/// What has been typed into the dialog.
pub struct SplitForm {
    by_ranges: bool,
    every: String,
    ranges: String,
}

impl Default for SplitForm {
    fn default() -> Self {
        Self {
            by_ranges: false,
            every: "1".to_string(),
            ranges: String::new(),
        }
    }
}

impl SplitForm {
    fn parts(&self, count: usize) -> Result<Vec<Vec<usize>>> {
        if self.by_ranges {
            split::ranges(&self.ranges, count)
        } else {
            split::every(self.every.trim().parse().unwrap_or(0), count)
        }
    }
}

pub fn body(ui: &mut Ui, form: &mut SplitForm) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.by_ranges, false, "Every");
        let field = TextEdit::singleline(&mut form.every).desired_width(40.0);
        if ui.add(field).gained_focus() {
            form.by_ranges = false;
        }
        ui.label("pages");
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.by_ranges, true, "Ranges");
        let field = TextEdit::singleline(&mut form.ranges).hint_text("1-3, 4-6, 9");
        if ui.add(field).gained_focus() {
            form.by_ranges = true;
        }
    });
}

/// Writes each part under a name that nothing has yet.
fn write(
    bytes: &Bytes,
    parts: &[Vec<usize>],
    folder: &std::path::Path,
    stem: &str,
    password: Option<&str>,
    running: &Running,
) -> std::result::Result<usize, String> {
    for (done, pages) in parts.iter().enumerate() {
        if !running.0.step(done, parts.len()) {
            return Ok(done);
        }
        let out = edit::extract(bytes, pages).map_err(|e| e.to_string())?;
        let path = unused(folder, stem, &format!("part{}", done + 1));
        write_protected(&path, &out, password)?;
    }
    Ok(parts.len())
}

pub fn start(app: &mut App, form: SplitForm) {
    let Some(tab) = app.tab() else {
        return;
    };
    let parts = match form.parts(tab.info.pages.len()) {
        Ok(parts) => parts,
        Err(e) => return app.dialog = Some(Dialog::Error(e.to_string())),
    };
    let stem = tab.name().trim_end_matches(".pdf").to_string();
    let bytes = tab.history.current().clone();
    let password = tab.password.clone();
    let watch = app.watch(app.jobs.ctx(), "Splitting", "file");
    watch.starts_after_asking();
    app.message = "◐ Choose a folder for the new files…".to_string();
    app.jobs.spawn(move || {
        let running = Running(watch);
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return Done::Cancelled;
        };
        let result = write(
            &bytes,
            &parts,
            &folder,
            &stem,
            password.as_deref(),
            &running,
        );
        Done::Written(result, folder)
    });
}

impl App {
    pub(crate) fn split_dialog(&mut self) {
        self.dialog = Some(Dialog::Form(Sheet::Split(SplitForm::default())));
    }

    pub(crate) fn files_written(
        &mut self,
        result: std::result::Result<usize, String>,
        to: PathBuf,
    ) {
        match result {
            Ok(count) => {
                let s = if count == 1 { "" } else { "s" };
                self.wrote(&format!("✓ {count} file{s} written"), to);
            }
            Err(e) => {
                self.message = "× Not saved".to_string();
                self.dialog = Some(Dialog::Error(e));
            }
        }
    }
}
