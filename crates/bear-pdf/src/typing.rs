//! Words typed straight on the page, for new marks and marks already there.

use bear_pdf_core::annotate::{Annotation, Listed, Shape};
use bear_pdf_core::edit::Edit;
use bear_pdf_core::win_ansi;
use egui::{Color32, FontId, Frame, Key, Stroke, StrokeKind, TextEdit, Ui, vec2};

use crate::app::App;
use crate::canvas::Sheet;
use crate::tools::Typing;
use crate::{clock, pick};

/// Starts typing the words of a new mark.
pub fn start(app: &mut App, page: usize, shape: Shape, color: [u8; 3]) {
    let Some(tab) = app.tab().map(|t| t.id) else {
        return;
    };
    app.tools.picked = None;
    app.tools.typing = Some(Typing {
        tab,
        page,
        over: None,
        shape,
        color,
        text: String::new(),
        fresh: true,
    });
}

/// Starts typing over the words of a mark in the file.
pub fn over(app: &mut App, mark: &Listed) {
    let (Some(tab), Some(shape)) = (app.tab(), mark.shape.clone()) else {
        return;
    };
    let Some(text) = shape.words() else {
        return;
    };
    app.tools.typing = Some(Typing {
        tab: tab.id,
        page: mark.page,
        over: Some(mark.index),
        shape,
        color: mark.color,
        text,
        fresh: true,
    });
}

/// Writes the words being typed, before the page leaves the screen. Answers whether
/// none are left to write.
pub fn commit(app: &mut App) -> bool {
    let Some(typed) = app.tools.typing.take() else {
        return true;
    };
    if let Some(index) = app.tabs.iter().position(|t| t.id == typed.tab) {
        app.active = index;
        finish(app, typed);
    }
    app.tools.typing.is_none()
}

/// The file change that the typed words ask for, if any.
fn change(app: &App, typed: &Typing) -> Option<Edit> {
    if typed.text.trim().is_empty() {
        return None;
    }
    let shape = typed.shape.with_words(&typed.text);
    let page = typed.page;
    let Some(index) = typed.over else {
        let annotation = Annotation {
            shape,
            color: typed.color,
            width: app.tools.width,
            author: app.signer.name.trim().to_string(),
            date: clock::pdf(clock::now()),
        };
        return Some(Edit::Annotate { page, annotation });
    };
    let mut marks = app.tab()?.info.notes.iter();
    let mark = marks.find(|m| m.page == page && m.index == index)?;
    let same = typed.shape.words().as_deref() == Some(typed.text.as_str());
    (!same).then(|| pick::redrawn(mark, shape, mark.color, mark.width))
}

/// Puts the typed words into the file. If they cannot go in yet, they stay to be typed on.
fn finish(app: &mut App, typed: Typing) {
    let written = !matches!(typed.shape, Shape::Note { .. });
    let unwritable = written && typed.text.lines().any(|l| win_ansi(l).is_err());
    if unwritable || !app.can_change() {
        app.message = if unwritable {
            "× The page's font lacks some of these letters".to_string()
        } else {
            "◐ Still working on the last change".to_string()
        };
        app.tools.typing = Some(Typing {
            fresh: true,
            ..typed
        });
        return;
    }
    if let Some(edit) = change(app, &typed) {
        app.apply(edit);
    }
}

/// Where the words go on the page, with the leader of a callout drawn to them.
fn place(app: &App, ui: &Ui, sheet: Sheet, typed: &Typing) -> (egui::Rect, f32) {
    let size = match typed.shape {
        Shape::Text { size, .. } | Shape::Callout { size, .. } => size,
        _ => 11.0,
    };
    // An empty box still has room to show the cursor.
    let words = match typed.text.as_str() {
        "" => "Type here",
        text => text,
    };
    let lines = typed.shape.with_words(words).outline();
    let mut corners = lines
        .first()
        .into_iter()
        .flatten()
        .map(|&p| sheet.to_screen(p));
    let first = corners.next().unwrap_or_default();
    let area = corners.fold(egui::Rect::from_min_max(first, first), |mut r, p| {
        r.extend_with(p);
        r
    });
    if let Some(leader) = lines.get(1) {
        let ends = leader.iter().map(|&p| sheet.to_screen(p)).collect();
        let [r, g, b] = typed.color;
        let width = app.tools.width * sheet.scale;
        let line = Stroke::new(width, Color32::from_rgb(r, g, b));
        ui.painter().add(egui::Shape::line(ends, line));
    }
    (area, size * sheet.scale)
}

/// The box being typed in. Clicking elsewhere keeps the words; Esc drops them.
pub fn show(app: &mut App, ui: &mut Ui, sheets: &[Sheet]) {
    let Some(mut typed) = app.tools.typing.take() else {
        return;
    };
    let here = app.tab().is_some_and(|t| t.id == typed.tab);
    let Some(&sheet) = sheets.iter().find(|s| here && s.page == typed.page) else {
        app.tools.typing = Some(typed);
        return;
    };
    let (area, size) = place(app, ui, sheet, &typed);
    let p = app.theme.palette(ui.ctx());
    // A note's words are not written on the page, so they are typed in black.
    let note = matches!(typed.shape, Shape::Note { .. });
    let [r, g, b] = if note { [0, 0, 0] } else { typed.color };
    let width = area.width().max(120.0);
    let rows = typed.text.split('\n').count();
    let field = TextEdit::multiline(&mut typed.text)
        .hint_text("Type here")
        .font(FontId::proportional(size))
        .text_color(Color32::from_rgb(r, g, b))
        .background_color(Color32::WHITE)
        .frame(
            Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(4.0 * sheet.scale),
        )
        .desired_rows(rows)
        .desired_width(width);
    let response = ui.put(
        egui::Rect::from_min_size(area.min, vec2(width, area.height())),
        field,
    );
    let outline = Stroke::new(1.5, p.accent);
    ui.painter()
        .rect_stroke(response.rect, 0.0, outline, StrokeKind::Outside);
    if std::mem::take(&mut typed.fresh) {
        response.request_focus();
        app.tools.typing = Some(typed);
        return;
    }
    let dropped = !response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape));
    let done = ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
    if dropped {
        return;
    }
    if done || !response.has_focus() {
        response.surrender_focus();
        finish(app, typed);
    } else {
        app.tools.typing = Some(typed);
    }
}
