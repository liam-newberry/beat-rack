mod analysis;
mod app;
mod atomic;
mod au;
mod audio;
mod demos;
mod engine;
mod fx;
mod guide;
mod kits;
mod logfile;
mod menu;
mod meter;
mod midi_file;
mod presets;
mod project;
mod render;
mod sounds;
mod stretch;
mod synth;
mod ui;

use eframe::egui;

const APP_NAME: &str = if env!("CARGO_PKG_VERSION_PRE").is_empty() {
    "Beat Rack"
} else {
    "Beat Rack Beta"
};

fn main() -> eframe::Result {
    logfile::install();
    if std::env::args_os().any(|arg| arg == "--safe-mode") {
        au::disable_plugins();
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 880.0])
            .with_min_inner_size([1200.0, 620.0])
            .with_title(APP_NAME)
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
