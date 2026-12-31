//! The panel at the left: page pictures, the table of contents and the notes.

use egui::text::LayoutJob;
use egui::{
    Align, Color32, Frame, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextFormat, Ui,
    vec2,
};

use bear_pdf_core::edit::Edit;

use crate::app::{App, SideTab};
use crate::command::Command;
use crate::menu;
use crate::panels;
use crate::render_cache::Key;
use crate::widgets::underlined;

const THUMB_WIDTH: f32 = 96.0;

/// The right click menu of a page picture. It acts on the chosen pages.
pub fn page_menu(app: &mut App, response: &egui::Response) {
    response.context_menu(|ui| {
        use Command as C;
        for command in [C::RotateLeft, C::RotateRight, C::DeletePages, C::Extract] {
            menu::entry(app, ui, command);
        }
    });
}

/// A small picture of a page with its number; the outline shows that it is chosen.
pub fn thumbnail(
    app: &mut App,
    ui: &mut Ui,
    page: usize,
    width: f32,
    chosen: bool,
) -> egui::Response {
    let p = app.theme.palette(ui.ctx());
    let Some(tab) = app.tabs.get(app.active) else {
        return ui.label("");
    };
    let g = tab.info.pages[page];
    let size = vec2(width, width * g.height / g.width.max(1.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let key = Key {
            tab: tab.id,
            version: tab.version,
            page,
            scale: (width * ui.ctx().pixels_per_point() / g.width.max(1.0) * 1000.0) as u32,
        };
        ui.painter().rect_filled(rect, 0.0, egui::Color32::WHITE);
        if let Some(texture) = app.pictures.get(key, &tab.info.source) {
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            ui.painter()
                .image(texture.id(), rect, whole, egui::Color32::WHITE);
        }
        let line = if chosen {
            Stroke::new(2.0, p.accent)
        } else {
            Stroke::new(1.0, p.border)
        };
        ui.painter()
            .rect_stroke(rect, 0.0, line, StrokeKind::Outside);
    }
    ui.label(RichText::new(format!("{}", page + 1)).color(p.muted));
    response
}

fn pages(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tab() else {
        return;
    };
    let (count, current) = (tab.info.pages.len(), tab.page);
    ui.vertical_centered(|ui| {
        for page in 0..count {
            let response = thumbnail(app, ui, page, THUMB_WIDTH, page == current);
            if (response.clicked() || response.secondary_clicked())
                && let Some(tab) = app.tab_mut()
            {
                tab.go_to(page);
            }
            page_menu(app, &response);
        }
    });
}

fn contents(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tabs.get_mut(app.active) else {
        return;
    };
    if tab.info.headings.is_empty() {
        ui.weak("This file has no table of contents.");
    }
    let mut go = None;
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        for heading in &tab.info.headings {
            let mut words = LayoutJob::default();
            let format = TextFormat {
                font_id: egui::TextStyle::Button.resolve(ui.style()),
                color: Color32::PLACEHOLDER,
                ..Default::default()
            };
            words.append(&heading.title, 20.0 * heading.level as f32, format);
            if ui.add(egui::Button::selectable(false, words)).clicked() {
                go = Some(heading.page);
            }
        }
    });
    if let Some(page) = go {
        tab.go_to(page);
    }
}

fn notes(app: &mut App, ui: &mut Ui) {
    let can_change = app.can_change();
    let Some(tab) = app.tabs.get_mut(app.active) else {
        return;
    };
    if tab.info.notes.is_empty() {
        ui.weak("There are no notes or marks in this file.");
        return;
    }
    ui.add(egui::TextEdit::singleline(&mut app.redline.filter).hint_text("Filter"));
    let wanted = app.redline.filter.to_lowercase();
    let (mut go, mut remove) = (None, None);
    for note in &tab.info.notes {
        let all = format!("{} {} {} {}", note.kind, note.author, note.date, note.text);
        if !all.to_lowercase().contains(&wanted) {
            continue;
        }
        // The × stands at the right end, and the row takes all the room before it.
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let by = [note.author.as_str(), &note.date].join(" ");
                let text = format!(
                    "{} · page {} {}\n{}",
                    note.kind,
                    note.page + 1,
                    note.text.replace('\n', " · "),
                    by.trim()
                );
                let cross = egui::Button::new("×").frame(false);
                if ui
                    .add_enabled(can_change, cross)
                    .on_hover_text("Remove")
                    .clicked()
                {
                    remove = Some((note.page, note.index));
                }
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    let label = egui::Button::selectable(false, text.trim_end()).wrap();
                    if ui.add(label).clicked() {
                        go = Some(note.page);
                    }
                });
            })
        });
    }
    if let Some(page) = go {
        tab.go_to(page);
    }
    if ui.button("Export list…").clicked() {
        app.export_markups();
    }
    if let Some((page, index)) = remove {
        app.apply(Edit::RemoveAnnotation { page, index });
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.tab().is_none() || !app.side_open {
        return;
    }
    let p = app.theme.palette(ui.ctx());
    let panel = egui::Panel::left("side")
        .default_size(200.0)
        .resizable(true)
        .frame(Frame::new().fill(p.panel).inner_margin(6.0));
    panel.show(ui, |ui| {
        ui.horizontal(|ui| {
            for (which, words) in [
                (SideTab::Pages, "PAGES"),
                (SideTab::Contents, "CONTENTS"),
                (SideTab::Notes, "MARKUPS"),
                (SideTab::Changes, "CHANGES"),
            ] {
                let text = RichText::new(words).small().extra_letter_spacing(1.0);
                if underlined(ui, &p, text, app.side_tab == which, 22.0).clicked() {
                    app.side_tab = which;
                }
            }
        });
        ui.separator();
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| match app.side_tab {
                SideTab::Pages => pages(app, ui),
                SideTab::Contents => contents(app, ui),
                SideTab::Notes => notes(app, ui),
                SideTab::Changes => panels::changes(app, ui),
            });
    });
}
