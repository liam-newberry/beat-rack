use super::{App, View};
use crate::audio::{self, MidiMsg};
use crate::engine::Cmd;
use crate::project::AutoTarget;
use eframe::egui::{self, Key, Modifiers};
use std::path::PathBuf;

/// Computer-keyboard piano: two octaves, laid out like a keyboard.
const KEYMAP: [(Key, u8); 25] = [
    (Key::Z, 0),
    (Key::S, 1),
    (Key::X, 2),
    (Key::D, 3),
    (Key::C, 4),
    (Key::V, 5),
    (Key::G, 6),
    (Key::B, 7),
    (Key::H, 8),
    (Key::N, 9),
    (Key::J, 10),
    (Key::M, 11),
    (Key::Q, 12),
    (Key::Num2, 13),
    (Key::W, 14),
    (Key::Num3, 15),
    (Key::E, 16),
    (Key::R, 17),
    (Key::Num5, 18),
    (Key::T, 19),
    (Key::Num6, 20),
    (Key::Y, 21),
    (Key::Num7, 22),
    (Key::U, 23),
    (Key::I, 24),
];

impl App {
    /// Menu clicks arrive as ids. Edit commands are replayed as the equivalent key or clipboard
    /// events, so text fields and the editors handle them exactly as if typed.
    pub(super) fn handle_menu(&mut self, ctx: &egui::Context) {
        let ids: Vec<String> = self
            .menu
            .as_ref()
            .map_or(vec![], |m| m.events.try_iter().collect());
        let key = |k: Key, modifiers: Modifiers| {
            ctx.input_mut(|i| {
                i.events.push(egui::Event::Key {
                    key: k,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                })
            })
        };
        for id in ids {
            match id.as_str() {
                "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                "new" => self.new_file(),
                "open" => self.open(),
                "save" => self.save(false),
                "save_as" => self.save(true),
                "export_song" => self.export(true),
                "export_pattern" => self.export(false),
                "export_stems" => self.export_stems(false),
                "export_channels" => self.export_stems(true),
                "template" => self.open_copy(false),
                "backup" => self.open_copy(true),
                "save_template" => self.save_template(),
                "relink" => self.relink(),
                "collect" => self.collect_samples(),
                "export_m4a" => self.export_compressed("m4a"),
                "export_flac" => self.export_compressed("flac"),
                "export_mp3" => self.export_compressed("mp3"),
                "audio_settings" => {
                    self.device_list = audio::output_device_names();
                    self.input_list = audio::input_device_names();
                    self.midi_outputs = audio::midi_output_names();
                    self.show_audio_settings = true;
                }
                "import_midi" => self.import_midi(),
                "export_song_midi" => self.export_midi(true),
                "export_midi" => self.export_midi(false),
                id if id.starts_with("demo_") => {
                    let song = id[5..]
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| crate::demos::SONGS.get(i));
                    if let Some((title, make)) = song {
                        self.load_demo(*make, title.split(':').next().unwrap_or(title));
                    }
                }

                "undo" => key(Key::Z, Modifiers::COMMAND),
                "redo" => key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
                "duplicate" => key(Key::D, Modifiers::COMMAND),
                "select_all" => key(Key::A, Modifiers::COMMAND),
                "delete" => key(Key::Backspace, Modifiers::NONE),
                "copy" => ctx.input_mut(|i| i.events.push(egui::Event::Copy)),
                "cut" => ctx.input_mut(|i| i.events.push(egui::Event::Cut)),
                "paste" => {
                    let text = arboard::Clipboard::new()
                        .and_then(|mut c| c.get_text())
                        .unwrap_or_default();
                    ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
                }
                "view_playlist" => self.view = View::Playlist,
                "view_rack" => self.view = View::Rack,
                "view_piano" => self.view = View::PianoRoll,
                "view_mixer" => self.view = View::Mixer,
                "welcome" => self.show_welcome = true,
                "toggle_browser" | "patterns_panel" | "inspector_panel" | "focus_layout"
                | "reset_layout" => {
                    match id.as_str() {
                        "toggle_browser" => {
                            self.browser_tab = self.settings.hide_patterns || !self.browser_tab;
                            self.settings.hide_patterns = false;
                        }
                        "patterns_panel" => self.settings.hide_patterns ^= true,
                        "inspector_panel" => self.settings.hide_inspector ^= true,
                        action => {
                            let focus = action == "focus_layout";
                            self.settings.hide_patterns = focus;
                            self.settings.hide_inspector = focus;
                            if !focus {
                                self.playlist.px_bar = 48.;
                                self.piano.px_step = 28.;
                            }
                        }
                    }
                    self.settings.save();
                }
                "play" => self.toggle_play(),
                "rec" => self.recording ^= true,
                "song_mode" => self.set_song_mode(!self.song_mode),
                "metro" => self.set_metronome(!self.metronome),
                "count_in" => self.count_in ^= true,
                "keys" => self.typing_keys ^= true,
                "help_readme" => {
                    _ = std::process::Command::new("open")
                        .arg("https://github.com/liam-newberry/beat-rack#readme")
                        .spawn()
                }
                "float_mixer" => {
                    self.detached_mixer ^= true;
                    if !self.detached_mixer {
                        self.view = View::Mixer;
                    } else if self.view == View::Mixer {
                        self.view = View::Playlist;
                    }
                }
                "studio" => self.studio_open(0),
                "tour" => self.studio_open(4),
                "updates" => self.check_updates(),
                "help_guide" => self.open_guide(),
                "help_shortcuts" => self.show_shortcuts = true,
                "feedback" => self.studio_open(5),
                "legal" => self.show_legal = true,
                "help_log" => {
                    // Reveals the log, or its folder before anything was written.
                    let log = crate::logfile::path();
                    let mut open = std::process::Command::new("open");
                    match log.exists() {
                        true => open.arg("-R").arg(&log),
                        false => open.arg(log.parent().unwrap_or(&log)),
                    };
                    _ = open.spawn();
                }
                r => {
                    if let Some(path) = r
                        .strip_prefix("recent:")
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| self.settings.recent.get(i).cloned())
                        && self.confirm_discard()
                    {
                        self.open_path(PathBuf::from(path));
                    }
                }
            }
        }
        // Keep the menu's checkmarks in step with the toolbar.
        let state = [
            self.recording,
            self.song_mode,
            self.metronome,
            self.count_in,
            self.typing_keys,
            self.browser_tab && !self.settings.hide_patterns,
        ];
        if let Some(m) = self.menu.as_ref().filter(|_| state != self.menu_state) {
            for (item, on) in [&m.rec, &m.song, &m.metro, &m.count_in, &m.keys, &m.browser]
                .into_iter()
                .zip(state)
            {
                item.set_checked(on);
            }
            self.menu_state = state;
        }
    }

    pub(super) fn handle_input(&mut self, ctx: &egui::Context) {
        self.drain_mic();
        self.drain_meters();
        while let Ok(m) = self.midi_rx.try_recv() {
            match m {
                MidiMsg::Note { key, vel, on } => self.record(key, vel, on),
                MidiMsg::Cc { cc, value } => self.midi_cc(cc, value),
                MidiMsg::Bend { ch, x } => self.record_value(AutoTarget::Bend(ch), x),
            }
        }
        self.release_typed_notes(ctx);
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::NONE, Key::Space) {
            self.toggle_play();
        }
        if pressed(cmd | Modifiers::SHIFT, Key::Z) {
            self.redo();
        } else if pressed(cmd, Key::Z) {
            self.undo();
        }
        if pressed(cmd | Modifiers::SHIFT, Key::S) {
            self.save(true);
        } else if pressed(cmd, Key::S) {
            self.save(false);
        }
        if pressed(cmd, Key::O) {
            self.open();
        }
        if pressed(cmd, Key::N) {
            self.new_file();
        }
        for (k, v) in [
            (Key::F5, View::Playlist),
            (Key::F6, View::Rack),
            (Key::F7, View::PianoRoll),
            (Key::F9, View::Mixer),
        ] {
            if pressed(Modifiers::NONE, k) {
                self.view = v;
            }
        }
        for (i, key) in [
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F8,
            Key::F10,
            Key::F11,
            Key::F12,
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(tab) = self
                .settings
                .tool_keys
                .iter()
                .position(|&x| x == i as u8 + 1)
                && pressed(Modifiers::NONE, key)
            {
                self.studio_open(tab);
            }
        }
        if self.pad_keys(ctx) || !self.typing_keys {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = e
            else {
                continue;
            };
            if !modifiers.is_none() {
                continue;
            }
            let Some(&(_, offset)) = KEYMAP.iter().find(|(k, _)| *k == key) else {
                continue;
            };
            let note = (48 + self.key_octave * 12 + offset as i32).clamp(0, 127) as u8;
            let Some(id) = self.project.channels.get(self.sel_channel).map(|c| c.id) else {
                continue;
            };
            _ = self.tx.try_send(Cmd::NoteOn(id, note, 0.8));
            self.typed_notes.push((key, id, note));
            self.record(note, 0.8, true);
        }
        self.release_typed_notes(ctx); // a tap can start and end within one frame
    }

    /// Ends the note of each computer key that is up, on the channel and pitch it started with.
    fn release_typed_notes(&mut self, ctx: &egui::Context) {
        let (held, up): (Vec<_>, Vec<_>) = std::mem::take(&mut self.typed_notes)
            .into_iter()
            .partition(|n| ctx.input(|i| i.key_down(n.0)));
        self.typed_notes = held;
        for (_, id, note) in up {
            _ = self.tx.try_send(Cmd::NoteOff(id, note));
            self.record(note, 0.8, false);
        }
    }
}
