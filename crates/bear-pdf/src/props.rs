//! The panel at the right: what belongs to the tool in hand, the form or the signature.

use bear_pdf_core::edit::Edit;
use bear_pdf_core::forms::{Field, Kind};
use egui::{Frame, RichText, ScrollArea, Ui};

use crate::app::App;
use crate::jobs::Pick;
use crate::panels;
use crate::redline;
use crate::theme::Palette;
use crate::tools::{Tool, View};
use crate::widgets::{Look, bar_button, heading, option_group};
use crate::{markprops, pick};

const COLORS: [([u8; 3], &str); 5] = [
    ([217, 48, 37], "Red"),
    ([26, 99, 184], "Blue"),
    ([30, 126, 52], "Green"),
    ([27, 27, 27], "Black"),
    ([179, 92, 0], "Orange"),
];

pub fn colors(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label("Colour");
        option_group(ui, &app.theme, &mut app.tools.color, &COLORS[..3]);
    });
    ui.horizontal(|ui| {
        ui.label("          ");
        option_group(ui, &app.theme, &mut app.tools.color, &COLORS[3..]);
    });
}

/// How the next note or added text will look. Its words are typed on the page.
fn draft(app: &mut App, ui: &mut Ui, p: &Palette) {
    let note = app.tools.tool == Tool::Note;
    heading(ui, p, if note { "New note" } else { "New text" });
    ui.label(app.tools.tool.hint());
    if !note {
        ui.horizontal(|ui| {
            ui.label("Size");
            let size = egui::DragValue::new(&mut app.tools.text_size).range(4.0..=96.0);
            ui.add(size.suffix(" pt"));
        });
        colors(app, ui);
    }
}

fn editing(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Text");
    let Some(editing) = app.tools.editing.as_mut() else {
        ui.weak(app.tools.tool.hint());
        return;
    };
    ui.add(egui::TextEdit::multiline(&mut editing.text).desired_width(f32::INFINITY));
    ui.label(format!("Font: {}", editing.run.font));
    ui.label(format!("Size: {} pt", editing.run.size));
    if editing.run.font.as_bytes().get(6) == Some(&b'+') {
        ui.label(RichText::new("⚠ Only part of the font is in this file").color(p.warn));
    }
    let changed = editing.text != editing.run.text && !editing.text.contains('\n');
    let (page, glyph, text) = (editing.page, editing.run.glyph, editing.text.clone());
    if bar_button(ui, &app.theme, "Change text", Look::Main, changed).clicked() {
        app.apply(Edit::ReplaceText {
            page,
            glyph,
            text,
            standard_font: false,
        });
    }
}

fn redaction(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Redaction");
    ui.label(app.tools.tool.hint());
    let marked = app.tools.redactions.len();
    let areas = if marked == 1 { "area" } else { "areas" };
    ui.label(format!("{marked} {areas} marked"));
    ui.label(
        "A redacted page becomes a picture: what is under the black is removed \
         from the file, and the page's words can no longer be selected.",
    );
    let any = !app.tools.redactions.is_empty();
    if bar_button(ui, &app.theme, "Clear marks", Look::Plain, any).clicked() {
        app.tools.redactions.clear();
    }
}

fn edit_view(app: &mut App, ui: &mut Ui, p: &Palette) {
    match app.tools.tool {
        Tool::EditText => editing(app, ui, p),
        Tool::AddText => draft(app, ui, p),
        Tool::Redact => redaction(app, ui, p),
        Tool::Image => {
            heading(ui, p, "Image");
            ui.label(app.tools.tool.hint());
            let chosen = app.tools.picture.is_some();
            ui.label(if chosen {
                "✓ A picture is chosen"
            } else {
                "No picture chosen"
            });
            if bar_button(ui, &app.theme, "Choose picture…", Look::Plain, true).clicked() {
                app.jobs.pick(Pick::Picture);
            }
        }
        _ => {
            heading(ui, p, "Drawing");
            ui.label(app.tools.tool.hint());
            colors(app, ui);
            ui.horizontal(|ui| {
                ui.label("Width");
                let width = egui::DragValue::new(&mut app.tools.width).range(0.5..=20.0);
                ui.add(width.speed(0.1).suffix(" pt"));
            });
        }
    }
}

fn field_row(app: &mut App, ui: &mut Ui, tab: u64, page: usize, field: &Field) {
    let name = if field.name.is_empty() {
        "(no name)"
    } else {
        &field.name
    };
    let id = field.id;
    ui.horizontal(|ui| {
        ui.label(format!("{name} · page {}", page + 1));
        let cross = egui::Button::new("×").frame(false);
        if ui.add(cross).on_hover_text("Remove the field").clicked() {
            app.apply(Edit::RemoveField { id });
        }
    });
    match &field.kind {
        Kind::CheckBox | Kind::Radio => {
            let mut on = !field.value.is_empty();
            if ui.checkbox(&mut on, "Ticked").changed() {
                let value = if on { "on".to_string() } else { String::new() };
                app.apply(Edit::FillField { id, value });
            }
        }
        Kind::Choice(_) => {
            let choices = field.choice_rows();
            let mut selected = field.selected;
            let title = choices
                .iter()
                .find(|(index, _)| Some(*index) == selected)
                .map_or(&field.value, |(_, label)| label);
            egui::ComboBox::from_id_salt(id)
                .selected_text(title)
                .show_ui(ui, |ui| {
                    for (index, label) in choices {
                        ui.selectable_value(&mut selected, Some(index), label);
                    }
                });
            if let Some(index) = selected
                && selected != field.selected
            {
                app.apply(Edit::SelectChoice { id, index });
            }
        }
        Kind::Text => {
            let key = (tab, id);
            let mut value = app
                .typed
                .remove(&key)
                .unwrap_or_else(|| field.value.clone());
            let edit = egui::TextEdit::singleline(&mut value)
                .id_salt(key)
                .desired_width(f32::INFINITY);
            let response = ui.add(edit);
            // Keep only uncommitted text. The PDF supplies every other value.
            if value != field.value {
                app.typed.insert(key, value.clone());
                if response.lost_focus() && app.can_change() && app.dialog.is_none() {
                    app.apply(Edit::FillField { id, value });
                }
            }
        }
    }
}

fn form_view(app: &mut App, ui: &mut Ui, p: &Palette) {
    if app.tools.tool != Tool::Fill {
        return panels::new_field(app, ui, p);
    }
    heading(ui, p, "Form fields");
    let Some(tab) = app.tab() else {
        return;
    };
    let id = tab.id;
    let fields = tab.info.fields.clone();
    if fields.is_empty() {
        ui.weak("This file has no form fields.");
    }
    for (page, field) in fields {
        ui.add_enabled_ui(app.can_change(), |ui| {
            field_row(app, ui, id, page, &field);
        });
    }
}

fn sign_view(app: &mut App, ui: &mut Ui, p: &Palette) {
    if app.tools.tool == Tool::Certify {
        return panels::certificate(app, ui, p);
    }
    if app.tools.tool == Tool::Stamp {
        redline::who(app, ui, p);
        ui.add_space(12.0);
        return redline::stamp_panel(app, ui, p);
    }
    panels::signatures(app, ui, p);
    heading(ui, p, "Signature");
    ui.label(Tool::Signature.hint());
    let chosen = app.tools.signature.is_some();
    ui.label(if chosen {
        "✓ A signature is chosen"
    } else {
        "No signature chosen"
    });
    if bar_button(ui, &app.theme, "Choose picture…", Look::Plain, true).clicked() {
        app.jobs.pick(Pick::Signature);
    }
    ui.add_space(12.0);
    ui.weak(
        "This places a picture of a signature. To sign with a certificate, use Sign with \
         certificate.",
    );
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let note = app.view == View::Read && app.tools.tool == Tool::Note;
    let chosen = pick::chosen(app).filter(|_| app.view != View::Pages);
    let chosen = chosen.cloned();
    let shown = note
        || chosen.is_some()
        || matches!(
            app.view,
            View::Edit | View::Forms | View::Sign | View::Redline
        );
    if app.tab().is_none() || !shown {
        return;
    }
    let p = app.theme.palette(ui.ctx());
    let panel = egui::Panel::right("props")
        .exact_size(app.theme.size("side-panel-media"))
        .frame(Frame::new().fill(p.panel).inner_margin(11.0));
    panel.show(ui, |ui| {
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| match app.view {
                _ if chosen.is_some() => {
                    if let Some(mark) = &chosen {
                        markprops::show(app, ui, &p, mark);
                    }
                }
                View::Read => draft(app, ui, &p),
                View::Edit => edit_view(app, ui, &p),
                View::Forms => form_view(app, ui, &p),
                View::Sign => sign_view(app, ui, &p),
                View::Redline => redline::panel(app, ui, &p),
                View::Pages => {}
            });
    });
}
