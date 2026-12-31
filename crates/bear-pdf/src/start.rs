//! What the window shows with no file open: the recent files, then what can be begun.

use egui::{Align, Layout, RichText, Sense, Ui, vec2};

use crate::app::App;
use crate::command::Command;
use crate::sheets::Task;
use crate::widgets::{Look, bar_button};

const WIDTH: f32 = 520.0;

enum Chosen {
    File(usize),
    Clear,
    Open,
    Join,
    Batch,
}

fn row(app: &App, ui: &mut Ui, index: usize) -> bool {
    let p = app.theme.palette(ui.ctx());
    let entry = &app.recent.files[index];
    let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
    let folder = entry.path.parent().unwrap_or(&entry.path);
    // Kept for the light behind the row, which is known only once the row is drawn.
    let behind = ui.painter().add(egui::Shape::Noop);
    let drawn = ui.horizontal(|ui| {
        let words = RichText::new(name).monospace().color(p.name);
        ui.label(words);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if entry.missing {
                ui.label(RichText::new("Missing").color(p.warn));
            } else {
                let count = entry.pages;
                let s = if count == 1 { "" } else { "s" };
                ui.label(RichText::new(format!("{count} page{s}")).color(p.muted));
            }
            let place = RichText::new(folder.display().to_string()).color(p.muted);
            ui.add(egui::Label::new(place).truncate());
        });
    });
    let sense = if entry.missing {
        Sense::hover()
    } else {
        Sense::click()
    };
    let id = ui.scope_id().with(("recent", index));
    let row = ui
        .interact(drawn.response.rect, id, sense)
        .on_hover_text(entry.path.display().to_string());
    if !entry.missing && (row.hovered() || row.has_focus()) {
        let light = egui::Shape::rect_filled(row.rect, 0.0, p.hover);
        ui.painter().set(behind, light);
    }
    let name = entry.path.display().to_string();
    row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !entry.missing, &name));
    row.clicked()
}

fn list(app: &App, ui: &mut Ui) -> Option<Chosen> {
    let p = app.theme.palette(ui.ctx());
    let mut chosen = None;
    if !app.recent.files.is_empty() {
        ui.horizontal(|ui| {
            crate::widgets::heading(ui, &p, "Recent files");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Clear list").clicked() {
                    chosen = Some(Chosen::Clear);
                }
            });
        });
        ui.separator();
        for index in 0..app.recent.files.len() {
            if row(app, ui, index) {
                chosen = Some(Chosen::File(index));
            }
        }
        ui.separator();
    } else {
        let words = "No recent files. Open one, or drop it here.";
        ui.label(RichText::new(words).color(p.muted));
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let theme = &app.theme;
        if bar_button(ui, theme, Command::Open.words(), Look::Main, true).clicked() {
            chosen = Some(Chosen::Open);
        }
        if bar_button(ui, theme, "Join files…", Look::Plain, true).clicked() {
            chosen = Some(Chosen::Join);
        }
        if bar_button(ui, theme, Command::Batch.words(), Look::Plain, true).clicked() {
            chosen = Some(Chosen::Batch);
        }
    });
    chosen
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let mut chosen = None;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 6.0);
        let width = WIDTH.min(ui.available_width() - 32.0);
        ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            chosen = list(app, ui);
        });
    });
    match chosen {
        Some(Chosen::File(index)) => {
            if let Some(entry) = app.recent.files.get(index) {
                app.jobs.read(entry.path.clone(), None);
            }
        }
        Some(Chosen::Clear) => app.recent.files.clear(),
        Some(Chosen::Open) => app.run(ui.ctx(), Command::Open),
        Some(Chosen::Join) => {
            app.batch.task = Task::Join;
            app.run(ui.ctx(), Command::Batch);
        }
        Some(Chosen::Batch) => app.run(ui.ctx(), Command::Batch),
        None => {}
    }
}
