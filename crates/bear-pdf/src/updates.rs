//! The window that looks for an update, fetches it and hands over to it.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use egui::{Context, RichText, Ui};

use crate::app::App;
use crate::dialogs::popup;
use crate::theme::semibold;
use crate::update::{self, Progress, Release, Result, Step, Version};
use crate::widgets::{Look, bar_button};

/// The answer of work done beside the window's thread.
type Coming<T> = Receiver<Result<T>>;

fn start<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Coming<T> {
    let (send, receive) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = send.send(work());
        ctx.request_repaint();
    });
    receive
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
    OpenPage,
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
        let text = "It is downloaded from GitHub, checked and installed. Your settings are kept.";
        let buttons = vec![
            (Choice::Install, "Download and install"),
            (Choice::OpenPage, "What is new"),
            (Choice::Close, "Cancel"),
        ];
        (title, text, buttons)
    } else {
        let text = "This copy was not installed by a setup or a package, so download the \
                    new version yourself.";
        let buttons = vec![
            (Choice::OpenPage, "Open download page"),
            (Choice::Close, "Cancel"),
        ];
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
            "Bear PDF closes, installs it and opens again.",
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

impl Stage {
    fn words(&self) -> Words {
        let plain = |title: &str, choice, button| (title.to_string(), "", vec![(choice, button)]);
        match self {
            Self::Looking(_) => plain("Looking for a newer version…", Choice::Close, "Cancel"),
            Self::Latest => plain("This is the latest version.", Choice::Close, "Close"),
            Self::Found(release) => found_words(release),
            Self::Working(version, progress, _) if progress.installing.load(Relaxed) => {
                let text = if cfg!(target_os = "linux") {
                    "Your system may ask for an administrator's password."
                } else {
                    ""
                };
                (format!("Installing Bear PDF {version}…"), text, Vec::new())
            }
            Self::Working(version, ..) => plain(
                &format!("Downloading Bear PDF {version}…"),
                Choice::Close,
                "Cancel",
            ),
            Self::Done(version, step) => done_words(*version, step),
            Self::Failed(why) => (
                why.clone(),
                "",
                vec![
                    (Choice::Again, "Try again"),
                    (Choice::OpenPage, "Open download page"),
                    (Choice::Close, "Close"),
                ],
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
        ui.label("Connecting…");
        return;
    }
    ui.add(egui::ProgressBar::new(done as f32 / total as f32).desired_height(8.0));
    ui.label(format!("{} of {}", megabytes(done), megabytes(total)));
}

impl Updates {
    pub fn new(ctx: &Context) -> Self {
        Self(look(ctx))
    }

    /// Takes in what the work beside the window has finished.
    fn poll(&mut self, ctx: &Context) {
        let next = match &self.0 {
            Stage::Looking(coming) => coming.try_recv().ok().map(|result| match result {
                Ok(None) => Stage::Latest,
                Ok(Some(release)) => Stage::Found(release),
                Err(why) => fail(why),
            }),
            Stage::Working(version, _, coming) => {
                // The bar moves while nothing else does.
                ctx.request_repaint_after(Duration::from_millis(100));
                coming.try_recv().ok().map(|result| match result {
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

    /// Closing the window also ends a download that is under way.
    fn stop(&self) {
        if let Stage::Working(_, progress, _) = &self.0 {
            progress.cancelled.store(true, Relaxed);
        }
    }

    /// Acts on a button. Answers whether the window stays open.
    fn choose(&mut self, choice: Choice, ctx: &Context) -> bool {
        match choice {
            Choice::Install => self.install(ctx),
            Choice::Again => self.0 = look(ctx),
            Choice::OpenPage => {
                ctx.open_url(egui::OpenUrl::new_tab(update::PAGE));
                return false;
            }
            Choice::TakeOver => {
                if let Stage::Done(_, step) = &self.0 {
                    take_over(step, ctx);
                }
                return false;
            }
            Choice::Close => {
                self.stop();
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
    ui.label(RichText::new(title).font(semibold(14.0)));
    if !text.is_empty() {
        ui.label(text);
    }
    if let Stage::Working(_, progress, _) = stage {
        progress_bar(ui, progress);
    }
    ui.weak(format!("You have Bear PDF {}.", Version::current()));
    ui.add_space(8.0);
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
    let installing = matches!(&updates.0, Stage::Working(_, p, _) if p.installing.load(Relaxed));
    let choice = modal
        .inner
        .or((left && !installing).then_some(Choice::Close));
    if choice.is_none_or(|choice| updates.choose(choice, ctx)) {
        app.updates = Some(updates);
    }
}
