//! Adds, lists and removes annotations: highlights, notes, drawings and shapes.
//!
//! Every annotation gets its own appearance, so that all readers show it alike.

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use std::sync::Arc;

use crate::appearance::{self, Color, color_array, numbers};
use crate::geometry::{PageGeometry, Point, Rect};
use crate::pdf::{array_at, page_id, resolve};
use crate::{Error, Result, editable, markup};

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
    /// Lines through words, one box per line.
    StrikeOut(Vec<Rect>),
    /// Words written straight on the page, from their top left.
    Text {
        at: Point,
        text: String,
        size: f32,
    },
    /// A revision cloud around an area.
    Cloud(Rect),
    /// Words in a box with a leader line to what they are about.
    Callout {
        tip: Point,
        at: Point,
        text: String,
        size: f32,
    },
    /// A boxed heading with lines under it and perhaps a picture, as for approvals.
    Stamp {
        area: Rect,
        title: String,
        lines: Vec<String>,
        picture: Option<Arc<Vec<u8>>>,
        /// The size of the lettering, or nothing to fill `area`.
        size: Option<f32>,
    },
    /// The numbered triangle that marks what a revision changed.
    Revision {
        at: Point,
        label: String,
    },
    /// A measured length with its value.
    Measure {
        from: Point,
        to: Point,
        label: String,
    },
    /// A picture file's bytes, fitted into `area`.
    Picture {
        area: Rect,
        data: Arc<Vec<u8>>,
    },
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub shape: Shape,
    pub color: Color,
    /// The width of drawn lines, in points.
    pub width: f32,
    /// Who made it, or nothing.
    pub author: String,
    /// When, as a PDF date (`D:YYYYMMDDHHmmSS…`), or nothing.
    pub date: String,
}

/// An annotation found in a file.
#[derive(Debug, Clone)]
pub struct Listed {
    pub page: usize,
    pub index: usize,
    pub kind: String,
    pub text: String,
    pub author: String,
    /// The day and minute it was made, as `YYYY-MM-DD HH:MM`, or nothing.
    pub date: String,
    pub rect: Rect,
    /// What it was drawn from, where that can be known.
    pub shape: Option<Shape>,
    pub color: Color,
    pub width: f32,
}

/// What an annotation needs written: its kind, its box, its drawing and its own entries.
pub(crate) struct Parts {
    pub subtype: &'static str,
    pub bounds: [f32; 4],
    pub commands: String,
    pub entries: Dictionary,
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

fn parts(doc: &mut Document, g: PageGeometry, a: &Annotation) -> Result<(Parts, Dictionary)> {
    let (color, width) = (a.color, a.width);
    let plain = match &a.shape {
        Shape::Highlight(rects) if rects.is_empty() => {
            return Err(Error::Refused("There is nothing to highlight here."));
        }
        Shape::Highlight(rects) => highlight(g, rects, color),
        Shape::Note { at, text } => note(g, *at, text, color),
        Shape::Ink(points) => ink(g, points, color, width),
        Shape::Rectangle(r) => rectangle(g, *r, color, width),
        Shape::Ellipse(r) => ellipse(g, *r, color, width),
        Shape::Arrow { from, to } => arrow(g, *from, *to, color, width),
        _ => return markup::parts(doc, g, a),
    };
    let resources = dictionary! {
        "ExtGState" => dictionary! { "Multiply" => dictionary! { "BM" => "Multiply" } },
    };
    Ok((plain, resources))
}

/// Adds an annotation to page `page`.
pub fn add(doc: &mut Document, g: PageGeometry, page: usize, a: &Annotation) -> Result<()> {
    let target = page_id(doc, page)?;
    let annot = dictionary_of(doc, g, target, a)?;
    attach(doc, target, annot)
}

/// The dictionary of a mark on the page `target`, with its drawing.
pub(crate) fn dictionary_of(
    doc: &mut Document,
    g: PageGeometry,
    target: ObjectId,
    a: &Annotation,
) -> Result<Dictionary> {
    let (parts, resources) = parts(doc, g, a)?;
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
    let record = editable::record(doc, g, &a.shape);
    annot.set("BearShape", record);
    if !a.author.is_empty() {
        annot.set("T", lopdf::text_string(&a.author));
    }
    if !a.date.is_empty() {
        annot.set("M", Object::string_literal(a.date.clone()));
        annot.set("CreationDate", Object::string_literal(a.date.clone()));
    }
    Ok(annot)
}

/// Puts an annotation's dictionary onto a page.
pub(crate) fn attach(doc: &mut Document, target: ObjectId, annot: Dictionary) -> Result<()> {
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
        b"Polygon" | b"PolyLine" => "Shape",
        _ => return None,
    })
}

/// `D:YYYYMMDDHHmm…` as `YYYY-MM-DD HH:MM`.
fn shown_date(date: &str) -> String {
    let digits = date.strip_prefix("D:").unwrap_or(date);
    let part = |from, to| digits.get(from..to).unwrap_or_default();
    if digits.len() < 12 || !digits.bytes().take(12).all(|b| b.is_ascii_digit()) {
        return String::new();
    }
    format!(
        "{}-{}-{} {}:{}",
        part(0, 4),
        part(4, 6),
        part(6, 8),
        part(8, 10),
        part(10, 12)
    )
}

fn listed(doc: &Document, g: PageGeometry, object: &Object) -> Option<Listed> {
    let dict = resolve(doc, object).as_dict().ok()?;
    let kind = kind_of(dict.get(b"Subtype").and_then(Object::as_name).ok()?)?;
    let entry = |key: &[u8]| {
        let value = dict.get(key).ok();
        value.and_then(|o| lopdf::decode_text_string(resolve(doc, o)).ok())
    };
    let values: Vec<f32> = array_at(doc, dict, b"Rect")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    let rect = g.rect_to_view(values.try_into().ok()?);
    Some(Listed {
        page: 0,
        index: 0,
        // What this program made says its kind more exactly than the PDF's own types do.
        kind: entry(b"Subj").unwrap_or_else(|| kind.to_string()),
        text: entry(b"Contents").unwrap_or_default(),
        author: entry(b"T").unwrap_or_default(),
        date: shown_date(&entry(b"M").unwrap_or_default()),
        rect,
        shape: editable::shape(doc, g, dict),
        color: color_of(doc, dict),
        width: width_of(doc, dict),
    })
}

fn color_of(doc: &Document, dict: &Dictionary) -> Color {
    let parts: Vec<u8> = array_at(doc, dict, b"C")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    match parts[..] {
        [r, g, b] => [r, g, b],
        [grey] => [grey; 3],
        _ => [217, 48, 37],
    }
}

fn width_of(doc: &Document, dict: &Dictionary) -> f32 {
    let style = dict.get(b"BS").ok().map(|o| resolve(doc, o));
    style
        .and_then(|o| o.as_dict().ok())
        .and_then(|d| d.get(b"W").ok())
        .and_then(|w| w.as_float().ok())
        .unwrap_or(1.0)
}

/// The lettering size of the first stamp or signature in the file that records one, for
/// later ones to match.
pub fn stamp_size(doc: &Document) -> Option<f32> {
    stamp_size_in(doc, doc.page_iter())
}

pub(crate) fn stamp_size_in(
    doc: &Document,
    mut ids: impl Iterator<Item = ObjectId>,
) -> Option<f32> {
    ids.find_map(|page| {
        crate::pdf::annotations(doc, Some(page))
            .iter()
            .find_map(|a| {
                let annot = resolve(doc, a).as_dict().ok()?;
                let size = annot.get(markup::SIZE_KEY.as_bytes()).ok()?;
                size.as_float().ok()
            })
    })
}

/// The annotations on a page that a person can see and remove.
pub fn list(doc: &Document, g: PageGeometry, page: usize) -> Vec<Listed> {
    let entries = crate::pdf::annotations(doc, doc.page_iter().nth(page));
    from_annotations(doc, g, page, entries)
}

pub(crate) fn from_annotations(
    doc: &Document,
    g: PageGeometry,
    page: usize,
    entries: &[Object],
) -> Vec<Listed> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, object)| {
            let found = listed(doc, g, object)?;
            Some(Listed {
                page,
                index,
                ..found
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
