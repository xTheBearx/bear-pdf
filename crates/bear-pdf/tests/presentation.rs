//! Check the exact decision used by the desktop renderer before a swap.

use eframe::egui;
use egui::epaint::textures::TexturesDelta;
use egui::epaint::{Mesh, PaintCallback, Primitive};
use egui::{ClippedPrimitive, Color32, Event, Rect, TextureId, pos2, vec2};
use present::{History, Surface};
use std::sync::Arc;

// Compile the production module here so the locked application test runner
// covers the patch without pulling in eframe's own development dependencies.
#[path = "../../../vendor/eframe/src/native/present.rs"]
mod present;

const WINDOW: Surface = Surface {
    size: [900, 700],
    pixels_per_point: 1.,
    clear_color: [0., 0., 0., 1.],
};

fn picture() -> Vec<ClippedPrimitive> {
    let clip_rect = Rect::from_min_size(pos2(0., 0.), vec2(100., 80.));
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(clip_rect, Color32::WHITE);
    vec![
        ClippedPrimitive {
            clip_rect,
            primitive: Primitive::Mesh(mesh),
        },
        ClippedPrimitive {
            clip_rect,
            primitive: Primitive::Clear(clip_rect.shrink(8.)),
        },
    ]
}

fn shown() -> History {
    let mut history = History::default();
    history.presented(WINDOW, picture());
    history
}

#[test]
fn motion_waits_for_native_exposure_without_consuming_events() {
    let mut history = History::default();
    let events = [Event::PointerMoved(pos2(2., 3.))];
    assert!(!history.can_defer(&events, false));
    history.presented(WINDOW, picture());
    assert!(!history.can_defer(&[], false));
    assert!(!history.can_defer(&events, true));
    assert!(history.can_defer(&events, false));
    assert!(history.passive(&events, false));
    assert!(!history.can_defer(&[Event::PointerGone], false));
    // Repeated scheduler checks must leave both passes available.
    for _ in 0..2 {
        assert!(history.can_defer(&[], false));
        assert!(history.can_defer(&[], false));
        assert!(history.passive(&[], false));
    }
    assert!(!history.can_defer(&[], false));
    history.invalidate();
    assert!(!history.can_defer(&events, false));
}

#[test]
fn passive_motion_includes_only_its_two_settling_passes() {
    let mut history = shown();
    assert!(!history.passive(&[], false));
    let first = Event::PointerMoved(pos2(5., 4.));
    assert!(history.passive(&[first], false));
    assert!(history.passive(&[], false));
    let raw = Event::MouseMoved(vec2(2., 1.));
    assert!(history.passive(&[raw], false));
    assert!(history.passive(&[], false));
    assert!(history.passive(&[], false));
    assert!(!history.passive(&[], false));
}

#[test]
fn dragging_clicks_wheel_and_leaving_cancel_reuse() {
    let mut history = shown();
    let at = pos2(4., 7.);
    let moved = || Event::PointerMoved(at);
    assert!(!history.passive(&[moved()], true));
    let click = Event::PointerButton {
        pos: at,
        pressed: true,
        button: egui::PointerButton::Primary,
        modifiers: Default::default(),
    };
    let scroll = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0., -1.),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    };
    for event in [click, scroll, Event::PointerGone] {
        assert!(history.passive(&[moved()], false));
        assert!(!history.passive(&[moved(), event], false));
        assert!(!history.passive(&[], false));
    }
}

#[test]
fn native_damage_and_display_changes_force_a_fresh_frame() {
    let mut history = shown();
    let scene = picture();
    let delta = TexturesDelta::default();
    assert!(history.unchanged(WINDOW, &scene, &delta));
    let mut changed = WINDOW;
    changed.size[0] += 1;
    assert!(!history.unchanged(changed, &scene, &delta));
    changed = WINDOW;
    changed.pixels_per_point = 2.;
    assert!(!history.unchanged(changed, &scene, &delta));
    changed = WINDOW;
    changed.clear_color[0] = 0.25;
    assert!(!history.unchanged(changed, &scene, &delta));
    history.passive(&[Event::PointerMoved(pos2(1., 1.))], false);
    history.invalidate();
    assert!(!history.passive(&[], false));
    assert!(!history.unchanged(WINDOW, &scene, &delta));
}

#[test]
fn clip_clear_and_draw_order_matter() {
    let history = shown();
    let delta = TexturesDelta::default();
    let changed = |scene: &[_]| !history.unchanged(WINDOW, scene, &delta);
    let mut scene = picture();
    assert!(!changed(&scene));
    assert!(changed(&scene[..1]));
    scene.reverse();
    assert!(changed(&scene));
    scene.reverse();
    scene[1].clip_rect.min.x += 1.;
    assert!(changed(&scene));
    let mut scene = picture();
    scene[1].primitive = Primitive::Clear(Rect::ZERO);
    assert!(changed(&scene));
}

#[test]
fn geometry_color_and_texture_identity_matter() {
    let history = shown();
    let textures = TexturesDelta::default();
    for change in 0..5 {
        let mut scene = picture();
        let Primitive::Mesh(mesh) = &mut scene[0].primitive else {
            panic!("expected the fixture's first primitive to be a mesh");
        };
        match change {
            0 => mesh.vertices[0].pos.x += 1.,
            1 => mesh.vertices[0].color = Color32::BLACK,
            2 => mesh.vertices[0].uv.y += 0.1,
            3 => mesh.indices.swap(0, 1),
            _ => mesh.texture_id = TextureId::Managed(42),
        }
        assert!(!history.unchanged(WINDOW, &scene, &textures));
    }
}

#[test]
fn uploads_and_frees_are_never_lost_behind_equal_meshes() {
    let mut textures = TexturesDelta::default();
    let scene = picture();
    let history = shown();
    let id = TextureId::Managed(0);
    textures.free(id);
    assert!(!history.unchanged(WINDOW, &scene, &textures));
    textures.clear();
    let image = egui::ColorImage::filled([1, 1], Color32::WHITE);
    textures.push(
        id,
        egui::epaint::ImageDelta::full(image, Default::default()),
    );
    assert!(!history.unchanged(WINDOW, &scene, &textures));
    textures.clear();
}

#[test]
fn callbacks_external_textures_and_oversized_frames_are_not_cached() {
    let mut history = shown();
    let mut big = Mesh::default();
    big.indices.reserve(1_100_000);
    let callback = PaintCallback {
        rect: Rect::ZERO,
        callback: Arc::new(()),
    };
    for item in [
        Primitive::Callback(callback),
        Primitive::Mesh(Mesh::with_texture(TextureId::User(0))),
        Primitive::Mesh(big),
    ] {
        let mut scene = picture();
        scene[0].primitive = item;
        let copy = scene.clone();
        history.presented(WINDOW, scene);
        let textures = TexturesDelta::default();
        assert!(!history.unchanged(WINDOW, &copy, &textures));
        assert!(!history.unchanged(WINDOW, &picture(), &textures));
    }
}

fn ready_to_settle() -> (egui::Context, History) {
    let ctx = egui::Context::default();
    let mut history = shown();
    for _ in 0..3 {
        ctx.run_ui(Default::default(), |_| {})
            .drop_without_applying_deltas();
    }
    history.observe(&ctx);
    let motion = vec![Event::PointerMoved(pos2(25., 75.))];
    for events in [motion, vec![]] {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        assert!(history.take_settled(&ctx, &input).is_none());
        assert!(history.passive(&input.events, false));
        let output = ctx.run_ui(input, |ui| ui.ctx().set_cursor_icon(egui::CursorIcon::Text));
        history.check_output(&output.platform_output);
        output.drop_without_applying_deltas();
    }
    (ctx, history)
}

#[test]
fn only_last_unchanged_pass_can_sleep_and_worker_can_wake_it() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (ctx, mut history) = ready_to_settle();
    let input = egui::RawInput::default();
    let ticket = history.take_settled(&ctx, &input).unwrap();
    assert!(history.take_settled(&ctx, &input).is_none());
    let _ = ctx.run_logic(&input, |_| {});
    history.finish_settled(&ctx, ticket);
    assert!(!ctx.has_requested_repaint());
    assert!(!history.can_defer(&[], false));
    let called = Arc::new(AtomicBool::new(false));
    let wake = Arc::clone(&called);
    ctx.set_request_repaint_callback(move |_| wake.store(true, Ordering::SeqCst));
    std::thread::spawn(move || ctx.request_repaint())
        .join()
        .unwrap();
    assert!(called.load(Ordering::SeqCst));
}

#[test]
fn workers_and_delayed_tooltips_override_settling_even_when_coalesced() {
    let input = egui::RawInput::default();
    let (ctx, mut history) = ready_to_settle();
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
    assert!(history.take_settled(&ctx, &input).is_none());
    let (ctx, mut history) = ready_to_settle();
    ctx.request_repaint();
    assert!(history.take_settled(&ctx, &input).is_none());

    // A worker may finish between the last check and run_logic.
    let (ctx, mut history) = ready_to_settle();
    let ticket = history.take_settled(&ctx, &input).unwrap();
    ctx.request_repaint_after(std::time::Duration::from_secs(1));
    let _ = ctx.run_logic(&input, |_| {});
    history.finish_settled(&ctx, ticket);
    assert!(ctx.has_requested_repaint());
}

#[test]
fn extra_passes_damage_new_frames_and_fresh_input_require_full_ui() {
    let input = egui::RawInput::default();
    let (ctx, mut history) = ready_to_settle();
    history.check_output(&egui::PlatformOutput {
        num_completed_passes: 2,
        ..Default::default()
    });
    assert!(history.take_settled(&ctx, &input).is_none());
    let (ctx, mut history) = ready_to_settle();
    history.invalidate();
    assert!(history.take_settled(&ctx, &input).is_none());
    let (ctx, mut history) = ready_to_settle();
    history.presented(WINDOW, picture());
    assert!(history.take_settled(&ctx, &input).is_none());
    let (ctx, mut history) = ready_to_settle();
    let mut next = input;
    next.events.push(Event::PointerMoved(pos2(4., 5.)));
    assert!(history.take_settled(&ctx, &next).is_none());
}
