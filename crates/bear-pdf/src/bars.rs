//! The bars round the page: views, tabs, the page's own commands and the status.

use egui::{Frame, Margin, RichText, Sense, Ui, vec2};

use crate::app::App;
use crate::command::{CMD, Command};
use crate::theme::semibold;
use crate::tools::View;
use crate::widgets::underlined;
use crate::{find, icons, menu, progress, toolbar, viewing};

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

fn tab_label(app: &App, ui: &mut Ui, index: usize) -> (egui::Response, bool) {
    let p = app.theme.palette(ui.ctx());
    let tab = &app.tabs[index];
    let on = index == app.active && !app.help.shown;
    let mut closed = false;
    let fill = if on { p.chrome } else { p.tab_bar };
    let shown = Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let edited = tab.history.is_unsaved() || app.has_draft(tab.id);
                let mark = if edited { "• " } else { "" };
                let name = RichText::new(format!("{mark}{}", tab.name()))
                    .monospace()
                    .color(if on { p.name } else { p.muted });
                let label = ui.add(
                    egui::Label::new(name)
                        .selectable(false)
                        .sense(Sense::click()),
                );
                let label = label.on_hover_text(tab.path.display().to_string());
                closed = label.middle_clicked()
                    || ui
                        .add(
                            egui::Label::new("×")
                                .selectable(false)
                                .sense(Sense::click()),
                        )
                        .on_hover_text(format!("Close ({CMD}W)"))
                        .clicked();
                label
            })
            .inner
        });
    if on {
        let rect = shown.response.rect;
        let line = egui::Stroke::new(2.0, p.accent);
        ui.painter().hline(rect.x_range(), rect.top() + 1.0, line);
    }
    (shown.inner, closed)
}

/// The help tab, after the files. It is closed like them.
fn help_tab(app: &mut App, ui: &mut Ui) {
    let p = app.theme.palette(ui.ctx());
    let on = app.help.shown;
    let fill = if on { p.chrome } else { p.tab_bar };
    let shown = Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(10, 2))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let color = if on { p.text } else { p.muted };
                let click = |words: RichText| {
                    egui::Label::new(words)
                        .selectable(false)
                        .sense(Sense::click())
                };
                let name = ui.add(click(RichText::new("Help").color(color)));
                let cross = ui.add(click(RichText::new("×")));
                let cross = cross.on_hover_text(format!("Close ({CMD}W)"));
                if cross.clicked() || name.middle_clicked() {
                    app.close_help();
                } else if name.clicked() {
                    app.open_help();
                }
            })
        });
    if on {
        let rect = shown.response.rect;
        let line = egui::Stroke::new(2.0, p.accent);
        ui.painter().hline(rect.x_range(), rect.top() + 1.0, line);
    }
}

fn tab_menu(app: &App, index: usize, label: &egui::Response) -> Option<Command> {
    if app.active != index || app.help.shown {
        return None;
    }
    // A shortcut can close the tab while its menu is still open. A tab
    // that takes the same place in the row must not inherit that menu.
    let id = egui::Id::unique(("tab-menu", app.tabs[index].id));
    let mut chosen = None;
    egui::Popup::context_menu(label).id(id).show(|ui| {
        for command in [Command::CloseTab, Command::CloseOthers, Command::ReopenTab] {
            if menu::chosen(app, ui, command) {
                chosen = Some(command);
            }
        }
    });
    chosen
}

fn file_tabs(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 1.0;
    let mut close = None;
    let mut chosen = None;
    for index in 0..app.tabs.len() {
        let (label, closed) = tab_label(app, ui, index);
        // The menu must act on the tab under the pointer.
        if label.clicked() || label.secondary_clicked() {
            app.choose_tab(index);
        }
        if let Some(command) = tab_menu(app, index, &label) {
            chosen = Some((app.tabs[index].id, command));
        }
        if closed {
            close = Some(index);
        }
    }
    // Finish drawing the row before changing its length.
    if let Some((id, command)) = chosen {
        if app.tab().is_some_and(|t| t.id == id) {
            app.run(ui.ctx(), command);
        }
    } else if let Some(index) = close {
        app.ask_close(index);
    }
}

pub fn tabs(app: &mut App, ui: &mut Ui) {
    if app.tabs.is_empty() && !app.help.open {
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
                file_tabs(app, ui);
                if app.help.open {
                    help_tab(app, ui);
                }
            });
        });
    });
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
            toolbar::view_commands(app, ui);
            ui.separator();
            find::field(app, ui);
            if app.view != View::Pages {
                toolbar::command(app, ui, Command::Extract);
            }
            toolbar::command(app, ui, Command::Save);
        });
    });
}

fn facts(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tab() else {
        return;
    };
    let page = tab.page;
    let size = tab.info.pages.get(page).map(|g| {
        let mm = |points: f32| points * 25.4 / 72.0;
        format!("{:.0} × {:.0} mm", mm(g.width), mm(g.height))
    });
    let version = format!("PDF {}", tab.info.version);
    let unsaved = tab.history.is_unsaved();
    let locked = tab.info.locked.clone();
    // Laid out from the right.
    viewing::controls(app, ui);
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
            progress::status(app, ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Right to left, so the version is in the corner, with or without a file.
                let version = concat!("v", env!("CARGO_PKG_VERSION"));
                ui.label(RichText::new(version).color(p.muted));
                if !app.help.shown {
                    ui.separator();
                    facts(app, ui);
                }
            });
        });
    });
}
