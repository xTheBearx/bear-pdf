//! Starts Bear PDF: opens the window and the files named on the command line.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bars;
mod bookmarks;
mod canvas;
mod clock;
mod command;
mod diagnostics;
mod dialogs;
mod doc;
mod exporting;
mod extras;
mod find;
mod guard;
mod help;
mod helpview;
mod icons;
mod imaging;
mod jobs;
mod keys;
mod links;
#[cfg(target_os = "macos")]
mod macos;
mod marking;
mod markprops;
mod menu;
mod organize;
mod panels;
mod pending;
mod pick;
mod print;
mod progress;
mod props;
mod protecting;
mod recent;
mod recovery;
mod redline;
mod render_cache;
mod results;
mod revising;
mod rows;
mod search;
mod select;
mod sheets;
mod side;
mod splitting;
mod start;
mod tab;
mod theme;
mod timeserver;
mod toolbar;
mod toolicons;
mod tools;
mod typing;
mod update;
mod updates;
mod viewing;
mod widgets;

use std::path::PathBuf;

const ICON: &[u8] = include_bytes!("../../../packaging/bear-pdf-256.png");

fn icon() -> egui::IconData {
    let picture = image::load_from_memory(ICON)
        .map(|i| i.to_rgba8())
        .unwrap_or_default();
    egui::IconData {
        width: picture.width(),
        height: picture.height(),
        rgba: picture.into_raw(),
    }
}

#[global_allocator]
static MEMORY: guard::Counting = guard::Counting;

fn main() -> std::process::ExitCode {
    // The copy that tries a file before the window reads it does nothing else.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == guard::CHECK)
    {
        return guard::check_here();
    }
    match window() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bear-pdf: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn window() -> eframe::Result {
    diagnostics::watch_for_panics();
    // What an earlier update left behind.
    update::clean_up();
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Bear PDF")
            .with_app_id("bear-pdf")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([760.0, 480.0])
            .with_icon(icon()),
        ..Default::default()
    };
    let ended = run(
        options,
        Box::new(|creation| Ok(Box::new(app::App::new(creation, files)))),
    );
    // Only after the window has closed and everything is saved.
    update::start_successor();
    ended
}

#[cfg(not(target_os = "macos"))]
fn run(options: eframe::NativeOptions, create: eframe::AppCreator<'static>) -> eframe::Result {
    eframe::run_native("bear-pdf", options, create)
}

/// As `eframe::run_native`, with two differences that only a Mac needs.
#[cfg(target_os = "macos")]
fn run(options: eframe::NativeOptions, create: eframe::AppCreator<'static>) -> eframe::Result {
    use winit::event_loop::EventLoop;
    use winit::platform::macos::EventLoopBuilderExtMacOS;

    let mut builder = EventLoop::<eframe::UserEvent>::with_user_event();
    // The stock menu's Quit ends the program without asking about unsaved work.
    builder.with_default_menu(false);
    let events = builder.build()?;
    // Finder sends the files to open as messages, not as arguments.
    macos::listen().map_err(|e| eframe::Error::AppCreation(e.into()))?;
    let mut app = eframe::create_native("bear-pdf", options, create, &events);
    events.run_app(&mut app)?;
    Ok(())
}
