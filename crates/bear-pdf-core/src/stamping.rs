//! Page numbers and watermarks, drawn into the pages.

use lopdf::{Document, dictionary};

use crate::appearance::{Color, fill};
use crate::lettering;
use crate::markup::as_seen;
use crate::pdf::{add_resource, draw_on_page, page_id};
use crate::render::Source;
use crate::{Error, Result};

/// How far a page number stands from the edges, in points.
const MARGIN: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    /// 3
    Number,
    /// 3 of 9
    OfAll,
    /// Page 3 of 9
    Words,
}

impl Form {
    pub fn text(self, number: usize, total: usize) -> String {
        match self {
            Form::Number => number.to_string(),
            Form::OfAll => format!("{number} of {total}"),
            Form::Words => format!("Page {number} of {total}"),
        }
    }
}

/// Where on the page as seen: at the top or the bottom; left, middle or right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub top: bool,
    /// -1 is left, 0 the middle, 1 right.
    pub side: i8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Numbering {
    /// The pages to number, in order.
    pub pages: Vec<usize>,
    /// The number of the first of them, and the number said to be the last.
    pub first: usize,
    pub total: usize,
    pub form: Form,
    pub place: Place,
    pub size: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Watermark {
    pub pages: Vec<usize>,
    pub text: String,
    pub size: f32,
    pub color: Color,
    /// From 0, unseen, to 1, solid.
    pub opacity: f32,
    /// Degrees anticlockwise from level.
    pub angle: f32,
}

pub fn number(doc: &mut Document, source: &Source, what: &Numbering) -> Result<()> {
    for (at, &page) in what.pages.iter().enumerate() {
        let id = page_id(doc, page)?;
        let g = source.geometry(page)?;
        let words = lettering::words(&what.form.text(what.first + at, what.total))?;
        let width = words.width * what.size;
        let x = match what.place.side {
            -1 => MARGIN,
            0 => (g.width - width) / 2.0,
            _ => g.width - MARGIN - width,
        };
        let y = if what.place.top {
            MARGIN + what.size * 0.7
        } else {
            g.height - MARGIN
        };
        let font = lettering::font(doc, &words)?;
        let name = add_resource(doc, id, "Font", font.into())?;
        let commands = format!(
            "{}0 g BT /{name} {} Tf 1 0 0 -1 {x} {y} Tm {} Tj ET\n",
            as_seen(g),
            what.size,
            words.hex()
        );
        draw_on_page(doc, id, commands.into_bytes())?;
    }
    Ok(())
}

/// Writes the words across the middle of each page, over what is there.
pub fn watermark(doc: &mut Document, source: &Source, what: &Watermark) -> Result<()> {
    if what.text.trim().is_empty() {
        return Err(Error::Refused("Type the words of the watermark first."));
    }
    let words = lettering::words(what.text.trim())?;
    let width = words.width * what.size;
    let (sin, cos) = what.angle.to_radians().sin_cos();
    let font = lettering::font(doc, &words)?;
    let see_through = doc.add_object(dictionary! { "Type" => "ExtGState", "ca" => what.opacity });
    for &page in &what.pages {
        let id = page_id(doc, page)?;
        let g = source.geometry(page)?;
        // Back half the length along the words, and down to put their middle on the middle.
        let x = g.width / 2.0 - cos * width / 2.0 + sin * what.size * 0.35;
        let y = g.height / 2.0 + sin * width / 2.0 + cos * what.size * 0.35;
        let name = add_resource(doc, id, "Font", font.into())?;
        let state = add_resource(doc, id, "ExtGState", see_through.into())?;
        let commands = format!(
            "{}/{state} gs {}BT /{name} {} Tf {cos} {} {} {} {x} {y} Tm {} Tj ET\n",
            as_seen(g),
            fill(what.color),
            what.size,
            -sin,
            -sin,
            -cos,
            words.hex()
        );
        draw_on_page(doc, id, commands.into_bytes())?;
    }
    Ok(())
}
