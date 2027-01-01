//! Turns validated touch controls and form choices into PDF edits.

use bear_pdf_core::annotate::{Annotation, Shape};
use bear_pdf_core::edit::Edit;
use bear_pdf_core::forms::Kind;
use bear_pdf_core::geometry::{PageGeometry, Point, Rect};
use serde_json::Value;

use super::{File, view::field_id};

type PageEdit = Result<(Edit, usize), String>;

impl File {
    pub(super) fn edit(&self, op: &str, req: &Value) -> PageEdit {
        let page = self.page();
        let edit = match op {
            "move" => {
                let to = self.page_index(req, "to")?;
                if to == page {
                    return Err("Choose a different page.".into());
                }
                return Ok((Edit::MovePage { from: page, to }, to));
            }
            "delete" => return self.delete(req),
            "rotate" => rotate(req, page)?,
            "fill" => self.fill(req)?,
            "mark" => Edit::Annotate {
                page,
                annotation: mark(req, self.geometry(page)?)?,
            },
            _ => return Err("Unknown command.".into()),
        };
        Ok((edit, page))
    }

    fn delete(&self, req: &Value) -> PageEdit {
        if req["confirmed"] != true {
            return Err("Confirm before deleting this page.".into());
        }
        let count = self.source.page_count();
        if count < 2 {
            return Err("A PDF needs at least one page.".into());
        }
        let pages = vec![self.page()];
        Ok((Edit::DeletePages { pages }, self.page().min(count - 2)))
    }

    fn fill(&self, req: &Value) -> Result<Edit, String> {
        let key = req["id"].as_str().ok_or("Choose a form field.")?;
        let field = self
            .fields()?
            .into_iter()
            .find(|f| field_id(f) == key)
            .ok_or("That field is unavailable on this page.")?;
        let id = field.id;
        if matches!(field.kind, Kind::Choice(_)) {
            let index = req["index"]
                .as_i64()
                .filter(|n| field.choice_indices.contains(n))
                .ok_or("Choose an option in this list.")?;
            return Ok(Edit::SelectChoice { id, index });
        }
        let value = input(req, "value")?;
        if field.kind != Kind::Text && !matches!(value.as_str(), "" | "on") {
            return Err("Choose whether the box is ticked.".into());
        }
        Ok(Edit::FillField { id, value })
    }
}

fn input(req: &Value, key: &str) -> Result<String, String> {
    req[key]
        .as_str()
        .filter(|s| s.len() <= 16_384)
        .map(str::to_owned)
        .ok_or_else(|| "Enter text of at most 16 KiB.".into())
}

fn rotate(req: &Value, page: usize) -> Result<Edit, String> {
    let turns = req["turns"]
        .as_i64()
        .filter(|n| matches!(n, -1 | 1))
        .ok_or("Choose left or right.")?;
    Ok(Edit::Rotate {
        pages: vec![page],
        degrees: turns * 90,
    })
}

fn fraction(req: &Value, key: &str) -> Result<f32, String> {
    req[key]
        .as_f64()
        .filter(|n| (0.0..=1.0).contains(n))
        .map(|n| n as f32)
        .ok_or_else(|| "Place the mark within the page.".into())
}

fn area(req: &Value, g: PageGeometry, at: Point) -> Result<Rect, String> {
    let x = at.x + fraction(req, "w")? * g.width;
    let y = at.y + fraction(req, "h")? * g.height;
    if x > g.width + 0.01 || y > g.height + 0.01 {
        return Err("Keep the whole mark inside the page.".into());
    }
    let to = Point::new(x.min(g.width), y.min(g.height));
    if to.x <= at.x || to.y <= at.y {
        return Err("Choose an area with a width and height.".into());
    }
    Ok(Rect::from_corners(at, to))
}

fn words(req: &Value, at: Point, note: bool) -> Result<Shape, String> {
    let text = input(req, "text")?;
    if text.trim().is_empty() {
        return Err("Type the text for the mark.".into());
    }
    if note {
        Ok(Shape::Note { at, text })
    } else {
        Ok(Shape::Text {
            at,
            text,
            size: 12.0,
        })
    }
}

fn shape(req: &Value, g: PageGeometry) -> Result<Shape, String> {
    let at = Point::new(
        fraction(req, "x")? * g.width,
        fraction(req, "y")? * g.height,
    );
    if at.x >= g.width || at.y >= g.height {
        return Err("Choose a point inside the page.".into());
    }
    let shape = match req["kind"].as_str() {
        Some("rectangle") => Shape::Rectangle(area(req, g, at)?),
        Some("ellipse") => Shape::Ellipse(area(req, g, at)?),
        Some("highlight") => Shape::Highlight(vec![area(req, g, at)?]),
        Some("note") => words(req, at, true)?,
        Some("text") => words(req, at, false)?,
        _ => return Err("Choose a supported mark.".into()),
    };
    Ok(shape)
}

fn mark(req: &Value, g: PageGeometry) -> Result<Annotation, String> {
    let shape = shape(req, g)?;
    let bounds = shape.bounds();
    if bounds.x1 > g.width + 0.01 || bounds.y1 > g.height + 0.01 {
        return Err("Move the mark inwards or shorten the text.".into());
    }
    let color = match shape {
        Shape::Highlight(_) => [255, 229, 102],
        Shape::Note { .. } => [255, 236, 130],
        _ => [217, 48, 37],
    };
    Ok(Annotation {
        shape,
        color,
        width: 2.0,
        author: String::new(),
        date: String::new(),
    })
}
