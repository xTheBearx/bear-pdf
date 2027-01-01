//! The find field: the words looked for, the places found and moving between them.

use bear_pdf_core::geometry::Rect;
use egui::{Key, Ui};

use crate::app::App;
use crate::command::CMD;
use crate::widgets::{Look, bar_button};

/// The words searched for, whether their capitals mattered, and the tab and version.
pub type Searched = (String, bool, u64, u64);

#[derive(Default)]
pub struct Find {
    pub query: String,
    pub match_case: bool,
    pub hits: Vec<(usize, Rect)>,
    pub current: usize,
    /// What the hits belong to.
    pub searched: Option<Searched>,
    pub focus: bool,
}

impl Find {
    pub fn forget(&mut self) {
        self.hits.clear();
        self.current = 0;
        self.searched = None;
    }
}

fn count(find: &Find) -> String {
    format!("{} of {}", find.current + 1, find.hits.len())
}

/// Goes to the next place found, or the one before.
fn step(app: &mut App, back: bool) {
    let found = app.find.hits.len();
    let Some(tab) = app.tabs.get_mut(app.active) else {
        return;
    };
    if found == 0 {
        return;
    }
    let step = if back { found - 1 } else { 1 };
    app.find.current = (app.find.current + step) % found;
    tab.go_to(app.find.hits[app.find.current].0);
    app.message = format!("{} found", count(&app.find));
}

/// Enter: on to another place if the words were searched for already, else a new search.
fn enter(app: &mut App, back: bool) {
    let Some(tab) = app.tab() else {
        return;
    };
    let wanted = (
        app.find.query.clone(),
        app.find.match_case,
        tab.id,
        tab.version,
    );
    let source = tab.info.source.clone();
    if app.find.searched.as_ref() == Some(&wanted) && !app.find.hits.is_empty() {
        step(app, back);
    } else if !app.find.query.is_empty() {
        app.message = "◐ Searching…".to_string();
        app.jobs.find(source, wanted);
    }
}

pub fn field(app: &mut App, ui: &mut Ui) {
    let edit = egui::TextEdit::singleline(&mut app.find.query)
        .hint_text(format!("Find  ({CMD}F)"))
        .desired_width(160.0);
    let response = ui.add(edit);
    if std::mem::take(&mut app.find.focus) {
        response.request_focus();
    }
    if response.changed() {
        app.find.forget();
    }
    let look = if app.find.match_case {
        Look::On
    } else {
        Look::Plain
    };
    let case = bar_button(ui, &app.theme, "Aa", look, true).on_hover_text("Match capitals");
    if case.clicked() {
        app.find.match_case = !app.find.match_case;
        app.find.forget();
        enter(app, false);
    }
    if !app.find.hits.is_empty() {
        let back = bar_button(ui, &app.theme, "‹", Look::Plain, true);
        if back.on_hover_text("Previous (Shift+Enter)").clicked() {
            step(app, true);
        }
        ui.label(count(&app.find));
        let on = bar_button(ui, &app.theme, "›", Look::Plain, true);
        if on.on_hover_text("Next (Enter)").clicked() {
            step(app, false);
        }
    }
    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        response.request_focus();
        enter(app, ui.input(|i| i.modifiers.shift));
    }
}
