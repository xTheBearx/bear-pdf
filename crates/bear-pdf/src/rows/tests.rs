//! Compare indexed rows to a full egui layout at deep scroll positions.

use super::{Content, Revision, Rows};
use egui::{Context, Id, Rect, Ui, UiBuilder, pos2, vec2};

const PAGES: Content = Content::Pages {
    scale: 1.0,
    turn: 0,
    across: 1,
};
const FIRST: Revision = Revision { tab: 1, version: 0 };

#[derive(Debug, PartialEq)]
struct Snapshot {
    visible: Vec<(usize, Id, Rect)>,
    bounds: Rect,
    following_id: Id,
}

fn mixed_row(ui: &mut Ui, i: usize, content: Content, visible: &mut Vec<(usize, Id, Rect)>) {
    let variation = (i % 9) as f32 * 13.65;
    let height = match content {
        Content::Thumbnails { .. } => 80.13,
        Content::Pages { .. } => 900.13,
    };
    let (id, rect) = ui.allocate_space(vec2(96.0, height + variation));
    if ui.is_rect_visible(rect) {
        visible.push((i, id, rect));
    }
    match content {
        Content::Thumbnails { label } => {
            let (id, rect) = ui.allocate_space(vec2(24.0, label));
            if ui.is_rect_visible(rect) {
                visible.push((i, id, rect));
            }
        }
        Content::Pages { .. } => ui.add_space(16.0),
    }
}

fn frame(
    ctx: &Context,
    rows: &mut Rows,
    content: Content,
    y: f32,
    full: bool,
) -> (usize, Snapshot) {
    let mut result = None;
    let output = ctx.run_ui(Default::default(), |ui| {
        let bounds = Rect::from_min_size(pos2(0., y), vec2(200., 600.));
        let mut ui = ui.new_child(UiBuilder::new().max_rect(bounds));
        ui.set_clip_rect(Rect::from_min_max(pos2(0., 0.), pos2(200., 600.)));
        let mut visits = 0;
        let mut visible = Vec::new();
        rows.show(&mut ui, FIRST, content, 2000, full, |ui, i| {
            visits += 1;
            mixed_row(ui, i, content, &mut visible);
        });
        let snapshot = Snapshot {
            visible,
            bounds: ui.min_rect(),
            following_id: ui.next_auto_id(),
        };
        result = Some((visits, snapshot));
    });
    output.drop_without_applying_deltas();
    result.unwrap()
}

#[test]
fn deep_scroll_keeps_widget_ids_positions_and_scroll_extent() {
    let ctx = Context::default();
    let mut rows = Rows::default();
    for density in [1.0, 1.25] {
        ctx.set_pixels_per_point(density);
        for (content, y) in [
            (Content::Thumbnails { label: 14.4 }, -285_000.25),
            (PAGES, -1_820_012.8),
        ] {
            let (initial, expected) = frame(&ctx, &mut rows, content, y, false);
            assert_eq!(initial, 2000);
            assert_eq!(ctx.pixels_per_point(), density);
            assert!(expected.visible.first().unwrap().0 > 1700);
            let (visited, actual) = frame(&ctx, &mut rows, content, y, false);
            assert!(visited <= 12, "visited {visited} rows");
            assert_eq!(actual, expected);
            assert_eq!(frame(&ctx, &mut rows, content, y, true), (2000, expected));
        }
    }
}

#[test]
fn changes_to_the_document_or_layout_force_remeasurement() {
    let ctx = Context::default();
    let mut rows = Rows::default();
    let mut visits = |revision, content, count, bounds, gap| {
        let mut seen = 0;
        ctx.run_ui(Default::default(), |ui| {
            let mut ui = ui.new_child(UiBuilder::new().max_rect(bounds));
            ui.spacing_mut().item_spacing.y = gap;
            ui.set_clip_rect(Rect::from_min_max(pos2(0., 0.), pos2(200., 200.)));
            rows.show(&mut ui, revision, content, count, false, |ui, _| {
                seen += 1;
                ui.allocate_space(vec2(96., 100.));
            });
        })
        .drop_without_applying_deltas();
        seen
    };
    let mut bounds = Rect::from_min_size(pos2(0., 0.), vec2(200., 200.));
    assert_eq!(visits(FIRST, PAGES, 20, bounds, 3.), 20);
    assert!(visits(FIRST, PAGES, 20, bounds, 3.) < 5);
    let edited = Revision {
        version: 1,
        ..FIRST
    };
    let other = Revision { tab: 2, ..edited };
    assert_eq!(visits(edited, PAGES, 20, bounds, 3.), 20);
    assert_eq!(visits(other, PAGES, 20, bounds, 3.), 20);
    assert_eq!(visits(other, PAGES, 21, bounds, 3.), 21);
    bounds = bounds.translate(vec2(0., -125.));
    assert_eq!(visits(other, PAGES, 21, bounds, 3.), 21);
    bounds.max.x += 10.;
    assert_eq!(visits(other, PAGES, 21, bounds, 3.), 21);
    assert_eq!(visits(other, PAGES, 21, bounds, 6.), 21);
    ctx.set_pixels_per_point(1.25);
    assert_eq!(visits(other, PAGES, 21, bounds, 6.), 21);
    let turned = Content::Pages {
        scale: 1.,
        turn: 1,
        across: 1,
    };
    assert_eq!(visits(other, turned, 21, bounds, 6.), 21);
    assert!(visits(other, turned, 21, bounds, 6.) < 6);
    assert_eq!(visits(other, turned, 0, bounds, 6.), 0);
}
