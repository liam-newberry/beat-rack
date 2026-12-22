pub mod browser;
pub mod mixer;
pub mod piano_roll;
pub mod playlist;
pub mod rack;
pub mod side;
pub mod theme;
pub mod toolbar;

use crate::project::AutoTarget;
use eframe::egui::{self, Color32};

fn editor_zoom(ui: &mut egui::Ui, key: &str, target: &mut f32, min: f32, max: f32) -> f32 {
    if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
        let delta = ui.input_mut(|i| {
            if i.modifiers.alt {
                std::mem::take(&mut i.smooth_scroll_delta.y)
            } else {
                0.
            }
        });
        *target = (*target * (delta * 0.004).exp()).clamp(min, max);
    }
    ui.ctx()
        .animate_value_with_time(ui.scope_id().with(key), *target, 0.12)
}

pub fn accent(app: &crate::app::App) -> Color32 {
    theme::swatch(app.settings.accent).unwrap_or(theme::ORANGE)
}

/// Keep every Audio Unit control accessible while limiting per-frame slider work.
fn parameter_page<'a>(
    ui: &mut egui::Ui,
    id: egui::Id,
    info: &'a [crate::au::ParamInfo],
    filter: &str,
) -> Vec<&'a crate::au::ParamInfo> {
    const PAGE: usize = 32;
    let needle = filter.trim().to_lowercase();
    let matches = info
        .iter()
        .filter(|i| needle.is_empty() || i.name.to_lowercase().contains(&needle))
        .collect::<Vec<_>>();
    let key = id.with("parameter_page");
    let (old, mut page) = ui
        .data(|d| d.get_temp::<(String, usize)>(key))
        .unwrap_or_default();
    let pages = matches.len().div_ceil(PAGE);
    if old != needle || page >= pages {
        page = 0;
    }
    if pages > 1 {
        ui.horizontal(|ui| {
            if ui.add_enabled(page > 0, egui::Button::new("‹")).clicked() {
                page = page.saturating_sub(1);
            }
            ui.label(format!("{} / {}", page + 1, pages));
            if ui
                .add_enabled(page + 1 < pages, egui::Button::new("›"))
                .clicked()
            {
                page += 1;
            }
        });
    } else if matches.is_empty() && !info.is_empty() {
        ui.weak("No matching parameters");
    }
    ui.data_mut(|d| d.insert_temp(key, (needle, page)));
    matches.into_iter().skip(page * PAGE).take(PAGE).collect()
}

pub fn key_name(key: u8) -> String {
    const N: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", N[key as usize % 12], key as i32 / 12 - 1)
}

pub fn is_black(key: u8) -> bool {
    matches!(key % 12, 1 | 3 | 6 | 8 | 10)
}

/// A stable, distinct color per pattern.
pub fn hue(i: usize) -> Color32 {
    theme::color_for(i)
}

pub fn snap_round(x: f64, snap: f64) -> f64 {
    if snap > 0.0 {
        (x / snap).round() * snap
    } else {
        x
    }
}

pub fn snap_floor(x: f64, snap: f64) -> f64 {
    if snap > 0.0 {
        (x / snap).floor() * snap
    } else {
        x
    }
}

/// What a right-click on an automatable control asked for.
#[derive(Clone, Copy)]
pub enum ControlAction {
    Automate(AutoTarget),
    Learn(AutoTarget),
    /// The control is being moved, for recording automation.
    Touch(AutoTarget),
}

/// Adds "Create automation clip" and "MIDI Learn" to a control's right-click menu.
pub fn automatable(
    resp: egui::Response,
    req: &mut Option<ControlAction>,
    target: AutoTarget,
) -> egui::Response {
    if resp.changed() || resp.dragged() {
        *req = Some(ControlAction::Touch(target));
    }
    resp.context_menu(|ui| {
        if ui.button("Create automation clip").clicked() {
            *req = Some(ControlAction::Automate(target));
        }
        if ui
            .button("MIDI Learn")
            .on_hover_text("Then move a knob or fader on your MIDI controller")
            .clicked()
        {
            *req = Some(ControlAction::Learn(target));
        }
    });
    resp
}

/// Shortcut keys shared by the piano roll and playlist editors.
pub struct EditKeys {
    pub all: bool,
    pub copy: bool,
    pub paste: bool,
    pub duplicate: bool,
    pub delete: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub shift: bool,
}

pub fn edit_keys(ui: &egui::Ui) -> EditKeys {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    if ctx.egui_wants_keyboard_input() {
        return EditKeys {
            all: false,
            copy: false,
            paste: false,
            duplicate: false,
            delete: false,
            up: false,
            down: false,
            left: false,
            right: false,
            shift: false,
        };
    }
    let cmd = Modifiers::COMMAND;
    ctx.input_mut(|i| {
        let shift = i.modifiers.shift;
        let arrow = |i: &mut egui::InputState, k| {
            i.consume_key(Modifiers::SHIFT, k) || i.consume_key(Modifiers::NONE, k)
        };
        EditKeys {
            all: i.consume_key(cmd, Key::A),
            // macOS delivers ⌘C/⌘V as clipboard events rather than key presses.
            copy: i.consume_key(cmd, Key::C)
                || i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            paste: i.consume_key(cmd, Key::V)
                || i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
            duplicate: i.consume_key(cmd, Key::D) || i.consume_key(cmd, Key::B),
            delete: i.consume_key(Modifiers::NONE, Key::Delete)
                || i.consume_key(Modifiers::NONE, Key::Backspace),
            up: arrow(i, Key::ArrowUp),
            down: arrow(i, Key::ArrowDown),
            left: arrow(i, Key::ArrowLeft),
            right: arrow(i, Key::ArrowRight),
            shift,
        }
    })
}
