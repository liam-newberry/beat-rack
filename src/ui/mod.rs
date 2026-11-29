pub mod mixer;
pub mod piano_roll;
pub mod playlist;
pub mod rack;
pub mod side;

use eframe::egui::{Color32, ecolor::Hsva};

pub const ACCENT: Color32 = Color32::from_rgb(255, 140, 40);

pub fn key_name(key: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[key as usize % 12], key as i32 / 12 - 1)
}

pub fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// A stable, distinct color per pattern.
pub fn hue(i: usize) -> Color32 {
    Hsva::new((i as f32 * 0.137 + 0.05) % 1.0, 0.5, 0.75, 1.0).into()
}

pub fn snap_round(x: f64, snap: f64) -> f64 {
    if snap > 0.0 { (x / snap).round() * snap } else { x }
}

pub fn snap_floor(x: f64, snap: f64) -> f64 {
    if snap > 0.0 { (x / snap).floor() * snap } else { x }
}
