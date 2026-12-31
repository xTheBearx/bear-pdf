//! Making a file from pictures, and taking the pictures out of the open one.

use std::path::{Path, PathBuf};

use bear_pdf_core::pictures;
use egui::Ui;

use crate::app::App;
use crate::dialogs::Dialog;
use crate::jobs::{Done, Pick, unused_as, write_safely};
use crate::sheets::{self, Sheet};
use crate::widgets::{Look, bar_button};

/// The list of pictures, in the order of their pages.
pub fn body(app: &mut App, ui: &mut Ui) {
    sheets::file_list(ui, &mut app.from_pictures, true);
    let count = app.from_pictures.len();
    ui.horizontal(|ui| {
        if bar_button(ui, &app.theme, "Add pictures…", Look::Plain, true).clicked() {
            app.jobs.pick(Pick::Pictures);
        }
        ui.label(format!("{count} chosen"));
    });
}

fn make(files: &[PathBuf], target: &Path) -> Result<(), String> {
    let read = |file: &PathBuf| std::fs::read(file).map_err(|e| e.to_string());
    let data = files.iter().map(read).collect::<Result<Vec<_>, _>>()?;
    let out = pictures::to_pdf(&data).map_err(|e| e.to_string())?;
    write_safely(target, &out).map_err(|e| e.to_string())
}

pub fn start(app: &mut App) {
    if app.from_pictures.is_empty() {
        let why = "Add at least one picture.";
        return app.dialog = Some(Dialog::Error(why.to_string()));
    }
    let files = std::mem::take(&mut app.from_pictures);
    app.message = "◐ Making the file…".to_string();
    app.jobs.spawn(move || {
        let chosen = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .set_file_name("pictures.pdf")
            .save_file();
        let Some(target) = chosen else {
            return Done::Cancelled;
        };
        Done::Exported(make(&files, &target).map(|()| Some(target)))
    });
}

/// Writes each picture into `folder` and says what was done.
fn write(bytes: &[u8], folder: &Path, stem: &str) -> Result<String, String> {
    let taken = pictures::take_out(bytes).map_err(|e| e.to_string())?;
    for (n, (data, kind)) in taken.pictures.iter().enumerate() {
        let path = unused_as(folder, stem, &format!("picture{}", n + 1), kind);
        write_safely(&path, data).map_err(|e| e.to_string())?;
    }
    let mut report = format!("Pictures written: {}.", taken.pictures.len());
    if taken.left > 0 {
        let left = taken.left;
        report += &format!("\nStored in a way that cannot be taken out: {left}.");
    }
    Ok(report)
}

impl App {
    pub(crate) fn pictures_dialog(&mut self) {
        self.dialog = Some(Dialog::Form(Sheet::FromPictures));
    }

    pub(crate) fn take_pictures(&mut self) {
        if !self.may_export() {
            return;
        }
        let Some(tab) = self.tab() else {
            return;
        };
        let stem = tab.name().trim_end_matches(".pdf").to_string();
        let bytes = tab.history.current().clone();
        self.jobs.spawn(move || {
            let Some(folder) = rfd::FileDialog::new().pick_folder() else {
                return Done::Cancelled;
            };
            match write(&bytes, &folder, &stem) {
                Ok(report) => Done::Batched(report, folder),
                Err(e) => Done::Written(Err(e), folder),
            }
        });
    }
}
