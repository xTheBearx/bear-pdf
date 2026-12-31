//! Lists the fields of a form and fills them in.

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::appearance::{self, helvetica, hex, win_ansi};
use crate::geometry::{PageGeometry, Rect};
use crate::pdf::{array_at, dict_at, page_id, resolve};
use crate::{Error, Result};

const RADIO: i64 = 1 << 15;
const PUSH_BUTTON: i64 = 1 << 16;
const READ_ONLY: i64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    CheckBox,
    Radio,
    /// A list to choose from.
    Choice(Vec<String>),
}

/// One box of a form on a page.
#[derive(Debug, Clone)]
pub struct Field {
    /// The object of the box, which [`set`] takes.
    pub id: ObjectId,
    pub name: String,
    pub kind: Kind,
    /// The text, or "on" or "" for a box that is ticked or not.
    pub value: String,
    pub rect: Rect,
}

/// An entry of a box or of the fields above it.
fn up<'a>(doc: &'a Document, mut dict: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    for _ in 0..32 {
        if let Ok(value) = dict.get(key) {
            return Some(resolve(doc, value));
        }
        let parent = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
        dict = doc.get_dictionary(parent).ok()?;
    }
    None
}

fn text_of(doc: &Document, dict: &Dictionary, key: &[u8]) -> String {
    match up(doc, dict, key) {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Some(o) => lopdf::decode_text_string(o).unwrap_or_default(),
        None => String::new(),
    }
}

/// The name of the state in which a tick box or round button is on.
fn on_state(doc: &Document, widget: &Dictionary) -> Vec<u8> {
    let looks = dict_at(doc, &dict_at(doc, widget, b"AP"), b"N");
    looks
        .iter()
        .map(|(name, _)| name.clone())
        .find(|name| name != b"Off")
        .unwrap_or_else(|| b"Yes".to_vec())
}

fn options(doc: &Document, dict: &Dictionary) -> Vec<String> {
    let Some(Object::Array(list)) = up(doc, dict, b"Opt") else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|o| match resolve(doc, o) {
            Object::Array(pair) => pair.last(),
            other => Some(other),
        })
        .filter_map(|o| lopdf::decode_text_string(o).ok())
        .collect()
}

fn kind_of(doc: &Document, dict: &Dictionary) -> Option<Kind> {
    let flags = up(doc, dict, b"Ff")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    if flags & READ_ONLY != 0 {
        return None;
    }
    match up(doc, dict, b"FT")?.as_name().ok()? {
        b"Tx" => Some(Kind::Text),
        b"Ch" => Some(Kind::Choice(options(doc, dict))),
        b"Btn" if flags & PUSH_BUTTON != 0 => None,
        b"Btn" if flags & RADIO != 0 => Some(Kind::Radio),
        b"Btn" => Some(Kind::CheckBox),
        _ => None,
    }
}

fn rect_of(doc: &Document, g: PageGeometry, dict: &Dictionary) -> Option<Rect> {
    let values: Vec<f32> = array_at(doc, dict, b"Rect")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    Some(g.rect_to_view(values.try_into().ok()?))
}

fn field_at(doc: &Document, g: PageGeometry, id: ObjectId) -> Option<Field> {
    let dict = doc.get_dictionary(id).ok()?;
    if dict.get(b"Subtype").and_then(Object::as_name).ok()? != b"Widget" {
        return None;
    }
    let kind = kind_of(doc, dict)?;
    let value = match kind {
        Kind::CheckBox | Kind::Radio => {
            let state = dict.get(b"AS").and_then(Object::as_name).unwrap_or(b"Off");
            if state == b"Off" {
                String::new()
            } else {
                "on".to_string()
            }
        }
        _ => text_of(doc, dict, b"V"),
    };
    Some(Field {
        id,
        name: text_of(doc, dict, b"T"),
        kind,
        value,
        rect: rect_of(doc, g, dict)?,
    })
}

/// The fields of a page that can be filled in.
pub fn list(doc: &Document, g: PageGeometry, page: usize) -> Vec<Field> {
    let Ok(dict) = page_id(doc, page).and_then(|id| Ok(doc.get_dictionary(id)?)) else {
        return Vec::new();
    };
    array_at(doc, dict, b"Annots")
        .iter()
        .filter_map(|a| field_at(doc, g, a.as_reference().ok()?))
        .collect()
}

/// The words a field holds.
pub(crate) fn value(doc: &Document, widget: ObjectId) -> String {
    doc.get_dictionary(widget)
        .map(|dict| text_of(doc, dict, b"V"))
        .unwrap_or_default()
}

/// Draws the text of a field inside its box.
fn text_look(doc: &mut Document, widget: ObjectId, text: &str) -> Result<()> {
    let bytes = win_ansi(text)?;
    let values: Vec<f32> = array_at(doc, doc.get_dictionary(widget)?, b"Rect")
        .iter()
        .filter_map(|o| o.as_float().ok())
        .collect();
    let [x0, y0, x1, y1]: [f32; 4] = values
        .try_into()
        .map_err(|_| Error::Refused("This field has no place on the page."))?;
    let (w, h) = ((x1 - x0).abs(), (y1 - y0).abs());
    let size = (h * 0.65).min(12.0);
    // A field with an outline of its own keeps it when filled.
    let outline = if doc.get_dictionary(widget)?.has(b"MK") {
        format!("q 1 g 0.45 G 1 w 0.5 0.5 {} {} re B Q ", w - 1.0, h - 1.0)
    } else {
        String::new()
    };
    let commands = format!(
        "{outline}/Tx BMC q 1 1 {} {} re W n BT /Helv {size} Tf 0 g 2 {} Td {} Tj ET Q EMC",
        w - 2.0,
        h - 2.0,
        (h - size) / 2.0 + size * 0.22,
        hex(&bytes),
    );
    let font = helvetica(doc);
    let resources = dictionary! { "Font" => dictionary! { "Helv" => font } };
    let look = appearance::form(doc, [0.0, 0.0, w, h], resources, commands);
    doc.get_dictionary_mut(widget)?
        .set("AP", dictionary! { "N" => look });
    Ok(())
}

/// The field a box belongs to: the box itself, or the one above it that has the name.
fn owner(doc: &Document, widget: ObjectId) -> Result<ObjectId> {
    let dict = doc.get_dictionary(widget)?;
    match dict.get(b"Parent").and_then(Object::as_reference) {
        Ok(parent) if !dict.has(b"T") => Ok(parent),
        _ => Ok(widget),
    }
}

fn set_button(doc: &mut Document, widget: ObjectId, on: bool) -> Result<()> {
    let field = owner(doc, widget)?;
    let state = on_state(doc, doc.get_dictionary(widget)?);
    let value = if on { state.clone() } else { b"Off".to_vec() };
    doc.get_dictionary_mut(field)?
        .set("V", Object::Name(value.clone()));
    // The other round buttons of the group go off.
    let kids: Vec<ObjectId> = array_at(doc, doc.get_dictionary(field)?, b"Kids")
        .iter()
        .filter_map(|k| k.as_reference().ok())
        .collect();
    for kid in kids.into_iter().filter(|&k| k != widget) {
        let same = on_state(doc, doc.get_dictionary(kid)?) == state;
        let look = if on && same {
            state.clone()
        } else {
            b"Off".to_vec()
        };
        doc.get_dictionary_mut(kid)?.set("AS", Object::Name(look));
    }
    doc.get_dictionary_mut(widget)?
        .set("AS", Object::Name(value));
    Ok(())
}

/// Sets the value of the field whose box is `widget`. For tick boxes, "" means off.
pub fn set(doc: &mut Document, widget: ObjectId, value: &str) -> Result<()> {
    let kind = kind_of(doc, doc.get_dictionary(widget)?)
        .ok_or(Error::Refused("This field cannot be filled in."))?;
    match kind {
        Kind::CheckBox | Kind::Radio => set_button(doc, widget, !value.is_empty())?,
        Kind::Text | Kind::Choice(_) => {
            text_look(doc, widget, value)?;
            let field = owner(doc, widget)?;
            let dict = doc.get_dictionary_mut(field)?;
            dict.set("V", lopdf::text_string(value));
            dict.remove(b"RV");
        }
    }
    // A scripted form would override what was typed.
    let catalog = doc.catalog()?;
    let mut form = dict_at(doc, catalog, b"AcroForm");
    if form.remove(b"XFA").is_some() {
        doc.catalog_mut()?.set("AcroForm", form);
    }
    Ok(())
}
