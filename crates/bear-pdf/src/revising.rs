//! The dialog that changes the rows of the revision table.

use bear_pdf_core::revisions::Row;
use egui::{ScrollArea, TextEdit, Ui};

fn cell(ui: &mut Ui, text: &mut String, width: f32, name: &str) {
    ui.add(
        TextEdit::singleline(text)
            .desired_width(width)
            .hint_text(name),
    );
}

pub fn body(ui: &mut Ui, rows: &mut Vec<Row>) {
    let mut gone = None;
    ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        for (i, row) in rows.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                cell(ui, &mut row.revision, 34.0, "Rev");
                cell(ui, &mut row.date, 76.0, "Date");
                cell(ui, &mut row.by, 40.0, "By");
                cell(ui, &mut row.description, 170.0, "What changed");
                if ui.button("×").on_hover_text("Remove this row").clicked() {
                    gone = Some(i);
                }
            });
        }
    });
    if let Some(i) = gone {
        rows.remove(i);
    }
    if rows.is_empty() {
        ui.label("With no rows, the table is taken off the page.");
    }
}
