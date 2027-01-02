//! The panel at the left: page pictures, the table of contents and the notes.

use egui::{Align, Frame, Layout, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, vec2};

use bear_pdf_core::edit::Edit;

use crate::app::{App, SideTab};
use crate::bookmarks;
use crate::command::Command;
use crate::menu;
use crate::panels;
use crate::render_cache::{Key, Part};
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
            part: Part::Thumbnail,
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

fn needs_all_pages(ui: &Ui) -> bool {
    // Keep all focus targets for keyboard use, assistive technology and
    // live interactions. Reserve space for clipped pages.
    ui.ctx().has_accesskit_node(egui::accesskit_root_id())
        || ui.memory(|m| m.options.screen_reader || m.focused().is_some())
        || egui::Popup::is_any_open(ui.ctx())
        || ui.input(|i| {
            i.pointer.any_down()
                || i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { .. }))
        })
}

fn pages(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tab() else {
        return;
    };
    let (count, current) = (tab.info.pages.len(), tab.page);
    let revision = tab.revision();
    let full = needs_all_pages(ui);
    let mut rows = std::mem::take(&mut app.thumbnails);
    ui.vertical_centered(|ui| {
        // Use the rounded height of a real line of page numbers. A small
        // per-page rounding difference would shift a deep scroll position.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let label = ui
            .painter()
            .layout_no_wrap("0".into(), font, egui::Color32::WHITE)
            .size()
            .y;
        let clip = ui.clip_rect().expand(label);
        let gap = ui.spacing().item_spacing.y;
        let content = crate::rows::Content::Thumbnails { label };
        rows.show(ui, revision, content, count, full, |ui, page| {
            if !full {
                let g = app.tabs[app.active].info.pages[page];
                let h = THUMB_WIDTH * g.height / g.width.max(1.0);
                let y = ui.cursor().top();
                if y > clip.bottom() || y + h + gap + label < clip.top() {
                    // Preserve both automatic widget IDs and egui rounding.
                    ui.allocate_space(vec2(THUMB_WIDTH, h));
                    ui.allocate_space(vec2(0., label));
                    return;
                }
            }
            let response = thumbnail(app, ui, page, THUMB_WIDTH, page == current);
            if (response.clicked() || response.secondary_clicked())
                && let Some(tab) = app.tab_mut()
            {
                tab.go_to(page);
            }
            page_menu(app, &response);
        });
    });
    app.thumbnails = rows;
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
                SideTab::Contents => bookmarks::panel(app, ui),
                SideTab::Notes => notes(app, ui),
                SideTab::Changes => panels::changes(app, ui),
            });
    });
}

#[cfg(test)]
mod tests;
