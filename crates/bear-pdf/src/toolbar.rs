//! The buttons of the page bar: an icon over its name, with like tools in one drop-down.

use egui::{Popup, Response, SetOpenCommand, Ui, vec2};

use crate::app::App;
use crate::command::Command;
use crate::icons::{self, Strokes};
use crate::tools::{Tool, View};
use crate::widgets::{Face, Look, stacked_button};
use crate::{dialogs::Dialog, toolicons};

#[derive(Clone, Copy)]
enum Entry {
    One(Command),
    /// Like commands behind one button, under the name they share.
    Group(&'static str, &'static [Command]),
}

use Command::Use;
use Entry::{Group, One};

fn entries(view: View) -> &'static [Entry] {
    match view {
        View::Read => &[
            One(Use(Tool::Select)),
            One(Use(Tool::Highlight)),
            One(Use(Tool::Note)),
        ],
        View::Edit => &[
            Group("Text", &[Use(Tool::EditText), Use(Tool::AddText)]),
            One(Use(Tool::Image)),
            Group(
                "Shape",
                &[
                    Use(Tool::Draw),
                    Use(Tool::Rectangle),
                    Use(Tool::Ellipse),
                    Use(Tool::Arrow),
                ],
            ),
            One(Use(Tool::Redact)),
        ],
        View::Pages => &[
            Group("Rotate", &[Command::RotateLeft, Command::RotateRight]),
            Group("Move", &[Command::MoveEarlier, Command::MoveLater]),
            One(Command::InsertFile),
            One(Command::Extract),
            One(Command::DeletePages),
        ],
        View::Forms => &[
            One(Use(Tool::Fill)),
            Group(
                "New field",
                &[
                    Use(Tool::TextField),
                    Use(Tool::CheckBox),
                    Use(Tool::RadioButton),
                    Use(Tool::ListField),
                ],
            ),
        ],
        View::Sign => &[
            One(Use(Tool::Signature)),
            One(Use(Tool::Stamp)),
            One(Use(Tool::Certify)),
        ],
        View::Redline => &[
            Group(
                "Mark",
                &[Use(Tool::Cloud), Use(Tool::Strike), Use(Tool::Arrow)],
            ),
            Group("Note", &[Use(Tool::Comment), Use(Tool::Callout)]),
            One(Use(Tool::Stamp)),
            Group(
                "Revision",
                &[Use(Tool::RevisionMark), Use(Tool::RevisionTable)],
            ),
            One(Use(Tool::Measure)),
        ],
    }
}

fn icon(command: Command) -> Strokes {
    match command {
        Use(tool) => toolicons::tool(tool),
        _ => toolicons::command(command),
    }
}

/// The name under the icon, shorter than in the menus where those are long.
fn short(command: Command) -> &'static str {
    match command {
        Use(Tool::Note) => "Note",
        Use(Tool::Signature) => "Signature",
        Use(Tool::Certify) => "Certify",
        Command::Extract => "Extract",
        Command::InsertFile => "Insert",
        Command::DeletePages => "Delete",
        _ => command.words(),
    }
}

/// The full name, with what the tool does or the command's keys.
fn tip(ui: &Ui, command: Command) -> String {
    let words = command.words();
    match (command, command.shortcut()) {
        (Use(tool), _) => format!("{words}: {}", tool.hint()),
        (_, Some(keys)) => format!("{words} ({})", ui.ctx().format_shortcut(&keys)),
        _ => words.to_string(),
    }
}

fn look(app: &App, command: Command) -> Look {
    match command {
        Use(tool) if app.tools.tool == tool => Look::On,
        Command::Save => Look::Main,
        _ => Look::Plain,
    }
}

pub fn command(app: &mut App, ui: &mut Ui, command: Command) {
    let enabled = app.enabled(command);
    let (icon, words, look) = (icon(command), short(command), look(app, command));
    let face = Face {
        icon,
        words,
        lists: false,
    };
    let response = stacked_button(ui, &app.theme, face, look, enabled);
    if response.on_hover_text(tip(ui, command)).clicked() {
        app.run(ui.ctx(), command);
    }
}

/// Where the member a group last did is remembered.
fn remembered(name: &str) -> egui::Id {
    egui::Id::unique(("group", name))
}

/// The member of a group that its button stands for: the tool in hand, or the last used.
fn standing(app: &App, ui: &Ui, name: &str, members: &[Command]) -> Command {
    let id = remembered(name);
    let held = members.iter().find(|&&m| m == Use(app.tools.tool));
    if let Some(&held) = held {
        ui.data_mut(|d| d.insert_temp(id, Entry::One(held)));
        return held;
    }
    match ui.data(|d| d.get_temp::<Entry>(id)) {
        Some(Entry::One(last)) => last,
        _ => members[0],
    }
}

/// Whether the click was on the icon, above the name. Keys have no place and open the list.
fn on_icon(response: &Response) -> bool {
    let middle = response.rect.center().y + 3.0;
    response
        .interact_pointer_pos()
        .is_some_and(|at| at.y < middle)
}

fn menu(app: &mut App, ui: &mut Ui, name: &'static str, members: &[Command], shown: Command) {
    for &member in members {
        let side = app.theme.size("icon-bar");
        let ink = ui.visuals().text_color();
        let strokes = icon(member);
        let picture = egui::Atom::paint(vec2(side, side), move |ui, args| {
            icons::paint(ui.painter(), args.rect, strokes, ink);
        });
        let row = egui::Button::new((picture, member.words())).selected(member == shown);
        let response = ui.add_enabled(app.enabled(member), row);
        if response.on_hover_text(tip(ui, member)).clicked() {
            let id = remembered(name);
            ui.data_mut(|d| d.insert_temp(id, Entry::One(member)));
            app.run(ui.ctx(), member);
        }
    }
}

/// A button for several commands: its icon does the one it shows, its name lists them all.
fn group(app: &mut App, ui: &mut Ui, name: &'static str, members: &[Command]) {
    let shown = standing(app, ui, name, members);
    let enabled = members.iter().any(|&m| app.enabled(m));
    let face = Face {
        icon: icon(shown),
        words: name,
        lists: true,
    };
    let look = look(app, shown);
    let response = stacked_button(ui, &app.theme, face, look, enabled);
    let response = response.on_hover_text(tip(ui, shown));
    let open = response.clicked().then(|| {
        if on_icon(&response) && app.enabled(shown) {
            app.run(ui.ctx(), shown);
            SetOpenCommand::Bool(false)
        } else {
            SetOpenCommand::Toggle
        }
    });
    Popup::menu(&response)
        .open_memory(open)
        .show(|ui| menu(app, ui, name, members, shown));
}

/// Once places have been marked for redaction, the button that carries it out.
fn redact_marked(app: &mut App, ui: &mut Ui) {
    let count = app.tools.redactions.len();
    let words = format!("Apply {count}");
    let face = Face {
        icon: toolicons::tool(Tool::Redact),
        words: &words,
        lists: false,
    };
    let response = stacked_button(ui, &app.theme, face, Look::Plain, count > 0);
    if response
        .on_hover_text(format!("Redact {count} marked…"))
        .clicked()
    {
        app.dialog = app.tab().map(|t| Dialog::ConfirmRedact(t.revision()));
    }
}

/// The view's own tools and commands, then undo and redo.
pub fn view_commands(app: &mut App, ui: &mut Ui) {
    for &entry in entries(app.view) {
        match entry {
            One(one) => command(app, ui, one),
            Group(name, members) => group(app, ui, name, members),
        }
    }
    if app.view == View::Edit && app.tools.tool == Tool::Redact {
        redact_marked(app, ui);
    }
    ui.separator();
    command(app, ui, Command::Undo);
    command(app, ui, Command::Redo);
}
