//! The panel for a chosen mark: what about it is not changed by dragging or typing.

use bear_pdf_core::annotate::{Listed, Shape};
use bear_pdf_core::edit::Edit;
use egui::{DragValue, Response, TextEdit, Ui};

use crate::app::App;
use crate::props::colors;
use crate::theme::Palette;
use crate::widgets::{Look, bar_button, heading};
use crate::{pick, typing};

/// A number is written when the hand lets go of it, not at every step on the way.
fn settled(response: &Response) -> bool {
    response.drag_stopped() || response.lost_focus()
}

fn colour_row(app: &mut App, ui: &mut Ui, mark: &Listed, shape: &Shape) {
    let kept = app.tools.color;
    app.tools.color = mark.color;
    colors(app, ui);
    let chosen = std::mem::replace(&mut app.tools.color, kept);
    if chosen != mark.color {
        app.apply(pick::redrawn(mark, shape.clone(), chosen, mark.width));
    }
}

fn width_row(app: &mut App, ui: &mut Ui, mark: &Listed, shape: &Shape) {
    let Some(picked) = app.tools.picked.as_mut() else {
        return;
    };
    let width = ui
        .horizontal(|ui| {
            ui.label("Line width");
            let value = DragValue::new(&mut picked.width).range(0.5..=20.0);
            ui.add(value.speed(0.1).suffix(" pt"))
        })
        .inner;
    let new = picked.width;
    if settled(&width) && (new - mark.width).abs() > 0.05 {
        app.apply(pick::redrawn(mark, shape.clone(), mark.color, new));
    }
}

fn size_row(app: &mut App, ui: &mut Ui, mark: &Listed, shape: &Shape) {
    let Some(picked) = app.tools.picked.as_mut() else {
        return;
    };
    let size = ui
        .horizontal(|ui| {
            ui.label("Text size");
            let value = DragValue::new(&mut picked.size).range(4.0..=96.0);
            ui.add(value.suffix(" pt"))
        })
        .inner;
    if !settled(&size) {
        return;
    }
    let new = picked.size;
    let mut resized = shape.clone();
    let old = match &mut resized {
        Shape::Text { size, .. } | Shape::Callout { size, .. } => std::mem::replace(size, new),
        Shape::Stamp { size, .. } => size.replace(new).unwrap_or(0.0),
        _ => return,
    };
    if (old - new).abs() > 0.05 {
        app.apply(pick::redrawn(mark, resized, mark.color, mark.width));
    }
}

/// The comment of a mark that writes no words of its own on the page.
fn comment_box(app: &mut App, ui: &mut Ui, mark: &Listed) {
    let Some(picked) = app.tools.picked.as_mut() else {
        return;
    };
    ui.label("Comment (kept with the mark, not shown on the page)");
    let field = TextEdit::multiline(&mut picked.comment).desired_width(f32::INFINITY);
    let left = ui.add(field).lost_focus();
    if left && picked.comment != mark.text {
        let (page, index, text) = (mark.page, mark.index, picked.comment.clone());
        app.apply(Edit::CommentAnnotation { page, index, text });
    }
}

fn shape_rows(app: &mut App, ui: &mut Ui, mark: &Listed, shape: &Shape) {
    let words = shape.words().is_some();
    if !matches!(shape, Shape::Picture { .. } | Shape::Note { .. }) {
        colour_row(app, ui, mark, shape);
    }
    if matches!(
        shape,
        Shape::Ink(_)
            | Shape::Rectangle(_)
            | Shape::Ellipse(_)
            | Shape::Arrow { .. }
            | Shape::Cloud(_)
            | Shape::Callout { .. }
            | Shape::Measure { .. }
    ) {
        width_row(app, ui, mark, shape);
    }
    if matches!(
        shape,
        Shape::Text { .. } | Shape::Callout { .. } | Shape::Stamp { .. }
    ) {
        size_row(app, ui, mark, shape);
    }
    if words && bar_button(ui, &app.theme, "Edit words", Look::Plain, true).clicked() {
        typing::over(app, mark);
    }
}

pub fn show(app: &mut App, ui: &mut Ui, p: &Palette, mark: &Listed) {
    heading(ui, p, &mark.kind);
    let who = [mark.author.as_str(), mark.date.as_str()];
    let who: Vec<&str> = who.into_iter().filter(|s| !s.is_empty()).collect();
    ui.weak(format!("Page {} {}", mark.page + 1, who.join(" · ")));
    if let Some(shape) = &mark.shape {
        shape_rows(app, ui, mark, shape);
    }
    if mark.shape.as_ref().is_none_or(|s| s.words().is_none()) {
        comment_box(app, ui, mark);
    }
    ui.add_space(12.0);
    if bar_button(ui, &app.theme, "Delete", Look::Plain, true).clicked() {
        pick::delete(app);
    }
    ui.weak(
        "Drag the mark to move it, or its squares to reshape it. \
         Double-click its words to type over them.",
    );
}
