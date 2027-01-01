//! The window that looks for an update, fetches it and hands over to it.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use egui::{Context, RichText, Ui};

use crate::app::App;
use crate::dialogs::popup;
use crate::theme::semibold;
use crate::update::{self, Progress, Release, Result, Step, Version};
use crate::widgets::{Look, bar_button, scrolled};

mod release;
pub(crate) use release::about;
#[cfg(test)]
mod tests;

/// The answer of work done beside the window's thread.
type Coming<T> = Receiver<Result<T>>;

fn start<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Coming<T> {
    let (send, receive) = channel();
    let wake = ctx.clone();
    let worker = std::thread::Builder::new().name("update".into());
    if worker
        .spawn(move || {
            let _ = send.send(work());
            wake.request_repaint();
        })
        .is_err()
    {
        ctx.request_repaint();
    }
    receive
}

/// A stopped worker must leave a retryable error instead of a frozen dialog.
fn receive<T>(coming: &Coming<T>) -> Option<Result<T>> {
    match coming.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("The update task stopped.".into())),
    }
}

enum Stage {
    Looking(Coming<Option<Release>>),
    Latest,
    Found(Release),
    Working(Version, Arc<Progress>, Coming<Step>),
    Done(Version, Step),
    Failed(String),
}

pub struct Updates(Stage);

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Install,
    Notes,
    Again,
    TakeOver,
    Close,
}

fn look(ctx: &Context) -> Stage {
    Stage::Looking(start(ctx, update::check))
}

fn fail(why: String) -> Stage {
    crate::diagnostics::record("update", &why);
    Stage::Failed(why)
}

/// The words, then the buttons. The first button is the main one.
type Words = (String, &'static str, Vec<(Choice, &'static str)>);

fn found_words(release: &Release) -> Words {
    let title = format!("Bear PDF {} is available.", release.version);
    if release.package.is_some() {
        let text = "Publisher signature verified. Bear PDF checks the download \
                    against the signed checksum before installing.";
        let buttons = vec![
            (Choice::Install, "Download and install"),
            (Choice::Notes, "Release notes"),
            (Choice::Close, "Cancel"),
        ];
        (title, text, buttons)
    } else {
        let text = "This copy needs a manual update. Open the release notes in \
                    your browser to find the downloads.";
        let buttons = vec![(Choice::Notes, "Release notes"), (Choice::Close, "Cancel")];
        (title, text, buttons)
    }
}

fn done_words(version: Version, step: &Step) -> Words {
    let (title, text, act, leave) = match step {
        Step::Restart(_) => (
            format!("Bear PDF {version} is installed."),
            "Restart to use it.",
            "Restart now",
            "Later",
        ),
        Step::Close(_) => (
            format!("Bear PDF {version} is ready."),
            "Download verified. Bear PDF asks about unsaved files before it closes.",
            "Install and restart",
            "Cancel",
        ),
        Step::Drag => (
            format!("The disk image of Bear PDF {version} is open."),
            "Quit Bear PDF, then drag the new one to Applications.",
            "Quit now",
            "Later",
        ),
    };
    let buttons = vec![(Choice::TakeOver, act), (Choice::Close, leave)];
    (title, text, buttons)
}

fn working_words(version: Version, progress: &Progress) -> Words {
    if progress.installing() {
        let text = if cfg!(target_os = "linux") {
            "Download verified. Your system may ask for an administrator password."
        } else {
            "Download verified."
        };
        return (format!("Installing Bear PDF {version}…"), text, Vec::new());
    }
    let total = progress.total.load(Relaxed);
    let title = if total > 0 && progress.done.load(Relaxed) >= total {
        format!("Verifying Bear PDF {version}…")
    } else {
        format!("Downloading Bear PDF {version}…")
    };
    let text = "The file must match the signed checksum.";
    (title, text, vec![(Choice::Close, "Cancel")])
}

impl Stage {
    fn words(&self) -> Words {
        match self {
            Self::Looking(_) => (
                "Checking for updates…".into(),
                "Looking for a release on GitHub.",
                vec![(Choice::Close, "Cancel")],
            ),
            Self::Latest => (
                "No newer release is available.".into(),
                "",
                vec![(Choice::Close, "Close"), (Choice::Notes, "Release notes")],
            ),
            Self::Found(release) => found_words(release),
            Self::Working(version, progress, _) => working_words(*version, progress),
            Self::Done(version, step) => done_words(*version, step),
            Self::Failed(why) => (
                format!("Update failed. {why}"),
                "Try again to check the release and its signature.",
                vec![(Choice::Again, "Try again"), (Choice::Close, "Close")],
            ),
        }
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

fn progress_bar(ui: &mut Ui, progress: &Progress) {
    let done = progress.done.load(Relaxed);
    let total = progress.total.load(Relaxed);
    if total == 0 {
        if done == 0 {
            ui.label("Connecting…");
        } else {
            ui.label(format!("{} downloaded", megabytes(done)));
        }
        return;
    }
    let part = done.min(total) as f32 / total as f32;
    ui.add(egui::ProgressBar::new(part).desired_height(ui.spacing().item_spacing.y));
    ui.label(format!("{} of {}", megabytes(done), megabytes(total)));
}

impl Updates {
    pub fn new(ctx: &Context) -> Self {
        Self(look(ctx))
    }

    /// Takes in what the work beside the window has finished.
    fn poll(&mut self, ctx: &Context) {
        let next = match &self.0 {
            Stage::Looking(coming) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                receive(coming).map(|result| match result {
                    Ok(None) => Stage::Latest,
                    Ok(Some(release)) => Stage::Found(release),
                    Err(why) => fail(why),
                })
            }
            Stage::Working(version, _, coming) => {
                // The bar moves while nothing else does.
                ctx.request_repaint_after(Duration::from_millis(100));
                receive(coming).map(|result| match result {
                    Ok(step) => Stage::Done(*version, step),
                    Err(why) => fail(why),
                })
            }
            _ => None,
        };
        if let Some(next) = next {
            self.0 = next;
        }
    }

    fn install(&mut self, ctx: &Context) {
        let Stage::Found(release) = &self.0 else {
            return;
        };
        let release = release.clone();
        let version = release.version;
        let progress = Arc::new(Progress::default());
        let shared = progress.clone();
        let coming = start(ctx, move || update::run(&release, &shared));
        self.0 = Stage::Working(version, progress, coming);
    }

    /// Acts on a button. Answers whether the window stays open.
    fn choose(&mut self, choice: Choice, ctx: &Context) -> bool {
        match choice {
            Choice::Install => self.install(ctx),
            Choice::Again => self.0 = look(ctx),
            Choice::Notes => {
                let version = match &self.0 {
                    Stage::Found(release) => release.version,
                    Stage::Latest => Version::current(),
                    _ => return true,
                };
                release::notes(ctx, version);
            }
            Choice::TakeOver => {
                if let Stage::Done(_, step) = &self.0 {
                    take_over(step, ctx);
                }
                return false;
            }
            Choice::Close => {
                if let Stage::Working(_, progress, _) = &self.0 {
                    return !progress.cancel();
                }
                return false;
            }
        }
        true
    }
}

/// Closes the program, which asks first about unsaved work, and starts the new one.
fn take_over(step: &Step, ctx: &Context) {
    if let Step::Restart(next) | Step::Close(next) = step {
        update::succeed(Some(next.clone()));
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

fn body(app: &App, ui: &mut Ui, stage: &Stage) -> Option<Choice> {
    let (title, text, buttons) = stage.words();
    scrolled(ui, "update status", |ui| {
        let label =
            RichText::new(title).font(semibold(ui.text_style_height(&egui::TextStyle::Body)));
        ui.add(egui::Label::new(label).selectable(true));
        if !text.is_empty() {
            ui.label(text);
        }
        if let Stage::Working(_, progress, _) = stage {
            progress_bar(ui, progress);
        }
        ui.weak(format!("Running {}", release::build()));
        if !matches!(stage, Stage::Working(..) | Stage::Looking(_)) {
            release::details(app, ui);
        }
    });
    ui.add_space(app.theme.size("gap"));
    let mut chosen = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        for (i, &(choice, words)) in buttons.iter().enumerate().rev() {
            let look = if i == 0 { Look::Main } else { Look::Plain };
            if bar_button(ui, &app.theme, words, look, true).clicked() {
                chosen = Some(choice);
            }
        }
    });
    chosen
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut updates) = app.updates.take() else {
        return;
    };
    updates.poll(ctx);
    let (modal, closed) = popup(app, ctx, "Updates", |app, ui| body(app, ui, &updates.0));
    // A click beside the window must not end a download; the cross and Esc do.
    let left = closed || ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let choice = modal.inner.or(left.then_some(Choice::Close));
    if choice.is_none_or(|choice| updates.choose(choice, ctx)) {
        app.updates = Some(updates);
    }
}
