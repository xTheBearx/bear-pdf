//! The redline tools: who is marking up, stamps, revisions and measuring.

use bear_pdf_core::annotate::{Annotation, Shape};
use bear_pdf_core::edit::Edit;
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::revisions::Row;
use bear_pdf_core::text;
use egui::{Ui, vec2};

use crate::app::App;
use crate::clock;
use crate::jobs::Pick;
use crate::panels;
use crate::theme::Palette;
use crate::tools::{Draft, Tool};
use crate::widgets::{Look, bar_button, heading, option_group};

pub const RED: [u8; 3] = [217, 48, 37];
pub const GREEN: [u8; 3] = [30, 126, 52];
pub const BLUE: [u8; 3] = [26, 99, 184];
/// What each colour of a redline usually means.
const MEANINGS: [([u8; 3], &str); 3] = [(RED, "Change"), (GREEN, "Delete"), (BLUE, "Comment")];

/// The statuses a stamp can give; the first only says who signed.
const STATUSES: [&str; 7] = [
    "Signed",
    "Approved",
    "Approved as noted",
    "Revise and resubmit",
    "Rejected",
    "For information",
    "As built",
];

/// The lettering sizes offered for stamps and signatures, in points.
const SIZES: [(f32, &str); 4] = [
    (7.0, "Small"),
    (10.0, "Medium"),
    (14.0, "Large"),
    (24.0, "Extra large"),
];
const USUAL_SIZE: f32 = SIZES[1].0;

/// Who the markups and stamps are by. Kept between runs.
#[derive(Default)]
pub struct Signer {
    pub name: String,
    pub role: String,
}

impl Signer {
    pub fn initials(&self) -> String {
        let firsts = self
            .name
            .split_whitespace()
            .filter_map(|w| w.chars().next());
        firsts.flat_map(char::to_uppercase).collect()
    }

    /// The name with the role after it, as stamps write them.
    fn line(&self) -> String {
        match self.role.trim() {
            "" => self.name.trim().to_string(),
            role => format!("{}, {role}", self.name.trim()),
        }
    }
}

pub struct Redline {
    pub status: &'static str,
    pub comment: String,
    pub with_picture: bool,
    /// The lettering size chosen; nothing matches the file.
    pub size: Option<f32>,
    pub revision: String,
    pub description: String,
    /// A length known from the drawing, its unit, and whether it is being traced.
    pub known: f32,
    pub unit: String,
    pub calibrating: bool,
    pub filter: String,
}

impl Default for Redline {
    fn default() -> Self {
        Self {
            status: STATUSES[0],
            comment: String::new(),
            with_picture: true,
            size: None,
            revision: "A".to_string(),
            description: String::new(),
            known: 1.0,
            unit: "m".to_string(),
            calibrating: false,
            filter: String::new(),
        }
    }
}

/// Puts a mark on a page under the person's name and the time.
pub fn mark(app: &mut App, page: usize, shape: Shape, color: [u8; 3]) {
    let annotation = Annotation {
        shape,
        color,
        width: app.tools.width,
        author: app.signer.name.trim().to_string(),
        date: clock::pdf(clock::now()),
    };
    app.apply(Edit::Annotate { page, annotation });
}

/// The lettering size a clicked stamp or signature gets.
pub fn size_of_click(app: &App) -> f32 {
    let in_file = app.tab().and_then(|t| t.info.stamp_size);
    app.redline.size.or(in_file).unwrap_or(USUAL_SIZE)
}

fn size_name(size: f32) -> String {
    match SIZES.iter().find(|s| (s.0 - size).abs() < 0.05) {
        Some((_, name)) => format!("{name} ({size} pt)"),
        None => format!("{size:.1} pt"),
    }
}

/// The choice of size, shared by stamps and certificate signatures.
pub fn size_choice(app: &mut App, ui: &mut Ui) {
    let matched = match app.tab().and_then(|t| t.info.stamp_size) {
        Some(size) => format!("Match this file: {}", size_name(size)),
        None => format!("Match this file: {}", size_name(USUAL_SIZE)),
    };
    ui.label("Size when clicked");
    egui::ComboBox::from_id_salt("stamp-size")
        .selected_text(app.redline.size.map_or_else(|| matched.clone(), size_name))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut app.redline.size, None, matched);
            for (size, _) in SIZES {
                ui.selectable_value(&mut app.redline.size, Some(size), size_name(size));
            }
        });
}

/// Stamps into `area`: at a set lettering size from its corner, or filling it.
fn stamp(app: &mut App, page: usize, area: Rect, size: Option<f32>) {
    if app.signer.name.trim().is_empty() {
        app.message = "× Type your name at the right first".to_string();
        return;
    }
    let mut lines = vec![app.signer.line(), clock::shown(clock::now())];
    if !app.redline.comment.trim().is_empty() {
        lines.push(app.redline.comment.trim().to_string());
    }
    let picture = app
        .redline
        .with_picture
        .then(|| app.tools.signature.clone());
    let shape = Shape::Stamp {
        area,
        title: app.redline.status.to_uppercase(),
        lines,
        picture: picture.flatten(),
        size,
    };
    mark(app, page, shape, app.tools.color);
}

fn strike(app: &mut App, page: usize, area: Rect) {
    let Some(tab) = app.tab() else {
        return;
    };
    let mut boxes = text::boxes_within(&tab.info.lines(page), area);
    if boxes.is_empty() {
        // A drawing or scan has no words: strike through the area itself.
        boxes.push(area);
    }
    mark(app, page, Shape::StrikeOut(boxes), app.tools.color);
}

/// How long `points` on the page is in the drawing, in words.
fn length(app: &App, points: f32) -> String {
    match app.tab().and_then(|t| t.scale.as_ref()) {
        Some((per_unit, unit)) => format!("{:.2} {unit}", points / per_unit),
        None => format!("{:.1} mm on paper", points * 25.4 / 72.0),
    }
}

fn measure(app: &mut App, page: usize, from: Point, to: Point) {
    let points = (to.x - from.x).hypot(to.y - from.y);
    if app.redline.calibrating {
        app.redline.calibrating = false;
        let (known, unit) = (app.redline.known, app.redline.unit.trim().to_string());
        if let Some(tab) = app.tab_mut() {
            tab.scale = Some((points / known, unit));
            app.message = "✓ Scale set".to_string();
        }
        return;
    }
    let label = length(app, points);
    mark(
        app,
        page,
        Shape::Measure { from, to, label },
        app.tools.color,
    );
}

fn revision_row(app: &mut App, page: usize, at: Point) {
    let row = Row {
        revision: app.redline.revision.trim().to_string(),
        date: clock::day(clock::now()),
        by: app.signer.initials(),
        description: app.redline.description.trim().to_string(),
    };
    app.apply(Edit::AddRevision { page, at, row });
}

/// What a click does with a redline tool.
pub fn click(app: &mut App, page: usize, at: Point) {
    match app.tools.tool {
        Tool::Comment => {
            app.tools.draft = Some(Draft {
                page,
                at,
                tip: None,
                text: String::new(),
            });
        }
        Tool::Stamp => {
            let size = size_of_click(app);
            stamp(app, page, Rect::from_corners(at, at), Some(size));
        }
        Tool::Certify => {
            let size = size_of_click(app);
            panels::place_signature(app, page, Rect::from_corners(at, at), Some(size));
        }
        Tool::RevisionMark => {
            let label = app.redline.revision.trim().to_string();
            mark(app, page, Shape::Revision { at, label }, app.tools.color);
        }
        Tool::RevisionTable => revision_row(app, page, at),
        _ => {}
    }
}

/// What a drag from `first` to `last` does with a redline tool.
pub fn drag(app: &mut App, page: usize, first: Point, last: Point) {
    let area = Rect::from_corners(first, last);
    match app.tools.tool {
        Tool::Cloud => mark(app, page, Shape::Cloud(area), app.tools.color),
        Tool::Strike => strike(app, page, area),
        Tool::Stamp => stamp(app, page, area, None),
        Tool::Measure => measure(app, page, first, last),
        Tool::Callout => {
            app.tools.draft = Some(Draft {
                page,
                at: last,
                tip: Some(first),
                text: String::new(),
            });
        }
        _ => {}
    }
}

pub fn who(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Marked up by");
    ui.add(egui::TextEdit::singleline(&mut app.signer.name).hint_text("Your name"));
    ui.add(egui::TextEdit::singleline(&mut app.signer.role).hint_text("Role (optional)"));
}

fn colors(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        option_group(ui, &app.theme, &mut app.tools.color, &MEANINGS);
    });
}

/// The words of a comment or callout and the button that puts them on the page.
fn words(app: &mut App, ui: &mut Ui) {
    let Some(draft) = app.tools.draft.as_mut() else {
        return;
    };
    ui.add(egui::TextEdit::multiline(&mut draft.text).desired_width(f32::INFINITY));
    let ready = !draft.text.trim().is_empty();
    let (page, at, tip, text) = (draft.page, draft.at, draft.tip, draft.text.clone());
    if bar_button(ui, &app.theme, "Add to page", Look::Main, ready).clicked() {
        let size = app.tools.text_size;
        let shape = match tip {
            Some(tip) => Shape::Callout {
                tip,
                at,
                text,
                size,
            },
            None => Shape::Text { at, text, size },
        };
        mark(app, page, shape, app.tools.color);
    }
}

pub fn stamp_panel(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Stamp");
    egui::ComboBox::from_id_salt("status")
        .selected_text(app.redline.status)
        .show_ui(ui, |ui| {
            for status in STATUSES {
                ui.selectable_value(&mut app.redline.status, status, status);
            }
        });
    ui.add(egui::TextEdit::singleline(&mut app.redline.comment).hint_text("Comment (optional)"));
    let chosen = app.tools.signature.is_some();
    if chosen {
        ui.checkbox(&mut app.redline.with_picture, "Show signature picture");
    }
    let words = if chosen {
        "Change signature picture…"
    } else {
        "Add signature picture…"
    };
    if bar_button(ui, &app.theme, words, Look::Plain, true).clicked() {
        app.jobs.pick(Pick::Signature);
    }
    size_choice(app, ui);
    colors(app, ui);
    ui.label(Tool::Stamp.hint());
    ui.weak("A stamp says who signed but proves nothing. Stamp before signing with a certificate.");
}

fn revision_panel(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Revision");
    ui.horizontal(|ui| {
        ui.label("Number or letter");
        let field = egui::TextEdit::singleline(&mut app.redline.revision);
        ui.add(field.desired_width(48.0));
    });
    if app.tools.tool == Tool::RevisionTable {
        let field = egui::TextEdit::multiline(&mut app.redline.description);
        ui.add(field.hint_text("What changed").desired_width(f32::INFINITY));
    }
    ui.label(app.tools.tool.hint());
}

fn measure_panel(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Scale");
    match app.tab().and_then(|t| t.scale.as_ref()) {
        Some((per_unit, unit)) => ui.label(format!("1 {unit} is {per_unit:.2} pt on the page")),
        None => ui.label("No scale set: lengths are on paper."),
    };
    ui.horizontal(|ui| {
        let known = egui::DragValue::new(&mut app.redline.known).range(0.001..=1_000_000.0);
        ui.add_sized(vec2(70.0, 20.0), known);
        let unit = egui::TextEdit::singleline(&mut app.redline.unit);
        ui.add(unit.desired_width(48.0));
    });
    let look = if app.redline.calibrating {
        Look::On
    } else {
        Look::Plain
    };
    if bar_button(ui, &app.theme, "Trace this length", look, true).clicked() {
        app.redline.calibrating = !app.redline.calibrating;
    }
    ui.label(if app.redline.calibrating {
        "Drag along the length you typed."
    } else {
        Tool::Measure.hint()
    });
}

/// The panel at the right in the Redline view.
pub fn panel(app: &mut App, ui: &mut Ui, p: &Palette) {
    who(app, ui, p);
    ui.add_space(12.0);
    match app.tools.tool {
        Tool::Stamp => stamp_panel(app, ui, p),
        Tool::RevisionMark | Tool::RevisionTable => {
            revision_panel(app, ui, p);
            colors(app, ui);
        }
        tool => {
            if tool == Tool::Measure {
                measure_panel(app, ui, p);
            } else {
                heading(ui, p, tool.words());
                ui.label(tool.hint());
            }
            colors(app, ui);
            if matches!(tool, Tool::Comment | Tool::Callout) {
                ui.horizontal(|ui| {
                    ui.label("Size");
                    let size = egui::DragValue::new(&mut app.tools.text_size).range(4.0..=96.0);
                    ui.add(size.suffix(" pt"));
                });
                words(app, ui);
            }
        }
    }
}
