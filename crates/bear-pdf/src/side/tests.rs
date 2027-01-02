//! Check when thumbnail controls must remain available outside the clip.

use super::{App, needs_all_pages, pages};
use crate::{doc::DocInfo, tab::Tab};
use egui::{Context, Event, Id, Key, PointerButton, Popup, RawInput, Rect, pos2};
use std::sync::Arc;

fn interaction(ctx: &Context, events: Vec<Event>) -> bool {
    let input = RawInput {
        events,
        ..Default::default()
    };
    let mut full = false;
    ctx.run_ui(input, |ui| full = needs_all_pages(ui))
        .drop_without_applying_deltas();
    full
}

#[test]
fn motion_uses_the_index_but_a_held_button_or_keystroke_preserves_all_targets() {
    let ctx = Context::default();
    let pos = pos2(54., 12.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Default::default(),
    };
    assert!(!interaction(&ctx, vec![Event::PointerMoved(pos)]));
    assert!(interaction(&ctx, vec![button(true)]));
    assert!(interaction(&ctx, vec![Event::PointerMoved(pos2(60., 30.))]));
    interaction(&ctx, vec![button(false)]);
    assert!(!interaction(&ctx, vec![]));
    let tab = Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    assert!(interaction(&ctx, vec![tab]));
}

#[test]
fn focus_popups_and_screen_readers_keep_the_full_sidebar() {
    let ctx = Context::default();
    ctx.run_ui(Default::default(), |ui| {
        assert!(!needs_all_pages(ui));
        let control = ui.button("Page");
        control.request_focus();
        assert!(needs_all_pages(ui));
        control.surrender_focus();
        assert!(!needs_all_pages(ui));
        Popup::open_id(ui.ctx(), Id::unique("page actions"));
        assert!(needs_all_pages(ui));
        Popup::close_all(ui.ctx());
        assert!(!needs_all_pages(ui));
        ui.memory_mut(|m| m.options.screen_reader = true);
        assert!(needs_all_pages(ui));
    })
    .drop_without_applying_deltas();
}

#[test]
fn enabling_accesskit_after_a_cached_frame_exposes_offscreen_page_numbers() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = App::new(&creation, vec![]);
    let png = include_bytes!("../../../../packaging/bear-pdf-64.png");
    let images = vec![png.to_vec(); 12];
    let bytes = Arc::new(bear_pdf_core::pictures::to_pdf(&images).unwrap());
    let info = DocInfo::read(&bytes).unwrap();
    app.tabs.push(Tab::new(1, "pages.pdf".into(), bytes, info));
    let mut draw = || {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_max(pos2(0., 0.), pos2(200., 160.))),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| pages(&mut app, ui))
    };
    draw().drop_without_applying_deltas();
    draw().drop_without_applying_deltas();
    ctx.enable_accesskit();
    let mut output = draw();
    let tree = output.platform_output.accesskit_update.take().unwrap();
    output.drop_without_applying_deltas();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.value() == Some("12"))
    );
}
