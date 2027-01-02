//! Regression tests for memory, request lifetime and zoom transitions.

use super::*;

fn page(number: usize) -> Key {
    Key {
        tab: 1,
        version: 1,
        page: number,
        part: Part::Page,
        scale: 1000,
    }
}

fn sample() -> Arc<Source> {
    let pdf = include_bytes!("../../../../integration/sample.pdf").to_vec();
    Arc::new(Source::new(Arc::new(pdf)).unwrap())
}

fn insert(cache: &mut RenderCache, key: Key, bytes: usize, used: u64) {
    let picture = Picture {
        used,
        bytes,
        texture: None,
    };
    cache.pictures.insert(key, picture);
}

#[test]
fn byte_budget_preserves_recent_pages_and_pins_the_visible_set() {
    let mut cache = RenderCache::new(egui::Context::default());
    cache.frame = 4;
    insert(&mut cache, page(0), 12, 1);
    insert(&mut cache, page(1), 4, 3);
    insert(&mut cache, page(2), 8, 4);
    cache.evict(12);
    assert!(!cache.pictures.contains_key(&page(0)));
    assert!(cache.pictures.contains_key(&page(1)));
    assert!(cache.pictures.contains_key(&page(2)));
    // Even a display larger than the budget must not trigger a redraw loop.
    cache.evict(4);
    assert_eq!(cache.pictures.len(), 1);
    assert!(cache.pictures.contains_key(&page(2)));
    cache.frame += 1;
    cache.evict(4);
    assert!(cache.pictures.is_empty());
}

#[test]
fn zoom_and_edits_retire_old_pictures_before_unrelated_tabs() {
    let mut cache = RenderCache::new(egui::Context::default());
    let thumb = Key {
        part: Part::Thumbnail,
        scale: 100,
        ..page(0)
    };
    let other = Key { tab: 2, ..page(1) };
    let stale = Key {
        scale: 3000,
        ..page(1)
    };
    let revision = Key {
        version: 0,
        ..thumb
    };
    for key in [thumb, other, stale, revision] {
        insert(&mut cache, key, 12, 0);
    }
    cache.frame = 1;
    cache.view = Some(page(0));
    cache.evict(BUDGET);
    assert_eq!(cache.pictures.len(), 2);
    assert!(cache.pictures.contains_key(&thumb));
    assert!(cache.pictures.contains_key(&other));
}

#[test]
fn zoom_preview_cannot_use_a_tile_or_a_closed_tabs_late_result() {
    let ctx = egui::Context::default();
    let mut cache = RenderCache::new(ctx.clone());
    let source = sample();
    let g = source.geometry(0).unwrap();
    let tile = tiles(g, 9000).unwrap().next().unwrap();
    let piece = Key {
        part: Part::Tile(tile),
        scale: 9000,
        ..page(0)
    };
    let tiny = || {
        Some(Image {
            width: 2,
            height: 1,
            rgba: vec![255; 8],
        })
    };
    assert!(cache.get(piece, &source).is_none());
    assert!(cache.get(piece, &source).is_none());
    assert_eq!(cache.wanted.len(), 1);
    cache.queue.0.lock().unwrap().done.push((piece, tiny()));
    cache.end_frame(&ctx);
    assert_eq!(cache.pictures[&piece].bytes, 8);
    assert!(cache.get(piece, &source).is_some());
    assert!(cache.get(page(0), &source).is_none());
    cache.queue.0.lock().unwrap().done.push((page(0), tiny()));
    cache.end_frame(&ctx);
    let zoom = Key {
        scale: 2000,
        ..page(0)
    };
    assert!(cache.get(zoom, &source).is_some());
    // After an edit, a missing or failed tile must never uncover old text.
    let edited = Key {
        version: 2,
        ..piece
    };
    assert!(cache.get(edited, &source).is_none());
    assert!(cache.preview(edited).is_none());
    cache.forget(1);
    cache.queue.0.lock().unwrap().done.push((zoom, tiny()));
    cache.end_frame(&ctx);
    assert!(cache.pictures.is_empty());
    assert!(cache.queue.0.lock().unwrap().wanted.is_empty());
}

#[test]
fn only_visible_tiles_are_requested_in_all_four_orientations() {
    use crate::{
        app::App,
        canvas,
        doc::DocInfo,
        tab::{Fit, Tab},
    };
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
    let pdf = Arc::new(include_bytes!("../../../../integration/sample.pdf").to_vec());
    let info = DocInfo::read(&pdf).unwrap();
    let mut tab = Tab::new(1, "zoom.pdf".into(), pdf, info);
    tab.fit = Fit::No;
    tab.zoom = 6.0;
    app.tabs.push(tab);
    ctx.set_pixels_per_point(2.0);
    for turn in 0..4 {
        app.tabs[0].turn = turn;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360., 240.),
            )),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            app.pictures.wanted.clear();
            canvas::show(&mut app, ui);
        });
        output.drop_without_applying_deltas();
        let requests = &app.pictures.wanted;
        assert!(!requests.is_empty());
        let g = app.tabs[0].info.pages[0];
        let grid = tiles(g, requests[0].0.scale).unwrap();
        assert!(requests.len() < grid.count());
        assert!(
            requests
                .iter()
                .all(|(key, _)| matches!(key.part, Part::Tile(_)))
        );
    }
}
