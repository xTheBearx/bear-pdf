//! Long work: how far it has got, the person's Cancel, and what there is to open after it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use egui::{Sense, Stroke, Ui, vec2};

use crate::app::App;
use crate::diagnostics;

#[derive(Default)]
struct State {
    done: AtomicUsize,
    total: AtomicUsize,
    cancelled: AtomicBool,
    finished: AtomicBool,
    /// The person is still being asked something: there is no work to show yet.
    asking: AtomicBool,
}

/// One piece of long work, shared by the window and the thread doing it.
#[derive(Clone)]
pub struct Watch {
    words: &'static str,
    /// What is counted: a page or a file.
    unit: &'static str,
    state: Arc<State>,
    ctx: egui::Context,
}

/// Held by the working thread; the work counts as over when this is dropped.
pub struct Running(pub Watch);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.state.finished.store(true, Relaxed);
        self.0.ctx.request_repaint();
    }
}

impl Watch {
    pub fn new(ctx: egui::Context, words: &'static str, unit: &'static str) -> Self {
        Self {
            words,
            unit,
            state: Arc::default(),
            ctx,
        }
    }

    /// Keeps the work out of the status bar until its first step.
    pub fn starts_after_asking(&self) {
        self.state.asking.store(true, Relaxed);
    }

    /// Says that `done` of `total` are done, and answers whether to go on.
    pub fn step(&self, done: usize, total: usize) -> bool {
        self.state.asking.store(false, Relaxed);
        self.state.done.store(done, Relaxed);
        self.state.total.store(total, Relaxed);
        self.ctx.request_repaint();
        !self.cancelled()
    }

    pub fn cancelled(&self) -> bool {
        self.state.cancelled.load(Relaxed)
    }

    fn line(&self) -> String {
        let total = self.state.total.load(Relaxed);
        let now = (self.state.done.load(Relaxed) + 1).min(total);
        match (self.cancelled(), total) {
            (true, _) => format!("{}: stopping…", self.words),
            (false, 0) => format!("{}…", self.words),
            _ => format!("{}: {} {now} of {total}", self.words, self.unit),
        }
    }
}

/// The left of the status bar: the work under way, or what was said last.
pub fn status(app: &mut App, ui: &mut Ui) {
    app.work.retain(|w| !w.state.finished.load(Relaxed));
    let shown = |w: &&Watch| !w.state.asking.load(Relaxed);
    if let Some(watch) = app.work.last().filter(shown) {
        let line = watch.line();
        busy_mark(ui);
        ui.label(line);
        if ui.button("Cancel").clicked() {
            watch.state.cancelled.store(true, Relaxed);
        }
        return;
    }
    match app.message.strip_prefix('◐') {
        Some(rest) => {
            busy_mark(ui);
            ui.label(rest.trim_start());
        }
        None => {
            ui.label(&app.message);
        }
    }
    after(app, ui);
}

/// The design's ◐, drawn because the font has no sign for it.
fn busy_mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    let ink = ui.visuals().text_color();
    let (centre, radius) = (rect.center(), 5.0);
    let left = (0..=16)
        .map(|i| {
            let turn = std::f32::consts::PI * (0.5 + i as f32 / 16.0);
            centre + radius * vec2(turn.cos(), turn.sin())
        })
        .collect();
    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(left, ink, Stroke::NONE));
    painter.circle_stroke(centre, radius, Stroke::new(1.0, ink));
}

/// Buttons to reach what was just written, shown while the message about it is.
fn after(app: &mut App, ui: &mut Ui) {
    let Some((said, path)) = app.written.clone() else {
        return;
    };
    if said != app.message {
        app.written = None;
        return;
    }
    let open_here = app.tabs.iter().any(|t| t.path == path);
    if is_pdf(&path) && !open_here && ui.button("Open file").clicked() {
        app.jobs.read(path.clone(), None);
    }
    if ui.button("Show in folder").clicked() && diagnostics::reveal(&path).is_err() {
        app.message = "× The folder could not be opened".to_string();
    }
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

impl App {
    /// Says that something was written, with the way to it.
    pub(crate) fn wrote(&mut self, said: &str, path: PathBuf) {
        self.message = said.to_string();
        self.written = Some((said.to_string(), path));
    }

    /// Starts watching a piece of long work.
    pub(crate) fn watch(
        &mut self,
        ctx: egui::Context,
        words: &'static str,
        unit: &'static str,
    ) -> Watch {
        let watch = Watch::new(ctx, words, unit);
        self.work.push(watch.clone());
        watch
    }
}
