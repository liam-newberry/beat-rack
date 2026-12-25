use super::App;
use crate::engine::Cmd;
use crate::ui::theme;
use eframe::egui;

impl App {
    pub(super) fn shortcuts_window(&mut self, ctx: &egui::Context) {
        let rows = [
            ("Space", "Play / stop"),
            ("⌘N  ⌘O  ⌘S  ⇧⌘S", "New, open, save, save as"),
            ("⌘E  ⇧⌘E", "Export song / pattern"),
            ("⌘Z  ⇧⌘Z", "Undo / redo"),
            (
                "⌘A  ⌘C  ⌘V  ⌘D  ⌫",
                "Select all, copy, paste, duplicate, delete",
            ),
            ("⇧-drag", "Box select (piano roll, playlist)"),
            ("Right-drag", "Erase notes / delete clips"),
            ("↑ ↓  (⇧)", "Transpose selection (by octave)"),
            ("← →", "Nudge selection"),
            ("F5  F6  F7  F9", "Playlist, rack, piano roll, mixer"),
            ("⌘R", "Record"),
            ("Right-click a control", "Create automation clip"),
        ];
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut self.show_shortcuts)
            .default_size([450., 700.])
            .vscroll(true)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.collapsing("Customize Studio Tools shortcuts", |ui| {
                    let names = ["Off", "F1", "F2", "F3", "F4", "F8", "F10", "F11", "F12"];
                    ui.weak("Choosing an occupied key moves it to the new tool.");
                    if ui.small_button("Clear custom bindings").clicked() {
                        self.settings.tool_keys = [0; 6];
                        self.settings.save();
                    }
                    for (i, label) in super::studio::TABS.iter().enumerate() {
                        let current = self.settings.tool_keys[i];
                        egui::ComboBox::from_label(*label)
                            .selected_text(*names.get(current as usize).unwrap_or(&"Off"))
                            .show_ui(ui, |ui| {
                                for (n, name) in names.iter().enumerate() {
                                    let owner = self
                                        .settings
                                        .tool_keys
                                        .iter()
                                        .position(|&v| v == n as u8 && n != 0);
                                    let title = match owner {
                                        Some(j) if j != i => {
                                            format!("{name} · {}", super::studio::TABS[j])
                                        }
                                        _ => name.to_string(),
                                    };
                                    if ui.selectable_label(current == n as u8, title).clicked() {
                                        for old in &mut self.settings.tool_keys {
                                            if *old == n as u8 {
                                                *old = 0;
                                            }
                                        }
                                        self.settings.tool_keys[i] = n as u8;
                                        self.settings.save();
                                        ui.close();
                                    }
                                }
                            });
                    }
                });
                let id = ui.scope_id().with("shortcut_query");
                let mut query = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                ui.add(egui::TextEdit::singleline(&mut query).hint_text("Find a key or action"));
                let needle = query.trim().to_lowercase();
                ui.data_mut(|d| d.insert_temp(id, query));
                egui::Grid::new("shortcuts")
                    .num_columns(2)
                    .spacing([24.0, 8.0])
                    .show(ui, |ui| {
                        for (k, what) in rows {
                            if !needle.is_empty()
                                && !format!("{k} {what}").to_lowercase().contains(&needle)
                            {
                                continue;
                            }
                            ui.label(egui::RichText::new(k).monospace().color(theme::TEXT));
                            ui.label(egui::RichText::new(what).color(theme::TEXT2));
                            ui.end_row();
                        }
                    });
            });
    }

    pub(super) fn audio_settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_audio_settings {
            return;
        }
        let mut open = true;
        let (mut apply, mut save) = (false, false);
        egui::Window::new("Audio & MIDI Settings")
            .default_size([520., 780.])
            .vscroll(true)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                apply |= self.output_settings(ui);
                ui.add_space(8.0);
                save |= self.export_settings(ui);
                ui.add_space(8.0);
                self.input_settings(ui);
                ui.add_space(8.0);
                let (midi_apply, midi_save) = self.midi_settings(ui);
                apply |= midi_apply;
                save |= midi_save;
                theme::section(ui, "Appearance");
                let speed = self.settings.scroll_speed.get_or_insert(1.);
                save |= ui
                    .add(
                        egui::Slider::new(speed, 0.25..=3.)
                            .text("Editor scrolling")
                            .suffix("×"),
                    )
                    .on_hover_text("Playlist and piano roll scroll speed")
                    .changed();
                ui.horizontal(|ui| {
                    for (i, name) in theme::THEMES.iter().enumerate() {
                        if ui
                            .selectable_value(&mut self.settings.theme, i, *name)
                            .changed()
                        {
                            theme::apply(ctx, i);
                            save = true;
                        }
                    }
                });
                ui.label("Rack and piano roll accent");
                let before = self.settings.accent;
                theme::color_picker(ui, &mut self.settings.accent);
                save |= before != self.settings.accent;
            });
        if save || apply {
            self.settings.save();
        }
        if apply {
            self.restart_audio();
        }
        self.show_audio_settings = open;
    }

    /// Output device and buffer size. True when they should be applied.
    fn output_settings(&mut self, ui: &mut egui::Ui) -> bool {
        theme::section(ui, "Audio output");
        let sr = self.sr;
        let size = |n: u32| format!("{n} samples ({:.1} ms)", n as f32 / sr * 1000.0);
        egui::Grid::new("audio_prefs")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Device");
                let device = &mut self.settings.audio_device;
                choice_menu(ui, "dev", "System default", device, &self.device_list);
                ui.end_row();
                ui.label("Buffer size");
                let label = self.settings.buffer_size.map_or("Default".into(), size);
                egui::ComboBox::from_id_salt("buf")
                    .selected_text(label)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        let buffer = &mut self.settings.buffer_size;
                        ui.selectable_value(buffer, None, "Default");
                        for n in [64u32, 128, 256, 512, 1024, 2048] {
                            ui.selectable_value(buffer, Some(n), size(n));
                        }
                    });
                ui.end_row();
                ui.label("Now");
                let cpu = self.shared.load() * 100.0;
                let now = format!(
                    "{} · {:.1} kHz · CPU {cpu:.0}%",
                    self.device_name,
                    sr / 1000.0
                );
                ui.label(egui::RichText::new(now).color(theme::TEXT2));
                ui.end_row();
            });
        ui.weak(
            "Smaller buffers feel tighter when playing live but need more CPU. \
             If you hear crackles, go bigger.",
        );
        ui.button("Apply and restart audio").clicked()
    }

    /// Export sample rate and range. True when one changed.
    fn export_settings(&mut self, ui: &mut egui::Ui) -> bool {
        theme::section(ui, "Export");
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Sample rate");
            for (rate, name) in [(44_100, "44.1 kHz"), (48_000, "48 kHz"), (96_000, "96 kHz")] {
                let current = self.settings.export_rate;
                let on = current == rate || (rate == 44_100 && current == 0);
                if ui.selectable_label(on, name).clicked() {
                    self.settings.export_rate = rate;
                    changed = true;
                }
            }
        });
        changed |= ui
            .checkbox(
                &mut self.settings.normalize,
                "Normalize song and pattern peaks to −1 dBFS",
            )
            .on_hover_text("Uses a temporary file. Stems keep their original relative levels.")
            .changed();
        ui.horizontal_wrapped(|ui| {
            ui.label("WAV");
            for (bits, name) in [(16, "16-bit"), (24, "24-bit"), (32, "32-bit float")] {
                let current = if self.settings.wav_bits == 0 {
                    24
                } else {
                    self.settings.wav_bits
                };
                if ui.selectable_label(current == bits, name).clicked() {
                    self.settings.wav_bits = bits;
                    changed = true;
                }
            }
            changed |= ui
                .add_enabled(
                    self.settings.wav_bits != 32,
                    egui::Checkbox::new(&mut self.settings.dither, "TPDF dither"),
                )
                .on_hover_text(
                    "Adds low-level triangular noise before integer WAV quantization. \
                     Leave off for floating point.",
                )
                .changed();
        });
        let loop_only = "Export only the loop region (song exports and stems)";
        changed
            | ui.checkbox(&mut self.settings.export_loop, loop_only)
                .changed()
    }

    /// The recording input. An armed input reopens with a new choice straight away.
    fn input_settings(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, "Audio input");
        let before = self.settings.input_device.clone();
        let device = &mut self.settings.input_device;
        choice_menu(ui, "in_dev", "System default", device, &self.input_list);
        let stereo = "Record in stereo (inputs 1 and 2)";
        let toggled = ui
            .checkbox(&mut self.settings.record_stereo, stereo)
            .changed();
        let offset = ui
            .add_enabled(
                !self.playing,
                egui::DragValue::new(&mut self.settings.recording_offset_ms)
                    .range(-500..=500)
                    .prefix("Recording offset  ")
                    .suffix(" ms"),
            )
            .on_hover_text(
                "Fine correction after device compensation. Positive shifts recorded audio later.",
            )
            .changed();
        if offset {
            self.settings.save();
        }
        if self.settings.input_device != before || toggled {
            self.settings.save();
            if self.mic_armed() {
                self.set_mic(true);
            }
        }
        ui.weak(
            "Takes are saved as WAVs in ~/Music/Beat Rack/Recordings. \
             Use headphones so the mic doesn't pick up the playback.",
        );
    }

    /// MIDI inputs, output, clock and learned controls. Returns (apply, save).
    fn midi_settings(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        theme::section(ui, "MIDI");
        ui.label(if self.midi_names.is_empty() {
            "No MIDI inputs found (connect one before launching)".to_string()
        } else {
            format!("Inputs: {}", self.midi_names.join(", "))
        });
        ui.weak(
            "Right-click any knob or fader → MIDI Learn, then move a control on your keyboard.",
        );
        let before = self.settings.midi_out.clone();
        ui.horizontal(|ui| {
            ui.label("Output");
            let out = &mut self.settings.midi_out;
            choice_menu(ui, "midi_out", "None", out, &self.midi_outputs);
        });
        let apply = self.settings.midi_out != before;
        let clock = "Send MIDI clock, start and stop";
        let save = ui.checkbox(&mut self.settings.midi_clock, clock).changed();
        if save {
            _ = self.tx.try_send(Cmd::MidiClock(self.settings.midi_clock));
        }
        ui.weak("Set a channel's MIDI out in its panel to play external gear.");
        let mut unmap = None;
        let mut reassign = None;
        egui::ScrollArea::vertical()
            .id_salt("cc_assignments")
            .max_height(114.)
            .show(ui, |ui| {
                for (i, &(cc, t)) in self.project.midi_map.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut value = cc;
                        if ui
                            .add(
                                egui::DragValue::new(&mut value)
                                    .range(0..=127)
                                    .speed(0.2)
                                    .prefix("CC "),
                            )
                            .changed()
                        {
                            reassign = Some((i, value));
                        }
                        ui.label(format!("→ {}", t.name(&self.project)));
                        if ui.small_button("Learn").clicked() {
                            self.learning = Some(t);
                            self.status =
                                "Move the replacement control on your MIDI device.".into();
                        }
                        if ui.small_button("×").clicked() {
                            unmap = Some(i);
                        }
                    });
                }
            });
        if let Some((i, value)) = reassign {
            self.project.midi_map[i].0 = value;
        }
        if self.learning.is_some() && ui.button("Cancel MIDI Learn").clicked() {
            self.learning = None;
        }
        if let Some(i) = unmap {
            self.project.midi_map.remove(i);
        }
        (apply, save)
    }
}

/// A menu picking one of `names`, or `none` (the system default, or nothing) for no choice.
fn choice_menu(
    ui: &mut egui::Ui,
    id: &str,
    none: &str,
    choice: &mut Option<String>,
    names: &[String],
) {
    let current = choice.clone().unwrap_or_else(|| none.into());
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(240.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(choice, None, none);
            for d in names {
                ui.selectable_value(choice, Some(d.clone()), d);
            }
        });
}
