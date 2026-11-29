mod app;
#[allow(dead_code)] // shortcut: feasibility spike, not wired into the engine yet; remove once channels and mixer slots use it.
mod au;
mod audio;
mod engine;
mod fx;
mod kits;
mod menu;
mod project;
mod sounds;
mod synth;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 880.0])
            .with_min_inner_size([1200.0, 620.0])
            .with_title("Beat Rack")
            // Unified toolbar: content runs under a transparent title bar, like Apple's pro apps.
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false),
        ..Default::default()
    };
    eframe::run_native(
        "Beat Rack",
        options,
        Box::new(|cc| {
            ui::theme::install(&cc.egui_ctx);
            Ok(Box::new(app::App::new(&cc.egui_ctx)))
        }),
    )
}
