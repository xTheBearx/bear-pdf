//! The revision table: one on the drawing, gaining a row for each revision.

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::annotate;
use crate::appearance::{self, numbers};
use crate::geometry::{Point, Rect};
use crate::lettering;
use crate::markup::{as_seen, width_of, words};
use crate::pdf::{array_at, page_id, resolve};
use crate::render::Source;
use crate::{Error, Result};

const WIDTHS: [f32; 4] = [34.0, 66.0, 70.0, 190.0];
const HEADINGS: [&str; 4] = ["REV", "DATE", "BY", "DESCRIPTION"];
const ROW: f32 = 15.0;
const SIZE: f32 = 8.0;
/// Where the rows are kept in the table's own dictionary.
const ROWS: &[u8] = b"BearRows";

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub revision: String,
    pub date: String,
    pub by: String,
    pub description: String,
}

impl Row {
    fn cells(&self) -> [&str; 4] {
        [&self.revision, &self.date, &self.by, &self.description]
    }
}

/// The table of the file, with the page it is on.
fn find(doc: &Document) -> Option<(usize, ObjectId)> {
    find_in(doc, doc.page_iter())
}

fn find_in(doc: &Document, ids: impl Iterator<Item = ObjectId>) -> Option<(usize, ObjectId)> {
    for (number, page) in ids.enumerate() {
        let dict = doc.get_dictionary(page).ok()?;
        for annot in array_at(doc, dict, b"Annots") {
            let Ok(id) = annot.as_reference() else {
                continue;
            };
            if doc.get_dictionary(id).is_ok_and(|d| d.has(ROWS)) {
                return Some((number, id));
            }
        }
    }
    None
}

fn rows_of(doc: &Document, table: &Dictionary) -> Vec<Row> {
    let text = |o: &Object| lopdf::decode_text_string(resolve(doc, o)).unwrap_or_default();
    array_at(doc, table, ROWS)
        .iter()
        .filter_map(|row| {
            let cells = resolve(doc, row).as_array().ok()?;
            let cell = |i: usize| cells.get(i).map(text).unwrap_or_default();
            Some(Row {
                revision: cell(0),
                date: cell(1),
                by: cell(2),
                description: cell(3),
            })
        })
        .collect()
}

/// The rows of the file's revision table; none if it has no table.
pub fn rows(doc: &Document) -> Vec<Row> {
    rows_in(doc, doc.page_iter())
}

pub(crate) fn rows_in(doc: &Document, ids: impl Iterator<Item = ObjectId>) -> Vec<Row> {
    find_in(doc, ids)
        .and_then(|(_, id)| Some(rows_of(doc, doc.get_dictionary(id).ok()?)))
        .unwrap_or_default()
}

/// `text` shortened with an ellipsis until it fits in `width`.
fn fitted(text: &str, width: f32) -> Result<String> {
    if width_of(text, SIZE)? <= width {
        return Ok(text.to_string());
    }
    let mut short: String = text.to_string();
    while !short.is_empty() && width_of(&format!("{short}…"), SIZE)? > width {
        short.pop();
    }
    Ok(short + "…")
}

fn drawing(at: Point, rows: &[Row]) -> Result<(Rect, String)> {
    let width: f32 = WIDTHS.iter().sum();
    let height = ROW * (rows.len() + 1) as f32;
    let area = Rect {
        x0: at.x,
        y0: at.y,
        x1: at.x + width,
        y1: at.y + height,
    };
    let mut out = format!(
        "1 g {} {} {width} {height} re f 0 g 0 G 0.8 w\n",
        at.x, at.y
    );
    let lines = rows.iter().map(Row::cells);
    for (i, cells) in std::iter::once(HEADINGS).chain(lines).enumerate() {
        let y = at.y + ROW * i as f32;
        let mut x = at.x;
        for (cell, wide) in cells.into_iter().zip(WIDTHS) {
            out += &format!("{x} {y} {wide} {ROW} re S\n");
            out += &words(&fitted(cell, wide - 6.0)?, x + 3.0, y + ROW - 4.5, SIZE)?;
            x += wide;
        }
    }
    Ok((area, out))
}

fn whole(row: &Row) -> Result<()> {
    if row.revision.trim().is_empty() || row.description.trim().is_empty() {
        return Err(Error::Refused(
            "Give the revision a number and a description.",
        ));
    }
    Ok(())
}

/// Where the top left of the table is on its page.
fn place(doc: &Document, source: &Source, page: usize, id: ObjectId) -> Result<Point> {
    let table = doc.get_dictionary(id)?;
    let values: Vec<f32> = array_at(doc, table, b"Rect")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    let values: [f32; 4] = values
        .try_into()
        .map_err(|_| Error::Refused("The revision table has no place on its page."))?;
    let place = source.geometry(page)?.rect_to_view(values);
    Ok(Point::new(place.x0, place.y0))
}

/// The table's annotation, drawn with `rows` with its top left at `at`.
fn drawn(
    doc: &mut Document,
    source: &Source,
    page: usize,
    at: Point,
    rows: &[Row],
) -> Result<Dictionary> {
    let g = source.geometry(page)?;
    let (area, commands) = drawing(at, rows)?;
    let bounds = g.rect_to_file(area);
    let resources = dictionary! { "Font" => lettering::fonts(doc, &commands)? };
    let look = appearance::form(doc, bounds, resources, as_seen(g) + &commands);
    let kept: Vec<Object> = rows
        .iter()
        .map(|r| r.cells().map(lopdf::text_string).to_vec().into())
        .collect();
    let contents: Vec<String> = rows.iter().map(|r| r.cells().join(" · ")).collect();
    let by = rows.last().map(|r| r.by.as_str()).unwrap_or_default();
    let mut table = dictionary! {
        "Type" => "Annot", "Subtype" => "Stamp", "F" => 4, "P" => page_id(doc, page)?,
        "Subj" => lopdf::text_string("Revision table"),
        "T" => lopdf::text_string(by),
        "Contents" => lopdf::text_string(&contents.join("\n")),
        "Rect" => numbers(&bounds),
        "AP" => dictionary! { "N" => look },
    };
    table.set("BearRows", kept);
    Ok(table)
}

/// Appends a row to the file's table, or starts the table with its top left at `at`.
pub fn add(doc: &mut Document, source: &Source, page: usize, at: Point, row: &Row) -> Result<()> {
    whole(row)?;
    let existing = find(doc);
    let (page, at, mut rows) = match existing {
        Some((page, id)) => {
            let rows = rows_of(doc, doc.get_dictionary(id)?);
            (page, place(doc, source, page, id)?, rows)
        }
        None => (page, at, Vec::new()),
    };
    rows.push(row.clone());
    let table = drawn(doc, source, page, at, &rows)?;
    match existing {
        Some((_, id)) => {
            *doc.get_dictionary_mut(id)? = table;
            Ok(())
        }
        None => annotate::attach(doc, page_id(doc, page)?, table),
    }
}

/// Puts `rows` in the table in place of those it has; with none, the table is taken away.
pub fn set(doc: &mut Document, source: &Source, rows: &[Row]) -> Result<()> {
    rows.iter().try_for_each(whole)?;
    let (page, id) = find(doc).ok_or(Error::Refused("This file has no revision table."))?;
    if rows.is_empty() {
        let target = page_id(doc, page)?;
        let mut annots = array_at(doc, doc.get_dictionary(target)?, b"Annots");
        annots.retain(|a| a.as_reference().ok() != Some(id));
        doc.get_dictionary_mut(target)?.set("Annots", annots);
        doc.delete_object(id);
        return Ok(());
    }
    let at = place(doc, source, page, id)?;
    let table = drawn(doc, source, page, at, rows)?;
    *doc.get_dictionary_mut(id)? = table;
    Ok(())
}
