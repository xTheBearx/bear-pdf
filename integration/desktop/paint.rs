//! Draw the real desktop controls in a display-independent egui context.
use std::sync::Arc;

use crate::{app::App, bars, doc::DocInfo, menu, tab::Tab, tools::View};
use eframe::App as _;
use egui::{Context, Event, Pos2, RawInput, Rect, Theme};
use egui::{TouchDeviceId, TouchId, TouchPhase};
use sha2::{Digest, Sha256};

fn setup(theme: Theme, scale: f32) -> (Context, App) {
    let ctx = Context::default();
    ctx.set_pixels_per_point(scale);
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = App::new(&creation, vec![]);
    app.dialog = None;
    app.theme_choice = theme.into();
    ctx.set_theme(theme);
    (ctx, app)
}

fn document(app: &mut App) {
    let sample = include_bytes!("../../../integration/sample.pdf");
    let bytes = Arc::new(sample.to_vec());
    let info = DocInfo::read(&bytes).unwrap();
    app.tabs.push(Tab::new(1, "sample.pdf".into(), bytes, info));
    app.show(View::Edit);
}

// The welcome window uses the whole app. On a document compare the controls
// around the page independently of background preview and thumbnail timing.
fn paint(app: &mut App, ui: &mut egui::Ui) {
    if app.tab().is_none() {
        app.ui(ui, &mut eframe::Frame::_new_kittest());
    } else {
        menu::show(app, ui);
        bars::views(app, ui);
        bars::page_bar(app, ui);
        bars::tabs(app, ui);
        bars::status(app, ui);
    }
}

fn input(bounds: Rect, touch: bool, frame: usize) -> RawInput {
    let pos = bounds.center();
    let mut events = vec![Event::PointerMoved(pos)];
    if touch && frame < 2 {
        events.push(Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(0),
            phase: [TouchPhase::Start, TouchPhase::End][frame],
            pos,
            force: None,
        });
    }
    RawInput {
        screen_rect: Some(bounds),
        events,
        ..Default::default()
    }
}

fn capture(ctx: &Context, app: &mut App, bounds: Rect, touch: bool) -> String {
    let mut digest = Sha256::new();
    for i in 0..4 {
        let mut out = ctx.run_ui(input(bounds, touch, i), |ui| paint(app, ui));
        // Include the actual letters as well as their texture coordinates.
        for shape in &out.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                digest.update(text.galley.text());
            }
        }
        out.textures_delta.clear();
        let draws = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!draws.is_empty());
        for draw in draws {
            record(&mut digest, draw);
        }
    }
    digest
        .finalize()
        .iter()
        .map(|n| format!("{n:02x}"))
        .collect()
}

fn record(digest: &mut Sha256, draw: egui::ClippedPrimitive) {
    let r = draw.clip_rect;
    let egui::epaint::Primitive::Mesh(mesh) = draw.primitive else {
        panic!("Unexpected custom drawing");
    };
    for n in [r.min.x, r.min.y, r.max.x, r.max.y] {
        digest.update(n.to_le_bytes());
    }
    for index in mesh.indices {
        digest.update(index.to_le_bytes());
    }
    for v in mesh.vertices {
        for n in [v.pos.x, v.pos.y, v.uv.x, v.uv.y] {
            digest.update(n.to_le_bytes());
        }
        digest.update(v.color.to_array());
    }
}

fn compare(theme: Theme, scale: f32, w: f32, h: f32) {
    let stamp = env!("BEAR_PAINT_RUN");
    let bounds = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
    for device in ["pointer", "touch"] {
        let (ctx, mut app) = setup(theme, scale);
        let key = format!("{theme:?}-{scale}x-{w}x{h}-{device}");
        let touch = device == "touch";
        let start = capture(&ctx, &mut app, bounds, touch);
        println!("PAINT {stamp} {key}-start {start}");
        document(&mut app);
        let edit = capture(&ctx, &mut app, bounds, touch);
        println!("PAINT {stamp} {key}-edit {edit}");
    }
}

#[test]
fn compare_desktop_appearance() {
    for theme in [Theme::Dark, Theme::Light] {
        for scale in [1.0, 2.0] {
            for (w, h) in [(1280., 900.), (390., 792.), (760., 390.)] {
                compare(theme, scale, w, h);
            }
        }
    }
}
