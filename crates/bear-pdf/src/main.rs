//! Starts Bear PDF: opens the window and the files named on the command line.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bars;
mod canvas;
mod command;
mod dialogs;
mod doc;
mod icons;
mod jobs;
mod menu;
mod organize;
mod print;
mod props;
mod recovery;
mod render_cache;
mod results;
mod side;
mod tab;
mod theme;
mod tools;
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

fn main() -> eframe::Result {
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
    eframe::run_native(
        "bear-pdf",
        options,
        Box::new(|creation| Ok(Box::new(app::App::new(creation, files)))),
    )
}
