//! Redline marks, their authors, the revision table, flattening and the markup list.

mod common;

use std::sync::Arc;

use bear_pdf_core::annotate::{self, Annotation, Listed, Shape};
use bear_pdf_core::edit::{self, Edit};
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::revisions::{self, Row};
use bear_pdf_core::{load, publish};
use common::{Bytes, file, holds, source, words};

fn done(bytes: &Bytes, edit: Edit) -> Bytes {
    Arc::new(edit::apply(bytes, &edit).unwrap())
}

const AREA: Rect = Rect {
    x0: 100.0,
    y0: 200.0,
    x1: 320.0,
    y1: 280.0,
};

fn mark(shape: Shape) -> Edit {
    let annotation = Annotation {
        shape,
        color: [217, 48, 37],
        width: 1.5,
        author: "Jane Doe".into(),
        date: "D:20261231140500-05'00'".into(),
    };
    Edit::Annotate {
        page: 0,
        annotation,
    }
}

fn list(bytes: &Bytes) -> Vec<Listed> {
    let g = source(bytes).geometry(0).unwrap();
    annotate::list(&load(bytes).unwrap(), g, 0)
}

fn every_mark() -> Vec<Shape> {
    let at = Point::new(100.0, 400.0);
    let to = Point::new(300.0, 400.0);
    vec![
        Shape::StrikeOut(vec![AREA]),
        Shape::Text {
            at,
            text: "Thicken wall".into(),
            size: 12.0,
        },
        Shape::Cloud(AREA),
        Shape::Callout {
            tip: to,
            at,
            text: "See note".into(),
            size: 10.0,
        },
        Shape::Stamp {
            area: AREA,
            title: "APPROVED AS NOTED".into(),
            lines: vec!["Jane Doe".into(), "2026-12-31".into()],
            picture: None,
            size: None,
        },
        Shape::Revision {
            at,
            label: "B".into(),
        },
        Shape::Measure {
            from: at,
            to,
            label: "3.50 m".into(),
        },
    ]
}

#[test]
fn marks_say_what_they_are_who_made_them_and_when() {
    let mut bytes = file(&["Drawing"]);
    for shape in every_mark() {
        bytes = done(&bytes, mark(shape));
    }
    let found = list(&bytes);
    let kinds: Vec<&str> = found.iter().map(|m| m.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "Strike-out",
            "Comment",
            "Revision cloud",
            "Callout",
            "Stamp",
            "Revision mark",
            "Measurement"
        ]
    );
    assert!(
        found
            .iter()
            .all(|m| m.author == "Jane Doe" && m.date == "2026-12-31 14:05")
    );
    assert!(
        source(&bytes)
            .render(0, 1.0)
            .unwrap()
            .rgba
            .chunks(4)
            .any(|p| p[0] > 180 && p[1] < 90)
    );
}

#[test]
fn a_stamp_box_closes_round_its_words() {
    let shape = Shape::Stamp {
        area: Rect {
            x0: 50.0,
            y0: 50.0,
            x1: 250.0,
            y1: 450.0,
        },
        title: "SIGNED".into(),
        lines: vec!["Jane Doe, Lead Engineer".into()],
        picture: None,
        size: None,
    };
    let bytes = done(&file(&["Drawing"]), mark(shape));
    let found = &list(&bytes)[0].rect;
    assert!(found.width() > 190.0 && found.height() < 80.0, "{found:?}");
}

#[test]
fn later_stamps_can_match_the_first() {
    let stamp = |area: Rect, size| {
        mark(Shape::Stamp {
            area,
            title: "SIGNED".into(),
            lines: vec!["Jane Doe".into()],
            picture: None,
            size,
        })
    };
    let first = done(&file(&["Drawing"]), stamp(AREA, Some(11.0)));
    assert_eq!(annotate::stamp_size(&load(&first).unwrap()), Some(11.0));
    let both = done(
        &first,
        stamp(
            Rect {
                y0: 500.0,
                y1: 501.0,
                ..AREA
            },
            Some(11.0),
        ),
    );
    let found = list(&both);
    assert!((found[0].rect.height() - found[1].rect.height()).abs() < 0.5);
    assert!((found[0].rect.width() - found[1].rect.width()).abs() < 0.5);
}

#[test]
fn flattening_keeps_the_look_and_drops_the_markups() {
    let mut bytes = file(&["Drawing"]);
    for shape in every_mark() {
        bytes = done(&bytes, mark(shape));
    }
    let flat: Bytes = Arc::new(publish::flatten(&bytes).unwrap());
    assert!(list(&flat).is_empty());
    let before = source(&bytes).render(0, 1.0).unwrap().rgba;
    let after = source(&flat).render(0, 1.0).unwrap().rgba;
    let unlike = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a.abs_diff(**b) > 40)
        .count();
    assert!(unlike < before.len() / 500, "{unlike} of {}", before.len());
    assert!(words(&flat, 0).contains("Drawing"));
}

#[test]
fn the_revision_table_gains_rows_where_it_stands() {
    let row = |revision: &str, description: &str| Row {
        revision: revision.into(),
        date: "2026-12-31".into(),
        by: "JD".into(),
        description: description.into(),
    };
    let add = |row, at| Edit::AddRevision { page: 0, at, row };
    let first = done(
        &file(&["Drawing"]),
        add(row("A", "First issue"), Point::new(150.0, 600.0)),
    );
    let second = done(
        &first,
        add(row("B", "Moved the door"), Point::new(0.0, 0.0)),
    );
    let found = list(&second);
    assert_eq!(found.len(), 1);
    assert!((found[0].rect.x0 - 150.0).abs() < 0.5 && (found[0].rect.y0 - 600.0).abs() < 0.5);
    let rows = revisions::rows(&load(&second).unwrap());
    assert_eq!(rows, [row("A", "First issue"), row("B", "Moved the door")]);
    assert!(holds(&second, "Moved the door"));
}

#[test]
fn the_list_exports_without_formulas() {
    let text = "=HYPERLINK(\"x\")".to_string();
    let bytes = done(
        &file(&["Drawing"]),
        mark(Shape::Text {
            at: Point::new(10.0, 10.0),
            text,
            size: 10.0,
        }),
    );
    let csv = publish::csv(&list(&bytes));
    assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{csv}");
    assert!(csv.contains("\"1\",\"Comment\",\"Jane Doe\",\"2026-12-31 14:05\""));
}
