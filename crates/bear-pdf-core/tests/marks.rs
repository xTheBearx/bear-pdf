//! Marks can be moved, reshaped and retyped after they are placed.

use std::sync::Arc;

use bear_pdf_core::annotate::{self, Annotation, Listed, Shape};
use bear_pdf_core::edit::{Edit, apply};
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::render::Source;
use bear_pdf_core::shape::Part;
use lopdf::{Document, Object, dictionary};

fn blank() -> Arc<Vec<u8>> {
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 600.into(), 800.into()],
    });
    doc.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }.into(),
    );
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", Object::Reference(root));
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    Arc::new(out)
}

fn edit(bytes: &Arc<Vec<u8>>, edit: Edit) -> Arc<Vec<u8>> {
    Arc::new(apply(bytes, &edit).unwrap())
}

fn only(bytes: &Arc<Vec<u8>>) -> Listed {
    let doc = bear_pdf_core::load(bytes).unwrap();
    let source = Source::new(bytes.clone()).unwrap();
    let list = annotate::list(&doc, source.geometry(0).unwrap(), 0);
    assert_eq!(list.len(), 1);
    list[0].clone()
}

fn annotation(shape: Shape) -> Annotation {
    Annotation {
        shape,
        color: [217, 48, 37],
        width: 2.0,
        author: "A".into(),
        date: String::new(),
    }
}

fn placed(shape: Shape) -> Arc<Vec<u8>> {
    edit(
        &blank(),
        Edit::Annotate {
            page: 0,
            annotation: annotation(shape),
        },
    )
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 0.1 && (a.y - b.y).abs() < 0.1
}

fn callout() -> Shape {
    Shape::Callout {
        tip: Point::new(50.0, 60.0),
        at: Point::new(200.0, 100.0),
        text: "check this".into(),
        size: 12.0,
    }
}

#[test]
fn a_moved_cloud_is_read_back_where_it_went() {
    let area = Rect::from_corners(Point::new(100.0, 100.0), Point::new(200.0, 160.0));
    let bytes = placed(Shape::Cloud(area));
    let before = only(&bytes).rect;
    let moved = edit(
        &bytes,
        Edit::MoveAnnotation {
            page: 0,
            index: 0,
            by: Point::new(30.0, 40.0),
        },
    );
    let after = only(&moved);
    assert!(near(
        Point::new(after.rect.x0, after.rect.y0),
        Point::new(before.x0 + 30.0, before.y0 + 40.0)
    ));
    let Some(Shape::Cloud(r)) = after.shape else {
        panic!("still a cloud");
    };
    assert!(near(Point::new(r.x0, r.y0), Point::new(130.0, 140.0)));
}

#[test]
fn a_callout_is_retyped_and_its_box_moves_alone() {
    let bytes = placed(callout());
    let shape = only(&bytes).shape.unwrap();
    let from = Point::new(205.0, 105.0);
    assert_eq!(shape.part_at(from, 4.0), Some(Part::Box));
    let shape = shape
        .dragged(Part::Box, from, Point::new(305.0, 105.0))
        .with_words("fixed");
    let changed = edit(
        &bytes,
        Edit::ChangeAnnotation {
            page: 0,
            index: 0,
            annotation: annotation(shape),
        },
    );
    let found = only(&changed);
    assert_eq!(found.text, "fixed");
    let Some(Shape::Callout { tip, at, text, .. }) = found.shape else {
        panic!("still a callout");
    };
    assert!(near(tip, Point::new(50.0, 60.0)) && near(at, Point::new(300.0, 100.0)));
    assert_eq!(text, "fixed");
}

#[test]
fn a_mark_from_another_program_can_be_reshaped() {
    let bytes = placed(Shape::Arrow {
        from: Point::new(10.0, 10.0),
        to: Point::new(90.0, 90.0),
    });
    // As another program would leave it: only the PDF's own entries.
    let mut doc = bear_pdf_core::load(&bytes).unwrap();
    for object in doc.objects.values_mut() {
        if let Ok(dict) = object.as_dict_mut() {
            dict.remove(b"BearShape");
        }
    }
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    let shape = only(&Arc::new(out)).shape.unwrap();
    let Shape::Arrow { to, .. } =
        shape.dragged(Part::Handle(1), Point::default(), Point::new(50.0, 70.0))
    else {
        panic!("an arrow");
    };
    assert!(near(to, Point::new(50.0, 70.0)));
}

#[test]
fn a_clicked_stamp_covers_what_was_drawn() {
    let here = Point::new(100.0, 100.0);
    let bytes = placed(Shape::Stamp {
        area: Rect::from_corners(here, here),
        title: "SIGNED".into(),
        lines: vec!["Sam".into()],
        picture: None,
        size: Some(10.0),
    });
    let shape = only(&bytes).shape.unwrap();
    assert_eq!(
        shape.part_at(Point::new(120.0, 110.0), 4.0),
        Some(Part::Whole)
    );
}

#[test]
fn outlines_are_grabbed_and_insides_of_clouds_are_not() {
    let cloud = Shape::Cloud(Rect::from_corners(
        Point::new(0.0, 0.0),
        Point::new(100.0, 100.0),
    ));
    assert_eq!(cloud.part_at(Point::new(50.0, 1.0), 4.0), Some(Part::Whole));
    assert_eq!(cloud.part_at(Point::new(50.0, 50.0), 4.0), None);
    assert_eq!(
        cloud.part_at(Point::new(100.0, 100.0), 4.0),
        Some(Part::Handle(2))
    );
}

#[test]
fn a_picture_keeps_its_bytes_when_reshaped() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(20, 10, image::Rgba([0, 0, 0, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let data = Arc::new(png.into_inner());
    let bytes = placed(Shape::Picture {
        area: Rect::from_corners(Point::new(100.0, 100.0), Point::new(200.0, 200.0)),
        data: data.clone(),
    });
    let Some(Shape::Picture { area, data: kept }) = only(&bytes).shape else {
        panic!("a picture");
    };
    // Fitted without stretching.
    assert!(near(Point::new(area.x1, area.y1), Point::new(200.0, 150.0)));
    assert_eq!(kept, data);
}
