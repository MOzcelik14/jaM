#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod dsp;
mod i18n;
mod model;
mod ui;

use app::JamApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("jaM.")
            .with_icon(std::sync::Arc::new(ui::icons::build_window_icon()))
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([920.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "jaM.",
        options,
        Box::new(|cc| Ok(Box::new(JamApp::new(cc)))),
    )
}
