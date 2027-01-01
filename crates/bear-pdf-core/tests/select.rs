//! Selecting text by dragging, double and triple clicking.

mod common;

use std::sync::Arc;

use bear_pdf_core::edit::{Edit, apply};
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::text::{self, Direction, Letter, Line};

/// Two lines of letters ten wide and ten high.
fn lines() -> Vec<Line> {
    let row = |words: &'static str, top: f32| {
        words.chars().enumerate().map(move |(i, c)| Letter {
            text: c.to_string(),
            glyph: None,
            direction: Direction::Right,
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

fn middle(r: Rect) -> Point {
    Point::new((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)
}

#[test]
fn rotated_words_keep_their_gaps_click_targets_and_selection_order() {
    let input = common::file(&["Hello World"]);
    for (degrees, direction) in [
        (90, Direction::Down),
        (180, Direction::Left),
        (270, Direction::Up),
    ] {
        let edit = Edit::Rotate {
            pages: vec![0],
            degrees,
        };
        let bytes = Arc::new(apply(&input, &edit).unwrap());
        assert!(common::holds(&bytes, "Hello World"));
        assert_eq!(common::words(&bytes, 0), "Hello World");
        let letters = text::letters(&common::source(&bytes), 0).unwrap();
        assert_eq!(letters[0].direction, direction);
        check_selection(letters);
    }
}

fn check_selection(mut letters: Vec<Letter>) {
    // Group a gap as a space even when the file gives only the positions.
    let gap = middle(letters.remove(5).rect);
    let lines = text::lines(letters);
    assert_eq!(lines.len(), 1);
    let first = &lines[0];
    assert!(first.letters[5].rect.contains(gap));
    assert_eq!(first.letters[5].glyph, None);
    let hits = text::search(&lines, "hello world", false);
    assert_eq!(hits, vec![first.rect()]);
    let click = middle(first.letters[8].rect);
    assert_eq!(text::word_at(&lines, click).text, "World");
    let r = first.rect();
    let span = text::span(&lines, Point::new(r.x0, r.y0), Point::new(r.x1, r.y1));
    assert_eq!(span.text, "Hello World");
    assert_eq!(span.boxes, hits);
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
