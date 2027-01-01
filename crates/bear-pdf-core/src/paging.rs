//! Cropping pages and putting them on paper of another size.

use lopdf::{Document, Object, ObjectId};

use crate::editable::Fit;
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

/// Moves the markups, links and fields of a page along with its content.
fn move_marks(doc: &mut Document, page: ObjectId, fit: Fit) -> Result<()> {
    let mut marks = array_at(doc, doc.get_dictionary(page)?, b"Annots");
    for mark in &mut marks {
        match mark {
            Object::Reference(id) => {
                if let Ok(mut dict) = doc.get_dictionary(*id).cloned() {
                    fit.move_mark(doc, &mut dict);
                    doc.set_object(*id, dict);
                }
            }
            Object::Dictionary(dict) => fit.move_mark(doc, dict),
            _ => {}
        }
    }
    if !marks.is_empty() {
        doc.get_dictionary_mut(page)?.set("Annots", marks);
    }
    Ok(())
}

/// Fit and clip the original view, leaving anything cropped away hidden.
fn fit_page(
    doc: &mut Document,
    id: ObjectId,
    [x0, y0, x1, y1]: [f32; 4],
    (new_w, new_h): (f32, f32),
) -> Result<f32> {
    let (old_w, old_h) = (x1 - x0, y1 - y0);
    let scale = (new_w / old_w).min(new_h / old_h);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Error::Refused("The page cannot fit that paper size."));
    }
    let by = (
        (new_w - old_w * scale) / 2.0 - x0 * scale,
        (new_h - old_h * scale) / 2.0 - y0 * scale,
    );
    let mut content = format!(
        "q {scale} 0 0 {scale} {} {} cm {x0} {y0} {old_w} {old_h} re W n\n",
        by.0, by.1
    )
    .into_bytes();
    content.extend(doc.get_page_content(id));
    content.extend_from_slice(b"\nQ\n");
    set_content(doc, id, content)?;
    move_marks(doc, id, Fit { scale, by })?;
    set_paper(doc, id, new_w, new_h)?;
    Ok(scale)
}

fn set_paper(doc: &mut Document, id: ObjectId, w: f32, h: f32) -> Result<()> {
    let dict = doc.get_dictionary_mut(id)?;
    // An omitted crop would inherit the parent's old box.
    let paper = boxed([0.0, 0.0, w, h]);
    dict.set("MediaBox", paper.clone());
    dict.set("CropBox", paper);
    for key in [&b"BleedBox"[..], b"TrimBox", b"ArtBox"] {
        dict.remove(key);
    }
    Ok(())
}

/// Puts each page, as large as it fits and in the middle, on paper `width`
/// by `height` points, turned to suit the page.
pub fn resize(
    doc: &mut Document,
    source: &Source,
    pages: &[usize],
    width: f32,
    height: f32,
) -> Result<()> {
    if ![width, height].iter().all(|&s| s.is_finite() && s > 0.0) {
        return Err(Error::Refused("Choose a positive paper size."));
    }
    let (short, long) = (width.min(height), width.max(height));
    let mut factors = vec![1.0; source.page_count()];
    for &page in pages {
        let id = page_id(doc, page)?;
        settle_page(doc, id)?;
        let g = source.geometry(page)?;
        // The file's box is the paper before the page is turned.
        let turned = inherited(doc, id, b"Rotate")
            .map(|o| resolve(doc, &o).as_i64().unwrap_or(0))
            .is_some_and(|r| r.rem_euclid(180) == 90);
        let (w, h) = if (g.width > g.height) != turned {
            (long, short)
        } else {
            (short, long)
        };
        factors[page] *= fit_page(doc, id, seen(g), (w, h))?;
    }
    crate::scale::resized(doc, &factors)
}
