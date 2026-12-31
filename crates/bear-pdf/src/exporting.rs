//! Writing pages out as pictures or text, and showing what a file says about itself.

use std::path::Path;
use std::sync::Arc;

use bear_pdf_core::export;
use bear_pdf_core::history::Bytes;
use bear_pdf_core::render::Source;
use egui::{Align, Layout, ScrollArea, Ui};

use crate::app::App;
use crate::dialogs::Dialog;
use crate::jobs::{Done, unused_as, write_safely};
use crate::progress::{Running, Watch};
use crate::sheets::Sheet;

const REFUSED: &str =
    "What is written would not be protected, so it is not written for a protected file.";

/// What has been chosen for pictures of pages.
pub struct PictureForm {
    jpeg: bool,
    /// Dots to the inch.
    dots: u16,
    chosen_only: bool,
    chosen: Vec<usize>,
}

pub fn body(ui: &mut Ui, form: &mut PictureForm) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.jpeg, false, "PNG");
        ui.radio_value(&mut form.jpeg, true, "JPEG");
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.dots, 150, "150 dpi");
        ui.radio_value(&mut form.dots, 300, "300 dpi");
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.chosen_only, false, "All pages");
        let words = match form.chosen.as_slice() {
            [page] => format!("Page {}", page + 1),
            pages => format!("The {} chosen pages", pages.len()),
        };
        ui.radio_value(&mut form.chosen_only, true, words);
    });
}

pub fn details_body(ui: &mut Ui, details: &[(&str, String)]) {
    let area = ScrollArea::vertical().max_height(300.0);
    area.auto_shrink([false, true]).show(ui, |ui| {
        for (name, value) in details {
            ui.horizontal_top(|ui| {
                let size = egui::vec2(90.0, ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
                    ui.set_min_width(size.x);
                    ui.weak(*name);
                });
                ui.add(egui::Label::new(value).wrap());
            });
        }
    });
}

fn write_pictures(
    bytes: Bytes,
    pages: &[usize],
    form: &PictureForm,
    folder: &Path,
    stem: &str,
    running: &Running,
) -> Result<usize, String> {
    let source = Source::new(bytes).map_err(|e| e.to_string())?;
    let (dots, kind) = (f32::from(form.dots), if form.jpeg { "jpg" } else { "png" });
    for (done, &page) in pages.iter().enumerate() {
        if !running.0.step(done, pages.len()) {
            return Ok(done);
        }
        let out = export::picture(&source, page, dots, form.jpeg).map_err(|e| e.to_string())?;
        let path = unused_as(folder, stem, &format!("page{}", page + 1), kind);
        write_safely(&path, &out).map_err(|e| e.to_string())?;
    }
    Ok(pages.len())
}

fn write_words(bytes: Bytes, path: &Path, watch: &Watch) -> Result<(), String> {
    let source = Source::new(bytes).map_err(|e| e.to_string())?;
    let step = |done, total| watch.step(done, total);
    let words = export::words(&source, &step).map_err(|e| e.to_string())?;
    write_safely(path, words.as_bytes()).map_err(|e| e.to_string())
}

pub fn start(app: &mut App, form: PictureForm) {
    let Some(tab) = app.tab() else {
        return;
    };
    let pages: Vec<usize> = if form.chosen_only {
        form.chosen.clone()
    } else {
        (0..tab.info.pages.len()).collect()
    };
    let stem = tab.name().trim_end_matches(".pdf").to_string();
    let bytes = tab.history.current().clone();
    let watch = app.watch(app.jobs.ctx(), "Writing pictures", "page");
    app.jobs.spawn(move || {
        let running = Running(watch);
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return Done::Cancelled;
        };
        let result = write_pictures(bytes, &pages, &form, &folder, &stem, &running);
        Done::Written(result, folder)
    });
}

impl App {
    /// Whether words and pictures may be taken out of the open file; says why not.
    pub(crate) fn may_export(&mut self) -> bool {
        let protected = self.tab().is_some_and(|t| t.password.is_some());
        if protected {
            self.dialog = Some(Dialog::Error(REFUSED.to_string()));
        }
        !protected
    }

    pub(crate) fn export_pictures(&mut self) {
        let chosen = self.target_pages();
        if self.may_export() {
            let form = PictureForm {
                jpeg: false,
                dots: 150,
                chosen_only: false,
                chosen,
            };
            self.dialog = Some(Dialog::Form(Sheet::Pictures(form)));
        }
    }

    pub(crate) fn export_text(&mut self) {
        if !self.may_export() {
            return;
        }
        let Some(tab) = self.tab() else {
            return;
        };
        let name = format!("{}.txt", tab.name().trim_end_matches(".pdf"));
        let bytes: Bytes = Arc::clone(tab.history.current());
        let watch = self.watch(self.jobs.ctx(), "Writing the text", "page");
        self.jobs.spawn(move || {
            let running = Running(watch);
            let chosen = rfd::FileDialog::new().set_file_name(&name).save_file();
            let Some(path) = chosen else {
                return Done::Cancelled;
            };
            let result = write_words(bytes, &path, &running.0);
            if running.0.cancelled() {
                return Done::Cancelled;
            }
            Done::Exported(result.map(|()| Some(path)))
        });
    }

    pub(crate) fn show_details(&mut self) {
        let can_remove = self.can_change();
        if let Some(tab) = self.tab() {
            let details = tab.info.details.clone();
            self.dialog = Some(Dialog::Form(Sheet::Details(details, can_remove)));
        }
    }
}
