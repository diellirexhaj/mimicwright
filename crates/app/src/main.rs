#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Mimicwright").with_inner_size([1600.0, 900.0]).with_min_inner_size([1280.0, 720.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("Mimicwright", options, Box::new(|c| Ok(Box::new(mimicwright::app::App::with_look(&c.egui_ctx, false)))))
}
