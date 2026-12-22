//! The toolbar: view switcher, transport, the position/tempo display and input toggles.

use super::theme::{self, Glyph};
use crate::app::{App, View};
use crate::project::{self, AutoTarget};
use eframe::egui::{self, Align, Layout, UiBuilder, pos2, vec2};
use std::sync::atomic::Ordering;

const RECORD_HINT: &str = "Record notes into the current pattern, or, in song mode with Input \
                           armed, record audio (⌘R)";
/// Height of the tallest LCD column (caption, gap and the mode control).
const LCD_ROW_HEIGHT: f32 = 40.0;
/// Height of the row each LCD control sits in, and the gap under its caption.
const LCD_SLOT: f32 = 26.0;
const LCD_GAP: f32 = 3.0;
const HELP_HINT: &str = "Open the User Guide";
const KEYS_HINT: &str = "Play the selected channel with Z–M and Q–I";
const INPUT_HINT: &str =
    "Arm the audio input. In song mode, Record + Play captures a take onto the playlist";
const MONITOR_HINT: &str = "Hear the input through the output. Use headphones, or the speakers \
                            will feed back into the mic";
const COUNT_IN_HINT: &str = "One bar of clicks before recording";
const TEMPO_HINT: &str = "Drag or double-click to change the tempo. Right-click → Create \
                          automation clip for tempo changes in the song";
const TAP_HINT: &str = "Click in time with the music to set the tempo";
const TIME_SIG_HINT: &str = "Opening time signature (also used by patterns). Right-click the \
                             playlist ruler to change it mid-song. Clips stay on their bar \
                             numbers.";

/// The toolbar doubles as the title bar: drag it to move the window, double-click to zoom.
pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let row = ui.available_rect_before_wrap();
    let bg = ui.interact(
        row,
        ui.scope_id().with("titlebar"),
        egui::Sense::click_and_drag(),
    );
    if bg.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if bg.double_clicked() {
        let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
    }
    let ltr = Layout::left_to_right(Align::Center);

    // Leave room for the window's close/minimize/zoom buttons.
    let left = egui::Rect::from_min_max(
        row.min + vec2(80.0, 0.0),
        pos2(row.center().x - 290.0, row.max.y),
    );
    ui.scope_builder(UiBuilder::new().max_rect(left).layout(ltr), |ui| {
        let views = [
            (View::Playlist, "Playlist"),
            (View::Rack, "Channel Rack"),
            (View::PianoRoll, "Piano Roll"),
            (View::Mixer, "Mixer"),
        ];
        if left.width() < 365. {
            egui::ComboBox::from_id_salt("compact_view")
                .width(122.)
                .selected_text(views.iter().find(|v| v.0 == app.view).unwrap().1)
                .show_ui(ui, |ui| {
                    for (view, label) in views {
                        ui.selectable_value(&mut app.view, view, label);
                    }
                })
                .response
                .on_hover_text("Switch editors with F5, F6, F7 or F9");
        } else {
            theme::segmented(ui, &mut app.view, &views);
        }
    });

    let center = egui::Rect::from_center_size(row.center(), vec2(560.0, row.height()));
    ui.scope_builder(UiBuilder::new().max_rect(center).layout(ltr), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if theme::transport_button(ui, Glyph::ToStart, false, theme::TEXT)
            .on_hover_text("Back to the start")
            .clicked()
        {
            app.song_from = 0;
            app.paused_at = None;
            if app.playing {
                app.play();
            }
        }
        let glyph = if app.playing {
            Glyph::Stop
        } else {
            Glyph::Play
        };
        if theme::transport_button(ui, glyph, app.playing, theme::GREEN)
            .on_hover_text("Play / stop (Space). Play carries on from where you stopped")
            .clicked()
        {
            app.toggle_play();
        }
        if theme::transport_button(ui, Glyph::Record, app.recording, theme::RED)
            .on_hover_text(RECORD_HINT)
            .clicked()
        {
            app.recording ^= true;
        }
        ui.add_space(8.0);
        lcd(app, ui);
    });

    let right = egui::Rect::from_min_max(
        pos2(row.center().x + 290.0, row.min.y),
        row.max - vec2(4.0, 0.0),
    );
    let rtl = Layout::right_to_left(Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(right).layout(rtl), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if ui.button("?").on_hover_text(HELP_HINT).clicked() {
            app.open_guide();
        }
        if right.width() < 450. {
            let label = if app.mic_armed() {
                "Input armed"
            } else {
                "Options"
            };
            ui.menu_button(label, |ui| options(app, ui))
                .response
                .on_hover_text("Typing keyboard, recording input, monitoring and click");
        } else {
            options(app, ui);
        }
    });
}

fn options(app: &mut App, ui: &mut egui::Ui) {
    if app.typing_keys {
        ui.add(
            egui::DragValue::new(&mut app.key_octave)
                .range(-3..=4)
                .prefix("Oct "),
        );
    }
    theme::pill_toggle(ui, &mut app.typing_keys, "Keys").on_hover_text(KEYS_HINT);
    let mut armed = app.mic_armed();
    if theme::pill_toggle(ui, &mut armed, "Input")
        .on_hover_text(INPUT_HINT)
        .changed()
    {
        app.set_mic(armed);
    }
    if app.mic_armed() {
        let mut mon = app.shared.monitor_on.load(Ordering::Relaxed);
        if theme::pill_toggle(ui, &mut mon, "Monitor")
            .on_hover_text(MONITOR_HINT)
            .changed()
        {
            app.shared.monitor_on.store(mon, Ordering::Relaxed);
        }
    }
    theme::pill_toggle(ui, &mut app.count_in, "Count-in").on_hover_text(COUNT_IN_HINT);
    let mut metro = app.metronome;
    if theme::pill_toggle(ui, &mut metro, "Metronome")
        .on_hover_text("Hear a click on each beat during playback")
        .changed()
    {
        app.set_metronome(metro);
    }
}

/// The black transport display: position, tempo, swing, pattern/song mode.
fn lcd(app: &mut App, ui: &mut egui::Ui) {
    let caption = |ui: &mut egui::Ui, t: &str| {
        ui.label(
            egui::RichText::new(t)
                .size(9.0)
                .color(theme::TEXT3)
                .strong(),
        )
    };
    egui::Frame::new()
        .fill(theme::LCD)
        .corner_radius(9)
        // Shifts the centered box down 1px to line up with the buttons beside it.
        .outer_margin(egui::Margin {
            top: 2,
            ..Default::default()
        })
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 3,
            bottom: 6,
        })
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(46, 46, 50)))
        .show(ui, |ui| {
            // `horizontal` sizes its row from this up front. The columns are taller than the
            // default row, so without it they hang below the middle and the box sits low.
            let widget_height = ui.spacing().interact_size.y;
            ui.spacing_mut().interact_size.y = LCD_ROW_HEIGHT;
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = widget_height;
                ui.spacing_mut().item_spacing = egui::vec2(16.0, 0.0);
                let counting = app.shared.counting_in.load(Ordering::Relaxed);
                let p = &app.project;
                let pos = if app.playing {
                    app.shared.pos()
                } else if app.song_mode {
                    app.paused_at.unwrap_or_else(|| p.at(app.song_from as f64))
                } else {
                    0.0
                };
                // The bar the position is in, the steps into it, and that bar's beat length.
                let (n, into, beat) = if app.song_mode {
                    let n = (p.bar_at(pos) + 1e-6).floor().max(0.0);
                    (
                        n as u32,
                        (pos - p.at(n)).max(0.0),
                        project::beat_steps(p.sig_at(n as u32)),
                    )
                } else {
                    ((pos / p.bar()) as u32, pos % p.bar(), p.beat())
                };
                let text = if counting {
                    "COUNT".to_string()
                } else {
                    format!(
                        "{}.{}.{}",
                        n + 1,
                        (into / beat) as u32 + 1,
                        (into % beat) as u32 + 1
                    )
                };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = LCD_GAP;
                    caption(ui, "POSITION");
                    slot(ui, |ui| {
                        // Reserve the widest readout so the box doesn't resize as bars count up.
                        let widest = ui.ctx().fonts_mut(|f| {
                            let font = egui::FontId::monospace(19.0);
                            f.layout_no_wrap("000.0.0".into(), font, theme::TEXT)
                                .size()
                                .x
                        });
                        ui.set_min_width(widest);
                        let color = if counting { theme::ORANGE } else { theme::TEXT };
                        theme::lcd_text(ui, &text, 19.0, color);
                    });
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = LCD_GAP;
                    // A default-height row is taller than the other columns' captions and pushes
                    // the tempo off the bottom of the toolbar; `horizontal` reads this up front.
                    ui.spacing_mut().interact_size.y = 11.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        caption(ui, "TEMPO");
                        tap_button(app, ui);
                    });
                    slot(ui, |ui| {
                        let w = &mut ui.visuals_mut().widgets;
                        w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                        w.inactive.bg_fill = egui::Color32::TRANSPARENT;
                        w.hovered.weak_bg_fill = egui::Color32::from_white_alpha(12);
                        ui.style_mut().override_font_id = Some(egui::FontId::monospace(19.0));
                        ui.spacing_mut().button_padding = egui::vec2(0.0, 0.0);
                        let bpm = ui
                            .add(
                                egui::DragValue::new(&mut app.project.bpm)
                                    .range(40.0..=300.0)
                                    .speed(0.2)
                                    .fixed_decimals(1),
                            )
                            .on_hover_text(TEMPO_HINT);
                        super::automatable(bpm, &mut app.auto_request, AutoTarget::Tempo);
                    });
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = LCD_GAP;
                    caption(ui, "TIME");
                    slot(ui, |ui| time_signature(app, ui));
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = LCD_GAP;
                    caption(ui, "SWING");
                    slot(ui, |ui| {
                        ui.spacing_mut().slider_width = 64.0;
                        let swing = egui::Slider::new(&mut app.project.swing, 0.0..=1.0);
                        ui.add(swing.show_value(false))
                            .on_hover_text("Delay alternating sixteenth notes to add swing");
                    });
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = LCD_GAP;
                    caption(ui, "MODE");
                    slot(ui, |ui| {
                        let mut song = app.song_mode;
                        if theme::segmented(ui, &mut song, &[(false, "PAT"), (true, "SONG")]) {
                            app.set_song_mode(song);
                        }
                    });
                });
            });
        });
}

/// A fixed-height row for one LCD control, so every column's control is centered on the same line.
fn slot(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // `horizontal` sizes its row from this up front, so it is set around the call.
    let height = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = LCD_SLOT;
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = height;
        add(ui);
    });
    ui.spacing_mut().interact_size.y = height;
}

fn time_signature(app: &mut App, ui: &mut egui::Ui) {
    let (n, d) = app.project.time_sig;
    egui::ComboBox::from_id_salt("time_sig")
        .width(52.0)
        .selected_text(format!("{n}/{d}"))
        .show_ui(ui, |ui| {
            for t in project::TIME_SIGS {
                ui.selectable_value(&mut app.project.time_sig, t, format!("{}/{}", t.0, t.1));
            }
        })
        .response
        .on_hover_text(TIME_SIG_HINT);
}

/// "TAP": click it in time and the tempo follows.
fn tap_button(app: &mut App, ui: &mut egui::Ui) {
    let text = egui::RichText::new("TAP")
        .size(9.0)
        .strong()
        .color(theme::BLUE);
    let tap = egui::Label::new(text)
        .selectable(false)
        .sense(egui::Sense::click());
    let resp = ui
        .add(tap)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(TAP_HINT);
    if resp.clicked() {
        let now = ui.input(|i| i.time);
        let id = egui::Id::unique("tap_tempo");
        if let Some(bpm) = ui.data_mut(|d| tap_tempo(d.get_temp_mut_or_default(id), now)) {
            app.project.bpm = bpm;
        }
    }
}

/// Taps further apart than this many seconds start a new count.
const TAP_RESET: f64 = 2.0;

/// Adds a tap at `now` (seconds) to `taps`; from the second on, returns the tempo they beat out.
fn tap_tempo(taps: &mut Vec<f64>, now: f64) -> Option<f32> {
    if taps.last().is_some_and(|&t| now - t > TAP_RESET) {
        taps.clear();
    }
    taps.push(now);
    // Eight taps average out a shaky hand and still follow a change of tempo.
    if taps.len() > 8 {
        taps.remove(0);
    }
    let span = taps.last()? - taps.first()?;
    let bpm = 60.0 * (taps.len() - 1) as f64 / span;
    (span > 0.0).then(|| bpm.round().clamp(40.0, 300.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::tap_tempo;

    #[test]
    fn taps_beat_out_the_tempo() {
        let mut taps = vec![];
        assert_eq!(tap_tempo(&mut taps, 10.0), None, "one tap is no tempo yet");
        assert_eq!(tap_tempo(&mut taps, 10.5), Some(120.0));
        tap_tempo(&mut taps, 11.0);
        assert_eq!(
            tap_tempo(&mut taps, 11.6),
            Some(113.0),
            "the average gap, rounded"
        );
        assert_eq!(
            tap_tempo(&mut taps, 20.0),
            None,
            "a pause starts a new count"
        );
        let mut tempo = None;
        for k in 1..8 {
            tempo = tap_tempo(&mut taps, 20.0 + 0.25 * k as f64);
        }
        assert_eq!(tempo, Some(240.0));
        for k in 1..=8 {
            tempo = tap_tempo(&mut taps, 21.75 + 0.5 * k as f64);
        }
        assert_eq!(tempo, Some(120.0), "only the last eight taps count");
        assert_eq!(
            tap_tempo(&mut vec![0.0], 0.1),
            Some(300.0),
            "within the tempo range"
        );
    }
}
