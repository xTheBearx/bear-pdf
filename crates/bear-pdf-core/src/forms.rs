//! Lists the fields of a form and fills them in.

use std::collections::HashMap;

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::appearance;
use crate::geometry::{PageGeometry, Rect};
use crate::lettering;
use crate::pdf::{annotations, array_at, dict_at, resolve};
use crate::{Error, Result};

const RADIO: i64 = 1 << 15;
const PUSH_BUTTON: i64 = 1 << 16;
const READ_ONLY: i64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    CheckBox,
    Radio,
    /// The display labels of a list to choose from.
    Choice(Vec<String>),
}

/// One box of a form on a page.
#[derive(Debug, Clone)]
pub struct Field {
    /// The object of the box, which [`set`] takes.
    pub id: ObjectId,
    pub name: String,
    pub kind: Kind,
    /// The text or selected label, or "on" or "" for a box that is ticked or not.
    pub value: String,
    /// Original PDF option indices in menu order, skipping unreadable entries.
    pub choice_indices: Vec<i64>,
    /// The selected PDF option, even when its label occurs more than once.
    pub selected: Option<i64>,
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

pub(crate) fn is_widget(dict: &Dictionary) -> bool {
    dict.get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|kind| kind == b"Widget")
}

/// A field's type may be kept on its parent instead of its widget.
pub(crate) fn field_type<'a>(doc: &'a Document, dict: &'a Dictionary) -> &'a [u8] {
    up(doc, dict, b"FT")
        .and_then(|o| o.as_name().ok())
        .unwrap_or_default()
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

struct Choice {
    index: i64,
    label: String,
    export: String,
}

/// A single option string serves both purposes. A pair gives the export value first.
/// Keep the original index even when some entries cannot be decoded.
fn options<'a>(doc: &'a Document, dict: &'a Dictionary) -> impl Iterator<Item = Choice> + 'a {
    let entries = match up(doc, dict, b"Opt") {
        Some(Object::Array(list)) => list.as_slice(),
        _ => &[],
    };
    entries
        .iter()
        .enumerate()
        .filter_map(move |(index, entry)| {
            let decode = |o| lopdf::decode_text_string(resolve(doc, o)).ok();
            let (export, label) = match resolve(doc, entry) {
                Object::Array(pair) => (decode(pair.first()?)?, decode(pair.get(1)?)?),
                other => {
                    let label = decode(other)?;
                    (label.clone(), label)
                }
            };
            Some(Choice {
                index: index as i64,
                label,
                export,
            })
        })
}

fn display_value(doc: &Document, dict: &Dictionary) -> (String, Option<i64>) {
    let value = text_of(doc, dict, b"V");
    if field_type(doc, dict) != b"Ch" || up(doc, dict, b"V").is_none() {
        return (value, None);
    }
    // Several options can share an export value. The index disambiguates them.
    let index = up(doc, dict, b"I").and_then(|o| o.as_array().ok()?.first()?.as_i64().ok());
    let mut first = None;
    for choice in options(doc, dict).filter(|item| item.export == value) {
        if index.is_none() || index == Some(choice.index) {
            return (choice.label, Some(choice.index));
        }
        first.get_or_insert((choice.label, Some(choice.index)));
    }
    first.unwrap_or((value, None))
}

fn flags(doc: &Document, dict: &Dictionary) -> i64 {
    up(doc, dict, b"Ff")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0)
}

fn kind_of(doc: &Document, dict: &Dictionary) -> Option<Kind> {
    let flags = flags(doc, dict);
    if flags & READ_ONLY != 0 {
        return None;
    }
    match field_type(doc, dict) {
        b"Tx" => Some(Kind::Text),
        b"Ch" => Some(Kind::Choice(
            options(doc, dict).map(|item| item.label).collect(),
        )),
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
    if !is_widget(dict) {
        return None;
    }
    let kind = kind_of(doc, dict)?;
    let (value, selected) = match kind {
        Kind::CheckBox | Kind::Radio => {
            let on = button_state(doc, dict) != b"Off";
            (if on { "on" } else { "" }.to_string(), None)
        }
        _ => display_value(doc, dict),
    };
    let choice_indices = match kind {
        Kind::Choice(_) => options(doc, dict).map(|item| item.index).collect(),
        _ => Vec::new(),
    };
    Some(Field {
        id,
        name: text_of(doc, dict, b"T"),
        kind,
        value,
        selected,
        choice_indices,
        rect: rect_of(doc, g, dict)?,
    })
}

impl Field {
    /// Number only ambiguous labels in the menu. Keep the page label unchanged.
    pub fn choice_rows(&self) -> Vec<(i64, String)> {
        let Kind::Choice(labels) = &self.kind else {
            return Vec::new();
        };
        let mut counts = HashMap::new();
        for label in labels {
            *counts.entry(label).or_insert(0) += 1;
        }
        self.choice_indices
            .iter()
            .zip(labels)
            .map(|(&index, label)| {
                let title = if counts[label] > 1 {
                    format!("{label} (option {})", index + 1)
                } else {
                    label.clone()
                };
                (index, title)
            })
            .collect()
    }
}

/// The fields of a page that can be filled in.
pub fn list(doc: &Document, g: PageGeometry, page: usize) -> Vec<Field> {
    from_annotations(doc, g, annotations(doc, doc.page_iter().nth(page)))
}

pub(crate) fn from_annotations(doc: &Document, g: PageGeometry, entries: &[Object]) -> Vec<Field> {
    entries
        .iter()
        .filter_map(|a| field_at(doc, g, a.as_reference().ok()?))
        .collect()
}

/// Prefer the state of this box. A round button shares its value with its group.
pub(crate) fn button_state<'a>(doc: &'a Document, dict: &'a Dictionary) -> &'a [u8] {
    if let Ok(state) = dict.get(b"AS").and_then(Object::as_name) {
        return state;
    }
    let Some(Object::Name(value)) = up(doc, dict, b"V") else {
        return b"Off";
    };
    if flags(doc, dict) & RADIO != 0 && *value != on_state(doc, dict) {
        return b"Off";
    }
    value
}

/// Give a field an appearance for publishing without changing its value or selection.
pub(crate) fn draw_value(doc: &mut Document, widget: ObjectId) -> Result<()> {
    let dict = doc.get_dictionary(widget)?;
    if field_type(doc, dict) == b"Btn" {
        let flags = flags(doc, dict);
        if flags & PUSH_BUTTON == 0 && button_state(doc, dict) != b"Off" {
            let (w, h) = dimensions(doc, widget)?;
            let look = crate::fields::look(doc, w, h, flags & RADIO != 0, true);
            doc.get_dictionary_mut(widget)?
                .set("AP", dictionary! { "N" => look });
        }
    } else {
        let (value, _) = display_value(doc, dict);
        if !value.is_empty() {
            text_look(doc, widget, &value)?;
        }
    }
    Ok(())
}

fn dimensions(doc: &Document, widget: ObjectId) -> Result<(f32, f32)> {
    let values: Vec<f32> = array_at(doc, doc.get_dictionary(widget)?, b"Rect")
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    let [x0, y0, x1, y1]: [f32; 4] = values
        .try_into()
        .map_err(|_| Error::Refused("This field has no place on the page."))?;
    Ok(((x1 - x0).abs(), (y1 - y0).abs()))
}

/// Draws the text of a field inside its box.
fn text_look(doc: &mut Document, widget: ObjectId, text: &str) -> Result<()> {
    let words = lettering::words(text)?;
    let (w, h) = dimensions(doc, widget)?;
    let size = (h * 0.65).min(12.0);
    // A field with an outline of its own keeps it when filled.
    let outline = if doc.get_dictionary(widget)?.has(b"MK") {
        format!("q 1 g 0.45 G 1 w 0.5 0.5 {} {} re B Q ", w - 1.0, h - 1.0)
    } else {
        String::new()
    };
    let commands = format!(
        "{outline}/Tx BMC q 1 1 {} {} re W n BT /{} {size} Tf 0 g 2 {} Td {} Tj ET Q EMC",
        w - 2.0,
        h - 2.0,
        words.font,
        (h - size) / 2.0 + size * 0.22,
        words.hex(),
    );
    let resources = dictionary! { "Font" => lettering::fonts(doc, &commands)? };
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

fn set_text(
    doc: &mut Document,
    widget: ObjectId,
    text: &str,
    choice: Option<&Choice>,
) -> Result<()> {
    text_look(doc, widget, text)?;
    let field = owner(doc, widget)?;
    let dict = doc.get_dictionary_mut(field)?;
    if let Some(choice) = choice {
        dict.set("V", lopdf::text_string(&choice.export));
        dict.set("I", vec![choice.index.into()]);
    } else {
        dict.set("V", lopdf::text_string(text));
        dict.remove(b"I");
    }
    dict.remove(b"RV");
    Ok(())
}

/// Sets the value of the field whose box is `widget`. For tick boxes, "" means off.
/// A choice takes a display label and stores the corresponding export value.
pub fn set(doc: &mut Document, widget: ObjectId, value: &str) -> Result<()> {
    let dict = doc.get_dictionary(widget)?;
    let kind = kind_of(doc, dict).ok_or(Error::Refused("This field cannot be filled in."))?;
    match kind {
        Kind::CheckBox | Kind::Radio => set_button(doc, widget, !value.is_empty())?,
        Kind::Text => set_text(doc, widget, value, None)?,
        Kind::Choice(_) => {
            let choice = {
                let mut matches = options(doc, dict).filter(|item| item.label == value);
                let first = matches.next();
                if matches.next().is_some() {
                    return Err(Error::Refused("Choose the numbered option for this label."));
                }
                first
            };
            set_text(doc, widget, value, choice.as_ref())?;
        }
    }
    remove_scripted_form(doc)
}

/// Select a choice by its zero-based position in the original PDF option array.
pub(crate) fn select(doc: &mut Document, widget: ObjectId, index: i64) -> Result<()> {
    let dict = doc.get_dictionary(widget)?;
    if field_type(doc, dict) != b"Ch" || flags(doc, dict) & READ_ONLY != 0 {
        return Err(Error::Refused("This field cannot be filled in."));
    }
    let choice = options(doc, dict)
        .find(|item| item.index == index)
        .ok_or(Error::Refused("This option is unavailable."))?;
    set_text(doc, widget, &choice.label, Some(&choice))?;
    remove_scripted_form(doc)
}

fn remove_scripted_form(doc: &mut Document) -> Result<()> {
    // A scripted form would override what was typed.
    let catalog = doc.catalog()?;
    let mut form = dict_at(doc, catalog, b"AcroForm");
    if form.remove(b"XFA").is_some() {
        doc.catalog_mut()?.set("AcroForm", form);
    }
    Ok(())
}
