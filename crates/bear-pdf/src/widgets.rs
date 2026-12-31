//! The controls of the Bear design that egui does not have as they are.

use egui::{Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui, vec2};

use crate::icons::{self, Strokes};
use crate::theme::{Palette, Theme};

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Plain,
    /// The one main button of a bar.
    Main,
    /// Something switched on.
    On,
}

/// The colours of a bar button: its words, its fill and its outline.
fn colours(p: &Palette, look: Look, enabled: bool) -> (Color32, Color32, Color32) {
    match look {
        _ if !enabled => (p.disabled, p.button, p.border),
        Look::Plain => (p.text, p.button, p.divider),
        Look::Main => (p.accent, p.button, p.accent),
        Look::On => (p.on_toggle, p.toggle_bg, p.divider),
    }
}

/// A button of a bar: 28 high, with a divider outline.
pub fn bar_button(ui: &mut Ui, theme: &Theme, words: &str, look: Look, enabled: bool) -> Response {
    let p = theme.palette(ui.ctx());
    let (ink, fill, line) = colours(&p, look, enabled);
    let button = egui::Button::new(RichText::new(words).color(ink))
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(CornerRadius::same(theme.size("radius-bar") as u8))
        .min_size(vec2(theme.size("bar-button"), theme.size("bar-button")));
    ui.add_enabled(enabled, button)
}

/// What a stacked button shows.
pub struct Face<'a> {
    pub icon: Strokes,
    pub words: &'a str,
    /// Whether the name opens a list, marked with a small pointer after it.
    pub lists: bool,
}

/// A bar button with its icon above its name.
pub fn stacked_button(
    ui: &mut Ui,
    theme: &Theme,
    face: Face,
    look: Look,
    enabled: bool,
) -> Response {
    let Face { icon, words, lists } = face;
    let p = theme.palette(ui.ctx());
    let (ink, fill, line) = colours(&p, look, enabled);
    let galley = egui::WidgetText::from(RichText::new(words).color(ink)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let side = theme.size("icon-view");
    let height = theme.size("bar-button") + side;
    // The pointer is drawn, since the font has no sign for it.
    let pointer = if lists { 10.0 } else { 0.0 };
    let named = galley.size().x + pointer;
    let width = named + 2.0 * theme.size("bar-button-pad");
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width.max(height), height), sense);
    let pointed = enabled && (response.hovered() || response.has_focus());
    let line = if pointed { p.accent } else { line };
    let radius = CornerRadius::same(theme.size("radius-bar") as u8);
    let stroke = Stroke::new(1.0, line);
    ui.painter()
        .rect(rect, radius, fill, stroke, egui::StrokeKind::Inside);
    let top = rect.top() + 6.0;
    let picture = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, top + side / 2.0),
        vec2(side, side),
    );
    icons::paint(ui.painter(), picture, icon, ink);
    let at = egui::pos2(rect.center().x - named / 2.0, picture.bottom() + 3.0);
    let tip = egui::pos2(at.x + named - 3.0, at.y + galley.size().y / 2.0 + 2.0);
    ui.painter().galley(at, galley, ink);
    if lists {
        let corners = vec![tip, tip + vec2(-3.0, -4.0), tip + vec2(3.0, -4.0)];
        let shape = egui::Shape::convex_polygon(corners, ink, Stroke::NONE);
        ui.painter().add(shape);
    }
    let name = words.to_string();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
    response
}

/// One of a few: a track with an orange pill on the chosen one.
pub fn option_group<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let p = theme.palette(ui.ctx());
    let mut changed = false;
    egui::Frame::new()
        .fill(p.window)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(theme.size("radius-track") as u8))
        .inner_margin(1.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for &(option, words) in options {
                    let on = *value == option;
                    let (ink, fill, line) = if on {
                        (p.on_chosen, p.chosen_bg, p.chosen)
                    } else {
                        (p.text, Color32::TRANSPARENT, Color32::TRANSPARENT)
                    };
                    let button = egui::Button::new(RichText::new(words).color(ink))
                        .fill(fill)
                        .stroke(Stroke::new(1.0, line));
                    if ui.add(button).clicked() && !on {
                        *value = option;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Content of any length in a dialog: it scrolls once it would crowd the window.
pub fn scrolled(ui: &mut Ui, name: &str, body: impl FnOnce(&mut Ui)) {
    let most = (ui.ctx().content_rect().height() * 0.3).min(240.0);
    let area = egui::ScrollArea::vertical()
        .id_salt(name)
        .max_height(most)
        .min_scrolled_height(most)
        .auto_shrink([false, true]);
    area.show(ui, body);
}

/// The heading of a panel: small capitals, letters apart, on chrome.
pub fn heading(ui: &mut Ui, p: &Palette, words: &str) {
    let text = RichText::new(words.to_uppercase())
        .small()
        .color(p.muted)
        .extra_letter_spacing(1.0);
    ui.add(egui::Label::new(text).selectable(false));
}

/// A word with a line under it when chosen, as in the views bar and panel tabs.
pub fn underlined(ui: &mut Ui, p: &Palette, words: RichText, on: bool, height: f32) -> Response {
    let text = words.color(if on { p.text } else { p.muted });
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let size = vec2(galley.size().x + 8.0, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, p.text);
    if on || response.has_focus() {
        let y = rect.bottom() - 1.0;
        ui.painter()
            .hline(rect.x_range(), y, Stroke::new(2.0, p.accent));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "tab"));
    response
}
