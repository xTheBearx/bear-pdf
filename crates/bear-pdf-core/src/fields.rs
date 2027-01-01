//! Makes new form fields, and takes fields away.

use std::collections::HashSet;

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

use crate::appearance::{self, helvetica, numbers};
use crate::geometry::{PageGeometry, Rect};
use crate::pdf::{array_at, dict_at, page_id};
use crate::{Error, Result};

const RADIO: i64 = 1 << 15;
const COMBO: i64 = 1 << 17;

/// The kind of a new field.
#[derive(Debug, Clone, PartialEq)]
pub enum NewKind {
    Text,
    CheckBox,
    /// One round button of the group that bears the field's name, with the value it gives.
    Radio(String),
    Choice(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct NewField {
    pub name: String,
    pub kind: NewKind,
}

fn top_fields(doc: &Document) -> Vec<Object> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let form = dict_at(doc, catalog, b"AcroForm");
    array_at(doc, &form, b"Fields")
}

fn named(doc: &Document, name: &str) -> Option<ObjectId> {
    top_fields(doc)
        .iter()
        .filter_map(|f| f.as_reference().ok())
        .find(|&id| {
            let title = doc.get_dictionary(id).ok().and_then(|d| d.get(b"T").ok());
            title
                .and_then(|t| lopdf::decode_text_string(t).ok())
                .as_deref()
                == Some(name)
        })
}

/// Writes the form's entry with `fields`, keeping its other settings.
fn set_fields(doc: &mut Document, fields: Vec<Object>) -> Result<()> {
    let mut form = dict_at(doc, doc.catalog()?, b"AcroForm");
    form.set("Fields", fields);
    if !form.has(b"DA") {
        form.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
    }
    let mut resources = dict_at(doc, &form, b"DR");
    let mut fonts = dict_at(doc, &resources, b"Font");
    if !fonts.has(b"Helv") {
        fonts.set("Helv", helvetica(doc));
        resources.set("Font", fonts);
        form.set("DR", resources);
    }
    // A scripted form would not show the new field.
    form.remove(b"XFA");
    doc.catalog_mut()?.set("AcroForm", form);
    Ok(())
}

/// The drawing of a box's outline, with `mark` inside it.
pub(crate) fn look(doc: &mut Document, w: f32, h: f32, round: bool, mark: bool) -> ObjectId {
    let mut commands = "1 g 0.45 G 1 w\n".to_string();
    let (x, y, r) = (w / 2.0, h / 2.0, w.min(h) / 2.0 - 0.5);
    commands += &if round {
        format!("{} B\n", circle(x, y, r))
    } else {
        format!("0.5 0.5 {} {} re B\n", w - 1.0, h - 1.0)
    };
    if mark && round {
        commands += &format!("0 g {} f\n", circle(x, y, r * 0.5));
    } else if mark {
        commands += &format!(
            "0 G {} w {} {} m {} {} l {} {} l S\n",
            r * 0.3,
            x - r * 0.6,
            y,
            x - r * 0.15,
            y - r * 0.5,
            x + r * 0.65,
            y + r * 0.55,
        );
    }
    appearance::form(doc, [0.0, 0.0, w, h], Dictionary::new(), commands)
}

fn circle(x: f32, y: f32, r: f32) -> String {
    let k = r * 0.5523;
    format!(
        "{} {y} m {} {} {} {} {x} {} c {} {} {} {} {} {y} c {} {} {} {} {x} {} c \
         {} {} {} {} {} {y} c h",
        x + r,
        x + r,
        y + k,
        x + k,
        y + r,
        y + r,
        x - k,
        y + r,
        x - r,
        y + k,
        x - r,
        x - r,
        y - k,
        x - k,
        y - r,
        y - r,
        x + k,
        y - r,
        x + r,
        y - k,
        x + r,
    )
}

/// The entries of a box that depend on its kind.
fn dress(doc: &mut Document, widget: &mut Dictionary, new: &NewField, w: f32, h: f32) {
    match &new.kind {
        NewKind::Text | NewKind::Choice(_) => {
            widget.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
            widget.set(
                "MK",
                dictionary! { "BC" => numbers(&[0.45]), "BG" => numbers(&[1.0]) },
            );
            let empty = look(doc, w, h, false, false);
            widget.set("AP", dictionary! { "N" => empty });
        }
        NewKind::CheckBox | NewKind::Radio(_) => {
            let (state, round) = match &new.kind {
                NewKind::Radio(value) => (value.clone(), true),
                _ => ("Yes".to_string(), false),
            };
            let mut states = Dictionary::new();
            states.set(state, look(doc, w, h, round, true));
            states.set("Off", look(doc, w, h, round, false));
            widget.set("AP", dictionary! { "N" => states });
            widget.set("AS", "Off");
        }
    }
    let (kind, flags) = match &new.kind {
        NewKind::Text => ("Tx", 0),
        NewKind::CheckBox => ("Btn", 0),
        NewKind::Radio(_) => ("Btn", RADIO),
        NewKind::Choice(options) => {
            let list = options
                .iter()
                .map(|o| lopdf::text_string(o))
                .collect::<Vec<_>>();
            widget.set("Opt", list);
            ("Ch", COMBO)
        }
    };
    widget.set("FT", kind);
    if flags != 0 {
        widget.set("Ff", flags);
    }
}

fn check(doc: &Document, new: &NewField) -> Result<()> {
    if new.name.trim().is_empty() || new.name.contains('.') {
        return Err(Error::Refused("Give the field a name without dots."));
    }
    match &new.kind {
        NewKind::Choice(options) if options.is_empty() => {
            Err(Error::Refused("Give the list at least one entry."))
        }
        NewKind::Radio(value) if value.trim().is_empty() || value == "Off" => {
            Err(Error::Refused("Give the button a value other than Off."))
        }
        NewKind::Radio(_) => Ok(()),
        _ if named(doc, &new.name).is_some() => {
            Err(Error::Refused("There is already a field with this name."))
        }
        _ => Ok(()),
    }
}

/// The group of round buttons with this name, made if there is none.
fn group(doc: &mut Document, name: &str) -> Result<ObjectId> {
    if let Some(id) = named(doc, name) {
        let flags = doc.get_dictionary(id)?.get(b"Ff").and_then(Object::as_i64);
        if flags.unwrap_or(0) & RADIO == 0 || !doc.get_dictionary(id)?.has(b"Kids") {
            return Err(Error::Refused(
                "This name belongs to a field of another kind.",
            ));
        }
        return Ok(id);
    }
    let id = doc.add_object(dictionary! {
        "FT" => "Btn", "Ff" => RADIO, "T" => lopdf::text_string(name),
        "V" => "Off", "Kids" => Vec::<Object>::new(),
    });
    let mut fields = top_fields(doc);
    fields.push(id.into());
    set_fields(doc, fields)?;
    Ok(id)
}

fn append(doc: &mut Document, owner: ObjectId, key: &str, value: ObjectId) -> Result<()> {
    let mut list = array_at(doc, doc.get_dictionary(owner)?, key.as_bytes());
    list.push(value.into());
    doc.get_dictionary_mut(owner)?.set(key, list);
    Ok(())
}

/// Puts a new field in `area` of a page.
pub fn add(
    doc: &mut Document,
    g: PageGeometry,
    page: usize,
    area: Rect,
    new: &NewField,
) -> Result<()> {
    check(doc, new)?;
    let page = page_id(doc, page)?;
    let rect = g.rect_to_file(area);
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    if w < 4.0 || h < 4.0 {
        return Err(Error::Refused("Drag out a larger box for the field."));
    }
    let mut widget = dictionary! {
        "Type" => "Annot", "Subtype" => "Widget", "Rect" => numbers(&rect),
        "F" => 4, "P" => page,
    };
    dress(doc, &mut widget, new, w, h);
    if let NewKind::Radio(_) = new.kind {
        let parent = group(doc, &new.name)?;
        widget.remove(b"FT");
        widget.remove(b"Ff");
        widget.set("Parent", parent);
        let id = doc.add_object(widget);
        append(doc, parent, "Kids", id)?;
        return append(doc, page, "Annots", id);
    }
    widget.set("T", lopdf::text_string(&new.name));
    let id = doc.add_object(widget);
    append(doc, page, "Annots", id)?;
    let mut fields = top_fields(doc);
    fields.push(id.into());
    set_fields(doc, fields)
}

/// Visit children before their parents. Bound the walk by the number of
/// objects even if a field points back to one of its ancestors.
fn field_order(doc: &Document, mut pending: Vec<Object>) -> Vec<ObjectId> {
    let mut visited = HashSet::new();
    let mut order = Vec::new();
    while let Some(field) = pending.pop() {
        let Ok(id) = field.as_reference() else {
            continue;
        };
        if !visited.insert(id) {
            continue;
        }
        if let Ok(dict) = doc.get_dictionary(id) {
            pending.extend(array_at(doc, dict, b"Kids"));
            order.push(id);
        }
    }
    order.reverse();
    order
}

fn trim_children(
    doc: &mut Document,
    roots: Vec<Object>,
    discarded: impl Fn(ObjectId, &Dictionary) -> bool,
) -> Result<HashSet<ObjectId>> {
    let mut gone = HashSet::new();
    for id in field_order(doc, roots) {
        let dict = doc.get_dictionary(id)?;
        let mut kids = array_at(doc, dict, b"Kids");
        let changed = trim(&mut kids, &gone);
        if discarded(id, dict) || (changed && kids.is_empty()) {
            gone.insert(id);
        } else if changed {
            doc.get_dictionary_mut(id)?.set("Kids", kids);
        }
    }
    Ok(gone)
}

/// Removes discarded boxes and the branches they leave empty.
pub(crate) fn prune(
    doc: &mut Document,
    discarded: impl Fn(ObjectId, &Dictionary) -> bool,
) -> Result<()> {
    let mut form = dict_at(doc, doc.catalog()?, b"AcroForm");
    let mut fields = array_at(doc, &form, b"Fields");
    let gone = trim_children(doc, fields.clone(), discarded)?;
    if gone.is_empty() {
        return Ok(());
    }
    trim(&mut fields, &gone);
    if fields.is_empty() {
        doc.catalog_mut()?.remove(b"AcroForm");
    } else {
        // The calculation order can keep removed values reachable.
        let mut order = array_at(doc, &form, b"CO");
        if trim(&mut order, &gone) {
            form.set("CO", order);
        }
        form.set("Fields", fields);
        form.remove(b"XFA");
        doc.catalog_mut()?.set("AcroForm", form);
    }
    Ok(())
}

fn trim(items: &mut Vec<Object>, gone: &HashSet<ObjectId>) -> bool {
    let before = items.len();
    items.retain(|item| !item.as_reference().is_ok_and(|id| gone.contains(&id)));
    items.len() != before
}

/// Takes the box `widget` off its page, and its field off the form once no box is left.
pub fn remove(doc: &mut Document, widget: ObjectId) -> Result<()> {
    doc.get_dictionary(widget)?;
    let gone = HashSet::from([widget]);
    for page in doc.get_pages().into_values() {
        let mut list = array_at(doc, doc.get_dictionary(page)?, b"Annots");
        if trim(&mut list, &gone) {
            doc.get_dictionary_mut(page)?.set("Annots", list);
        }
    }
    prune(doc, |id, _| id == widget)
}
