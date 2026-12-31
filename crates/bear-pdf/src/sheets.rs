//! The dialogs with things to fill in: passwords, file size and batches.

use std::path::PathBuf;

use bear_pdf_core::batch::Action;
use bear_pdf_core::compress::Level;
use bear_pdf_core::edit::Edit;
use bear_pdf_core::protect::Protection;
use bear_pdf_core::revisions::Row;
use egui::{Button, TextEdit, Ui};

use crate::app::App;
use crate::bookmarks::{self, BookmarkForm};
use crate::dialogs::{Answer, Dialog};
use crate::exporting::{self, PictureForm};
use crate::imaging;
use crate::jobs::Pick;
use crate::keys::{self, IdentityForm};
use crate::marking::{self, MarkForm};
use crate::protecting::{self, ProtectForm};
use crate::revising;
use crate::splitting::{self, SplitForm};
use crate::widgets::{Look, bar_button};

pub enum Sheet {
    /// The password of a file, to open or unlock it.
    Unlock {
        path: PathBuf,
        from: Option<PathBuf>,
        wrong: bool,
        typed: String,
    },
    Protect(ProtectForm),
    /// The keys and cards that can be signed with.
    Keys,
    NewIdentity(IdentityForm),
    Reduce,
    Batch,
    Split(SplitForm),
    Pictures(PictureForm),
    /// Page numbers, a watermark, cropping or page size.
    Mark(Box<MarkForm>),
    FromPictures,
    Bookmark(BookmarkForm),
    Revisions(Vec<Row>),
    /// What the file says about itself, and whether it may be taken out.
    Details(Vec<(&'static str, String)>, bool),
    Note(&'static str, String),
}

/// A message that is not an error.
pub fn note(title: &'static str, text: String) -> Dialog {
    Dialog::Form(Sheet::Note(title, text))
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Task {
    #[default]
    Reduce,
    Recognise,
    Protect,
    Unprotect,
    Rotate,
    Join,
}

const TASKS: [(Task, &str); 6] = [
    (Task::Reduce, "Reduce file size"),
    (Task::Recognise, "Recognise text (OCR)"),
    (Task::Protect, "Add a password"),
    (Task::Unprotect, "Remove the password"),
    (Task::Rotate, "Rotate right"),
    (Task::Join, "Join into one file"),
];

/// What has been chosen for a batch so far.
#[derive(Default)]
pub struct BatchForm {
    pub files: Vec<PathBuf>,
    pub folder: Option<PathBuf>,
    pub task: Task,
    pub password: String,
}

impl BatchForm {
    fn action(&self) -> Option<Action> {
        match self.task {
            Task::Reduce => Some(Action::Compress(Level::Light)),
            Task::Recognise => Some(Action::Recognise),
            Task::Protect => Some(Action::Protect(self.password.clone())),
            Task::Unprotect => Some(Action::Unprotect(self.password.clone())),
            Task::Rotate => Some(Action::Rotate(90)),
            Task::Join => None,
        }
    }

    fn needs_password(&self) -> bool {
        matches!(self.task, Task::Protect | Task::Unprotect)
    }

    fn ready(&self) -> bool {
        !self.files.is_empty()
            && self.folder.is_some()
            && !(self.needs_password() && self.password.is_empty())
    }
}

impl Sheet {
    pub fn unlock(path: PathBuf, from: Option<PathBuf>, wrong: bool) -> Self {
        Sheet::Unlock {
            path,
            from,
            wrong,
            typed: String::new(),
        }
    }

    pub fn protect(now: Option<&Protection>) -> Self {
        Sheet::Protect(ProtectForm::new(now))
    }

    pub fn text(&self) -> (&'static str, String) {
        match self {
            Sheet::Unlock { path, wrong, .. } => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let tried = if *wrong {
                    "\n× That password did not work."
                } else {
                    ""
                };
                ("Password needed", format!("{name} is protected.{tried}"))
            }
            Sheet::Protect(_) => (
                "Password",
                "The file will open only with this password (AES-256). A forgotten password \
                 cannot be recovered."
                    .to_string(),
            ),
            Sheet::Reduce => (
                "Reduce file size",
                "Pictures lose some quality. Undo brings them back until the file is closed."
                    .to_string(),
            ),
            Sheet::Keys => (
                "Keys and cards",
                "The private key stays where it is kept; it is only asked to sign.".to_string(),
            ),
            Sheet::NewIdentity(_) => (
                "Create a signing identity",
                "A new key and a certificate for it, in a file only its password opens. Keep \
                 both safe. No authority vouches for it, so others see it as unknown."
                    .to_string(),
            ),
            Sheet::Batch => (
                "Do to many files",
                "The results are new files. The originals are left as they are.".to_string(),
            ),
            Sheet::Split(_) => (
                "Split file",
                "Each part becomes a new file. This one is left as it is.".to_string(),
            ),
            Sheet::Pictures(_) => (
                "Export pages as pictures",
                "Each page becomes a new picture file.".to_string(),
            ),
            Sheet::Details(details, _) => {
                let words = if details.is_empty() {
                    "This file says nothing about itself."
                } else {
                    "What this file says about itself. Removing it can be undone until the \
                     file is closed."
                };
                ("Document details", words.to_string())
            }
            Sheet::Mark(form) => {
                let (title, words) = form.title();
                (title, words.to_string())
            }
            Sheet::FromPictures => (
                "Pictures to PDF",
                "Each picture becomes a page, in this order.".to_string(),
            ),
            Sheet::Bookmark(form) => match form.heading {
                Some(_) => ("Rename bookmark", "The new name:".to_string()),
                None => ("Add bookmark", format!("To page {}.", form.page + 1)),
            },
            Sheet::Revisions(_) => (
                "Revision table",
                "Each revision has a number, a date, who made it and what changed.".to_string(),
            ),
            Sheet::Note(title, text) => (title, text.clone()),
        }
    }

    pub fn choices(&self) -> &'static [(Answer, &'static str)] {
        use Answer::{Cancel, No, Yes};
        match self {
            Sheet::Unlock { .. } => &[(Yes, "Open"), (Cancel, "Cancel")],
            Sheet::Protect(_) => &[
                (Yes, "Set password"),
                (No, "Remove password"),
                (Cancel, "Cancel"),
            ],
            Sheet::Reduce => &[(Yes, "Keep quality"), (No, "Smallest"), (Cancel, "Cancel")],
            Sheet::Keys => &[
                (Cancel, "Done"),
                (Yes, "Create an identity…"),
                (No, "Look again"),
            ],
            Sheet::NewIdentity(_) => &[(Yes, "Choose where to save it"), (Cancel, "Cancel")],
            Sheet::Batch => &[(Yes, "Start"), (Cancel, "Cancel")],
            Sheet::Split(_) => &[(Yes, "Choose folder and split"), (Cancel, "Cancel")],
            Sheet::Pictures(_) => &[(Yes, "Choose folder and export"), (Cancel, "Cancel")],
            Sheet::Details(details, true) if !details.is_empty() => {
                &[(Yes, "Remove details"), (Cancel, "Close")]
            }
            Sheet::Details(..) | Sheet::Note(..) => &[(Cancel, "Close")],
            Sheet::Mark(form) => match form.button() {
                "Add numbers" => &[(Yes, "Add numbers"), (Cancel, "Cancel")],
                "Add watermark" => &[(Yes, "Add watermark"), (Cancel, "Cancel")],
                "Crop" => &[(Yes, "Crop"), (Cancel, "Cancel")],
                _ => &[(Yes, "Change size"), (Cancel, "Cancel")],
            },
            Sheet::FromPictures => &[(Yes, "Make PDF"), (Cancel, "Cancel")],
            Sheet::Bookmark(form) if form.heading.is_some() => {
                &[(Yes, "Rename"), (Cancel, "Cancel")]
            }
            Sheet::Bookmark(_) => &[(Yes, "Add"), (Cancel, "Cancel")],
            Sheet::Revisions(_) => &[(Yes, "Save table"), (Cancel, "Cancel")],
        }
    }
}

pub(crate) fn secret(ui: &mut Ui, label: &str, typed: &mut String) {
    ui.label(label);
    let field = ui.add(TextEdit::singleline(typed).password(true));
    // The first password field takes the cursor when the dialog opens.
    if ui.memory(|m| m.focused().is_none()) {
        field.request_focus();
    }
}

/// The chosen files, each of which can be left out; for joining, in an order that can be
/// changed. The list scrolls when there are many.
pub(crate) fn file_list(ui: &mut Ui, files: &mut Vec<PathBuf>, ordered: bool) {
    let count = files.len();
    let (mut swap, mut remove) = (None, None);
    crate::widgets::scrolled(ui, "files", |ui| {
        for (i, file) in files.iter().enumerate() {
            ui.horizontal(|ui| {
                if ordered {
                    let up = ui.add_enabled(i > 0, Button::new("↑"));
                    if up.on_hover_text("Earlier").clicked() {
                        swap = Some((i - 1, i));
                    }
                    let down = ui.add_enabled(i + 1 < count, Button::new("↓"));
                    if down.on_hover_text("Later").clicked() {
                        swap = Some((i, i + 1));
                    }
                }
                if ui.button("×").on_hover_text("Leave out").clicked() {
                    remove = Some(i);
                }
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let number = if ordered {
                    format!("{}. ", i + 1)
                } else {
                    String::new()
                };
                let label = egui::Label::new(format!("{number}{name}")).truncate();
                ui.add(label).on_hover_text(file.display().to_string());
            });
        }
    });
    if let Some((a, b)) = swap {
        files.swap(a, b);
    }
    if let Some(i) = remove {
        files.remove(i);
    }
}

fn batch_body(app: &mut App, ui: &mut Ui) {
    for (task, words) in TASKS {
        ui.radio_value(&mut app.batch.task, task, words);
    }
    if app.batch.needs_password() {
        secret(ui, "Password", &mut app.batch.password);
    }
    ui.add_space(8.0);
    let ordered = app.batch.task == Task::Join;
    file_list(ui, &mut app.batch.files, ordered);
    let count = app.batch.files.len();
    let folder = app.batch.folder.as_ref().map(|f| f.display().to_string());
    let mut pick = None;
    ui.horizontal(|ui| {
        if bar_button(ui, &app.theme, "Choose files…", Look::Plain, true).clicked() {
            pick = Some(Pick::BatchFiles);
        }
        ui.label(format!("{count} chosen"));
    });
    ui.horizontal(|ui| {
        if bar_button(ui, &app.theme, "Save results in…", Look::Plain, true).clicked() {
            pick = Some(Pick::Folder);
        }
        ui.label(folder.unwrap_or_else(|| "No folder chosen".to_string()));
    });
    if let Some(pick) = pick {
        app.jobs.pick(pick);
    }
}

/// The things to fill in, between the words and the buttons.
pub fn body(app: &mut App, ui: &mut Ui, sheet: &mut Sheet) {
    match sheet {
        Sheet::Unlock { typed, .. } => secret(ui, "Password", typed),
        Sheet::Protect(form) => protecting::body(ui, form),
        Sheet::Keys => keys::body(app, ui),
        Sheet::NewIdentity(form) => keys::new_identity_body(ui, form),
        Sheet::Batch => batch_body(app, ui),
        Sheet::Split(form) => splitting::body(ui, form),
        Sheet::Pictures(form) => exporting::body(ui, form),
        Sheet::Mark(form) => marking::body(app, ui, form),
        Sheet::FromPictures => imaging::body(app, ui),
        Sheet::Bookmark(form) => bookmarks::body(ui, form),
        Sheet::Revisions(rows) => revising::body(ui, rows),
        Sheet::Details(details, _) => exporting::details_body(ui, details),
        Sheet::Reduce | Sheet::Note(..) => {}
    }
}

pub fn answer(app: &mut App, sheet: Sheet, answer: Answer) {
    if answer == Answer::Cancel {
        return;
    }
    let yes = answer == Answer::Yes;
    match sheet {
        Sheet::Unlock {
            path, from, typed, ..
        } => app.jobs.read_with(path, from, Some(typed)),
        Sheet::Protect(_) if !yes => app.set_password(None),
        Sheet::Protect(form) => match form.protection() {
            Ok(protection) => app.set_password(Some(protection)),
            Err(why) => app.dialog = Some(Dialog::Error(why.to_string())),
        },
        Sheet::Reduce => {
            let level = if yes { Level::Light } else { Level::Strong };
            app.apply(Edit::Compress(level));
        }
        Sheet::Keys => keys::answer(app, yes),
        Sheet::NewIdentity(form) => keys::create(app, form),
        Sheet::Batch => start_batch(app),
        Sheet::Split(form) => splitting::start(app, form),
        Sheet::Pictures(form) => exporting::start(app, form),
        Sheet::Mark(form) => app.apply(form.edit()),
        Sheet::FromPictures => imaging::start(app),
        Sheet::Bookmark(form) => app.apply(form.edit()),
        Sheet::Revisions(rows) => app.apply(Edit::SetRevisions { rows }),
        Sheet::Details(..) => app.apply(Edit::RemoveDetails),
        Sheet::Note(..) => {}
    }
}

fn start_batch(app: &mut App) {
    let form = &app.batch;
    match &form.folder {
        Some(folder) if form.ready() => {
            let (files, folder, action) = (form.files.clone(), folder.clone(), form.action());
            let watch = app.watch(app.jobs.ctx(), "Working on the files", "file");
            app.jobs.batch(files, folder, action, watch);
            app.batch.password.clear();
        }
        _ => {
            let why = "Choose the files and a folder, and type a password if one is needed.";
            app.dialog = Some(Dialog::Error(why.to_string()));
        }
    }
}
