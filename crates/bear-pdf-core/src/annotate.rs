//! Adds, lists and removes annotations: highlights, notes, drawings and shapes.
//!
//! Every annotation gets its own appearance, so that all readers show it alike.

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::appearance::{self, Color, color_array, numbers};
use crate::geometry::{PageGeometry, Point, Rect};
use crate::pdf::{array_at, page_id, resolve};
use crate::{Error, Result};

const NOTE_SIDE: f32 = 20.0;

#[derive(Debug, Clone)]
pub enum Shape {
    /// Boxes over words, one per line.
    Highlight(Vec<Rect>),
    Note {
        at: Point,
        text: String,
    },
    Ink(Vec<Point>),
    Rectangle(Rect),
    Ellipse(Rect),
    Arrow {
        from: Point,
        to: Point,
    },
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub shape: Shape,
    pub color: Color,
    /// The width of drawn lines, in points.
    pub width: f32,
}

/// An annotation found in a file.
#[derive(Debug, Clone)]
pub struct Listed {
    pub page: usize,
    pub index: usize,
    pub kind: String,
    pub text: String,
    pub rect: Rect,
}

/// What an annotation needs written: its kind, its box, its drawing and its own entries.
struct Parts {
    subtype: &'static str,
    bounds: [f32; 4],
    commands: String,
    entries: Dictionary,
}

fn bounds_of(points: &[(f32, f32)], margin: f32) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &(x, y) in points {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    [b[0] - margin, b[1] - margin, b[2] + margin, b[3] + margin]
}

fn path(points: &[(f32, f32)]) -> String {
    let mut out = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        let op = if i == 0 { 'm' } else { 'l' };
        out += &format!("{x:.2} {y:.2} {op}\n");
    }
    out
}

fn highlight(g: PageGeometry, rects: &[Rect], color: Color) -> Parts {
    let mut commands = "/Multiply gs\n".to_string() + &appearance::fill(color);
    let mut quads = Vec::new();
    let mut corners = Vec::new();
    for r in rects {
        let top_left = g.to_file(Point::new(r.x0, r.y0));
        let top_right = g.to_file(Point::new(r.x1, r.y0));
        let bottom_left = g.to_file(Point::new(r.x0, r.y1));
        let bottom_right = g.to_file(Point::new(r.x1, r.y1));
        commands += &path(&[top_left, top_right, bottom_right, bottom_left]);
        commands += "f\n";
        let quad = [top_left, top_right, bottom_left, bottom_right];
        corners.extend(quad);
        quads.extend(quad.iter().flat_map(|p| [p.0, p.1]));
    }
    Parts {
        subtype: "Highlight",
        bounds: bounds_of(&corners, 0.0),
        commands,
        entries: dictionary! { "QuadPoints" => numbers(&quads) },
    }
}

fn note(g: PageGeometry, at: Point, text: &str, color: Color) -> Parts {
    let area = Rect::from_corners(at, Point::new(at.x + NOTE_SIDE, at.y + NOTE_SIDE));
    let b = g.rect_to_file(area);
    let (x, y) = (b[0], b[1]);
    let mut commands = appearance::fill(color) + "0 0 0 RG 1 w\n";
    commands += &format!("{:.2} {:.2} 18 18 re B\n", x + 1.0, y + 1.0);
    for line in [14.0, 10.0, 6.0] {
        commands += &format!(
            "{:.2} {:.2} m {:.2} {:.2} l S\n",
            x + 5.0,
            y + line,
            x + 15.0,
            y + line
        );
    }
    Parts {
        subtype: "Text",
        bounds: b,
        commands,
        entries: dictionary! {
            "Contents" => lopdf::text_string(text),
            "Name" => "Comment",
        },
    }
}

fn ink(g: PageGeometry, points: &[Point], color: Color, width: f32) -> Parts {
    let file: Vec<_> = points.iter().map(|&p| g.to_file(p)).collect();
    let commands =
        appearance::stroke(color) + &format!("{width} w 1 J 1 j\n") + &path(&file) + "S\n";
    let flat: Vec<f32> = file.iter().flat_map(|p| [p.0, p.1]).collect();
    Parts {
        subtype: "Ink",
        bounds: bounds_of(&file, width),
        commands,
        entries: dictionary! { "InkList" => vec![numbers(&flat)] },
    }
}

fn rectangle(g: PageGeometry, r: Rect, color: Color, width: f32) -> Parts {
    let b = g.rect_to_file(r);
    let commands = appearance::stroke(color)
        + &format!(
            "{width} w\n{} {} {} {} re S\n",
            b[0],
            b[1],
            b[2] - b[0],
            b[3] - b[1]
        );
    Parts {
        subtype: "Square",
        bounds: bounds_of(&[(b[0], b[1]), (b[2], b[3])], width / 2.0),
        commands,
        entries: Dictionary::new(),
    }
}

fn ellipse(g: PageGeometry, r: Rect, color: Color, width: f32) -> Parts {
    let b = g.rect_to_file(r);
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let (rx, ry) = ((b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0);
    // The usual approximation of a quarter circle by one curve.
    let (kx, ky) = (rx * 0.5523, ry * 0.5523);
    let commands = appearance::stroke(color)
        + &format!("{width} w\n{} {cy} m\n", cx + rx)
        + &format!(
            "{} {} {} {} {cx} {} c\n",
            cx + rx,
            cy + ky,
            cx + kx,
            cy + ry,
            cy + ry
        )
        + &format!(
            "{} {} {} {} {} {cy} c\n",
            cx - kx,
            cy + ry,
            cx - rx,
            cy + ky,
            cx - rx
        )
        + &format!(
            "{} {} {} {} {cx} {} c\n",
            cx - rx,
            cy - ky,
            cx - kx,
            cy - ry,
            cy - ry
        )
        + &format!(
            "{} {} {} {} {} {cy} c S\n",
            cx + kx,
            cy - ry,
            cx + rx,
            cy - ky,
            cx + rx
        );
    Parts {
        subtype: "Circle",
        bounds: bounds_of(&[(b[0], b[1]), (b[2], b[3])], width / 2.0),
        commands,
        entries: Dictionary::new(),
    }
}

fn arrow(g: PageGeometry, from: Point, to: Point, color: Color, width: f32) -> Parts {
    let (a, b) = (g.to_file(from), g.to_file(to));
    let angle = (b.1 - a.1).atan2(b.0 - a.0);
    let head = 6.0 + width * 2.0;
    let barb = |turn: f32| {
        let at = angle + turn;
        (b.0 - head * at.cos(), b.1 - head * at.sin())
    };
    let (left, right) = (barb(0.45), barb(-0.45));
    let commands = appearance::stroke(color)
        + &format!("{width} w 1 J 1 j\n")
        + &path(&[a, b])
        + &path(&[left, b, right])
        + "S\n";
    Parts {
        subtype: "Line",
        bounds: bounds_of(&[a, b, left, right], width),
        commands,
        entries: dictionary! {
            "L" => numbers(&[a.0, a.1, b.0, b.1]),
            "LE" => vec!["None".into(), "OpenArrow".into()],
        },
    }
}

fn parts(g: PageGeometry, a: &Annotation) -> Result<Parts> {
    let (color, width) = (a.color, a.width);
    Ok(match &a.shape {
        Shape::Highlight(rects) if rects.is_empty() => {
            return Err(Error::Refused("There is nothing to highlight here."));
        }
        Shape::Highlight(rects) => highlight(g, rects, color),
        Shape::Note { at, text } => note(g, *at, text, color),
        Shape::Ink(points) => ink(g, points, color, width),
        Shape::Rectangle(r) => rectangle(g, *r, color, width),
        Shape::Ellipse(r) => ellipse(g, *r, color, width),
        Shape::Arrow { from, to } => arrow(g, *from, *to, color, width),
    })
}

/// Adds an annotation to page `page`.
pub fn add(doc: &mut Document, g: PageGeometry, page: usize, a: &Annotation) -> Result<()> {
    let target = page_id(doc, page)?;
    let parts = parts(g, a)?;
    let resources = dictionary! {
        "ExtGState" => dictionary! { "Multiply" => dictionary! { "BM" => "Multiply" } },
    };
    let look = appearance::form(doc, parts.bounds, resources, parts.commands);
    let mut annot = dictionary! {
        "Type" => "Annot",
        "Subtype" => parts.subtype,
        "Rect" => numbers(&parts.bounds),
        "C" => color_array(a.color),
        "F" => 4,
        "P" => target,
        "BS" => dictionary! { "W" => Object::Real(a.width.into()) },
        "AP" => dictionary! { "N" => look },
    };
    annot.extend(&parts.entries);
    let id = doc.add_object(annot);
    let mut annots = array_at(doc, doc.get_dictionary(target)?, b"Annots");
    annots.push(id.into());
    doc.get_dictionary_mut(target)?.set("Annots", annots);
    Ok(())
}

fn kind_of(subtype: &[u8]) -> Option<&'static str> {
    Some(match subtype {
        b"Highlight" => "Highlight",
        b"Text" => "Note",
        b"Ink" => "Drawing",
        b"Square" => "Rectangle",
        b"Circle" => "Ellipse",
        b"Line" => "Arrow",
        b"Underline" => "Underline",
        b"StrikeOut" => "Strike-out",
        b"FreeText" => "Text box",
        b"Stamp" => "Stamp",
        _ => return None,
    })
}

fn listed(doc: &Document, g: PageGeometry, object: &Object) -> Option<(String, String, Rect)> {
    let dict = resolve(doc, object).as_dict().ok()?;
    let kind = kind_of(dict.get(b"Subtype").and_then(Object::as_name).ok()?)?;
    let text = dict
        .get(b"Contents")
        .ok()
        .and_then(|o| lopdf::decode_text_string(resolve(doc, o)).ok())
        .unwrap_or_default();
    let values: Vec<f32> = array_at(doc, dict, b"Rect")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    let rect = g.rect_to_view(values.try_into().ok()?);
    Some((kind.to_string(), text, rect))
}

/// The annotations on a page that a person can see and remove.
pub fn list(doc: &Document, g: PageGeometry, page: usize) -> Vec<Listed> {
    let Ok(dict) = page_id(doc, page).and_then(|id| Ok(doc.get_dictionary(id)?)) else {
        return Vec::new();
    };
    array_at(doc, dict, b"Annots")
        .iter()
        .enumerate()
        .filter_map(|(index, object)| {
            let (kind, text, rect) = listed(doc, g, object)?;
            Some(Listed {
                page,
                index,
                kind,
                text,
                rect,
            })
        })
        .collect()
}

/// Removes the annotation at `index` in the page's list.
pub fn remove(doc: &mut Document, page: usize, index: usize) -> Result<()> {
    let target: ObjectId = page_id(doc, page)?;
    let mut annots = array_at(doc, doc.get_dictionary(target)?, b"Annots");
    if index >= annots.len() {
        return Err(Error::Refused("That annotation is no longer there."));
    }
    annots.remove(index);
    doc.get_dictionary_mut(target)?.set("Annots", annots);
    Ok(())
}
