#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;
mod io;
mod view;
mod app;

use app::AlignApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    // Load the window icon (used by Linux/Windows; macOS uses the .icns from the bundle).
    let icon = eframe::icon_data::from_png_bytes(
        include_bytes!("../assets/icon_512.png")
    ).expect("failed to load window icon");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 650.0])
            .with_title("kvick")
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "Kvick",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(AlignApp::default()))
        }),
    )
}
