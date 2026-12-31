//! Taking hold of a mark on the page: choosing it, moving it and stretching it.

use std::sync::Arc;

use bear_pdf_core::annotate::{Annotation, Listed, Shape};
use bear_pdf_core::edit::Edit;
use bear_pdf_core::geometry::Point;
use bear_pdf_core::shape::Part;
use egui::{Color32, CursorIcon, Painter, PointerButton, Response, Stroke, StrokeKind, vec2};

use crate::app::App;
use crate::canvas::Sheet;
use crate::tools::{Grab, Picked, Tool};
use crate::{clock, redline, typing};

/// How near the pointer must come to a line or a handle, in logical pixels.
const REACH: f32 = 6.0;

/// What a mark covers. One whose drawing is not understood is taken as a picture: a box
/// that can be moved and stretched.
fn shape_of(mark: &Listed) -> Shape {
    mark.shape.clone().unwrap_or_else(|| Shape::Picture {
        area: mark.rect,
        data: Arc::default(),
    })
}

/// Whether an edit leaves every mark where it was in its page's list.
pub fn keeps_numbering(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::ChangeAnnotation { .. }
            | Edit::MoveAnnotation { .. }
            | Edit::ResizeAnnotation { .. }
            | Edit::CommentAnnotation { .. }
    )
}

/// The mark chosen, if it is still in the file.
pub fn chosen(app: &App) -> Option<&Listed> {
    let picked = app.tools.picked.as_ref()?;
    let tab = app.tab().filter(|t| t.id == picked.tab)?;
    tab.info
        .notes
        .iter()
        .find(|m| m.page == picked.page && m.index == picked.index)
}

/// Whether the pointer takes hold of marks just now.
fn takes_hold(app: &App) -> bool {
    app.tools.tool != Tool::Redact && !app.redline.calibrating
}

/// The mark under `at` and the part of it there: the chosen one first, then the topmost.
fn under(app: &App, page: usize, at: Point, reach: f32) -> Option<(Listed, Part)> {
    let part = |m: &Listed| {
        let found = shape_of(m).part_at(at, reach)?;
        // Only the chosen mark shows its handles, so only it is stretched.
        let handle = matches!(found, Part::Handle(_));
        let held = chosen(app).is_some_and(|c| c.page == m.page && c.index == m.index);
        Some((m.clone(), if handle && !held { Part::Whole } else { found }))
    };
    let tab = app.tab()?;
    let on_page = tab.info.notes.iter().filter(|m| m.page == page);
    let held = chosen(app).filter(|c| c.page == page).and_then(part);
    held.or_else(|| on_page.rev().find_map(part))
}

pub fn choose(app: &mut App, mark: &Listed) {
    let Some(tab) = app.tab() else {
        return;
    };
    let size = match mark.shape {
        Some(Shape::Text { size, .. } | Shape::Callout { size, .. }) => size,
        Some(Shape::Stamp { size, .. }) => size.unwrap_or(10.0),
        _ => 12.0,
    };
    app.tools.picked = Some(Picked {
        tab: tab.id,
        page: mark.page,
        index: mark.index,
        grab: None,
        width: mark.width,
        size,
        comment: mark.text.clone(),
    });
}

/// The mark drawn again as `shape`, still by whoever made it.
pub fn redrawn(mark: &Listed, shape: Shape, color: [u8; 3], width: f32) -> Edit {
    Edit::ChangeAnnotation {
        page: mark.page,
        index: mark.index,
        annotation: Annotation {
            shape,
            color,
            width,
            author: mark.author.clone(),
            date: clock::pdf(clock::now()),
        },
    }
}

/// What letting go of `part` of a mark does to the file.
fn dropped(app: &App, mark: &Listed, part: Part, from: Point, to: Point) -> Edit {
    let (page, index) = (mark.page, mark.index);
    let by = Point::new(to.x - from.x, to.y - from.y);
    if part == Part::Whole {
        return Edit::MoveAnnotation { page, index, by };
    }
    let new = shape_of(mark).dragged(part, from, to);
    let new = match new {
        Shape::Picture { area, .. } if mark.shape.is_none() => {
            return Edit::ResizeAnnotation { page, index, area };
        }
        // A measured line says its new length.
        Shape::Measure { from, to, .. } => {
            let label = redline::length(app, (to.x - from.x).hypot(to.y - from.y));
            Shape::Measure { from, to, label }
        }
        other => other,
    };
    redrawn(mark, new, mark.color, mark.width)
}

/// Follows a mark being dragged, and puts it where it is let go.
fn carry(app: &mut App, response: &Response, at: Option<Point>, scale: f32) {
    let Some(picked) = app.tools.picked.as_mut() else {
        return;
    };
    let Some(grab) = picked.grab.as_mut() else {
        return;
    };
    if let Some(at) = at {
        grab.to = at;
    }
    if !response.drag_stopped() {
        return;
    }
    let (part, from, to) = (grab.part, grab.from, grab.to);
    picked.grab = None;
    if (to.x - from.x).hypot(to.y - from.y) * scale < 2.0 {
        return;
    }
    if let Some(mark) = chosen(app).cloned() {
        let edit = dropped(app, &mark, part, from, to);
        app.apply(edit);
    }
}

/// A click chooses the mark there; a second one types over its words.
fn click(app: &mut App, response: &Response, found: Option<Listed>) -> bool {
    let Some(mark) = found else {
        app.tools.picked = None;
        return false;
    };
    let has_words = mark.shape.as_ref().is_some_and(|s| s.words().is_some());
    // A double click on highlighted words is for the word under it.
    if response.double_clicked() && !has_words {
        return false;
    }
    choose(app, &mark);
    if response.double_clicked() {
        typing::over(app, &mark);
    }
    true
}

/// Starts carrying the mark under the pointer, if one that moves is there.
fn take_hold(app: &mut App, page: usize, from: Point, reach: f32) -> bool {
    let found = under(app, page, from, reach);
    let Some((mark, part)) = found.filter(|(m, _)| shape_of(m).movable()) else {
        app.tools.picked = None;
        return false;
    };
    choose(app, &mark);
    if let Some(picked) = app.tools.picked.as_mut() {
        picked.grab = Some(Grab {
            part,
            from,
            to: from,
        });
    }
    true
}

/// What the mouse does with marks. Answers whether that used it up.
pub fn mouse(app: &mut App, response: &Response, sheet: Sheet) -> bool {
    // While words are being typed a click only ends the typing.
    if app.tools.typing.is_some() {
        return true;
    }
    if !takes_hold(app) {
        return false;
    }
    let reach = REACH / sheet.scale;
    let pointer = response.interact_pointer_pos().map(|p| sheet.on_page(p));
    if app.tools.picked.as_ref().is_some_and(|p| p.grab.is_some()) {
        carry(app, response, pointer, sheet.scale);
        return true;
    }
    if response.drag_started_by(PointerButton::Primary) {
        let origin = response.ctx.input(|i| i.pointer.press_origin());
        let from = origin.map(|p| sheet.to_page(p)).or(pointer);
        return from.is_some_and(|from| take_hold(app, sheet.page, from, reach));
    }
    if response.clicked()
        && let Some(at) = pointer
    {
        let found = under(app, sheet.page, at, reach).map(|f| f.0);
        return click(app, response, found);
    }
    let over = response
        .hover_pos()
        .and_then(|p| under(app, sheet.page, sheet.to_page(p), reach));
    let Some((mark, part)) = over.filter(|_| app.tools.drag.is_none() && !response.dragged())
    else {
        return false;
    };
    if !shape_of(&mark).movable() {
        return false;
    }
    let icon = match part {
        Part::Handle(_) => CursorIcon::Crosshair,
        _ => CursorIcon::Move,
    };
    response.ctx.set_cursor_icon(icon);
    true
}

/// The outline and handles of the chosen mark, where it is or is being dragged to.
pub fn draw(app: &App, painter: &Painter, sheet: Sheet, accent: Color32) {
    let Some(mark) = chosen(app).filter(|m| m.page == sheet.page) else {
        return;
    };
    let grab = app.tools.picked.as_ref().and_then(|p| p.grab.as_ref());
    let mut shape = shape_of(mark);
    if let Some(g) = grab {
        shape = shape.dragged(g.part, g.from, g.to);
    }
    let line = Stroke::new(1.5, accent);
    for part in shape.outline() {
        let points = part.iter().map(|&p| sheet.to_screen(p)).collect();
        painter.add(egui::Shape::line(points, line));
    }
    for handle in shape.handles() {
        let square = egui::Rect::from_center_size(sheet.to_screen(handle), vec2(8.0, 8.0));
        painter.rect(square, 0.0, Color32::WHITE, line, StrokeKind::Middle);
    }
}

/// Takes the chosen mark out of the file.
pub fn delete(app: &mut App) {
    let Some(mark) = chosen(app) else {
        return;
    };
    let (page, index) = (mark.page, mark.index);
    app.apply(Edit::RemoveAnnotation { page, index });
}
