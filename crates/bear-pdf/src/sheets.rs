//! The dialogs with things to fill in: passwords, file size and batches.

use std::path::PathBuf;

use bear_pdf_core::batch::Action;
use bear_pdf_core::compress::Level;
use bear_pdf_core::edit::Edit;
use egui::{TextEdit, Ui};

use crate::app::App;
use crate::dialogs::{Answer, Dialog};
use crate::jobs::Pick;
use crate::widgets::{Look, bar_button};

pub enum Sheet {
    /// The password of a file, to open or unlock it.
    Unlock {
        path: PathBuf,
        from: Option<PathBuf>,
        wrong: bool,
        typed: String,
    },
    /// A new password, typed twice.
    Protect {
        typed: String,
        again: String,
    },
    Reduce,
    Batch,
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

    pub fn protect() -> Self {
        Sheet::Protect {
            typed: String::new(),
            again: String::new(),
        }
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
            Sheet::Protect { .. } => (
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
            Sheet::Batch => (
                "Do to many files",
                "The results are new files. The originals are left as they are.".to_string(),
            ),
            Sheet::Note(title, text) => (title, text.clone()),
        }
    }

    pub fn choices(&self) -> &'static [(Answer, &'static str)] {
        use Answer::{Cancel, No, Yes};
        match self {
            Sheet::Unlock { .. } => &[(Yes, "Open"), (Cancel, "Cancel")],
            Sheet::Protect { .. } => &[
                (Yes, "Set password"),
                (No, "Remove password"),
                (Cancel, "Cancel"),
            ],
            Sheet::Reduce => &[(Yes, "Keep quality"), (No, "Smallest"), (Cancel, "Cancel")],
            Sheet::Batch => &[(Yes, "Start"), (Cancel, "Cancel")],
            Sheet::Note(..) => &[(Cancel, "Close")],
        }
    }
}

fn secret(ui: &mut Ui, label: &str, typed: &mut String) {
    ui.label(label);
    let field = ui.add(TextEdit::singleline(typed).password(true));
    // The first password field takes the cursor when the dialog opens.
    if ui.memory(|m| m.focused().is_none()) {
        field.request_focus();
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
        Sheet::Protect { typed, again } => {
            secret(ui, "New password", typed);
            secret(ui, "Type it again", again);
        }
        Sheet::Batch => batch_body(app, ui),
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
        Sheet::Protect { .. } if !yes => app.set_password(None),
        Sheet::Protect { typed, again } => {
            if typed.is_empty() || typed != again {
                let why = "The two passwords must be the same and not empty.";
                app.dialog = Some(Dialog::Error(why.to_string()));
            } else {
                app.set_password(Some(typed));
            }
        }
        Sheet::Reduce => {
            let level = if yes { Level::Light } else { Level::Strong };
            app.apply(Edit::Compress(level));
        }
        Sheet::Batch => start_batch(app),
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
