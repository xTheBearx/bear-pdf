//! Toolbar buttons with the label below the icon and optional menu at right.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, Galley, Key, Modifiers, PointerButton, Popup, Rect, Response,
    Role::Button, Sense, SetOpenCommand, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use super::{Look, Theme, colours};
use crate::icons::{self, Strokes};

#[derive(Clone, Copy)]
pub struct Face<'a> {
    pub icon: Strokes,
    pub words: &'a str,
}

struct Label {
    text: Arc<Galley>,
    icon: Strokes,
    side: f32,
}

impl Label {
    fn new(ui: &Ui, theme: &Theme, face: Face<'_>) -> Self {
        let text = egui::WidgetText::from(face.words).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        Self {
            text,
            icon: face.icon,
            side: theme.size("icon-view"),
        }
    }

    fn size(&self, theme: &Theme) -> egui::Vec2 {
        let height = theme.size("bar-button") + self.side;
        let width = self.text.size().x + 2.0 * theme.size("bar-button-pad");
        vec2(width.max(height), height)
    }

    fn paint(self, ui: &Ui, theme: &Theme, rect: Rect, ink: Color32) {
        let gap = theme.size("gap-tight");
        let height = self.side + gap + self.text.size().y;
        let center = rect.center();
        let top = center.y - height / 2.0;
        let size = egui::Vec2::splat(self.side);
        let mid = pos2(center.x, top + self.side / 2.0);
        let icon = Rect::from_center_size(mid, size);
        icons::paint(ui.painter(), icon, self.icon, ink);
        let x = center.x - self.text.size().x / 2.0;
        let at = pos2(x, icon.bottom() + gap);
        ui.painter()
            .galley_with_override_text_color(at, self.text, ink);
    }
}

pub fn stacked_button(
    ui: &mut Ui,
    theme: &Theme,
    face: Face<'_>,
    look: Look,
    enabled: bool,
) -> Response {
    let words = face.words;
    let label = Label::new(ui, theme, face);
    let response = ui.add_enabled(enabled, |ui: &mut Ui| {
        ui.allocate_response(label.size(theme), Sense::click())
    });
    response.widget_info(|| WidgetInfo::labeled(Button, response.enabled(), words));
    let frame = Frame::new(theme, &response, look, false);
    frame.paint(ui);
    label.paint(ui, theme, response.rect, frame.ink);
    response
}

/// The active command and the menu may be available independently.
pub struct SplitButton<'a> {
    pub face: Face<'a>,
    pub action: &'a str,
    pub selected: Option<bool>,
    pub enabled: bool,
    pub menu_enabled: bool,
}

pub struct SplitResponse {
    pub action: Response,
    pub arrow: Response,
    pub activated: bool,
}

impl SplitButton<'_> {
    pub fn show(
        self,
        ui: &mut Ui,
        theme: &Theme,
        rows: impl FnOnce(&mut Ui, bool),
    ) -> SplitResponse {
        let label = Label::new(ui, theme, self.face);
        let width = theme.size("split-arrow");
        // Wrap both parts as one item. Only the two parts accept input.
        let (_, rect) = ui.allocate_space(label.size(theme) + vec2(width, 0.0));
        let parts = self.interact(ui, rect, width);
        let open = parts.show_menu(rect, self.face.words, rows);
        let look = if self.selected == Some(true) {
            Look::On
        } else {
            Look::Plain
        };
        let left = Frame::new(theme, &parts.action, look, false);
        let right = Frame::new(theme, &parts.arrow, Look::Plain, open);
        paint_pair(ui, theme, left, right);
        label.paint(ui, theme, left.rect, left.ink);
        caret(ui, theme, right.rect, right.ink);
        parts
    }

    fn interact(&self, ui: &mut Ui, rect: Rect, width: f32) -> SplitResponse {
        let (left, right) = rect.split_left_right_at_x(rect.right() - width);
        let id = ui.make_persistent_id(("split", self.face.words));
        let action = ui.add_enabled(self.enabled, |ui: &mut Ui| {
            ui.interact(left, id.with("action"), Sense::click())
        });
        let arrow = ui.add_enabled(self.menu_enabled, |ui: &mut Ui| {
            ui.interact(right, id.with("menu"), Sense::click())
        });
        let enabled = action.enabled();
        action.widget_info(|| match self.selected {
            Some(on) => WidgetInfo::selected(Button, enabled, on, self.action),
            None => WidgetInfo::labeled(Button, enabled, self.action),
        });
        let activated = clicked(&action);
        SplitResponse {
            action,
            arrow,
            activated,
        }
    }
}

// egui allows a small movement between press and release. Crossing the divider
// cancels the press. Keyboard and accessibility clicks have no release point.
fn clicked(part: &Response) -> bool {
    part.clicked()
        && (!part.clicked_by(PointerButton::Primary)
            || part
                .interact_pointer_pos()
                .is_some_and(|p| part.rect.contains(p)))
}

impl SplitResponse {
    fn show_menu(&self, rect: Rect, name: &str, rows: impl FnOnce(&mut Ui, bool)) -> bool {
        let arrow = &self.arrow;
        let ctx = &arrow.ctx;
        let title = format!("{name} menu");
        arrow.widget_info(|| WidgetInfo::labeled(Button, arrow.enabled(), &title));
        let popup = Popup::menu(arrow).anchor(rect).accessible_name(title);
        let id = popup.get_id();
        let toggle = clicked(arrow);
        let set = if self.activated || !arrow.enabled() {
            Some(SetOpenCommand::Bool(false))
        } else {
            toggle.then_some(SetOpenCommand::Toggle)
        };
        let keyboard = toggle && !arrow.clicked_by(PointerButton::Primary);
        let shown = popup.open_memory(set).show(|ui| rows(ui, keyboard));
        let open = Popup::is_id_open(ctx, id);
        if shown.is_some() && !open {
            return_focus(arrow);
        }
        ctx.accesskit_node_builder(arrow.id, |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(open);
        });
        open
    }
}

fn return_focus(arrow: &Response) {
    // Escape must not propagate to a pending text edit underneath.
    let closed_by_key = arrow.ctx.input_mut(|input| {
        input.consume_key(Modifiers::NONE, Key::Escape)
            || input.key_pressed(Key::Enter)
            || input.key_pressed(Key::Space)
    });
    if closed_by_key {
        arrow.request_focus();
    }
}

#[derive(Clone, Copy)]
struct Frame {
    rect: Rect,
    corners: CornerRadius,
    fill: Color32,
    ink: Color32,
    stroke: Stroke,
    highlighted: bool,
}

impl Frame {
    fn new(theme: &Theme, part: &Response, look: Look, open: bool) -> Self {
        let p = theme.palette(&part.ctx);
        let (ink, base, line) = colours(&p, look, part.enabled());
        let hover = part.hover_pos().is_some_and(|pos| part.rect.contains(pos));
        let down = open || part.is_pointer_button_down_on();
        let focus = part.has_focus() && part.enabled();
        let highlighted = part.enabled() && (hover || down || focus);
        let (ink, fill) = match (part.enabled(), down, hover) {
            (true, true, _) => (p.text, p.button_down),
            (true, _, true) => (p.text, p.button_hover),
            _ => (ink, base),
        };
        let width = theme.size(if focus { "focus-line" } else { "line" });
        let outline = if highlighted { p.accent } else { line };
        Self {
            rect: part.rect,
            corners: CornerRadius::same(theme.size("radius-bar") as u8),
            fill,
            ink,
            stroke: Stroke::new(width, outline),
            highlighted,
        }
    }

    fn paint(self, ui: &Ui) {
        ui.painter().rect(
            self.rect,
            self.corners,
            self.fill,
            self.stroke,
            StrokeKind::Inside,
        );
    }
}

fn paint_pair(ui: &Ui, theme: &Theme, mut left: Frame, mut right: Frame) {
    left.corners.ne = 0;
    left.corners.se = 0;
    right.corners.nw = 0;
    right.corners.sw = 0;
    // Only the outlines share a pixel. The hit rectangles never overlap.
    left.rect.max.x += theme.size("line");
    if left.highlighted && !right.highlighted {
        right.paint(ui);
        left.paint(ui);
    } else {
        left.paint(ui);
        right.paint(ui);
    }
}

fn caret(ui: &Ui, theme: &Theme, rect: Rect, ink: Color32) {
    let half = theme.size("icon-view") / 4.0;
    let center = rect.center();
    let points = vec![
        center + vec2(-half, -half * 0.6),
        center + vec2(half, -half * 0.6),
        center + vec2(0.0, half * 0.6),
    ];
    ui.painter()
        .add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
}

#[cfg(test)]
mod tests;
