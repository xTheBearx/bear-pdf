//! Moving about a file and sizing it on the screen: pages, zoom, fitting and full screen.

use egui::{Ui, ViewportCommand};

use crate::app::App;
use crate::command::{CMD, Command};
use crate::tab::Fit;

const ZOOMS: [f32; 12] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0,
];

pub fn is_full_screen(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

pub fn set_full_screen(ctx: &egui::Context, on: bool) {
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
}

/// Runs `command` if it is about how the file is shown, and says whether it was.
pub fn run(app: &mut App, ctx: &egui::Context, command: Command) -> bool {
    use Command as C;
    match command {
        C::FullScreen => set_full_screen(ctx, !is_full_screen(ctx)),
        C::GoToPage => app.page_box.focus = true,
        C::ZoomIn | C::ZoomOut | C::ZoomReset | C::FitWidth | C::FitPage => resize(app, command),
        C::FirstPage | C::LastPage | C::NextPage | C::PreviousPage => turn(app, command),
        C::RotateView | C::TwoPages => arrange(app, command),
        _ => return false,
    }
    true
}

/// Changes how the pages are laid out to be read, staying on the one being read.
fn arrange(app: &mut App, command: Command) {
    if command == Command::TwoPages {
        app.two_up = !app.two_up;
    }
    let Some(tab) = app.tab_mut() else {
        return;
    };
    if command == Command::RotateView {
        tab.turn = (tab.turn + 1) % 4;
    }
    tab.go_to(tab.page);
}

fn turn(app: &mut App, command: Command) {
    let Some(tab) = app.tab_mut() else {
        return;
    };
    let page = tab.page;
    tab.go_to(match command {
        Command::FirstPage => 0,
        Command::LastPage => usize::MAX,
        Command::NextPage => page + 1,
        _ => page.saturating_sub(1),
    });
}

fn resize(app: &mut App, command: Command) {
    let Some(tab) = app.tab_mut() else {
        return;
    };
    match command {
        Command::FitWidth => tab.fit = Fit::Width,
        Command::FitPage => {
            tab.fit = Fit::Page;
            tab.go_to(tab.page);
        }
        _ => {
            tab.fit = Fit::No;
            tab.zoom = zoomed(tab.zoom, command);
        }
    }
}

fn zoomed(zoom: f32, command: Command) -> f32 {
    match command {
        Command::ZoomIn => ZOOMS.into_iter().find(|&z| z > zoom + 0.001).unwrap_or(6.0),
        Command::ZoomOut => {
            let smaller = ZOOMS.into_iter().rev().find(|&z| z < zoom - 0.001);
            smaller.unwrap_or(0.25)
        }
        _ => 1.0,
    }
}

/// What is typed in the status bar's page number.
#[derive(Default)]
pub struct PageBox {
    pub text: String,
    pub focus: bool,
}

/// The page number, which can be typed over to go to a page. Laid out from the right.
fn page_box(app: &mut App, ui: &mut Ui, page: usize, count: usize) {
    ui.label(format!("of {count}"));
    let id = ui.make_persistent_id("page-box");
    if !ui.memory(|m| m.has_focus(id)) {
        app.page_box.text = (page + 1).to_string();
    }
    let field = egui::TextEdit::singleline(&mut app.page_box.text)
        .id(id)
        .desired_width(36.0)
        .align(egui::Align2::CENTER_CENTER);
    let response = ui.add(field).on_hover_text(format!("Go to page ({CMD}G)"));
    if std::mem::take(&mut app.page_box.focus) {
        app.page_box.text.clear();
        response.request_focus();
    }
    if response.lost_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter))
        && let Ok(number) = app.page_box.text.trim().parse::<usize>()
        && let Some(tab) = app.tab_mut()
    {
        tab.go_to(number.saturating_sub(1));
    }
    ui.label("Page");
}

fn button(app: &mut App, ui: &mut Ui, words: &str, tip: &str, command: Command) {
    if ui.button(words).on_hover_text(tip).clicked() {
        app.run(ui.ctx(), command);
    }
}

/// The zoom and page controls of the status bar, laid out from the right.
pub fn controls(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tab() else {
        return;
    };
    let (page, count, zoom) = (tab.page, tab.info.pages.len(), tab.zoom);
    button(app, ui, "+", &format!("Zoom in ({CMD}+)"), Command::ZoomIn);
    let percent = format!("{:.0} %", zoom * 100.0);
    button(
        app,
        ui,
        &percent,
        &format!("Actual size ({CMD}0)"),
        Command::ZoomReset,
    );
    button(
        app,
        ui,
        "−",
        &format!("Zoom out ({CMD}−)"),
        Command::ZoomOut,
    );
    button(app, ui, "Fit page", "Show a whole page", Command::FitPage);
    button(
        app,
        ui,
        "Fit width",
        "Show the page's whole width",
        Command::FitWidth,
    );
    ui.separator();
    button(app, ui, "›", "Next page (Page Down)", Command::NextPage);
    page_box(app, ui, page, count);
    button(
        app,
        ui,
        "‹",
        "Previous page (Page Up)",
        Command::PreviousPage,
    );
}
