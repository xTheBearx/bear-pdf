//! Reuse the last presented Glow frame during passive pointer motion.
//! Bear PDF and Bear Torrent patch for eframe 0.38.1.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::egui::epaint::textures::TexturesDelta;
use crate::egui::epaint::{Primitive, Vertex};
use crate::egui::{ClippedPrimitive, Event, TextureId};
use crate::egui::{Context, PlatformOutput, RawInput};

// Retain at most one modest set of meshes. A very large selection or page
// overlay should not raise the application's steady-state memory use.
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Surface {
    pub size: [u32; 2],
    pub pixels_per_point: f32,
    pub clear_color: [f32; 4],
}

type Scene = Vec<ClippedPrimitive>;

#[derive(Default)]
pub(super) struct History {
    presented: Option<(Surface, Scene)>,
    follow_ups: u8,
    requests: Arc<AtomicUsize>,
    expected: Option<usize>,
}

impl History {
    // Unlike the wake callback, the observer sees delayed and coalesced
    // requests too. egui's automatic settling callbacks do not increment it.
    pub fn observe(&self, ctx: &Context) {
        let requests = Arc::clone(&self.requests);
        ctx.set_repaint_observer(move |_| {
            requests.fetch_add(1, Ordering::SeqCst);
        });
    }

    pub fn invalidate(&mut self) {
        self.presented = None;
        self.follow_ups = 0;
        self.expected = None;
    }

    // Check queued input without consuming it or advancing the pass count.
    pub fn can_defer(&self, events: &[Event], button_down: bool) -> bool {
        self.presented.is_some()
            && !button_down
            && (!events.is_empty() || self.follow_ups > 0)
            && events.iter().all(is_motion)
    }

    // egui 0.38 requests two passes after each input batch. Both must
    // consume their repaint requests, even when the second needs no UI.
    pub fn passive(&mut self, events: &[Event], button_down: bool) -> bool {
        if button_down || !events.iter().all(is_motion) {
            self.follow_ups = 0;
            return false;
        }
        if !events.is_empty() {
            self.follow_ups = 2;
            // The input batch itself makes one immediate request.
            self.expected = Some(self.requests.load(Ordering::SeqCst).wrapping_add(1));
        } else if self.follow_ups != 0 {
            self.follow_ups -= 1;
        } else {
            return false;
        }
        true
    }

    // Keep the full path for custom cursors, editors and accessibility.
    pub fn check_output(&mut self, output: &PlatformOutput) {
        if output.num_completed_passes != 1
            || output.cursor_image.is_some()
            || output.ime.is_some()
            || output.accesskit_update.is_some()
            || !output.events.is_empty()
            || !output.commands.is_empty()
        {
            self.expected = None;
        }
    }

    // Only the final empty pass after two unchanged frames qualifies.
    // Every presentation, invalidation or additional repaint cancels it.
    pub fn take_settled(&mut self, ctx: &Context, input: &RawInput) -> Option<usize> {
        if self.follow_ups != 1 || self.presented.is_none() {
            return None;
        }
        let expected = self.expected.take()?;
        if !input.events.is_empty()
            || !input.focused
            || !input.hovered_files.is_empty()
            || !input.dropped_files.is_empty()
            || !input.viewport().events.is_empty()
            || ctx.input(|i| {
                i.pointer.any_down()
                    || i.any_touches()
                    || i.modifiers.any()
                    || !i.keys_down.is_empty()
                    || i.raw.screen_rect != input.screen_rect
                    || i.viewport() != input.viewport()
            })
            || ctx.memory(|m| m.focused().is_some() || m.options.screen_reader)
            || crate::egui::Popup::is_any_open(ctx)
            || self.requests.load(Ordering::SeqCst) != expected
        {
            return None;
        }
        self.follow_ups = 0;
        Some(expected)
    }

    // If a worker raced the check, its wake may have been coalesced
    // with the tick we just consumed. Schedule a full pass in that case.
    pub fn finish_settled(&self, ctx: &Context, expected: usize) {
        if self.requests.load(Ordering::SeqCst) != expected {
            ctx.request_repaint();
        }
    }

    pub fn unchanged(
        &self,
        surface: Surface,
        primitives: &[ClippedPrimitive],
        textures: &TexturesDelta,
    ) -> bool {
        let Some((last, previous)) = &self.presented else {
            return false;
        };
        textures.is_empty()
            && *last == surface
            && previous.len() == primitives.len()
            && previous.iter().zip(primitives).all(same_primitive)
    }

    // Take ownership only after a successful swap. Never trust a raw GL
    // texture or a paint callback, which can change behind egui's back.
    pub fn presented(&mut self, surface: Surface, scene: Scene) {
        self.expected = None;
        let fits = cacheable(&scene, scene.capacity());
        self.presented = fits.then_some((surface, scene));
    }
}

fn is_motion(event: &Event) -> bool {
    matches!(event, Event::PointerMoved(_) | Event::MouseMoved(_))
}

fn cacheable(primitives: &[ClippedPrimitive], capacity: usize) -> bool {
    let mut bytes = capacity * size_of::<ClippedPrimitive>();
    if bytes > MAX_BYTES {
        return false;
    }
    for item in primitives {
        match &item.primitive {
            Primitive::Clear(_) => {}
            Primitive::Callback(_) => return false,
            Primitive::Mesh(mesh) => {
                if matches!(mesh.texture_id, TextureId::User(_)) {
                    return false;
                }
                bytes += mesh.indices.capacity() * size_of::<u32>()
                    + mesh.vertices.capacity() * size_of::<Vertex>();
                if bytes > MAX_BYTES {
                    return false;
                }
            }
        }
    }
    true
}

fn same_primitive((a, b): (&ClippedPrimitive, &ClippedPrimitive)) -> bool {
    a.clip_rect == b.clip_rect
        && match (&a.primitive, &b.primitive) {
            (Primitive::Mesh(left), Primitive::Mesh(right)) => left == right,
            (Primitive::Clear(left), Primitive::Clear(right)) => left == right,
            _ => false,
        }
}
