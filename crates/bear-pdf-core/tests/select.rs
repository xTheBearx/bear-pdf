//! Selecting text by dragging, double and triple clicking.

use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::text::{self, Letter, Line};

/// Two lines of letters ten wide and ten high.
fn lines() -> Vec<Line> {
    let row = |words: &'static str, top: f32| {
        words.chars().enumerate().map(move |(i, c)| Letter {
            text: c.to_string(),
            glyph: None,
            rect: Rect {
                x0: 10.0 * i as f32,
                y0: top,
                x1: 10.0 * (i + 1) as f32,
                y1: top + 10.0,
            },
        })
    };
    text::lines(row("one two", 0.0).chain(row("three", 20.0)).collect())
}

#[test]
fn a_drag_follows_the_text_either_way() {
    let (a, b) = (Point::new(41.0, 5.0), Point::new(29.0, 25.0));
    let down = text::span(&lines(), a, b);
    assert_eq!(down.text, "two\nthr");
    assert_eq!(down.boxes.len(), 2);
    assert_eq!(text::span(&lines(), b, a), down);
}

#[test]
fn a_drag_past_the_end_takes_the_rest_of_the_line() {
    let got = text::span(&lines(), Point::new(0.0, 5.0), Point::new(500.0, 5.0));
    assert_eq!(got.text, "one two");
}

#[test]
fn clicks_take_a_word_or_a_line() {
    assert_eq!(text::word_at(&lines(), Point::new(58.0, 5.0)).text, "two");
    assert_eq!(text::word_at(&lines(), Point::new(2.0, 5.0)).text, "one");
    assert_eq!(text::line_at(&lines(), Point::new(2.0, 25.0)).text, "three");
    assert!(text::on_text(&lines(), Point::new(15.0, 5.0)));
    assert!(!text::on_text(&lines(), Point::new(300.0, 200.0)));
}
