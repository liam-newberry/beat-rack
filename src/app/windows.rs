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
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Grid::new("shortcuts")
                    .num_columns(2)
                    .spacing([24.0, 8.0])
                    .show(ui, |ui| {
                        for (k, what) in rows {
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
        let mut apply = false;
        let mut save = false;
        let mut unmap = None;
        egui::Window::new("Audio & MIDI Settings").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            theme::section(ui, "Audio output");
            egui::Grid::new("audio_prefs").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Device");
                let current = self.settings.audio_device.clone().unwrap_or_else(|| "System default".into());
                egui::ComboBox::from_id_salt("dev").selected_text(current).width(240.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.audio_device, None, "System default");
                    for d in &self.device_list {
                        ui.selectable_value(&mut self.settings.audio_device, Some(d.clone()), d);
                    }
                });
                ui.end_row();
                ui.label("Buffer size");
                let label = self.settings.buffer_size.map_or("Default".to_string(), |n| format!("{n} samples ({:.1} ms)", n as f32 / self.sr * 1000.0));
                egui::ComboBox::from_id_salt("buf").selected_text(label).width(240.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.buffer_size, None, "Default");
                    for n in [64u32, 128, 256, 512, 1024, 2048] {
                        ui.selectable_value(&mut self.settings.buffer_size, Some(n), format!("{n} samples ({:.1} ms)", n as f32 / self.sr * 1000.0));
                    }
                });
                ui.end_row();
                ui.label("Now");
                ui.label(egui::RichText::new(format!("{} · {:.1} kHz · CPU {:.0}%", self.device_name, self.sr / 1000.0, self.shared.load() * 100.0)).color(theme::TEXT2));
                ui.end_row();
            });
            ui.weak("Smaller buffers feel tighter when playing live but need more CPU. If you hear crackles, go bigger.");
            if ui.button("Apply and restart audio").clicked() {
                apply = true;
            }
            ui.add_space(8.0);
            theme::section(ui, "Export");
            ui.horizontal(|ui| {
                ui.label("Sample rate");
                for (rate, name) in [(44_100, "44.1 kHz"), (48_000, "48 kHz"), (96_000, "96 kHz")] {
                    let on = self.settings.export_rate == rate || (rate == 44_100 && self.settings.export_rate == 0);
                    if ui.selectable_label(on, name).clicked() {
                        self.settings.export_rate = rate;
                        save = true;
                    }
                }
            });
            save |= ui.checkbox(&mut self.settings.export_loop, "Export only the loop region (song exports and stems)").changed();
            ui.add_space(8.0);
            theme::section(ui, "Audio input");
            let current = self.settings.input_device.clone().unwrap_or_else(|| "System default".into());
            let before = self.settings.input_device.clone();
            egui::ComboBox::from_id_salt("in_dev").selected_text(current).width(240.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.settings.input_device, None, "System default");
                for d in &self.input_list {
                    ui.selectable_value(&mut self.settings.input_device, Some(d.clone()), d);
                }
            });
            let toggled = ui.checkbox(&mut self.settings.record_stereo, "Record in stereo (inputs 1 and 2)").changed();
            if self.settings.input_device != before || toggled {
                self.settings.save();
                if self.mic_armed() {
                    self.set_mic(true); // reopen with the new choice
                }
            }
            ui.weak("Takes are saved as WAVs in ~/Music/Beat Rack/Recordings. Use headphones so the mic doesn't pick up the playback.");
            ui.add_space(8.0);
            theme::section(ui, "MIDI");
            ui.label(if self.midi_names.is_empty() { "No MIDI inputs found (connect one before launching)".to_string() } else { format!("Inputs: {}", self.midi_names.join(", ")) });
            ui.weak("Right-click any knob or fader → MIDI Learn, then move a control on your keyboard.");
            ui.horizontal(|ui| {
                ui.label("Output");
                let before = self.settings.midi_out.clone();
                egui::ComboBox::from_id_salt("midi_out").selected_text(before.clone().unwrap_or_else(|| "None".into())).width(220.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.midi_out, None, "None");
                    for d in &self.midi_outputs {
                        ui.selectable_value(&mut self.settings.midi_out, Some(d.clone()), d);
                    }
                });
                apply |= self.settings.midi_out != before;
            });
            if ui.checkbox(&mut self.settings.midi_clock, "Send MIDI clock, start and stop").changed() {
                _ = self.tx.try_send(Cmd::MidiClock(self.settings.midi_clock));
                save = true;
            }
            ui.weak("Set a channel's MIDI out in its panel to play external gear.");
            for (i, (cc, t)) in self.project.midi_map.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("CC {cc} → {}", t.name(&self.project)));
                    if ui.small_button("×").clicked() {
                        unmap = Some(i);
                    }
                });
            }
        });
        if let Some(i) = unmap {
            self.project.midi_map.remove(i);
        }
        if save {
            self.settings.save();
        }
        if apply {
            self.settings.save();
            self.restart_audio();
        }
        self.show_audio_settings = open;
    }
}
