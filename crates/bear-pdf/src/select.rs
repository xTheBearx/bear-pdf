//! Selecting text by dragging over it, for copying, highlighting and striking out.

use bear_pdf_core::annotate::Shape;
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::text::{self, Selected};
use egui::{PointerButton, Pos2, Response, Ui, vec2};

use crate::app::App;
use crate::canvas::{HIGHLIGHT, Sheet};
use crate::command::Command;
use crate::menu::entry;
use crate::redline::mark;
use crate::tools::{Selection, Tool};

pub fn handles(tool: Tool) -> bool {
    matches!(tool, Tool::Select | Tool::Highlight | Tool::Strike)
}

fn show(app: &mut App, page: usize, found: Selected) {
    app.tools.selection = (!found.boxes.is_empty()).then(|| Selection {
        boxes: found.boxes.into_iter().map(|r| (page, r)).collect(),
        text: found.text,
    });
}

/// A right click on selected words offers to copy them.
pub fn menu(app: &mut App, response: &Response, sheet: Sheet) {
    if response.secondary_clicked() {
        let at = response.interact_pointer_pos().map(|p| sheet.to_page(p));
        let on = at.is_some_and(|at| {
            app.tools.selection.as_ref().is_some_and(|s| {
                s.boxes.iter().any(|(page, r)| {
                    *page == sheet.page
                        && (r.x0..=r.x1).contains(&at.x)
                        && (r.y0..=r.y1).contains(&at.y)
                })
            })
        });
        app.tools.copy_menu = on.then_some(sheet.page);
    }
    if app.tools.copy_menu == Some(sheet.page) && app.tools.selection.is_some() {
        response.context_menu(|ui| entry(app, ui, Command::Copy));
    }
}

/// A press starts a selection; clicks take a word or a line.
pub fn mouse(app: &mut App, response: &Response, sheet: Sheet) {
    if response.hovered() {
        response.ctx.set_cursor_icon(egui::CursorIcon::Text);
    }
    // A field typed in before, such as Find, gives up the keyboard, so that the copy key
    // acts on what is selected here.
    if response.clicked() || response.drag_started_by(PointerButton::Primary) {
        response
            .ctx
            .memory_mut(|m| m.focused().inspect(|&id| m.surrender_focus(id)));
    }
    let Some(tab) = app.tab() else {
        return;
    };
    let lines = tab.info.lines(sheet.page);
    let at = response.interact_pointer_pos().map(|p| sheet.to_page(p));
    if let Some(at) = at
        && app.tools.tool == Tool::Select
        && response.clicked()
    {
        let found = if response.triple_clicked() {
            text::line_at(&lines, at)
        } else if response.double_clicked() && text::on_text(&lines, at) {
            text::word_at(&lines, at)
        } else {
            Selected::default()
        };
        show(app, sheet.page, found);
    }
    if response.drag_started_by(PointerButton::Primary) {
        // Start where the button went down, not where the drag was noticed.
        let origin = response.ctx.input(|i| i.pointer.press_origin());
        app.tools.anchor = origin.map(|p| (sheet.page, sheet.to_page(p)));
        app.tools.selection = None;
    }
}

/// The page under the pointer, or the nearest page across a gap.
fn under(sheets: &[Sheet], at: Pos2) -> Option<Sheet> {
    let away = |s: &Sheet| s.rect.distance_sq_to_pos(at);
    let nearest = sheets.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
    nearest.copied()
}

/// The words from `from` on one page to `to` on the same or another.
fn across(app: &App, from: (usize, Point), to: (usize, Point)) -> Option<Selection> {
    let tab = app.tab()?;
    let (start, end) = if from.0 <= to.0 {
        (from, to)
    } else {
        (to, from)
    };
    let mut boxes = Vec::new();
    let mut words = Vec::new();
    for page in start.0..=end.0 {
        // Between two pages, a page is taken from its first letter to its last.
        let lines = tab.info.lines(page);
        let first = lines.first().map(|l| l.rect());
        let last = lines.last().map(|l| l.rect());
        let a = match first {
            Some(r) if page != start.0 => Point::new(r.x0, r.y0),
            _ => start.1,
        };
        let b = match last {
            Some(r) if page != end.0 => Point::new(r.x1 + 1.0, r.y1),
            _ => end.1,
        };
        let found = text::span(&lines, a, b);
        boxes.extend(found.boxes.into_iter().map(|r| (page, r)));
        words.extend((!found.text.is_empty()).then_some(found.text));
    }
    (!boxes.is_empty()).then(|| Selection {
        boxes,
        text: words.join("\n"),
    })
}

/// Marks what was dragged over. Where there is no text, as on a drawing, the area itself.
fn finish(app: &mut App, page: usize, from: Point, to: Point) {
    let area = Rect::from_corners(from, to);
    if app.tools.tool == Tool::Select || (area.width() < 3.0 && area.height() < 3.0) {
        return;
    }
    let Some(tab) = app.tab() else {
        return;
    };
    let lines = tab.info.lines(page);
    let mut boxes = if text::on_text(&lines, from) {
        text::span(&lines, from, to).boxes
    } else {
        text::boxes_within(&lines, area)
    };
    if boxes.is_empty() {
        boxes.push(area);
    }
    app.tools.selection = None;
    if app.tools.tool == Tool::Highlight {
        mark(app, page, Shape::Highlight(boxes), HIGHLIGHT);
    } else {
        mark(app, page, Shape::StrikeOut(boxes), app.tools.color);
    }
}

/// Keeps the selection up with the pointer while the button is held, over any page, and
/// scrolls when the pointer is dragged past the top or bottom.
pub fn follow(app: &mut App, ui: &Ui, sheets: &[Sheet]) {
    let Some((page, from)) = app.tools.anchor else {
        return;
    };
    let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    let Some((at, sheet)) = at.and_then(|at| Some((at, under(sheets, at)?))) else {
        app.tools.anchor = None;
        return;
    };
    // Highlighting and striking out stay on the page they began on.
    let selecting = app.tools.tool == Tool::Select;
    let sheet = match sheets.iter().find(|s| s.page == page) {
        Some(own) if !selecting => *own,
        _ => sheet,
    };
    let head = (sheet.page, sheet.to_page(at));
    app.tools.selection = across(app, (page, from), head);
    if !down {
        app.tools.anchor = None;
        finish(app, page, from, head.1);
        return;
    }
    let view = ui.clip_rect();
    let past = (view.top() - at.y).max(0.0) - (at.y - view.bottom()).max(0.0);
    if past != 0.0 {
        let scrolled = vec2(0.0, past * 0.3);
        ui.scroll_with_delta_animation(scrolled, egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }
}

#[test]
fn review_two_pages_drag_ends_on_the_right_page() {
    let make = |page, x| Sheet {
        page,
        rect: egui::Rect::from_min_size(egui::pos2(x, 0.), egui::vec2(100., 200.)),
        scale: 1.,
        turn: 0,
    };
    let sheets = [make(0, 0.), make(1, 116.)];
    let pointer = egui::pos2(170., 80.);
    assert!(sheets[1].rect.contains(pointer));
    assert_eq!(under(&sheets, pointer).unwrap().page, 1);
    assert_eq!(under(&sheets, egui::pos2(112., 80.)).unwrap().page, 1);
    assert_eq!(under(&sheets, egui::pos2(104., 80.)).unwrap().page, 0);
    assert_eq!(under(&sheets, egui::pos2(170., 225.)).unwrap().page, 1);
}
