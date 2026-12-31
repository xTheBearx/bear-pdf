//! Cropping pages and putting them on paper of another size.

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::geometry::{PageGeometry, Rect};
use crate::pdf::{array_at, inherited, page_id, resolve, set_content, settle_page};
use crate::render::Source;
use crate::{Error, Result};

/// The smallest a cropped page may be, in points: half an inch.
const SMALLEST: f32 = 36.0;

/// The part of the page that is seen, in the file's own coordinates.
fn seen(g: PageGeometry) -> [f32; 4] {
    g.rect_to_file(Rect {
        x0: 0.0,
        y0: 0.0,
        x1: g.width,
        y1: g.height,
    })
}

fn boxed(values: [f32; 4]) -> Vec<Object> {
    values.into_iter().map(Object::from).collect()
}

/// Hides `margins` (left, top, right and bottom as seen) of each page. What is hidden stays
/// in the file.
pub fn crop(doc: &mut Document, source: &Source, pages: &[usize], margins: [f32; 4]) -> Result<()> {
    let [left, top, right, bottom] = margins;
    for &page in pages {
        let id = page_id(doc, page)?;
        let g = source.geometry(page)?;
        let area = Rect {
            x0: left,
            y0: top,
            x1: g.width - right,
            y1: g.height - bottom,
        };
        let negative = margins.iter().any(|&m| m < 0.0);
        if negative || area.width() < SMALLEST || area.height() < SMALLEST {
            return Err(Error::Refused(
                "These margins leave too little of the page.",
            ));
        }
        settle_page(doc, id)?;
        let kept = boxed(g.rect_to_file(area));
        doc.get_dictionary_mut(id)?.set("CropBox", kept);
    }
    Ok(())
}

/// A move from the old page to the new: a scale, then a shift.
#[derive(Clone, Copy)]
struct Fit {
    scale: f32,
    by: (f32, f32),
}

impl Fit {
    /// Applies it to a list of numbers that run x, y, x, y.
    fn points(self, list: &[Object]) -> Vec<Object> {
        let shift = [self.by.0, self.by.1];
        let one = |(i, o): (usize, &Object)| match o.as_float() {
            Ok(v) => Object::from(v * self.scale + shift[i % 2]),
            Err(_) => o.clone(),
        };
        list.iter().enumerate().map(one).collect()
    }
}

/// The entries of a mark that hold places on the page.
const PLACES: [&[u8]; 5] = [b"Rect", b"QuadPoints", b"Vertices", b"L", b"CL"];

fn move_mark(mark: &mut Dictionary, fit: Fit) {
    for key in PLACES {
        if let Ok(list) = mark.get(key).and_then(Object::as_array) {
            let moved = fit.points(list);
            mark.set(key, moved);
        }
    }
    if let Ok(strokes) = mark.get(b"InkList").and_then(Object::as_array) {
        let moved: Vec<Object> = strokes
            .iter()
            .map(|s| match s.as_array() {
                Ok(list) => Object::Array(fit.points(list)),
                Err(_) => s.clone(),
            })
            .collect();
        mark.set("InkList", moved);
    }
}

/// Moves the markups, links and fields of a page along with its content.
fn move_marks(doc: &mut Document, page: ObjectId, fit: Fit) -> Result<()> {
    let mut marks = array_at(doc, doc.get_dictionary(page)?, b"Annots");
    for mark in &mut marks {
        match mark {
            Object::Reference(id) => {
                if let Ok(dict) = doc.get_dictionary_mut(*id) {
                    move_mark(dict, fit);
                }
            }
            Object::Dictionary(dict) => move_mark(dict, fit),
            _ => {}
        }
    }
    if !marks.is_empty() {
        doc.get_dictionary_mut(page)?.set("Annots", marks);
    }
    Ok(())
}

/// Puts each page, as large as it fits and in the middle, on paper `width` by `height`
/// points, turned to suit the page.
pub fn resize(
    doc: &mut Document,
    source: &Source,
    pages: &[usize],
    width: f32,
    height: f32,
) -> Result<()> {
    for &page in pages {
        let id = page_id(doc, page)?;
        settle_page(doc, id)?;
        let g = source.geometry(page)?;
        let [x0, y0, x1, y1] = seen(g);
        let (old_w, old_h) = (x1 - x0, y1 - y0);
        let (short, long) = (width.min(height), width.max(height));
        // Paper lies the way the page is seen; the file's box is before the page is turned.
        let (mut new_w, mut new_h) = if g.width > g.height {
            (long, short)
        } else {
            (short, long)
        };
        let turned = inherited(doc, id, b"Rotate")
            .map(|o| resolve(doc, &o).as_i64().unwrap_or(0))
            .is_some_and(|r| r.rem_euclid(180) == 90);
        if turned {
            std::mem::swap(&mut new_w, &mut new_h);
        }
        let scale = (new_w / old_w).min(new_h / old_h);
        let by = (
            (new_w - old_w * scale) / 2.0 - x0 * scale,
            (new_h - old_h * scale) / 2.0 - y0 * scale,
        );
        // Clipped to what was seen, so that nothing cropped away comes back into view.
        let mut content = format!(
            "q {scale} 0 0 {scale} {} {} cm {x0} {y0} {old_w} {old_h} re W n\n",
            by.0, by.1
        )
        .into_bytes();
        content.extend(doc.get_page_content(id));
        content.extend_from_slice(b"\nQ\n");
        set_content(doc, id, content)?;
        move_marks(doc, id, Fit { scale, by })?;
        let dict = doc.get_dictionary_mut(id)?;
        dict.set("MediaBox", boxed([0.0, 0.0, new_w, new_h]));
        for key in [&b"CropBox"[..], b"BleedBox", b"TrimBox", b"ArtBox"] {
            dict.remove(key);
        }
    }
    Ok(())
}
