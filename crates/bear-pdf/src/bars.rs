//! The bars round the page: views, tabs, the page's own commands and the status.

use egui::{Frame, Margin, RichText, Sense, Ui, vec2};

use crate::app::App;
use crate::command::{CMD, Command};
use crate::theme::semibold;
use crate::tools::{Tool, View};
use crate::widgets::{Look, icon_button, underlined};
use crate::{dialogs::Dialog, icons, toolicons};

fn bar(id: &'static str, height: f32, fill: egui::Color32) -> egui::Panel {
    egui::Panel::top(id).exact_size(height).frame(
        Frame::new()
            .fill(fill)
            .inner_margin(Margin::symmetric(8, 0)),
    )
}

pub fn views(app: &mut App, ui: &mut Ui) {
    let p = app.theme.palette(ui.ctx());
    let height = app.theme.size("views-bar");
    bar("views", height, p.panel).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for view in View::ALL {
                let on = app.view == view;
                let side = app.theme.size("icon-view");
                let (area, icon) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                let color = if on { p.text } else { p.muted };
                icons::paint(ui.painter(), area, icons::view(view), color);
                let words = RichText::new(view.words()).font(semibold(15.0));
                let word = underlined(ui, &p, words, on, height - 2.0);
                if icon.clicked() || word.clicked() {
                    app.show(view);
                }
                ui.add_space(12.0);
            }
        });
    });
}

fn tab_label(app: &App, ui: &mut Ui, index: usize) -> (bool, bool) {
    let p = app.theme.palette(ui.ctx());
    let tab = &app.tabs[index];
    let on = index == app.active;
    let mut chosen = false;
    let mut closed = false;
    let fill = if on { p.chrome } else { p.tab_bar };
    let shown = Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let mark = if tab.history.is_unsaved() { "• " } else { "" };
                let name = RichText::new(format!("{mark}{}", tab.name()))
                    .monospace()
                    .color(if on { p.name } else { p.muted });
                let label = ui.add(
                    egui::Label::new(name)
                        .selectable(false)
                        .sense(Sense::click()),
                );
                let label = label.on_hover_text(tab.path.display().to_string());
                chosen = label.clicked();
                closed = label.middle_clicked()
                    || ui
                        .add(
                            egui::Label::new("×")
                                .selectable(false)
                                .sense(Sense::click()),
                        )
                        .on_hover_text(format!("Close ({CMD}W)"))
                        .clicked();
            })
        });
    if on {
        let rect = shown.response.rect;
        let line = egui::Stroke::new(2.0, p.accent);
        ui.painter().hline(rect.x_range(), rect.top() + 1.0, line);
    }
    (chosen, closed)
}

pub fn tabs(app: &mut App, ui: &mut Ui) {
    if app.tabs.is_empty() {
        return;
    }
    let p = app.theme.palette(ui.ctx());
    let height = app.theme.size("tab-row");
    let panel = egui::Panel::top("tabs")
        .exact_size(height)
        .frame(Frame::new().fill(p.tab_bar));
    panel.show(ui, |ui| {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let mut close = None;
                for index in 0..app.tabs.len() {
                    let (chosen, closed) = tab_label(app, ui, index);
                    if chosen {
                        app.choose_tab(index);
                    }
                    if closed {
                        close = Some(index);
                    }
                }
                if let Some(index) = close {
                    app.ask_close(index);
                }
            });
        });
    });
}

fn command_button(app: &mut App, ui: &mut Ui, command: Command, look: Look) {
    let enabled = app.enabled(command);
    let icon = toolicons::command(command);
    let mut response = icon_button(ui, &app.theme, icon, command.words(), look, enabled);
    if let Some(keys) = command.shortcut() {
        let text = format!("{} ({})", command.words(), ui.ctx().format_shortcut(&keys));
        response = response.on_hover_text(text);
    }
    if response.clicked() {
        app.run(ui.ctx(), command);
    }
}

fn view_commands(app: &mut App, ui: &mut Ui) {
    for &tool in app.view.tools() {
        let look = if app.tools.tool == tool {
            Look::On
        } else {
            Look::Plain
        };
        let icon = toolicons::tool(tool);
        let response = icon_button(ui, &app.theme, icon, tool.words(), look, true);
        if response.on_hover_text(tool.hint()).clicked() {
            app.run(ui.ctx(), Command::Use(tool));
        }
    }
    if app.view == View::Pages {
        for command in [
            Command::RotateLeft,
            Command::RotateRight,
            Command::MoveEarlier,
            Command::MoveLater,
            Command::InsertFile,
            Command::Extract,
            Command::DeletePages,
        ] {
            command_button(app, ui, command, Look::Plain);
        }
    }
    if app.view == View::Edit && app.tools.tool == Tool::Redact {
        let count = app.tools.redactions.len();
        let words = format!("Redact {count} marked…");
        let icon = toolicons::tool(Tool::Redact);
        if icon_button(ui, &app.theme, icon, &words, Look::Plain, count > 0).clicked() {
            app.dialog = Some(Dialog::ConfirmRedact);
        }
    }
    ui.separator();
    command_button(app, ui, Command::Undo, Look::Plain);
    command_button(app, ui, Command::Redo, Look::Plain);
}

fn find_field(app: &mut App, ui: &mut Ui) {
    let field = egui::TextEdit::singleline(&mut app.find.query)
        .hint_text(format!("Find  ({CMD}F)"))
        .desired_width(160.0);
    let response = ui.add(field);
    if std::mem::take(&mut app.find.focus) {
        response.request_focus();
    }
    if response.changed() && app.find.query.is_empty() {
        app.find.hits.clear();
    }
    if !(response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
        return;
    }
    response.request_focus();
    let Some(tab) = app.tabs.get_mut(app.active) else {
        return;
    };
    let wanted = (app.find.query.clone(), tab.id, tab.version);
    if app.find.searched.as_ref() == Some(&wanted) && !app.find.hits.is_empty() {
        // Enter again goes to the next place.
        app.find.current = (app.find.current + 1) % app.find.hits.len();
        tab.go_to(app.find.hits[app.find.current].0);
        app.message = format!("{} of {} found", app.find.current + 1, app.find.hits.len());
    } else if !app.find.query.is_empty() {
        app.message = "◐ Searching…".to_string();
        app.jobs
            .find(tab.id, tab.info.source.clone(), app.find.query.clone());
    }
}

pub fn page_bar(app: &mut App, ui: &mut Ui) {
    if app.tab().is_none() {
        return;
    }
    let p = app.theme.palette(ui.ctx());
    let panel = egui::Panel::top("page-bar").frame(
        Frame::new()
            .fill(p.chrome)
            .inner_margin(Margin::symmetric(8, 5)),
    );
    panel.show(ui, |ui| {
        // Narrow windows wrap the commands to a second line rather than cut them off.
        ui.horizontal_wrapped(|ui| {
            view_commands(app, ui);
            ui.separator();
            find_field(app, ui);
            if app.view != View::Pages {
                command_button(app, ui, Command::Extract, Look::Plain);
            }
            command_button(app, ui, Command::Save, Look::Main);
        });
    });
}

fn facts(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tab() else {
        return;
    };
    let (page, count, zoom) = (tab.page, tab.info.pages.len(), tab.zoom);
    let size = tab.info.pages.get(page).map(|g| {
        let mm = |points: f32| points * 25.4 / 72.0;
        format!("{:.0} × {:.0} mm", mm(g.width), mm(g.height))
    });
    let version = format!("PDF {}", tab.info.version);
    let unsaved = tab.history.is_unsaved();
    let locked = tab.info.locked.clone();
    // Laid out from the right.
    if ui
        .button("+")
        .on_hover_text(format!("Zoom in ({CMD}+)"))
        .clicked()
    {
        app.run(ui.ctx(), Command::ZoomIn);
    }
    let percent = format!("{:.0} %", zoom * 100.0);
    if ui
        .button(percent)
        .on_hover_text(format!("Actual size ({CMD}0)"))
        .clicked()
    {
        app.run(ui.ctx(), Command::ZoomReset);
    }
    if ui
        .button("−")
        .on_hover_text(format!("Zoom out ({CMD}−)"))
        .clicked()
    {
        app.run(ui.ctx(), Command::ZoomOut);
    }
    ui.separator();
    if ui
        .button("›")
        .on_hover_text("Next page (Page Down)")
        .clicked()
    {
        app.run(ui.ctx(), Command::NextPage);
    }
    ui.label(format!("Page {} of {count}", page + 1));
    if ui
        .button("‹")
        .on_hover_text("Previous page (Page Up)")
        .clicked()
    {
        app.run(ui.ctx(), Command::PreviousPage);
    }
    ui.separator();
    if let Some(size) = size {
        ui.label(size);
        ui.separator();
    }
    ui.label(version);
    if unsaved {
        ui.separator();
        ui.label("• Unsaved changes");
    }
    if let Some(why) = locked {
        ui.separator();
        let p = app.theme.palette(ui.ctx());
        ui.label(RichText::new("⚠ Read only").color(p.warn))
            .on_hover_text(why);
    }
}

pub fn status(app: &mut App, ui: &mut Ui) {
    let p = app.theme.palette(ui.ctx());
    let panel = egui::Panel::bottom("status")
        .exact_size(app.theme.size("status-bar"))
        .frame(
            Frame::new()
                .fill(p.chrome)
                .inner_margin(Margin::symmetric(10, 0)),
        );
    panel.show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(&app.message);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                facts(app, ui);
            });
        });
    });
}

pub fn start_page(app: &mut App, ui: &mut Ui) {
    let p = app.theme.palette(ui.ctx());
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.label(RichText::new("No file is open. Open one, or drop it here.").color(p.muted));
        ui.add_space(8.0);
        command_button(app, ui, Command::Open, Look::Main);
    });
}
