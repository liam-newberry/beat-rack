mod app;
mod audio;
mod engine;
mod fx;
mod project;
mod sounds;
mod synth;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 860.0]).with_min_inner_size([960.0, 560.0]).with_title("Beat Rack"),
        ..Default::default()
    };
    eframe::run_native(
        "Beat Rack",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(app::App::new(&cc.egui_ctx)))
        }),
    )
}
