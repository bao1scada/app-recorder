#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod audio;
mod config;
mod ui;

use eframe::egui;
use ui::RecorderApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Thu Âm Ứng Dụng")
            .with_inner_size([430.0, 540.0])
            .with_min_inner_size([380.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Thu Âm Ứng Dụng",
        options,
        Box::new(|cc| Ok(Box::new(RecorderApp::new(cc)))),
    )
}
