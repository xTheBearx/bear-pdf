//! The menu bar: every command with its key.

use egui::{Button, Ui};

use crate::app::App;
use crate::command::Command;
use crate::tools::{Tool, View};

use Command as C;

/// Commands of a menu; `None` is a dividing line.
type Entries = &'static [Option<Command>];

const MENUS: [(&str, Entries); 7] = [
    (
        "File",
        &[
            Some(C::Open),
            Some(C::Save),
            Some(C::SaveAs),
            Some(C::Extract),
            None,
            Some(C::Print),
            Some(C::Batch),
            None,
            Some(C::CloseTab),
            Some(C::ReopenTab),
            Some(C::Quit),
        ],
    ),
    ("Edit", &[Some(C::Undo), Some(C::Redo), None, Some(C::Find)]),
    (
        "View",
        &[
            Some(C::Show(View::Read)),
            Some(C::Show(View::Edit)),
            Some(C::Show(View::Pages)),
            Some(C::Show(View::Forms)),
            Some(C::Show(View::Sign)),
            Some(C::Show(View::Redline)),
            None,
            Some(C::ZoomIn),
            Some(C::ZoomOut),
            Some(C::ZoomReset),
            None,
            Some(C::ToggleSide),
            Some(C::PreviousPage),
            Some(C::NextPage),
        ],
    ),
    (
        "Document",
        &[
            Some(C::RotateLeft),
            Some(C::RotateRight),
            None,
            Some(C::MoveEarlier),
            Some(C::MoveLater),
            Some(C::InsertFile),
            Some(C::DeletePages),
            None,
            Some(C::Recognise),
            Some(C::Compare),
            Some(C::Reduce),
            Some(C::Password),
            None,
            Some(C::ExportMarkups),
            Some(C::Publish),
        ],
    ),
    (
        "Tools",
        &[
            Some(C::Use(Tool::Select)),
            Some(C::Use(Tool::Highlight)),
            Some(C::Use(Tool::Note)),
            None,
            Some(C::Use(Tool::EditText)),
            Some(C::Use(Tool::AddText)),
            Some(C::Use(Tool::Image)),
            Some(C::Use(Tool::Draw)),
            Some(C::Use(Tool::Rectangle)),
            Some(C::Use(Tool::Ellipse)),
            Some(C::Use(Tool::Arrow)),
            Some(C::Use(Tool::Redact)),
            None,
            Some(C::Use(Tool::Signature)),
            Some(C::Use(Tool::Certify)),
            Some(C::Use(Tool::Stamp)),
            None,
            Some(C::Use(Tool::Cloud)),
            Some(C::Use(Tool::Strike)),
            Some(C::Use(Tool::Comment)),
            Some(C::Use(Tool::Callout)),
            Some(C::Use(Tool::RevisionMark)),
            Some(C::Use(Tool::RevisionTable)),
            Some(C::Use(Tool::Measure)),
            None,
            Some(C::Use(Tool::TextField)),
            Some(C::Use(Tool::CheckBox)),
            Some(C::Use(Tool::RadioButton)),
            Some(C::Use(Tool::ListField)),
        ],
    ),
    (
        "Settings",
        &[
            Some(C::Theme(egui::ThemePreference::System)),
            Some(C::Theme(egui::ThemePreference::Dark)),
            Some(C::Theme(egui::ThemePreference::Light)),
        ],
    ),
    ("Help", &[Some(C::Keys), Some(C::About)]),
];

fn checked(app: &App, command: Command) -> bool {
    match command {
        C::Show(view) => app.view == view,
        C::Use(tool) => app.tools.tool == tool && app.view.tools().contains(&tool),
        C::Theme(choice) => app.theme_choice == choice,
        C::ToggleSide => app.side_open,
        _ => false,
    }
}

fn entry(app: &mut App, ui: &mut Ui, command: Command) {
    let mark = if checked(app, command) { "✓" } else { "    " };
    let mut button =
        Button::new(format!("{mark} {}", command.words())).min_size([220.0, 24.0].into());
    if let Some(keys) = command.shortcut() {
        button = button.shortcut_text(ui.ctx().format_shortcut(&keys));
    }
    if ui.add_enabled(app.enabled(command), button).clicked() {
        app.run(ui.ctx(), command);
        ui.close();
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let height = app.theme.size("menu-bar");
    egui::Panel::top("menu").exact_size(height).show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            for (title, entries) in MENUS {
                ui.menu_button(title, |ui| {
                    for command in entries {
                        match command {
                            Some(command) => entry(app, ui, *command),
                            None => {
                                ui.separator();
                            }
                        }
                    }
                });
            }
        });
    });
}
