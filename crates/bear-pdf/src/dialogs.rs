//! The questions and messages that stop the window until they are answered.

use std::path::PathBuf;

use bear_pdf_core::edit::Edit;
use egui::{Key, Ui};

use crate::app::App;
use crate::command::KEYS;
use crate::recovery;
use crate::sheets::{self, Sheet};
use crate::widgets::{Look, bar_button};

pub enum Dialog {
    Error(String),
    About,
    Keys,
    ConfirmRedact,
    ConfirmDelete(Vec<usize>),
    /// A tab, by its number, with unsaved work.
    ConfirmClose(u64),
    ConfirmQuit,
    /// The font lacks these letters; the change that was asked for.
    OtherFont(String, Edit),
    /// Unsaved work from an earlier run: the file and the copy.
    Recover(Vec<(PathBuf, PathBuf)>),
    /// A change that would spoil the signatures of a tab's file.
    BreakSignature(u64, Edit),
    /// A dialog with things to fill in.
    Form(Sheet),
}

impl Dialog {
    pub fn recovery(left: Vec<(PathBuf, PathBuf)>) -> Option<Self> {
        (!left.is_empty()).then_some(Dialog::Recover(left))
    }
}

/// What the person pressed.
#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Yes,
    No,
    Cancel,
}

/// Buttons at the bottom right: the one that acts, others, then Cancel.
fn buttons(app: &App, ui: &mut Ui, choices: &[(Answer, &str)]) -> Option<Answer> {
    let mut answer = None;
    ui.add_space(11.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        for (i, &(value, words)) in choices.iter().enumerate().rev() {
            let look = if i == 0 { Look::Main } else { Look::Plain };
            if bar_button(ui, &app.theme, words, look, true).clicked() {
                answer = Some(value);
            }
        }
    });
    answer
}

fn text_of(dialog: &Dialog) -> (&'static str, String) {
    match dialog {
        Dialog::Error(e) => ("That did not work", e.clone()),
        Dialog::About => (
            "Bear PDF",
            format!(
                "Version {}. A PDF viewer and editor.",
                env!("CARGO_PKG_VERSION")
            ),
        ),
        Dialog::Keys => ("Keyboard shortcuts", String::new()),
        Dialog::ConfirmRedact => (
            "Redact the marked areas?",
            "What is under them is removed, and each such page becomes a picture. The \
             file's title, contents list and other pages are not searched for the same words."
                .to_string(),
        ),
        Dialog::ConfirmDelete(pages) => {
            let list: Vec<String> = pages.iter().map(|p| (p + 1).to_string()).collect();
            (
                "Delete pages?",
                format!("Pages to delete: {}.", list.join(", ")),
            )
        }
        Dialog::ConfirmClose(_) => ("Save the changes?", "This file has unsaved changes.".into()),
        Dialog::ConfirmQuit => (
            "Quit without saving?",
            "Some files have unsaved changes.".into(),
        ),
        Dialog::OtherFont(letters, _) => (
            "The font lacks some letters",
            format!(
                "This file's copy of the font cannot write: {letters}\nThe line can be \
                 written in Helvetica instead, which will look different."
            ),
        ),
        Dialog::BreakSignature(..) => (
            "Change a signed file?",
            "This file is signed. Changing it makes the signatures invalid.".into(),
        ),
        Dialog::Form(sheet) => sheet.text(),
        Dialog::Recover(left) => {
            let names: Vec<String> = left.iter().map(|l| l.0.display().to_string()).collect();
            (
                "Recover unsaved work?",
                format!(
                    "Bear PDF closed before these were saved:\n{}",
                    names.join("\n")
                ),
            )
        }
    }
}

fn choices(dialog: &Dialog) -> &'static [(Answer, &'static str)] {
    use Answer::{Cancel, No, Yes};
    match dialog {
        Dialog::Error(_) | Dialog::About | Dialog::Keys => &[(Cancel, "Close")],
        Dialog::ConfirmRedact => &[(Yes, "Redact"), (Cancel, "Cancel")],
        Dialog::ConfirmDelete(_) => &[(Yes, "Delete"), (Cancel, "Cancel")],
        Dialog::ConfirmClose(_) => &[(Yes, "Save"), (No, "Discard"), (Cancel, "Cancel")],
        Dialog::ConfirmQuit => &[(Yes, "Save all"), (No, "Discard"), (Cancel, "Cancel")],
        Dialog::OtherFont(..) => &[(Yes, "Use Helvetica"), (Cancel, "Cancel")],
        Dialog::Recover(_) => &[(Yes, "Recover"), (No, "Discard"), (Cancel, "Later")],
        Dialog::BreakSignature(..) => &[(Yes, "Change it"), (Cancel, "Cancel")],
        Dialog::Form(sheet) => sheet.choices(),
    }
}

fn save_tab(app: &mut App, id: u64) {
    if let Some(t) = app.tabs.iter().find(|t| t.id == id) {
        let bytes = t.history.current().clone();
        app.jobs
            .save(t.id, t.path.clone(), bytes, t.password.clone());
    }
}

fn answer(app: &mut App, ctx: &egui::Context, dialog: Dialog, answer: Answer) {
    let yes = answer == Answer::Yes;
    match dialog {
        Dialog::Form(sheet) => sheets::answer(app, sheet, answer),
        _ if answer == Answer::Cancel => {}
        Dialog::BreakSignature(id, edit) => {
            if let Some(tab) = app.tabs.iter_mut().find(|t| t.id == id) {
                tab.may_break = true;
                app.apply(edit);
            }
        }
        Dialog::ConfirmRedact => {
            let areas = app.tools.redactions.clone();
            app.apply(Edit::Redact { areas });
        }
        Dialog::ConfirmDelete(pages) => app.apply(Edit::DeletePages { pages }),
        Dialog::ConfirmClose(id) if yes => save_tab(app, id),
        Dialog::ConfirmClose(id) => {
            if let Some(index) = app.tabs.iter().position(|t| t.id == id) {
                app.close(index);
            }
        }
        Dialog::ConfirmQuit => {
            app.quitting = true;
            if yes {
                let ids: Vec<u64> = app
                    .tabs
                    .iter()
                    .filter(|t| t.history.is_unsaved())
                    .map(|t| t.id)
                    .collect();
                ids.into_iter().for_each(|id| save_tab(app, id));
            } else {
                app.tabs
                    .iter()
                    .filter(|t| t.history.is_unsaved())
                    .for_each(|t| recovery::drop_copy(&t.path));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        Dialog::OtherFont(
            _,
            Edit::ReplaceText {
                page, glyph, text, ..
            },
        ) => {
            app.apply(Edit::ReplaceText {
                page,
                glyph,
                text,
                standard_font: true,
            });
        }
        Dialog::Recover(left) => {
            for (original, copy) in left {
                if yes {
                    app.jobs.read(original, Some(copy));
                } else {
                    recovery::drop_copy(&original);
                }
            }
        }
        _ => {}
    }
}

fn key_list(ui: &mut Ui) {
    egui::Grid::new("keys").striped(true).show(ui, |ui| {
        for (command, modifiers, key) in KEYS {
            let keys = egui::KeyboardShortcut::new(modifiers, key);
            ui.label(command.words());
            ui.weak(ui.ctx().format_shortcut(&keys));
            ui.end_row();
        }
    });
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialog.take() else {
        return;
    };
    let (title, text) = text_of(&dialog);
    let modal = egui::Modal::new(egui::Id::unique(("dialog", title))).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(title);
        ui.label(&text);
        if matches!(dialog, Dialog::Keys) {
            key_list(ui);
        }
        if let Dialog::Form(sheet) = &mut dialog {
            sheets::body(app, ui, sheet);
        }
        buttons(app, ui, choices(&dialog))
    });
    let mut pressed = modal.inner;
    if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        pressed = Some(Answer::Cancel);
    }
    // Enter does not delete.
    let harmless = !matches!(
        dialog,
        Dialog::ConfirmDelete(_) | Dialog::ConfirmRedact | Dialog::BreakSignature(..)
    );
    if harmless && ctx.input(|i| i.key_pressed(Key::Enter)) {
        pressed = pressed.or(Some(choices(&dialog)[0].0));
    }
    match pressed {
        Some(value) => answer(app, ctx, dialog, value),
        None => app.dialog = Some(dialog),
    }
}
