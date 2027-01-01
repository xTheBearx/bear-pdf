//! Produces page images, text, annotations and page-local form controls.

#[cfg(test)]
mod tests;

use base64::prelude::*;
use bear_pdf_core::forms::{self, Field, Kind};
use bear_pdf_core::geometry::{PageGeometry, Rect};
use bear_pdf_core::render::Image;
use bear_pdf_core::{Document, annotate, inspect, load_mobile, text};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use serde_json::{Value, json};

use super::{File, Reply};
use crate::budget;

// Bound decoded buffers as well as the data sent to the native WebView.
const MAX_SIDE: f32 = 2048.0;
const MAX_PIXELS: f32 = 2_000_000.0;
// Bound rendering coordinates independently of the small output raster.
const MAX_VIRTUAL_SIDE: f64 = 16_384.0;
const MAX_TEXT: usize = 1024 * 1024;

pub(super) fn supported(g: &PageGeometry) -> bool {
    let sizes = 1.0..=1_000_000.0;
    sizes.contains(&g.width) && sizes.contains(&g.height)
}

fn scale(g: PageGeometry, requested: f32) -> f32 {
    let fit = MAX_SIDE / g.width.max(g.height);
    let budget = (MAX_PIXELS / g.width / g.height).sqrt();
    (requested / g.width).min(fit).min(budget)
}

// Regions are fractions of the displayed page. Clamp tiny rounding errors
// at page edges when the web view converts CSS pixels to fractions.
fn axis(start: &Value, span: &Value, extent: f32) -> Result<(f32, f32), String> {
    const INVALID: &str = "Choose a visible part of the page.";
    const ROUNDING: f64 = 0.000_001;
    let start = start.as_f64().ok_or(INVALID)?;
    let end = start + span.as_f64().ok_or(INVALID)?;
    if start < -ROUNDING || end > 1.0 + ROUNDING {
        return Err(INVALID.into());
    }
    let lo = start.max(0.0) as f32 * extent;
    let hi = end.min(1.0) as f32 * extent;
    if lo >= hi {
        return Err(INVALID.into());
    }
    Ok((lo, hi))
}

fn region(g: PageGeometry, area: &Value) -> Result<Rect, String> {
    let (x0, x1) = axis(&area["x"], &area["w"], g.width)?;
    let (y0, y1) = axis(&area["y"], &area["h"], g.height)?;
    Ok(Rect { x0, x1, y0, y1 })
}

fn tile_size(g: PageGeometry, area: Rect, requested: f64) -> Result<(u16, u16), String> {
    let w = f64::from(area.width());
    let h = f64::from(area.height());
    let zoom = MAX_VIRTUAL_SIDE / f64::from(g.width.max(g.height));
    let side = f64::from(MAX_SIDE) / w.max(h);
    let pixels = (f64::from(MAX_PIXELS) / w / h).sqrt();
    let factor = (requested / w).min(zoom).min(side).min(pixels);
    let width = (w * factor + 1e-8) as u16;
    let height = (h * factor + 1e-8) as u16;
    if width == 0 || height == 0 {
        return Err("Zoom out to show more of the page.".into());
    }
    budget::reserve(usize::from(width) * usize::from(height) * 32)?;
    Ok((width, height))
}

impl File {
    pub(super) fn geometry(&self, page: usize) -> Result<PageGeometry, String> {
        self.source.geometry(page).map_err(|e| e.to_string())
    }

    pub(super) fn render(&self, req: &Value) -> Reply {
        let page = self.page_index(req, "page")?;
        let width = req["width"]
            .as_f64()
            .filter(|n| *n > 0.0)
            .ok_or("Choose a positive image width.")?;
        let g = self.geometry(page)?;
        if let Some(bounds) = req.get("region") {
            let area = region(g, bounds)?;
            let pixels = tile_size(g, area, width)?;
            let detail = self.source.render_region(page, area, pixels);
            budget::checkpoint()?;
            return encoded_page(detail.map_err(|e| e.to_string())?, g);
        }
        let factor = scale(g, width.clamp(1.0, f64::from(MAX_SIDE)) as f32);
        if (g.width.min(g.height) * factor) < 1.0 {
            return Err("This page is too narrow to display.".into());
        }
        // Leave room for tile storage, RGBA, PNG, base64 and the reply.
        let pixels = (g.width * factor).ceil() * (g.height * factor).ceil();
        budget::reserve(pixels as usize * 32)?;
        let image = self
            .source
            .render(page, factor)
            .map_err(|e| e.to_string())?;
        budget::checkpoint()?;
        encoded_page(image, g)
    }

    fn lines(&self, page: usize) -> Result<Vec<text::Line>, String> {
        let limit = inspect::MOBILE_TEXT_BYTES;
        budget::reserve(limit)?;
        let glyphs = text::bounded_letters(&self.source, page, limit);
        let letters = glyphs.map_err(|e| e.to_string())?;
        budget::checkpoint()?;
        let lines = text::lines(letters);
        budget::checkpoint()?;
        Ok(lines)
    }

    pub(super) fn text(&self, req: &Value) -> Reply {
        let page = self.page_index(req, "page")?;
        let mut words = String::new();
        for line in self.lines(page)? {
            budget::checkpoint()?;
            if !words.is_empty() {
                words.push('\n');
            }
            words.push_str(&line.text());
            if words.len() > MAX_TEXT {
                return Err("Too much text to display at once.".into());
            }
        }
        Ok(json!({"text": words}))
    }

    pub(super) fn search(&self, req: &Value) -> Reply {
        let query = req["query"]
            .as_str()
            .map(str::trim)
            .filter(|q| !q.is_empty() && q.len() <= 1024)
            .ok_or("Enter a word or short phrase to find.")?;
        let mut matches = Vec::new();
        for page in 0..self.source.page_count() {
            if !text::search(&self.lines(page)?, query, false).is_empty() {
                matches.push(page);
            }
        }
        budget::checkpoint()?;
        Ok(json!({"matches": matches}))
    }

    fn document(&self) -> Result<Document, String> {
        let bytes = &self.versions.current().bytes;
        budget::reserve(bytes.len())?;
        let doc = load_mobile(bytes).map_err(|e| e.to_string())?;
        budget::checkpoint()?;
        Ok(doc)
    }

    pub(super) fn notes(&self) -> Reply {
        let doc = self.document()?;
        let page = self.page();
        let list = annotate::list(&doc, self.geometry(page)?, page);
        let mut notes = Vec::new();
        let mut size = 0;
        for note in list {
            budget::checkpoint()?;
            size += note.text.len() + note.kind.len();
            if size > MAX_TEXT || notes.len() >= 2048 {
                return Err("Too many notes to list here.".into());
            }
            notes.push(json!({"kind": note.kind, "text": note.text}));
        }
        Ok(json!({"notes": notes}))
    }

    pub(super) fn fields(&self) -> Result<Vec<Field>, String> {
        let doc = self.document()?;
        Ok(forms::list(&doc, self.geometry(self.page())?, self.page()))
    }

    pub(super) fn forms(&self) -> Reply {
        let mut fields = Vec::new();
        let mut size = 0;
        for field in self.fields()? {
            budget::checkpoint()?;
            size += field.name.len() + field.value.len();
            if let Kind::Choice(labels) = &field.kind {
                size += labels.iter().map(|s| s.len() + 16).sum::<usize>();
            }
            if size > MAX_TEXT || fields.len() >= 2048 {
                return Err("This form is too large to fill on mobile.".into());
            }
            fields.push(describe(&field));
        }
        Ok(json!({"fields": fields}))
    }
}

pub(super) fn field_id(field: &Field) -> String {
    format!("{}-{}", field.id.0, field.id.1)
}

fn describe(field: &Field) -> Value {
    let kind = match field.kind {
        Kind::Text => "text",
        Kind::CheckBox => "checkbox",
        Kind::Radio => "radio",
        Kind::Choice(_) => "choice",
    };
    let choices: Vec<Value> = field
        .choice_rows()
        .into_iter()
        .map(|(index, label)| json!({"index": index, "label": label}))
        .collect();
    json!({
        "id": field_id(field),
        "label": field.name,
        "value": field.value,
        "kind": kind,
        "choices": choices,
        "selected": field.selected,
    })
}

fn encoded_page(image: Image, g: PageGeometry) -> Reply {
    if image.width == 0 || image.height == 0 {
        return Err("This page is too narrow to display.".into());
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &image.rgba,
            image.width as u32,
            image.height as u32,
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    budget::reserve(png.len().saturating_mul(5))?;
    let mut url = String::from("data:image/png;base64,");
    BASE64_STANDARD.encode_string(&png, &mut url);
    budget::checkpoint()?;
    let mut result = json!({
        "width": g.width, "height": g.height,
        "pixelWidth": image.width, "pixelHeight": image.height,
    });
    result["image"] = Value::String(url);
    Ok(result)
}
