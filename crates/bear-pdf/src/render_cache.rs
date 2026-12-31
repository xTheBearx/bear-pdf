//! Draws pages on a thread of its own and keeps the pictures on the graphics card.

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Condvar, Mutex};

use bear_pdf_core::render::{Image, Source};

/// The most pictures kept before the longest unused are dropped.
const KEPT: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub tab: u64,
    pub version: u64,
    pub page: usize,
    /// The picture's pixels per point, in thousandths.
    pub scale: u32,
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
}

pub struct RenderCache {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    pictures: HashMap<Key, Picture>,
    wanted: Vec<(Key, Arc<Source>)>,
    frame: u64,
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
        let drawn = std::panic::catch_unwind(AssertUnwindSafe(|| {
            source.render(key.page, key.scale as f32 / 1000.0).ok()
        }));
        let Ok(mut held) = lock.lock() else { return };
        held.done.push((key, drawn.ok().flatten()));
        held.wanted.retain(|(k, _)| *k != key);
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
        }
    }

    /// The picture for `key`, asking for it if need be. Until it is ready an older or
    /// differently sized picture of the same page stands in.
    pub fn get(&mut self, key: Key, source: &Arc<Source>) -> Option<egui::TextureHandle> {
        if let Some(picture) = self.pictures.get_mut(&key) {
            picture.used = self.frame;
            return picture.texture.clone();
        }
        self.wanted.push((key, source.clone()));
        let stand_in = self
            .pictures
            .iter_mut()
            .filter(|(k, _)| k.tab == key.tab && k.page == key.page)
            .max_by_key(|(k, _)| (k.version, k.scale))?
            .1;
        stand_in.used = self.frame;
        stand_in.texture.clone()
    }

    /// Takes finished pictures and hands the thread this frame's wishes.
    pub fn end_frame(&mut self, ctx: &egui::Context) {
        let (lock, signal) = &*self.queue;
        let Ok(mut held) = lock.lock() else { return };
        for (key, image) in held.done.drain(..) {
            let texture = image.map(|i| {
                let color = egui::ColorImage::from_rgba_premultiplied([i.width, i.height], &i.rgba);
                ctx.load_texture("page", color, egui::TextureOptions::LINEAR)
            });
            self.pictures.insert(
                key,
                Picture {
                    texture,
                    used: self.frame,
                },
            );
        }
        self.wanted.retain(|(k, _)| !self.pictures.contains_key(k));
        held.wanted = std::mem::take(&mut self.wanted);
        signal.notify_one();
        drop(held);
        self.evict();
        self.frame += 1;
    }

    fn evict(&mut self) {
        while self.pictures.len() > KEPT {
            let oldest = self
                .pictures
                .iter()
                .filter(|(_, p)| p.used + 1 < self.frame)
                .min_by_key(|(_, p)| p.used)
                .map(|(k, _)| *k);
            let Some(oldest) = oldest else { return };
            self.pictures.remove(&oldest);
        }
    }

    pub fn forget(&mut self, tab: u64) {
        self.pictures.retain(|k, _| k.tab != tab);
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
