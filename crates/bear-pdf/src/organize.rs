//! The Pages view: all pages side by side, to choose, move and drag.

use crate::canvas;
use bear_pdf_core::edit::Edit;
use egui::{ScrollArea, Ui};

use crate::app::App;
use crate::side::{page_menu, thumbnail};

const WIDTH: f32 = 140.0;

/// Ctrl adds or removes a page, Shift chooses a range, a plain click chooses one.
fn choose(app: &mut App, ui: &Ui, page: usize) {
    let modifiers = ui.input(|i| i.modifiers);
    let Some(tab) = app.tab_mut() else {
        return;
    };
    if modifiers.command {
        if let Some(at) = tab.chosen_pages.iter().position(|&p| p == page) {
            tab.chosen_pages.remove(at);
        } else {
            tab.chosen_pages.push(page);
        }
    } else if modifiers.shift {
        let from = tab.page;
        tab.chosen_pages = (from.min(page)..=from.max(page)).collect();
        return;
    } else {
        tab.chosen_pages = vec![page];
    }
    tab.page = page;
}

/// A dragged page takes the rest of the choice with it, if it is part of one.
fn drop_pages(app: &mut App, chosen: &[usize], from: usize, to: usize) {
    if chosen.len() < 2 || !chosen.contains(&from) {
        return app.apply(Edit::MovePage { from, to });
    }
    if chosen.contains(&to) {
        return;
    }
    // The pages moved are no longer at the numbers that were chosen.
    if let Some(tab) = app.tab_mut() {
        tab.chosen_pages.clear();
    }
    app.apply(Edit::MovePages {
        pages: chosen.to_vec(),
        from,
        to,
    });
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tab() else {
        return;
    };
    let count = tab.info.pages.len();
    let chosen = tab.chosen_pages.clone();
    let mut moved = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(12.0);
        canvas::pan(ui);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(18.0, 18.0);
            for page in 0..count {
                ui.vertical(|ui| {
                    let on = chosen.contains(&page);
                    let response = thumbnail(app, ui, page, WIDTH, on);
                    // A right click on a page outside the choice chooses it alone.
                    if response.clicked() || response.secondary_clicked() && !on {
                        choose(app, ui, page);
                    }
                    page_menu(app, &response);
                    response.dnd_set_drag_payload(page);
                    if let Some(from) = response.dnd_release_payload::<usize>() {
                        moved = Some((*from, page));
                    }
                });
            }
        });
    });
    if let Some((from, to)) = moved
        && from != to
    {
        drop_pages(app, &chosen, from, to);
    }
}
