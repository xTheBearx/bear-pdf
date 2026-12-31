//! The pages themselves, and what the mouse does on them with the tool in hand.

use std::sync::Arc;

use bear_pdf_core::annotate::Shape;
use bear_pdf_core::compare::Kind as ChangeKind;
use bear_pdf_core::geometry::{Point, Rect};
use egui::{
    Color32, Painter, Pos2, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::App;
use crate::jobs::Pick;
use crate::links;
use crate::panels;
use crate::redline::{self, mark};
use crate::render_cache::Key;
use crate::select;
use crate::tab::{Fit, Tab};
use crate::tools::{Drag, Tool, View};
use crate::{pick, typing};

/// Logical pixels in a point of the page at 100 %.
const PIXELS_PER_POINT: f32 = 96.0 / 72.0;
pub const HIGHLIGHT: [u8; 3] = [255, 229, 102];
/// The colour a new note is given.
pub const NOTE_COLOR: [u8; 3] = [255, 236, 130];

/// Where one page lies on the screen.
#[derive(Clone, Copy)]
pub struct Sheet {
    pub page: usize,
    pub rect: egui::Rect,
    pub scale: f32,
}

impl Sheet {
    pub fn to_page(self, at: Pos2) -> Point {
        let d = (at - self.rect.min) / self.scale;
        Point::new(d.x, d.y)
    }

    /// The place on the page nearest to `at`: a mark cannot be put off the paper.
    pub fn on_page(self, at: Pos2) -> Point {
        self.to_page(at.clamp(self.rect.min, self.rect.max))
    }

    pub fn to_screen(self, p: Point) -> Pos2 {
        self.rect.min + vec2(p.x, p.y) * self.scale
    }

    fn area(self, r: Rect) -> egui::Rect {
        egui::Rect::from_min_max(
            self.to_screen(Point::new(r.x0, r.y0)),
            self.to_screen(Point::new(r.x1, r.y1)),
        )
    }
}

fn picture(app: &mut App, ui: &Ui, sheet: Sheet) {
    let Some(tab) = app.tabs.get(app.active) else {
        return;
    };
    let pixels = sheet.scale * ui.ctx().pixels_per_point();
    let key = Key {
        tab: tab.id,
        version: tab.version,
        page: sheet.page,
        scale: (pixels * 1000.0) as u32,
    };
    ui.painter().rect_filled(sheet.rect, 0.0, Color32::WHITE);
    if let Some(texture) = app.pictures.get(key, &tab.info.source) {
        let whole = egui::Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        ui.painter()
            .image(texture.id(), sheet.rect, whole, Color32::WHITE);
    }
}

/// Marks of finds, selections, redactions and the text being changed.
fn marks(app: &App, ui: &Ui, sheet: Sheet) {
    let p = app.theme.palette(ui.ctx());
    let painter = ui.painter();
    let tint = |c: Color32| c.gamma_multiply(0.35);
    for (i, (page, hit)) in app.find.hits.iter().enumerate() {
        if *page == sheet.page {
            painter.rect_filled(sheet.area(*hit), 0.0, tint(p.chosen));
            if i == app.find.current {
                let line = Stroke::new(2.0, p.chosen);
                painter.rect_stroke(sheet.area(*hit), 0.0, line, StrokeKind::Outside);
            }
        }
    }
    if let Some(selection) = &app.tools.selection {
        for &(_, r) in selection.boxes.iter().filter(|b| b.0 == sheet.page) {
            painter.rect_filled(sheet.area(r), 0.0, tint(p.accent));
        }
    }
    for (page, r) in &app.tools.redactions {
        if *page == sheet.page {
            painter.rect_filled(sheet.area(*r), 0.0, Color32::BLACK.gamma_multiply(0.6));
            let line = Stroke::new(2.0, p.fail);
            painter.rect_stroke(sheet.area(*r), 0.0, line, StrokeKind::Outside);
        }
    }
    let changed = app.tab().and_then(|t| t.changes.as_ref());
    for change in changed.into_iter().flatten() {
        if change.page == sheet.page && change.kind == ChangeKind::Added {
            for &r in &change.boxes {
                painter.rect_filled(sheet.area(r), 0.0, tint(p.warn));
            }
        }
    }
    let accent = Stroke::new(2.0, p.accent);
    if let Some(editing) = app.tools.editing.as_ref().filter(|e| e.page == sheet.page) {
        painter.rect_stroke(
            sheet.area(editing.run.rect),
            0.0,
            accent,
            StrokeKind::Outside,
        );
    }
    pick::draw(app, painter, sheet, p.accent);
    if app.view == View::Forms
        && let Some(tab) = app.tab()
    {
        for (_, field) in tab.info.fields.iter().filter(|f| f.0 == sheet.page) {
            let line = Stroke::new(1.0, p.accent);
            painter.rect_stroke(sheet.area(field.rect), 0.0, line, StrokeKind::Outside);
        }
    }
}

/// The shape being dragged out.
fn preview(app: &App, painter: &Painter, sheet: Sheet) {
    let Some(drag) = app.tools.drag.as_ref().filter(|d| d.page == sheet.page) else {
        return;
    };
    let (Some(&first), Some(&last)) = (drag.points.first(), drag.points.last()) else {
        return;
    };
    let [r, g, b] = app.tools.color;
    let stroke = Stroke::new(app.tools.width * sheet.scale, Color32::from_rgb(r, g, b));
    let area = sheet.area(Rect::from_corners(first, last));
    let thin = Stroke::new(1.0, Color32::from_gray(90));
    match app.tools.tool {
        Tool::Draw => {
            let points = drag.points.iter().map(|&p| sheet.to_screen(p)).collect();
            painter.add(egui::Shape::line(points, stroke));
        }
        Tool::Arrow => {
            painter.arrow(
                sheet.to_screen(first),
                sheet.to_screen(last) - sheet.to_screen(first),
                stroke,
            );
        }
        Tool::Ellipse => {
            painter.add(egui::Shape::ellipse_stroke(
                area.center(),
                area.size() / 2.0,
                stroke,
            ));
        }
        Tool::Rectangle => {
            painter.rect_stroke(area, 0.0, stroke, StrokeKind::Middle);
        }
        Tool::Callout | Tool::Measure => {
            painter.line_segment([sheet.to_screen(first), sheet.to_screen(last)], stroke);
        }
        _ => {
            painter.rect_stroke(area, 0.0, thin, StrokeKind::Middle);
        }
    }
}

fn click(app: &mut App, page: usize, at: Point) {
    match app.tools.tool {
        Tool::Note => {
            let shape = Shape::Note {
                at,
                text: String::new(),
            };
            typing::start(app, page, shape, NOTE_COLOR);
        }
        Tool::AddText => {
            let shape = Shape::Text {
                at,
                text: String::new(),
                size: app.tools.text_size,
            };
            typing::start(app, page, shape, app.tools.color);
        }
        Tool::EditText if app.can_change() => {
            app.tools.editing = None;
            if let Some(tab) = app.tabs.get(app.active) {
                let bytes = tab.history.current().clone();
                app.jobs
                    .find_run(tab.id, bytes, tab.info.source.clone(), (page, at));
            }
        }
        _ => redline::click(app, page, at),
    }
}

fn place_picture(app: &mut App, page: usize, area: Rect) {
    let signature = app.tools.tool == Tool::Signature;
    let held = if signature {
        &app.tools.signature
    } else {
        &app.tools.picture
    };
    match held {
        Some(data) => {
            let data: Arc<Vec<u8>> = data.clone();
            mark(app, page, Shape::Picture { area, data }, app.tools.color);
        }
        None => app.jobs.pick(if signature {
            Pick::Signature
        } else {
            Pick::Picture
        }),
    }
}

/// Acts on a drag that has been let go.
fn release(app: &mut App, drag: Drag) {
    let (Some(&first), Some(&last)) = (drag.points.first(), drag.points.last()) else {
        return;
    };
    let (page, color) = (drag.page, app.tools.color);
    let area = Rect::from_corners(first, last);
    let tiny = area.width() < 3.0 && area.height() < 3.0;
    match app.tools.tool {
        Tool::Draw if drag.points.len() > 1 => mark(app, page, Shape::Ink(drag.points), color),
        // A still hand on a stamp is a click, which has its own size.
        _ if tiny => {}
        Tool::Rectangle => mark(app, page, Shape::Rectangle(area), color),
        Tool::Ellipse => mark(app, page, Shape::Ellipse(area), color),
        Tool::Arrow => mark(
            app,
            page,
            Shape::Arrow {
                from: first,
                to: last,
            },
            color,
        ),
        Tool::Redact => app.tools.redactions.push((page, area)),
        Tool::Image | Tool::Signature => place_picture(app, page, area),
        Tool::TextField | Tool::CheckBox | Tool::RadioButton | Tool::ListField => {
            panels::place_field(app, page, area);
        }
        Tool::Certify => panels::place_signature(app, page, area, None),
        _ => redline::drag(app, page, first, last),
    }
}

fn mouse(app: &mut App, response: &Response, sheet: Sheet) {
    if app.view == View::Forms && app.tools.tool == Tool::Fill {
        return;
    }
    if pick::mouse(app, response, sheet) {
        return;
    }
    if select::handles(app.tools.tool) {
        select::mouse(app, response, sheet);
        links::mouse(app, response, sheet);
        return;
    }
    let pointer = response.interact_pointer_pos().map(|p| sheet.on_page(p));
    if response.clicked()
        && let Some(at) = pointer
    {
        click(app, sheet.page, at);
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        // Start where the button went down, not where the drag was noticed.
        let origin = response.ctx.input(|i| i.pointer.press_origin());
        let start = origin.map(|p| sheet.to_page(p)).or(pointer);
        app.tools.drag = start.map(|p| Drag {
            page: sheet.page,
            points: vec![p],
        });
    }
    if response.dragged()
        && let (Some(at), Some(drag)) = (pointer, app.tools.drag.as_mut())
        && drag.page == sheet.page
    {
        drag.points.push(at);
    }
    if response.drag_stopped()
        && app
            .tools
            .drag
            .as_ref()
            .is_some_and(|d| d.page == sheet.page)
        && let Some(drag) = app.tools.drag.take()
    {
        release(app, drag);
    }
    if response.hovered() {
        let icon = match app.tools.tool {
            Tool::EditText => egui::CursorIcon::Text,
            _ => egui::CursorIcon::Crosshair,
        };
        response.ctx.set_cursor_icon(icon);
    }
}

/// Holding the middle button takes hold of the pages and moves them with the mouse.
pub fn pan(ui: &Ui) {
    let held = ui.input(|i| {
        let origin = i.pointer.press_origin();
        origin
            .filter(|_| i.pointer.middle_down())
            .map(|o| (o, i.pointer.delta()))
    });
    if let Some((origin, moved)) = held
        && ui.clip_rect().contains(origin)
    {
        ui.scroll_with_delta_animation(moved, egui::style::ScrollAnimation::none());
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

/// Ctrl and the wheel make the page larger or smaller.
fn wheel(app: &mut App, ui: &Ui) {
    let zoom = ui.input(|i| i.zoom_delta());
    if zoom != 1.0
        && ui.rect_contains_pointer(ui.max_rect())
        && let Some(tab) = app.tab_mut()
    {
        tab.zoom = (tab.zoom * zoom).clamp(0.25, 6.0);
        tab.fit = Fit::No;
    }
}

/// The zoom that fits the pages to the room there is, if they are being fitted.
fn fitted(tab: &Tab, room: egui::Vec2) -> Option<f32> {
    let widest = tab.info.pages.iter().map(|g| g.width).fold(1.0, f32::max);
    let across = (room.x - 48.0) / (widest * PIXELS_PER_POINT);
    let zoom = match tab.fit {
        Fit::No => return None,
        Fit::Opening => across.min(1.0),
        Fit::Width => across,
        Fit::Page => {
            let page = tab.info.pages.get(tab.page)?;
            let size = vec2(page.width, page.height) * PIXELS_PER_POINT;
            ((room.x - 48.0) / size.x).min((room.y - 32.0) / size.y)
        }
    };
    Some(zoom.clamp(0.25, 6.0))
}

pub fn show(app: &mut App, ui: &mut Ui) {
    wheel(app, ui);
    let Some(tab) = app.tabs.get_mut(app.active) else {
        return;
    };
    if let Some(zoom) = fitted(tab, ui.available_size())
        && (zoom - tab.zoom).abs() > 0.001
    {
        // The window changed size: stay on the page being read.
        tab.zoom = zoom;
        tab.scroll_to.get_or_insert(tab.page);
    }
    let scale = tab.zoom * PIXELS_PER_POINT;
    let jump = tab.scroll_to.take();
    let sizes: Vec<egui::Vec2> = tab
        .info
        .pages
        .iter()
        .map(|g| vec2(g.width, g.height) * scale)
        .collect();
    let id = tab.id;
    let widest = sizes.iter().map(|s| s.x).fold(0.0, f32::max);
    ScrollArea::both()
        .id_salt(("pages", id))
        .auto_shrink(false)
        .show(ui, |ui| {
            let gap = 16.0;
            let width = ui.available_width().max(widest + 2.0 * gap);
            let top = ui.clip_rect().top() + ui.clip_rect().height() / 3.0;
            let mut current = None;
            ui.add_space(gap);
            let mut sheets = Vec::new();
            for (page, size) in sizes.into_iter().enumerate() {
                let (row, _) = ui.allocate_exact_size(vec2(width, size.y), Sense::hover());
                let rect = egui::Rect::from_center_size(row.center(), size);
                if jump == Some(page) {
                    ui.scroll_to_rect(rect, Some(egui::Align::TOP));
                }
                if rect.top() <= top {
                    current = Some(page);
                }
                let sheet = Sheet { page, rect, scale };
                sheets.push(sheet);
                if ui.is_rect_visible(rect) {
                    let response = ui.interact(
                        rect,
                        ui.scope_id().with(("page", page)),
                        Sense::click_and_drag(),
                    );
                    picture(app, ui, sheet);
                    marks(app, ui, sheet);
                    select::menu(app, &response, sheet);
                    mouse(app, &response, sheet);
                    preview(app, ui.painter(), sheet);
                }
                ui.add_space(gap);
            }
            select::follow(app, ui, &sheets);
            typing::show(app, ui, &sheets);
            pan(ui);
            // The page a third of the way down is the one being read.
            if let (None, Some(page), Some(tab)) = (jump, current, app.tab_mut()) {
                tab.page = page;
            }
        });
}
