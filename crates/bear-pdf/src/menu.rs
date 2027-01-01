//! The menu bar: every command with its key.

use egui::{Button, Ui};

use crate::app::App;
use crate::command::Command;
use crate::tools::View;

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
            Some(C::FromPictures),
            None,
            Some(C::CloseTab),
            Some(C::CloseOthers),
            Some(C::ReopenTab),
            Some(C::Quit),
        ],
    ),
    (
        "Edit",
        &[
            Some(C::Undo),
            Some(C::Redo),
            None,
            Some(C::Copy),
            Some(C::Find),
        ],
    ),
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
            Some(C::FitWidth),
            Some(C::FitPage),
            None,
            Some(C::FirstPage),
            Some(C::PreviousPage),
            Some(C::NextPage),
            Some(C::LastPage),
            Some(C::GoToPage),
            None,
            Some(C::TwoPages),
            Some(C::RotateView),
            Some(C::ToggleSide),
            Some(C::FullScreen),
            None,
            Some(C::Search),
            Some(C::ShortcutList),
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
            Some(C::Split),
            Some(C::Bookmark),
            None,
            Some(C::Recognise),
            Some(C::Compare),
            Some(C::Reduce),
            Some(C::Password),
            None,
            Some(C::Details),
            None,
        ],
    ),
    // Filled by `tool_menus`: too many tools for one list.
    ("Tools", &[]),
    (
        "Settings",
        &[
            Some(C::Theme(egui::ThemePreference::System)),
            Some(C::Theme(egui::ThemePreference::Dark)),
            Some(C::Theme(egui::ThemePreference::Light)),
            None,
            Some(C::FollowLinks),
            Some(C::RememberRecent),
        ],
    ),
    (
        "Help",
        &[
            Some(C::Help),
            Some(C::Diagnostics),
            Some(C::Updates),
            Some(C::About),
        ],
    ),
];

/// Everything the menus offer, each once.
pub fn commands() -> Vec<Command> {
    let listed = MENUS.iter().flat_map(|menu| menu.1).flatten().copied();
    let tools = View::ALL.into_iter().flat_map(View::tools);
    let grouped = GROUPS.iter().flat_map(|group| group.2).copied();
    let mut all = Vec::new();
    for command in listed.chain(grouped).chain(tools.map(|&tool| C::Use(tool))) {
        if command != C::Search && !all.contains(&command) {
            all.push(command);
        }
    }
    all
}

/// Lists that open from the foot of a menu: the menu, the list's name and its commands.
const GROUPS: [(&str, &str, &[Command]); 2] = [
    (
        "Document",
        "Add to pages",
        &[C::PageNumbers, C::Watermark, C::Crop, C::PageSize],
    ),
    (
        "Document",
        "Export",
        &[
            C::ExportPictures,
            C::ExportText,
            C::ExtractPictures,
            C::ExportMarkups,
            C::Publish,
        ],
    ),
];

fn checked(app: &App, command: Command) -> bool {
    match command {
        C::Show(view) => app.view == view,
        C::Use(tool) => app.tools.tool == tool && app.view.tools().contains(&tool),
        C::Theme(choice) => app.theme_choice == choice,
        C::FollowLinks => app.follow_links,
        C::RememberRecent => app.recent.on,
        C::ToggleSide => app.side_open,
        C::TwoPages => app.two_up,
        _ => false,
    }
}

/// Draws a menu item and closes the menu when chosen. The caller runs the command
/// once it is safe to change the objects being drawn.
pub fn chosen(app: &App, ui: &mut Ui, command: Command) -> bool {
    let mark = if checked(app, command) { "✓" } else { "    " };
    let mut button =
        Button::new(format!("{mark} {}", command.words())).min_size([220.0, 24.0].into());
    if let Some(keys) = command.shortcut() {
        button = button.shortcut_text(ui.ctx().format_shortcut(&keys));
    }
    let clicked = ui.add_enabled(app.enabled(command), button).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

pub fn entry(app: &mut App, ui: &mut Ui, command: Command) {
    if chosen(app, ui, command) {
        app.run(ui.ctx(), command);
    }
}

/// The tools, in a list for each view that has some.
fn tool_menus(app: &mut App, ui: &mut Ui) {
    for view in View::ALL {
        if view.tools().is_empty() {
            continue;
        }
        ui.menu_button(view.words(), |ui| {
            for &tool in view.tools() {
                entry(app, ui, C::Use(tool));
            }
        });
    }
}

fn menu_of(app: &mut App, ui: &mut Ui, title: &str, entries: Entries) {
    if title == "Tools" {
        tool_menus(app, ui);
    }
    for command in entries {
        match command {
            Some(command) => entry(app, ui, *command),
            None => {
                ui.separator();
            }
        }
    }
    for (_, name, commands) in GROUPS.iter().filter(|group| group.0 == title) {
        ui.menu_button(*name, |ui| {
            for &command in *commands {
                entry(app, ui, command);
            }
        });
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let height = app.theme.size("menu-bar");
    egui::Panel::top("menu").exact_size(height).show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            for (title, entries) in MENUS {
                ui.menu_button(title, |ui| menu_of(app, ui, title, entries));
            }
        });
    });
}
