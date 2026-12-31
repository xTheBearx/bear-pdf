//! Command search (Ctrl+K): every command of the menus, found by its words.

use egui::{Align, Button, Key, Layout, Modifiers, RichText, ScrollArea, TextEdit, Ui, vec2};

use crate::app::App;
use crate::command::Command;
use crate::dialogs::popup;
use crate::menu;

#[derive(Default)]
pub struct Search {
    query: String,
    chosen: usize,
}

/// The commands whose words hold every word typed.
fn found(query: &str) -> Vec<Command> {
    let wanted = query.to_lowercase();
    menu::commands()
        .into_iter()
        .filter(|command| {
            let words = command.words().to_lowercase();
            wanted.split_whitespace().all(|part| words.contains(part))
        })
        .collect()
}

/// ↑ and ↓ move through the list; Enter runs the one they stand on.
fn keys(search: &mut Search, ui: &Ui, list: &[Command]) -> (bool, Option<Command>) {
    let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let before = search.chosen;
    if pressed(Key::ArrowDown) {
        search.chosen += 1;
    }
    if pressed(Key::ArrowUp) {
        search.chosen = search.chosen.saturating_sub(1);
    }
    search.chosen = search.chosen.min(list.len().saturating_sub(1));
    let run = pressed(Key::Enter).then(|| list.get(search.chosen).copied());
    (search.chosen != before, run.flatten())
}

fn row(app: &App, ui: &mut Ui, command: Command, on: bool) -> egui::Response {
    let mut button = Button::selectable(on, command.words()).min_size(vec2(360.0, 24.0));
    if let Some(shortcut) = command.shortcut() {
        button = button.shortcut_text(RichText::new(ui.ctx().format_shortcut(&shortcut)).weak());
    }
    ui.add_enabled(app.enabled(command), button)
}

fn body(app: &App, ui: &mut Ui, search: &mut Search) -> Option<Command> {
    let list = found(&search.query);
    let (moved, mut run) = keys(search, ui, &list);
    let field = TextEdit::singleline(&mut search.query)
        .hint_text("Search commands")
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    field.request_focus();
    if field.changed() {
        search.chosen = 0;
    }
    ui.add_space(8.0);
    let height = (ui.ctx().content_rect().height() * 0.5).min(360.0);
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                for (index, &command) in list.iter().enumerate() {
                    let on = index == search.chosen;
                    let response = row(app, ui, command, on);
                    if on && moved {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        run = Some(command);
                    }
                }
            });
            if list.is_empty() {
                ui.weak("No command has these words.");
            }
        });
    run.filter(|&command| app.enabled(command))
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut search) = app.search.take() else {
        return;
    };
    let (modal, closed) = popup(app, ctx, "Search commands", |app, ui| {
        body(app, ui, &mut search)
    });
    if let Some(command) = modal.inner {
        app.run(ctx, command);
    } else if !(closed
        || modal.backdrop_response.clicked()
        || ctx.input(|i| i.key_pressed(Key::Escape)))
    {
        app.search = Some(search);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_typed_must_be_in_the_command() {
        assert!(found("page rotate").is_empty());
        assert_eq!(found("ROT le"), [Command::RotateLeft]);
        let all = found("");
        assert!(all.contains(&Command::Save) && !all.contains(&Command::Search));
    }
}
