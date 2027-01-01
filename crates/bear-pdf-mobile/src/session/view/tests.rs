//! Check viewport alignment, raster limits and work on scanned pages.

use std::time::{Duration, Instant};

use base64::prelude::*;
use image::RgbImage;
use serde_json::{Value, json};

use crate::budget;
use crate::session::{Session, codec_samples};
use crate::tests::common::file;

fn viewed(pages: &[&str]) -> Session {
    let mut session = Session::default();
    session.open(file(pages).to_vec(), "Detail.pdf").unwrap();
    session
}

fn request(width: u32, x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({
        "op":"render", "page":0, "width":width,
        "region":{"x":x, "y":y, "w":w, "h":h}
    })
}

fn decode(reply: &Value) -> RgbImage {
    let url = reply["image"].as_str().unwrap();
    let encoded = url.strip_prefix("data:image/png;base64,").unwrap();
    let bytes = BASE64_STANDARD.decode(encoded).unwrap();
    let image = image::load_from_memory(&bytes).unwrap().into_rgb8();
    assert_eq!(reply["pixelWidth"], image.width());
    assert_eq!(reply["pixelHeight"], image.height());
    assert!(image.width().max(image.height()) <= 2048);
    assert!(image.width() * image.height() <= 2_000_000);
    image
}

#[test]
fn high_zoom_text_tracks_the_visible_part_of_the_rotated_page() {
    // "Detail" is inset 72 points from the left, baseline 142 from the top.
    let mut session = viewed(&["Detail"]);
    let upper_left = request(720, 0.1, 0.14, 0.15, 0.06);
    let upper_right = request(720, 0.8, 0.14, 0.15, 0.06);
    let mut ink = |area| {
        let image = decode(&session.request(&area).unwrap());
        assert_eq!(image.width(), 720);
        image.pixels().filter(|pixel| pixel.0[0] < 128).count()
    };
    assert!(ink(upper_left.clone()) > 1000);
    assert_eq!(ink(upper_right), 0);

    session.request(&json!({"op":"rotate","turns":1})).unwrap();
    let clockwise = request(408, 0.80, 0.1, 0.06, 0.15);
    let visible = decode(&session.request(&clockwise).unwrap());
    assert!(visible.pixels().any(|p| p.0[0] < 128));
    let blank = decode(&session.request(&upper_left).unwrap());
    assert!(blank.pixels().all(|p| p.0[0] == 255));
}

#[test]
fn malformed_or_unrenderable_regions_leave_document_and_page_intact() {
    let mut session = viewed(&["First", "Second"]);
    let before = session.request(&json!({"op":"go", "page":1})).unwrap();
    for invalid in [
        json!({"op":"render","page":0,"width":720,"region":null}),
        json!({"op":"render","page":0,"width":720,"region":{"x":0}}),
        request(720, -0.1, 0.0, 0.25, 0.25),
        request(720, 0.0, 0.8, 0.25, 0.21),
        request(720, 0.1, 0.2, 0.0, 0.25),
        request(720, 0.1, 0.2, 0.4, -0.1),
        request(720, 0.1, 0.2, 1e-12, 0.1),
        request(0, 0.1, 0.2, 0.4, 0.1),
    ] {
        assert!(session.request(&invalid).is_err(), "{invalid}");
    }
    let edge = request(720, 0.8, -1e-10, 0.2000000001, 0.1);
    let reply = session.request(&edge).unwrap();
    assert_eq!(reply["pixelWidth"], 720);
    assert_eq!(reply["width"], 595.0);
    assert_eq!(reply["height"], 842.0);
    assert_eq!(session.request(&json!({"op":"state"})).unwrap(), before);
}

#[test]
fn excessive_zoom_respects_virtual_page_and_physical_tile_limits() {
    let mut session = viewed(&["Zoom"]);
    let largest = request(100_000, 0.0, 0.0, 0.25, 0.25);
    let image = decode(&session.request(&largest).unwrap());
    assert!(image.width() * image.height() > 1_900_000);
    let tiny = request(100_000, 0.25, 0.5, 0.01, 0.01);
    let image = decode(&session.request(&tiny).unwrap());
    assert!(image.height() <= 164);
    let wide = request(100_000, 0.0, 0.5, 0.95, 0.02);
    let image = decode(&session.request(&wide).unwrap());
    assert_eq!(image.width(), 2048);
}

#[test]
fn region_respects_memory_and_time_limits_without_mutating_the_page() {
    let mut session = viewed(&["Zoom"]);
    let before = session.request(&json!({"op":"rotate","turns":1})).unwrap();
    let tile = request(720, 0.2, 0.3, 0.2, 0.2);
    for (ram, time) in [(1024, Duration::from_secs(5)), (usize::MAX, Duration::ZERO)] {
        budget::limited(ram, time, || assert!(session.request(&tile).is_err()));
    }
    assert_eq!(session.request(&json!({"op":"state"})).unwrap(), before);
}

#[test]
fn pan_across_a_large_scan_within_the_worker_deadline() {
    let (input, _) = codec_samples::large_scan();
    let mut session = Session::default();
    session.open(input.clone(), "Scan.pdf").unwrap();
    let started = Instant::now();
    // Eight megapixel source. A full 8192 x 4096 RGBA raster would use
    // 128 MiB. Request only the visible 1024 x 512 pixels on each pan.
    budget::run(|| {
        for x in [0.0, 0.375, 0.875] {
            let detail = request(1024, x, 0.25, 0.125, 0.125);
            let view = decode(&session.request(&detail).unwrap());
            assert_eq!(view.dimensions(), (1024, 512));
            assert_eq!(view.get_pixel(512, 256).0, [255, 0, 0]);
        }
        budget::checkpoint().unwrap();
    });
    eprintln!(
        "Three scan viewports including PNG decode: {:?}",
        started.elapsed()
    );
    assert_eq!(session.bytes().unwrap(), input);
}
