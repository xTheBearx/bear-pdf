//! Changing marks already in a file.
//!
//! A mark made here keeps what it was made from under `/BearShape`, so that it can be drawn
//! again. A mark from another program is read from the PDF's own entries.

use std::sync::Arc;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::annotate::{self, Annotation, Shape};
use crate::appearance::numbers;
use crate::geometry::{PageGeometry, Point, Rect};
use crate::markup::SIZE_KEY;
use crate::pdf::{array_at, page_id, resolve};
use crate::{Error, Result};

const KEY: &[u8] = b"BearShape";

/// Entries that say how a mark is drawn, replaced when it is drawn again.
const DRAWN: [&str; 15] = [
    "DS",
    "DA",
    "AS",
    "BE",
    "IT",
    "CL",
    "RD",
    "L",
    "LE",
    "Vertices",
    "InkList",
    "QuadPoints",
    "BearShape",
    "BearSize",
    "Name",
];

fn kind(shape: &Shape) -> &'static str {
    match shape {
        Shape::Highlight(_) => "Highlight",
        Shape::Note { .. } => "Note",
        Shape::Ink(_) => "Ink",
        Shape::Rectangle(_) => "Rectangle",
        Shape::Ellipse(_) => "Ellipse",
        Shape::Arrow { .. } => "Arrow",
        Shape::StrikeOut(_) => "StrikeOut",
        Shape::Text { .. } => "Text",
        Shape::Cloud(_) => "Cloud",
        Shape::Callout { .. } => "Callout",
        Shape::Stamp { .. } => "Stamp",
        Shape::Revision { .. } => "Revision",
        Shape::Measure { .. } => "Measure",
        Shape::Picture { .. } => "Picture",
    }
}

/// The points that fix a shape's place.
fn points(shape: &Shape) -> Vec<Point> {
    let two = |r: &Rect| [Point::new(r.x0, r.y0), Point::new(r.x1, r.y1)];
    match shape {
        Shape::Highlight(rects) | Shape::StrikeOut(rects) => rects.iter().flat_map(two).collect(),
        Shape::Ink(points) => points.clone(),
        Shape::Rectangle(r) | Shape::Ellipse(r) | Shape::Cloud(r) => two(r).to_vec(),
        Shape::Stamp { area, .. } | Shape::Picture { area, .. } => two(area).to_vec(),
        Shape::Arrow { from, to } | Shape::Measure { from, to, .. } => vec![*from, *to],
        Shape::Callout { tip, at, .. } => vec![*tip, *at],
        Shape::Note { at, .. } | Shape::Text { at, .. } | Shape::Revision { at, .. } => vec![*at],
    }
}

/// What `/BearShape` holds for `shape`.
pub(crate) fn record(doc: &mut Document, g: PageGeometry, shape: &Shape) -> Dictionary {
    let flat: Vec<f32> = points(shape)
        .iter()
        .flat_map(|&p| {
            let q = g.to_file(p);
            [q.0, q.1]
        })
        .collect();
    let mut out = dictionary! { "Kind" => kind(shape), "Points" => numbers(&flat) };
    if let Some(words) = shape.words() {
        out.set("Text", lopdf::text_string(&words));
    }
    let (size, picture) = match shape {
        Shape::Text { size, .. } | Shape::Callout { size, .. } => (Some(*size), None),
        Shape::Stamp { size, picture, .. } => (*size, picture.as_ref()),
        Shape::Picture { data, .. } => (None, Some(data)),
        _ => (None, None),
    };
    if let Some(size) = size {
        out.set("Size", Object::Real(size.into()));
    }
    if let Some(bytes) = picture {
        let stream = Stream::new(Dictionary::new(), bytes.as_ref().clone());
        out.set("Picture", doc.add_object(stream));
    }
    out
}

fn floats(doc: &Document, dict: &Dictionary, key: &[u8]) -> Vec<f32> {
    array_at(doc, dict, key)
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect()
}

fn pairs(g: PageGeometry, flat: &[f32]) -> Vec<Point> {
    flat.as_chunks::<2>()
        .0
        .iter()
        .map(|c| g.rect_to_view([c[0], c[1], c[0], c[1]]))
        .map(|r| Point::new(r.x0, r.y0))
        .collect()
}

fn text_of(doc: &Document, dict: &Dictionary, key: &[u8]) -> String {
    let value = dict.get(key).ok();
    value
        .and_then(|o| lopdf::decode_text_string(resolve(doc, o)).ok())
        .unwrap_or_default()
}

fn name_of<'a>(dict: &'a Dictionary, key: &[u8]) -> &'a [u8] {
    dict.get(key).and_then(Object::as_name).unwrap_or_default()
}

fn boxes(p: &[Point]) -> Vec<Rect> {
    p.as_chunks::<2>()
        .0
        .iter()
        .map(|c| Rect::from_corners(c[0], c[1]))
        .collect()
}

/// A shape this program recorded.
fn recorded(doc: &Document, g: PageGeometry, record: &Dictionary) -> Option<Shape> {
    let p = pairs(g, &floats(doc, record, b"Points"));
    let text = text_of(doc, record, b"Text");
    let size = record.get(b"Size").and_then(Object::as_float).ok();
    let picture = record
        .get(b"Picture")
        .ok()
        .map(|o| resolve(doc, o))
        .and_then(|o| o.as_stream().ok())
        .map(|s| Arc::new(s.content.clone()));
    let area = || Some(Rect::from_corners(*p.first()?, *p.get(1)?));
    let ends = || Some((*p.first()?, *p.get(1)?));
    let at = p.first().copied();
    Some(match name_of(record, b"Kind") {
        b"Highlight" => Shape::Highlight(boxes(&p)),
        b"StrikeOut" => Shape::StrikeOut(boxes(&p)),
        b"Ink" => Shape::Ink(p),
        b"Rectangle" => Shape::Rectangle(area()?),
        b"Ellipse" => Shape::Ellipse(area()?),
        b"Cloud" => Shape::Cloud(area()?),
        b"Arrow" => ends().map(|(from, to)| Shape::Arrow { from, to })?,
        b"Measure" => ends().map(|(from, to)| Shape::Measure {
            from,
            to,
            label: text,
        })?,
        b"Callout" => ends().map(|(tip, at)| Shape::Callout {
            tip,
            at,
            text,
            size: size.unwrap_or(12.0),
        })?,
        b"Note" => Shape::Note { at: at?, text },
        b"Text" => Shape::Text {
            at: at?,
            text,
            size: size.unwrap_or(12.0),
        },
        b"Revision" => Shape::Revision {
            at: at?,
            label: text,
        },
        b"Picture" => Shape::Picture {
            area: area()?,
            data: picture?,
        },
        b"Stamp" => {
            let mut lines = text.lines().map(String::from);
            Shape::Stamp {
                area: area()?,
                title: lines.next().unwrap_or_default(),
                lines: lines.collect(),
                picture,
                size,
            }
        }
        _ => return None,
    })
}

/// The lettering size in a default appearance string such as `/Helv 11 Tf 0 g`.
fn lettering(da: &str) -> f32 {
    let words: Vec<&str> = da.split_whitespace().collect();
    let size = words
        .iter()
        .position(|&w| w == "Tf")
        .and_then(|i| words.get(i.checked_sub(1)?)?.parse::<f32>().ok());
    size.filter(|&s| s > 0.0).unwrap_or(12.0)
}

/// Words written on the page by another program: a comment, or a callout with its leader.
fn free_text(doc: &Document, g: PageGeometry, dict: &Dictionary, area: Rect) -> Shape {
    let text = text_of(doc, dict, b"Contents");
    let size = lettering(&text_of(doc, dict, b"DA"));
    let at = Point::new(area.x0, area.y0);
    match pairs(g, &floats(doc, dict, b"CL")).first() {
        Some(&tip) => Shape::Callout {
            tip,
            at,
            text,
            size,
        },
        None => Shape::Text { at, text, size },
    }
}

/// A shape read from the PDF's own entries, for marks other programs made.
fn foreign(doc: &Document, g: PageGeometry, dict: &Dictionary) -> Option<Shape> {
    let rect: [f32; 4] = floats(doc, dict, b"Rect").try_into().ok()?;
    let area = g.rect_to_view(rect);
    let quads = || {
        let p = pairs(g, &floats(doc, dict, b"QuadPoints"));
        p.as_chunks::<4>()
            .0
            .iter()
            .map(|q| Rect::from_corners(q[0], q[3]))
            .collect::<Vec<_>>()
    };
    let text = text_of(doc, dict, b"Contents");
    Some(match name_of(dict, b"Subtype") {
        b"Highlight" => Shape::Highlight(quads()),
        b"StrikeOut" => Shape::StrikeOut(quads()),
        b"Text" => Shape::Note {
            at: Point::new(area.x0, area.y0),
            text,
        },
        b"Square" => Shape::Rectangle(area),
        b"Circle" => Shape::Ellipse(area),
        b"Line" => {
            let p = pairs(g, &floats(doc, dict, b"L"));
            let (from, to) = (*p.first()?, *p.get(1)?);
            match name_of(dict, b"IT") {
                b"LineDimension" => Shape::Measure {
                    from,
                    to,
                    label: text,
                },
                _ => Shape::Arrow { from, to },
            }
        }
        b"Ink" => {
            let strokes = array_at(doc, dict, b"InkList");
            // Several strokes are one drawing that can only be moved and stretched whole.
            let [one] = strokes.as_slice() else {
                return None;
            };
            let flat: Vec<f32> = resolve(doc, one)
                .as_array()
                .ok()?
                .iter()
                .filter_map(|o| o.as_float().ok())
                .collect();
            Shape::Ink(pairs(g, &flat))
        }
        b"FreeText" => free_text(doc, g, dict, area),
        b"Polygon" if dict.has(b"BE") => {
            let p = pairs(g, &floats(doc, dict, b"Vertices"));
            let first = *p.first()?;
            let around = p.iter().fold(Rect::from_corners(first, first), |r, &q| {
                r.union(&Rect::from_corners(q, q))
            });
            Shape::Cloud(around)
        }
        _ => return None,
    })
}

/// The shape of a mark, so far as it can be known.
pub(crate) fn shape(doc: &Document, g: PageGeometry, dict: &Dictionary) -> Option<Shape> {
    let own = dict.get(KEY).ok().map(|o| resolve(doc, o));
    match own.and_then(|o| o.as_dict().ok()) {
        Some(record) => recorded(doc, g, record).map(|s| as_drawn(doc, g, dict, s)),
        None => foreign(doc, g, dict),
    }
}

/// A stamp or picture covers what was drawn, which may be less than the room it was given:
/// the box is read from the mark itself.
fn as_drawn(doc: &Document, g: PageGeometry, dict: &Dictionary, mut shape: Shape) -> Shape {
    let Ok(rect) = <[f32; 4]>::try_from(floats(doc, dict, b"Rect")) else {
        return shape;
    };
    let drawn = g.rect_to_view(rect);
    match &mut shape {
        // A stamp keeps a point of space round its frame.
        Shape::Stamp { area, .. } => {
            *area = Rect {
                x0: drawn.x0 + 1.0,
                y0: drawn.y0 + 1.0,
                x1: drawn.x1 - 1.0,
                y1: drawn.y1 - 1.0,
            };
        }
        Shape::Picture { area, .. } => *area = drawn,
        _ => {}
    }
    shape
}

/// Changes the dictionary of the mark at `index` of a page.
fn rewrite(
    doc: &mut Document,
    page: usize,
    index: usize,
    change: impl FnOnce(&mut Document, ObjectId, Dictionary) -> Result<Dictionary>,
) -> Result<()> {
    let target = page_id(doc, page)?;
    let mut annots = array_at(doc, doc.get_dictionary(target)?, b"Annots");
    let gone = Error::Refused("That annotation is no longer there.");
    let entry = annots.get(index).ok_or(gone)?;
    let old = resolve(doc, entry).as_dict()?.clone();
    let new = change(doc, target, old)?;
    match entry.as_reference() {
        Ok(id) => doc.set_object(id, new),
        Err(_) => {
            annots[index] = Object::Dictionary(new);
            doc.get_dictionary_mut(target)?.set("Annots", annots);
        }
    }
    Ok(())
}

/// Draws the mark at `index` again as `new`, keeping who made it and what refers to it.
pub fn change(
    doc: &mut Document,
    g: PageGeometry,
    page: usize,
    index: usize,
    new: &Annotation,
) -> Result<()> {
    rewrite(doc, page, index, |doc, target, mut old| {
        let mut drawn = annotate::dictionary_of(doc, g, target, new)?;
        // On a shape without words, Contents and RC hold the comment.
        if new.shape.words().is_none() {
            drawn.remove(b"Contents");
        } else {
            old.remove(b"RC");
        }
        for key in ["T", "CreationDate", "F"] {
            if old.has(key.as_bytes()) {
                drawn.remove(key.as_bytes());
            }
        }
        for key in DRAWN {
            old.remove(key.as_bytes());
        }
        // One by one: `extend` would join arrays end to end.
        for (key, value) in drawn.iter() {
            old.set(key.clone(), value.clone());
        }
        Ok(old)
    })
}

/// A uniform scale followed by a translation, both in file coordinates.
#[derive(Clone, Copy)]
pub(crate) struct Fit {
    pub scale: f32,
    pub by: (f32, f32),
}

impl Fit {
    fn points(self, doc: &Document, value: &Object) -> Object {
        let Ok(items) = resolve(doc, value).as_array() else {
            return value.clone();
        };
        let shift = [self.by.0, self.by.1];
        let one = |(i, item): (usize, &Object)| match resolve(doc, item).as_float() {
            Ok(v) => Object::from(v * self.scale + shift[i % 2]),
            Err(_) => item.clone(),
        };
        Object::Array(items.iter().enumerate().map(one).collect())
    }

    fn length(self, doc: &Document, dict: &mut Dictionary, key: &[u8]) {
        if self.scale != 1.0
            && let Ok(value) = dict.get(key)
            && let Ok(length) = resolve(doc, value).as_float()
        {
            dict.set(key, length * self.scale);
        }
    }

    /// Keep the editing handles and sizes in step with the visible annotation.
    fn move_record(self, doc: &Document, mark: &mut Dictionary) {
        if let Ok(value) = mark.get(KEY)
            && let Ok(record) = resolve(doc, value).as_dict()
        {
            let mut record = record.clone();
            if let Ok(value) = record.get(b"Points") {
                record.set("Points", self.points(doc, value));
            }
            self.length(doc, &mut record, b"Size");
            mark.set(KEY, record);
        }
        self.length(doc, mark, SIZE_KEY.as_bytes());
    }

    /// Copy nested entries before moving them. Other marks can share them.
    pub(crate) fn move_mark(self, doc: &Document, mark: &mut Dictionary) {
        for key in ["Rect", "QuadPoints", "L", "CL", "Vertices"] {
            if let Ok(value) = mark.get(key.as_bytes()) {
                mark.set(key, self.points(doc, value));
            }
        }
        if let Ok(value) = mark.get(b"InkList")
            && let Ok(strokes) = resolve(doc, value).as_array()
        {
            let moved: Vec<_> = strokes.iter().map(|s| self.points(doc, s)).collect();
            mark.set("InkList", moved);
        }
        self.move_record(doc, mark);
        if self.scale != 1.0
            && let Ok(value) = mark.get(b"BS")
            && let Ok(style) = resolve(doc, value).as_dict()
        {
            let mut style = style.clone();
            self.length(doc, &mut style, b"W");
            mark.set("BS", style);
        }
    }
}

/// Moves the mark at `index` by `by`, leaving how it looks alone.
pub fn shift(
    doc: &mut Document,
    g: PageGeometry,
    page: usize,
    index: usize,
    by: Point,
) -> Result<()> {
    let zero = g.to_file(Point::new(0.0, 0.0));
    let to = g.to_file(by);
    let by = (to.0 - zero.0, to.1 - zero.1);
    rewrite(doc, page, index, |doc, _, mut dict| {
        Fit { scale: 1.0, by }.move_mark(doc, &mut dict);
        Ok(dict)
    })
}

/// Stretches a mark that can only be stretched: readers fit its drawing to the new box.
pub fn resize(
    doc: &mut Document,
    g: PageGeometry,
    page: usize,
    index: usize,
    area: Rect,
) -> Result<()> {
    rewrite(doc, page, index, |_, _, mut dict| {
        dict.set("Rect", numbers(&g.rect_to_file(area)));
        Ok(dict)
    })
}

/// Sets the comment a mark carries, which is not written on the page.
pub fn comment(doc: &mut Document, page: usize, index: usize, text: &str) -> Result<()> {
    rewrite(doc, page, index, |_, _, mut dict| {
        dict.set("Contents", lopdf::text_string(text));
        dict.remove(b"RC");
        Ok(dict)
    })
}
