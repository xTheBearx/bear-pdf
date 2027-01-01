//! The controls of the Bear design that egui does not have as they are.

use egui::{Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui, vec2};

mod stacked;
pub use stacked::{Face, SplitButton, stacked_button};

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
