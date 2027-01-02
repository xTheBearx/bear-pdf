//! Draws pages on a thread of its own and keeps the pictures on the graphics card.

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Condvar, Mutex};

use bear_pdf_core::render::{Image, Source};

#[cfg(test)]
mod tests;
mod tiles;
pub use tiles::{Tile, tiles};

// Visible pictures are pinned even if the display needs more than this.
// Keep a count limit too, including failed requests and tiny thumbnails.
const BUDGET: usize = 64 * 1024 * 1024;
const KEPT: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Thumbnail,
    Page,
    Tile(Tile),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub part: Part,
    pub tab: u64,
    pub version: u64,
    pub page: usize,
    /// The picture's pixels per point, in thousandths.
    pub scale: u32,
}

impl Key {
    fn render(self, source: &Source) -> bear_pdf_core::Result<Image> {
        if let Part::Tile(tile) = self.part {
            let area = tile.sample_area(source.geometry(self.page)?, self.scale);
            return source.render_region(self.page, area, tile.pixels());
        }
        source.render(self.page, self.scale as f32 / 1000.0)
    }

    fn obsolete(self, view: Key) -> bool {
        self.tab == view.tab
            && (self.version != view.version
                || (self.part != Part::Thumbnail && self.scale != view.scale))
    }
}

#[derive(Default)]
struct Queue {
    wanted: Vec<(Key, Arc<Source>)>,
    done: Vec<(Key, Option<Image>)>,
    closed: bool,
}

struct Picture {
    texture: Option<egui::TextureHandle>,
    used: u64,
    bytes: usize,
}

pub struct RenderCache {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    pictures: HashMap<Key, Picture>,
    wanted: Vec<(Key, Arc<Source>)>,
    frame: u64,
    view: Option<Key>,
}

fn work(queue: Arc<(Mutex<Queue>, Condvar)>, ctx: egui::Context) {
    let (lock, signal) = &*queue;
    loop {
        let Ok(mut held) = lock.lock() else { return };
        while held.wanted.is_empty() && !held.closed {
            let Ok(next) = signal.wait(held) else { return };
            held = next;
        }
        if held.closed {
            return;
        }
        let (key, source) = held.wanted.remove(0);
        drop(held);
        // A damaged page must not take the drawing thread down with it.
        let drawn = std::panic::catch_unwind(AssertUnwindSafe(|| key.render(&source).ok()));
        let Ok(mut held) = lock.lock() else { return };
        held.done.push((key, drawn.ok().flatten()));
        held.wanted.retain(|(k, _)| *k != key);
        drop(held);
        ctx.request_repaint();
    }
}

impl RenderCache {
    pub fn new(ctx: egui::Context) -> Self {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let theirs = queue.clone();
        std::thread::spawn(move || work(theirs, ctx));
        Self {
            queue,
            pictures: HashMap::new(),
            wanted: Vec::new(),
            frame: 0,
            view: None,
        }
    }

    /// Ask for a missing picture. A different size of the same page can
    /// stand in until it is ready, but never a different document revision.
    pub fn get(&mut self, key: Key, source: &Arc<Source>) -> Option<egui::TextureHandle> {
        if key.part != Part::Thumbnail {
            self.view = Some(key);
        }
        if let Some(picture) = self.pictures.get_mut(&key) {
            picture.used = self.frame;
            return picture.texture.clone();
        }
        if !self.wanted.iter().any(|(k, _)| *k == key) {
            self.wanted.push((key, source.clone()));
        }
        if matches!(key.part, Part::Tile(_)) {
            return None;
        }
        self.preview(key)
    }

    /// A tile must never stand in for a whole page or a neighbouring tile.
    pub fn preview(&mut self, key: Key) -> Option<egui::TextureHandle> {
        let stand_in = self
            .pictures
            .iter_mut()
            .filter(|(k, p)| {
                k.tab == key.tab
                    && k.version == key.version
                    && k.page == key.page
                    && !matches!(k.part, Part::Tile(_))
                    && p.texture.is_some()
            })
            .max_by_key(|(k, _)| k.scale)?
            .1;
        stand_in.used = self.frame;
        stand_in.texture.clone()
    }

    /// Takes finished pictures and hands the thread this frame's wishes.
    pub fn end_frame(&mut self, ctx: &egui::Context) {
        let (lock, signal) = &*self.queue;
        let Ok(mut held) = lock.lock() else { return };
        // Only upload results still needed by the current view. A render
        // may complete after a tab closes or while the reader changes zoom.
        let mut ready = std::mem::take(&mut held.done);
        ready.retain(|(key, _)| self.wanted.iter().any(|(k, _)| k == key));
        self.wanted
            .retain(|(key, _)| !ready.iter().any(|(k, _)| k == key));
        held.wanted = std::mem::take(&mut self.wanted);
        if !held.wanted.is_empty() {
            signal.notify_one();
        }
        drop(held);

        for (key, image) in ready {
            let bytes = image.as_ref().map_or(0, |i| i.rgba.len());
            let texture = image.map(|i| {
                let color = egui::ColorImage::from_rgba_premultiplied([i.width, i.height], &i.rgba);
                ctx.load_texture("page", color, egui::TextureOptions::LINEAR)
            });
            self.pictures.insert(
                key,
                Picture {
                    texture,
                    used: self.frame,
                    bytes,
                },
            );
        }
        self.evict(BUDGET);
        self.frame += 1;
    }

    fn evict(&mut self, budget: usize) {
        if let Some(view) = self.view.take() {
            self.pictures
                .retain(|key, picture| picture.used == self.frame || !key.obsolete(view));
        }
        let mut bytes: usize = self.pictures.values().map(|p| p.bytes).sum();
        if bytes <= budget && self.pictures.len() <= KEPT {
            return;
        }
        let mut unused: Vec<_> = self
            .pictures
            .iter()
            .filter(|(_, p)| p.used != self.frame)
            .map(|(key, p)| (*key, p.used))
            .collect();
        unused.sort_unstable_by_key(|&(_, used)| used);
        for (key, _) in unused {
            if bytes <= budget && self.pictures.len() <= KEPT {
                break;
            }
            if let Some(old) = self.pictures.remove(&key) {
                bytes -= old.bytes;
            }
        }
    }

    pub fn forget(&mut self, tab: u64) {
        self.pictures.retain(|k, _| k.tab != tab);
        self.wanted.retain(|(k, _)| k.tab != tab);
        if let Ok(mut held) = self.queue.0.lock() {
            held.wanted.retain(|(k, _)| k.tab != tab);
            held.done.retain(|(k, _)| k.tab != tab);
        }
    }
}

impl Drop for RenderCache {
    fn drop(&mut self) {
        let (lock, signal) = &*self.queue;
        if let Ok(mut held) = lock.lock() {
            held.closed = true;
        }
        signal.notify_one();
    }
}

#[test]
fn review_jump_to_right_page_brings_it_into_view() {
    use crate::{
        app::App,
        canvas,
        command::Command,
        doc::DocInfo,
        tab::{Fit, Tab},
    };
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
    let pdf = include_bytes!("../../../integration/sample.pdf").to_vec();
    let bytes = Arc::new(bear_pdf_core::batch::join(vec![pdf; 4]).unwrap());
    let info = DocInfo::read(&bytes).unwrap();
    let mut tab = Tab::new(1, "pages.pdf".into(), bytes, info);
    tab.fit = Fit::No;
    tab.zoom = 3.0;
    assert!(tab.info.pages[0].width * 4.0 > 900.);
    app.tabs.push(tab);
    app.two_up = true;
    let show = |app: &mut App, i: usize| {
        app.pictures.wanted.clear();
        let input = egui::RawInput {
            time: Some(i as f64 / 60.),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900., 600.),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| canvas::show(app, ui));
        output.textures_delta.clear();
    };
    show(&mut app, 0);
    app.run(&ctx, Command::NextPage);
    for i in 1..21 {
        show(&mut app, i);
    }
    assert_eq!(app.tab().unwrap().page, 1);
    let drawn: Vec<_> = app.pictures.wanted.iter().map(|(k, _)| k.page).collect();
    assert!(
        drawn.contains(&1),
        "page 2 selected but the canvas requested only {drawn:?} (zero-based)"
    );
    app.run(&ctx, Command::PreviousPage);
    for i in 21..41 {
        show(&mut app, i);
    }
    assert_eq!(app.tab().unwrap().page, 0);
    assert!(app.pictures.wanted.iter().any(|(key, _)| key.page == 0));
    // Jump past a row. Scrolling must not reset the active page to the
    // left side of the destination spread.
    app.run(&ctx, Command::LastPage);
    let last = app.tab().unwrap().info.pages.len() - 1;
    for i in 41..61 {
        show(&mut app, i);
        assert_eq!(app.tab().unwrap().page, last);
    }
    assert!(app.pictures.wanted.iter().any(|(key, _)| key.page == last));
}
