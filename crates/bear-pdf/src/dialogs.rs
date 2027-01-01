//! The questions and messages that stop the window until they are answered.

use std::path::PathBuf;

use bear_pdf_core::edit::Edit;
use egui::{Align, Frame, Key, Layout, Margin, Sense, Stroke, Ui, vec2};

use crate::app::App;
use crate::icons;
use crate::recovery;
use crate::sheets::{self, Sheet};
use crate::tab::Revision;
use crate::update;
use crate::widgets::{Look, bar_button, scrolled};

pub struct DeletePages {
    pub target: Revision,
    pub pages: Vec<usize>,
}

pub enum Dialog {
    Error(String),
    About,
    ConfirmRedact(Revision),
    ConfirmDelete(DeletePages),
    /// A tab, by its number, with unsaved work.
    ConfirmClose(Revision),
    ConfirmQuit,
    /// The font lacks these letters; the change that was asked for.
    OtherFont(Revision, String, Edit),
    /// Unsaved work from an earlier run: the file and the copy.
    Recover(Vec<(PathBuf, PathBuf)>),
    /// A change that would spoil the signatures of a tab's file.
    BreakSignature(Revision, Edit),
    /// A web address a link in a file leads to.
    OpenLink(String),
    /// A dialog with things to fill in.
    Form(Sheet),
    Document(Revision, Sheet),
}

impl App {
    /// File-specific sheets must still refer to the same revision on OK.
    pub(crate) fn document_sheet(&mut self, sheet: Sheet) {
        if let Some(t) = self.tab() {
            self.dialog = Some(Dialog::Document(t.revision(), sheet));
        }
    }
}

impl Dialog {
    fn target(&self) -> Option<Revision> {
        match self {
            Self::BreakSignature(r, _)
            | Self::ConfirmDelete(DeletePages { target: r, .. })
            | Self::ConfirmRedact(r)
            | Self::OtherFont(r, ..)
            | Self::Document(r, _) => Some(*r),
            _ => None,
        }
    }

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

fn text_of(app: &App, dialog: &Dialog) -> (&'static str, String) {
    match dialog {
        Dialog::Error(e) => ("That did not work", e.clone()),
        Dialog::About => ("About Bear PDF", String::new()),
        Dialog::ConfirmRedact(_) => (
            "Redact the marked areas?",
            "What is under them is removed, and each such page becomes a picture. The \
             file's title, contents list and other pages are not searched for the same words."
                .to_string(),
        ),
        Dialog::ConfirmDelete(DeletePages { pages, .. }) => {
            let list: Vec<String> = pages.iter().map(|p| (p + 1).to_string()).collect();
            (
                "Delete pages?",
                format!("Pages to delete: {}.", list.join(", ")),
            )
        }
        Dialog::ConfirmClose(target) => {
            let name = app
                .tabs
                .iter()
                .find(|t| t.id == target.tab)
                .map(|t| t.name())
                .unwrap_or_else(|| "This file".into());
            ("Save the changes?", format!("{name} has unsaved changes."))
        }
        Dialog::ConfirmQuit => (
            "Quit without saving?",
            "Some files have unsaved changes.".into(),
        ),
        Dialog::OtherFont(_, letters, _) => (
            "The font lacks some letters",
            format!(
                "This file's copy of the font cannot write: {letters}\nThe line can be \
                 written in a built-in font instead, which will look different."
            ),
        ),
        Dialog::BreakSignature(..) => (
            "Change a signed file?",
            "This file is signed. Changing it makes the signatures invalid.".into(),
        ),
        Dialog::OpenLink(address) => (
            "Open this link?",
            format!(
                "Your browser will go to: {}\n\nThe full address:\n{address}",
                bear_pdf_core::links::site(address)
            ),
        ),
        Dialog::Form(sheet) | Dialog::Document(_, sheet) => sheet.text(),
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
        Dialog::Error(_) | Dialog::About => &[(Cancel, "Close")],
        Dialog::ConfirmRedact(_) => &[(Yes, "Redact"), (Cancel, "Cancel")],
        Dialog::ConfirmDelete(_) => &[(Yes, "Delete"), (Cancel, "Cancel")],
        Dialog::ConfirmClose(_) => &[(Yes, "Save"), (No, "Discard"), (Cancel, "Cancel")],
        Dialog::ConfirmQuit => &[(Yes, "Save all"), (No, "Discard"), (Cancel, "Cancel")],
        Dialog::OtherFont(..) => &[(Yes, "Use built-in font"), (Cancel, "Cancel")],
        Dialog::Recover(_) => &[(Yes, "Recover"), (No, "Discard"), (Cancel, "Later")],
        Dialog::BreakSignature(..) => &[(Yes, "Change it"), (Cancel, "Cancel")],
        Dialog::OpenLink(_) => &[(Yes, "Open"), (Cancel, "Cancel")],
        Dialog::Form(sheet) | Dialog::Document(_, sheet) => sheet.choices(),
    }
}

fn confirm_revision(app: &mut App, target: Revision, answer: Answer) -> bool {
    if answer != Answer::Cancel && app.at_revision(target) {
        return true;
    }
    if let Some(t) = app.tabs.iter_mut().find(|t| t.revision() == target) {
        t.after_edit = None;
    }
    if answer != Answer::Cancel {
        app.message = "The document changed. Choose that command again.".into();
    }
    false
}

fn answer(app: &mut App, ctx: &egui::Context, dialog: Dialog, answer: Answer) {
    if let Some(target) = dialog.target()
        && !confirm_revision(app, target, answer)
    {
        return;
    }
    let yes = answer == Answer::Yes;
    match dialog {
        Dialog::Form(sheet) | Dialog::Document(_, sheet) => sheets::answer(app, sheet, answer),
        // An update waiting to take over is not wanted any more.
        Dialog::ConfirmQuit if answer == Answer::Cancel => update::succeed(None),
        _ if answer == Answer::Cancel => {}
        Dialog::BreakSignature(_, edit) => {
            if let Some(tab) = app.tab_mut() {
                tab.may_break = true;
                app.apply(edit);
            }
        }
        Dialog::OpenLink(address) => ctx.open_url(egui::OpenUrl::new_tab(address)),
        Dialog::ConfirmRedact(_) => {
            let areas = app.tools.redactions.clone();
            app.apply(Edit::Redact { areas });
        }
        Dialog::ConfirmDelete(DeletePages { pages, .. }) => app.apply(Edit::DeletePages { pages }),
        Dialog::ConfirmClose(target) => app.finish_close(target, yes),
        Dialog::ConfirmQuit => app.finish_quit(ctx, yes),
        Dialog::OtherFont(
            _,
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

/// The cross at the right of a title bar.
fn close_button(app: &App, ui: &mut Ui) -> bool {
    let p = app.theme.palette(ui.ctx());
    let side = app.theme.size("bar-button");
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, 0.0, p.button_hover);
    }
    let icon = app.theme.size("icon-bar");
    let area = egui::Rect::from_center_size(rect.center(), vec2(icon, icon));
    let color = if lit { p.text } else { p.muted };
    icons::paint(ui.painter(), area, icons::CLOSE, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
    response.on_hover_text("Close (Esc)").clicked()
}

/// The title on its band, the cross, and the line under them. Whether the cross was pressed.
fn title_bar(app: &App, ui: &mut Ui, title: &str) -> bool {
    let p = app.theme.palette(ui.ctx());
    let height = app.theme.size("dialog-title");
    let margin = Margin {
        left: app.theme.size("dialog-margin") as i8,
        right: app.theme.size("gap-tight") as i8,
        top: 0,
        bottom: 0,
    };
    let band = Frame::new().fill(p.button).inner_margin(margin);
    let closed = band.show(ui, |ui| {
        let size = vec2(ui.available_width(), height);
        let layout = Layout::right_to_left(Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            let closed = close_button(app, ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.heading(title);
            });
            closed
        })
        .inner
    });
    let line = vec2(ui.available_width(), app.theme.size("mark-line"));
    let (rect, _) = ui.allocate_exact_size(line, Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.accent);
    closed.inner
}

/// A popup window: an accent outline round a title bar and what is asked.
pub fn popup<R>(
    app: &mut App,
    ctx: &egui::Context,
    title: &'static str,
    body: impl FnOnce(&mut App, &mut Ui) -> R,
) -> (egui::ModalResponse<R>, bool) {
    let p = app.theme.palette(ctx);
    let outline = Stroke::new(app.theme.size("mark-line"), p.accent);
    let frame = Frame::new().fill(p.panel).stroke(outline);
    let margin = app.theme.size("dialog-margin");
    let mut closed = false;
    let id = egui::Id::unique(("dialog", title));
    let shown = egui::Modal::new(id).frame(frame).show(ctx, |ui| {
        ui.set_width(380.0 + 2.0 * margin);
        let gap = ui.spacing().item_spacing;
        ui.spacing_mut().item_spacing.y = 0.0;
        closed = title_bar(app, ui, title);
        let inner = Frame::new().inner_margin(margin);
        inner
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = gap;
                ui.set_width(ui.available_width());
                body(app, ui)
            })
            .inner
    });
    (shown, closed)
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialog.take() else {
        return;
    };
    let (title, text) = text_of(app, &dialog);
    let (modal, closed) = popup(app, ctx, title, |app, ui| {
        if matches!(dialog, Dialog::About) {
            scrolled(ui, "about", |ui| crate::updates::about(app, ui));
        } else if !text.is_empty() {
            // A report or a list of files can be long.
            scrolled(ui, "words", |ui| {
                ui.label(&text);
            });
        }
        if let Dialog::Form(sheet) | Dialog::Document(_, sheet) = &mut dialog {
            sheets::body(app, ui, sheet);
        }
        buttons(app, ui, choices(&dialog))
    });
    let mut pressed = modal.inner;
    if closed || modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        pressed = Some(Answer::Cancel);
    }
    // Enter does not delete, nor leave the program for an address from a file.
    let harmless = !matches!(
        dialog,
        Dialog::ConfirmDelete(_)
            | Dialog::ConfirmRedact(_)
            | Dialog::BreakSignature(..)
            | Dialog::OpenLink(_)
            | Dialog::Document(_, Sheet::Details(..))
    );
    let about_control = matches!(dialog, Dialog::About) && ctx.memory(|m| m.focused().is_some());
    if harmless && !about_control && ctx.input(|i| i.key_pressed(Key::Enter)) {
        pressed = pressed.or(Some(choices(&dialog)[0].0));
    }
    match pressed {
        Some(value) => answer(app, ctx, dialog, value),
        None => app.dialog = Some(dialog),
    }
}

#[cfg(test)]
mod review_tests;
