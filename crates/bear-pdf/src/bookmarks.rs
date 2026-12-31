//! The table of contents at the left, and adding, renaming and removing its bookmarks.

use bear_pdf_core::edit::Edit;
use bear_pdf_core::outline::Heading;
use egui::text::LayoutJob;
use egui::{Align, Color32, Layout, TextEdit, TextFormat, Ui};

use crate::app::App;
use crate::dialogs::Dialog;
use crate::sheets::Sheet;

/// The dialog that names a bookmark: a new one to a page, or one there already.
pub struct BookmarkForm {
    /// The bookmark being renamed; none for a new one.
    pub heading: Option<Heading>,
    pub page: usize,
    pub title: String,
}

impl BookmarkForm {
    pub fn edit(self) -> Edit {
        match self.heading {
            Some(heading) => Edit::RenameBookmark {
                id: heading.id,
                title: self.title,
            },
            None => Edit::AddBookmark {
                page: self.page,
                title: match self.title.trim() {
                    "" => format!("Page {}", self.page + 1),
                    _ => self.title,
                },
            },
        }
    }
}

pub fn body(ui: &mut Ui, form: &mut BookmarkForm) {
    let field = TextEdit::singleline(&mut form.title)
        .hint_text(match form.heading {
            Some(_) => "Name".to_string(),
            None => format!("Page {}", form.page + 1),
        })
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    if ui.memory(|m| m.focused().is_none()) {
        field.request_focus();
    }
}

/// What a row of the list was asked to do.
enum Asked {
    Go(usize),
    Rename(Heading),
    Remove(Heading),
}

fn row(ui: &mut Ui, heading: &Heading, can_change: bool) -> Option<Asked> {
    let mut words = LayoutJob::default();
    let format = TextFormat {
        font_id: egui::TextStyle::Button.resolve(ui.style()),
        color: Color32::PLACEHOLDER,
        ..Default::default()
    };
    words.append(&heading.title, 20.0 * heading.level as f32, format);
    let response = ui.add(egui::Button::selectable(false, words));
    let mut asked = response.clicked().then_some(Asked::Go(heading.page));
    response.context_menu(|ui| {
        if ui
            .add_enabled(can_change, egui::Button::new("Rename…"))
            .clicked()
        {
            asked = Some(Asked::Rename(heading.clone()));
        }
        if ui
            .add_enabled(can_change, egui::Button::new("Remove"))
            .clicked()
        {
            asked = Some(Asked::Remove(heading.clone()));
        }
    });
    asked
}

pub fn panel(app: &mut App, ui: &mut Ui) {
    let can_change = app.can_change();
    let add = egui::Button::new("Bookmark this page…");
    if ui.add_enabled(can_change, add).clicked() {
        app.bookmark_dialog(None);
    }
    let Some(tab) = app.tab() else {
        return;
    };
    if tab.info.headings.is_empty() {
        ui.weak("This file has no table of contents.");
    }
    let mut asked = None;
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        for heading in &tab.info.headings {
            asked = row(ui, heading, can_change).or(asked.take());
        }
    });
    match asked {
        Some(Asked::Go(page)) => {
            if let Some(tab) = app.tab_mut() {
                tab.go_to(page);
            }
        }
        Some(Asked::Rename(heading)) => app.bookmark_dialog(Some(heading)),
        Some(Asked::Remove(heading)) => app.apply(Edit::RemoveBookmark { id: heading.id }),
        None => {}
    }
}

impl App {
    /// Asks for the name of a new bookmark to the page being read, or a new name for one.
    pub(crate) fn bookmark_dialog(&mut self, heading: Option<Heading>) {
        let Some(page) = self.tab().map(|t| t.page) else {
            return;
        };
        // Empty for a new one, so that typing names it; left so, it takes the page's number.
        let title = heading
            .as_ref()
            .map(|h| h.title.clone())
            .unwrap_or_default();
        let form = BookmarkForm {
            heading,
            page,
            title,
        };
        self.dialog = Some(Dialog::Form(Sheet::Bookmark(form)));
    }
}
