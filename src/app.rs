use crate::audio::{self, MidiNote};
use crate::engine::{Cmd, Garbage, Shared, Snapshot};
use crate::fx::{FxKind, FxState};
use crate::project::{AudioClip, AutoTarget, Automation, BAR, Clip, Instrument, MAX_FX, MIXER_TRACKS, Note, PLAYLIST_ROWS, Pattern, Project, SamplerParams, SynthParams};
use crate::sounds::{self, Sample};
use crate::menu::NativeMenu;
use crate::ui::{self, browser::BrowserState, piano_roll::PianoState, playlist::PlaylistState, theme};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use eframe::egui::{self, Key, Modifiers};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Playlist,
    Rack,
    PianoRoll,
    Mixer,
}

/// Computer-keyboard piano: two octaves, laid out like a keyboard.
const KEYMAP: [(Key, u8); 25] = [
    (Key::Z, 0), (Key::S, 1), (Key::X, 2), (Key::D, 3), (Key::C, 4), (Key::V, 5), (Key::G, 6), (Key::B, 7), (Key::H, 8), (Key::N, 9),
    (Key::J, 10), (Key::M, 11), (Key::Q, 12), (Key::Num2, 13), (Key::W, 14), (Key::Num3, 15), (Key::E, 16), (Key::R, 17), (Key::Num5, 18),
    (Key::T, 19), (Key::Num6, 20), (Key::Y, 21), (Key::Num7, 22), (Key::U, 23), (Key::I, 24),
];

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub recent: Vec<String>,
    pub browser_root: Option<String>,
}

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Application Support/Beat Rack")
}

fn autosave_path() -> PathBuf {
    data_dir().join("autosave.beatrack")
}

const AUTOSAVE_EVERY: Duration = Duration::from_secs(60);

pub struct App {
    pub project: Project,
    committed: Project,
    saved: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    sent: Option<Project>,
    fx_sent: [[Option<FxKind>; MAX_FX]; MIXER_TRACKS],
    cache: HashMap<String, Arc<Sample>>,
    empty: Arc<Sample>,
    pub view: View,
    pub sel_channel: usize,
    pub cur_pattern: usize,
    pub sel_track: usize,
    pub song_mode: bool,
    pub playing: bool,
    pub recording: bool,
    pub typing_keys: bool,
    pub key_octave: i32,
    pub song_from: u32,
    pub piano: PianoState,
    pub playlist: PlaylistState,
    pub browser: BrowserState,
    pub browser_tab: bool,
    pub settings: Settings,
    pub note_clip: Vec<Note>,
    pub clip_clip: Vec<Clip>,
    pub auto_request: Option<AutoTarget>,
    pub metronome: bool,
    pub count_in: bool,
    peaks: HashMap<String, Arc<Vec<f32>>>,
    last_autosave: Instant,
    menu: Option<NativeMenu>,
    menu_state: [bool; 6],
    show_shortcuts: bool,
    pub meters: [f32; MIXER_TRACKS * 2],
    pub shared: Arc<Shared>,
    tx: SyncSender<Cmd>,
    garbage: Receiver<Garbage>,
    audio_ok: bool,
    sr: f32,
    midi_rx: Receiver<MidiNote>,
    sel_ch_id: Arc<AtomicU32>,
    rec_pending: HashMap<u8, (f64, f32)>,
    path: Option<PathBuf>,
    pub status: String,
    export_rx: Option<Receiver<String>>,
    title: String,
    _stream: Option<cpal::Stream>,
    _midi: Vec<midir::MidiInputConnection<()>>,
}

/// "builtin:Trap Hard/Kick" → "Kick"; "/path/to/Snare 2.wav" → "Snare 2".
pub fn display_name(source: &str) -> String {
    match source.strip_prefix("builtin:") {
        Some(b) => b.rsplit('/').next().unwrap_or(b).to_string(),
        None => Path::new(source).file_stem().map_or("Sample".into(), |n| n.to_string_lossy().to_string()),
    }
}

fn new_project() -> Project {
    let mut p = Project::empty();
    for name in ["Kick", "Clap", "Closed Hat", "Snare"] {
        p.add_channel(name, Instrument::Sampler(SamplerParams::new(format!("builtin:Trap Hard/{name}"))), 0);
    }
    p.add_channel("Synth", Instrument::Synth(SynthParams::preset("Lead")), 0);
    p
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let project = Project::demo();
        let (tx, rx) = sync_channel(256);
        let (garbage_tx, garbage) = sync_channel(256);
        let shared = Arc::new(Shared::new());
        let empty = Arc::new(Sample { data: vec![0.0; 2], rate: 44_100.0 });
        let sel_ch_id = Arc::new(AtomicU32::new(project.channels[0].id));
        let (midi_tx, midi_rx) = channel();

        let mut app = App {
            committed: project.clone(),
            saved: project.clone(),
            project,
            undo: vec![],
            redo: vec![],
            sent: None,
            fx_sent: [[None; MAX_FX]; MIXER_TRACKS],
            cache: HashMap::new(),
            empty,
            view: View::Playlist,
            sel_channel: 0,
            cur_pattern: 0,
            sel_track: 1,
            song_mode: true,
            playing: false,
            recording: false,
            typing_keys: false,
            key_octave: 0,
            song_from: 0,
            piano: PianoState::default(),
            playlist: PlaylistState::default(),
            browser: BrowserState::default(),
            browser_tab: false,
            settings: std::fs::read_to_string(data_dir().join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
            note_clip: vec![],
            clip_clip: vec![],
            auto_request: None,
            metronome: false,
            count_in: true,
            peaks: HashMap::new(),
            last_autosave: Instant::now(),
            menu: None,
            menu_state: [false; 6],
            show_shortcuts: false,
            meters: [0.0; MIXER_TRACKS * 2],
            shared: shared.clone(),
            tx: tx.clone(),
            garbage,
            audio_ok: false,
            sr: 44_100.0,
            midi_rx,
            sel_ch_id: sel_ch_id.clone(),
            rec_pending: HashMap::new(),
            path: None,
            status: String::new(),
            export_rx: None,
            title: String::new(),
            _stream: None,
            _midi: vec![],
        };

        let snap = app.build_snapshot();
        match audio::start(snap, rx, garbage_tx, shared) {
            Ok((stream, sr)) => {
                app._stream = Some(stream);
                app.sr = sr;
                app.audio_ok = true;
                app.sent = Some(app.project.clone());
                for (t, track) in app.project.mixer.iter().enumerate() {
                    for (slot, e) in track.fx.iter().enumerate() {
                        app.fx_sent[t][slot] = Some(e.kind);
                    }
                }
                app.status = format!("Audio running at {sr} Hz. Space = play/stop.");
            }
            Err(e) => app.status = format!("Audio unavailable ({e}). Editing and export still work."),
        }
        let repaint_ctx = ctx.clone();
        let (conns, names) = audio::start_midi(tx, midi_tx, sel_ch_id, move || repaint_ctx.request_repaint());
        if !names.is_empty() {
            app.status += &format!(" MIDI: {}", names.join(", "));
        }
        app._midi = conns;
        app.menu = Some(NativeMenu::install(ctx));
        app.refresh_recent_menu();
        app.offer_recovery();
        app
    }

    // ---- autosave, recovery, settings ----

    fn offer_recovery(&mut self) {
        let path = autosave_path();
        let Ok(json) = std::fs::read_to_string(&path) else { return };
        let restore = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Recover project?")
            .set_description("Beat Rack did not quit cleanly. Recover the unsaved project from your last session?")
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes;
        if restore {
            match serde_json::from_str::<Project>(&json) {
                Ok(mut p) => {
                    p.sanitize();
                    self.load_project(p, None);
                    self.saved = Project::empty(); // recovered work counts as unsaved
                    self.status = "Recovered the autosaved project. Save it with ⌘S.".into();
                }
                Err(e) => self.status = format!("Autosave was unreadable: {e}"),
            }
        }
        _ = std::fs::remove_file(path);
    }

    fn autosave(&mut self) {
        if !self.dirty() || self.last_autosave.elapsed() < AUTOSAVE_EVERY {
            return;
        }
        self.last_autosave = Instant::now();
        let json = serde_json::to_string(&self.project).expect("project serializes");
        if let Err(e) = std::fs::create_dir_all(data_dir()).and_then(|_| std::fs::write(autosave_path(), json)) {
            self.status = format!("Autosave failed: {e}");
        }
    }

    pub fn save_settings(&self) {
        let json = serde_json::to_string_pretty(&self.settings).expect("settings serialize");
        _ = std::fs::create_dir_all(data_dir()).and_then(|_| std::fs::write(data_dir().join("settings.json"), json));
    }

    fn push_recent(&mut self, path: &Path) {
        let p = path.to_string_lossy().to_string();
        self.settings.recent.retain(|r| *r != p);
        self.settings.recent.insert(0, p);
        self.settings.recent.truncate(10);
        self.save_settings();
        self.refresh_recent_menu();
    }

    fn refresh_recent_menu(&mut self) {
        if let Some(m) = &mut self.menu {
            m.set_recent(&self.settings.recent);
        }
    }

    fn load_demo(&mut self, make: fn() -> Project, name: &str) {
        if self.confirm_discard() {
            self.load_project(make(), None);
            self.song_mode = true;
            self.view = View::Playlist;
            self.status = format!("Loaded the {name} demo. Press Space.");
        }
    }

    // ---- native menu bar ----

    /// Menu clicks arrive as ids. Edit commands are replayed as the equivalent key or clipboard
    /// events, so text fields and the editors handle them exactly as if typed.
    fn handle_menu(&mut self, ctx: &egui::Context) {
        let ids: Vec<String> = self.menu.as_ref().map_or(vec![], |m| m.events.try_iter().collect());
        let key = |k: Key, modifiers: Modifiers| {
            ctx.input_mut(|i| i.events.push(egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers }))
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
                "demo_house" => self.load_demo(Project::demo, "House"),
                "demo_trap" => self.load_demo(Project::trap, "Trap"),
                "demo_sherm" => self.load_demo(Project::sherm, "Bay Slap"),
                "undo" => key(Key::Z, Modifiers::COMMAND),
                "redo" => key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
                "duplicate" => key(Key::D, Modifiers::COMMAND),
                "select_all" => key(Key::A, Modifiers::COMMAND),
                "delete" => key(Key::Backspace, Modifiers::NONE),
                "copy" => ctx.input_mut(|i| i.events.push(egui::Event::Copy)),
                "cut" => ctx.input_mut(|i| i.events.push(egui::Event::Cut)),
                "paste" => {
                    let text = arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default();
                    ctx.input_mut(|i| i.events.push(egui::Event::Paste(text)));
                }
                "view_playlist" => self.view = View::Playlist,
                "view_rack" => self.view = View::Rack,
                "view_piano" => self.view = View::PianoRoll,
                "view_mixer" => self.view = View::Mixer,
                "toggle_browser" => self.browser_tab ^= true,
                "play" => self.toggle_play(),
                "rec" => self.recording ^= true,
                "song_mode" => self.set_song_mode(!self.song_mode),
                "metro" => self.set_metronome(!self.metronome),
                "count_in" => self.count_in ^= true,
                "keys" => self.typing_keys ^= true,
                "help_readme" => _ = std::process::Command::new("open").arg("https://github.com/Writing-For-Rights/audio-mixer-clone#readme").spawn(),
                "help_shortcuts" => self.show_shortcuts = true,
                r => {
                    if let Some(path) = r.strip_prefix("recent:").and_then(|i| i.parse::<usize>().ok()).and_then(|i| self.settings.recent.get(i).cloned()) {
                        if self.confirm_discard() {
                            self.open_path(PathBuf::from(path));
                        }
                    }
                }
            }
        }
        // Keep the menu's checkmarks in step with the toolbar.
        let state = [self.recording, self.song_mode, self.metronome, self.count_in, self.typing_keys, self.browser_tab];
        if let Some(m) = self.menu.as_ref().filter(|_| state != self.menu_state) {
            for (item, on) in [&m.rec, &m.song, &m.metro, &m.count_in, &m.keys, &m.browser].into_iter().zip(state) {
                item.set_checked(on);
            }
            self.menu_state = state;
        }
    }

    fn set_song_mode(&mut self, song: bool) {
        self.song_mode = song;
        if self.playing {
            self.play();
        }
    }

    fn set_metronome(&mut self, on: bool) {
        self.metronome = on;
        _ = self.tx.try_send(Cmd::Metronome(on));
    }

    fn shortcuts_window(&mut self, ctx: &egui::Context) {
        let rows = [
            ("Space", "Play / stop"),
            ("⌘N  ⌘O  ⌘S  ⇧⌘S", "New, open, save, save as"),
            ("⌘E  ⇧⌘E", "Export song / pattern"),
            ("⌘Z  ⇧⌘Z", "Undo / redo"),
            ("⌘A  ⌘C  ⌘V  ⌘D  ⌫", "Select all, copy, paste, duplicate, delete"),
            ("⇧-drag", "Box select (piano roll, playlist)"),
            ("Right-drag", "Erase notes / delete clips"),
            ("↑ ↓  (⇧)", "Transpose selection (by octave)"),
            ("← →", "Nudge selection"),
            ("F5  F6  F7  F9", "Playlist, rack, piano roll, mixer"),
            ("⌘R", "Record"),
            ("Right-click a control", "Create automation clip"),
        ];
        egui::Window::new("Keyboard Shortcuts").open(&mut self.show_shortcuts).collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("shortcuts").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                for (k, what) in rows {
                    ui.label(egui::RichText::new(k).monospace().color(theme::TEXT));
                    ui.label(egui::RichText::new(what).color(theme::TEXT2));
                    ui.end_row();
                }
            });
        });
    }

    // ---- samples for the browser and audio clips ----

    /// `source` is a file path or "builtin:Kit/Sound".
    pub fn audition(&mut self, source: &str) {
        // shortcut: every auditioned file stays in the sample cache until quit; add eviction if browsing huge libraries.
        let s = self.sample(source);
        _ = self.tx.try_send(Cmd::Audition(Some(s)));
    }

    pub fn add_audio_clip(&mut self, source: &str, row: Option<u32>, start: u32) {
        let src = source.to_string();
        let s = self.sample(&src);
        if s.data.len() <= 2 {
            return; // load failed; `sample` set the status
        }
        let secs = s.data.len() as f64 / s.rate as f64;
        let bar_secs = 60.0 / self.project.bpm as f64 * 4.0;
        let len = (secs / bar_secs).ceil().max(1.0) as u32;
        let row = row.unwrap_or_else(|| self.free_row(start, len));
        let track = self.project.channels.get(self.sel_channel).map_or(0, |c| c.track);
        let audio = AudioClip { source: src, gain: 1.0, track };
        self.project.playlist.push(Clip { audio: Some(audio), ..Clip::pattern(0, row, start, len) });
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        self.status = format!("Added {} to the playlist at bar {}", display_name(source), start + 1);
    }

    fn free_row(&self, start: u32, len: u32) -> u32 {
        (0..PLAYLIST_ROWS)
            .find(|&r| !self.project.playlist.iter().any(|c| c.row == r && c.start < start + len && start < c.start + c.len))
            .unwrap_or(PLAYLIST_ROWS - 1)
    }

    /// Peak envelope (one value per 256 frames) for drawing waveforms.
    /// Also returns the sample's rate, to map peaks to time.
    pub fn peaks(&mut self, source: &str) -> (Arc<Vec<f32>>, f32) {
        let s = self.sample(source);
        if let Some(p) = self.peaks.get(source) {
            return (p.clone(), s.rate);
        }
        let p = Arc::new(s.data.chunks(256).map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs()))).collect());
        self.peaks.insert(source.to_string(), Arc::clone(&p));
        (p, s.rate)
    }

    fn create_automation(&mut self, target: AutoTarget) {
        let v = target.current(&self.project).map_or(0.5, |x| target.norm(x));
        let (start, len) = (self.song_from, 4);
        let row = self.free_row(start, len);
        let auto = Automation { target, points: vec![(0.0, v), (len as f64 * BAR, v)] };
        self.project.playlist.push(Clip { auto: Some(auto), ..Clip::pattern(0, row, start, len) });
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        self.view = View::Playlist;
        self.status = format!("Automation clip for {} added at bar {}. Edit its points below the playlist.", target.name(&self.project), start + 1);
    }

    // ---- helpers used by the views ----

    pub fn pattern(&mut self) -> &mut Pattern {
        &mut self.project.patterns[self.cur_pattern]
    }

    pub fn preview(&self, ch: usize, key: u8) {
        if let Some(c) = self.project.channels.get(ch) {
            _ = self.tx.try_send(Cmd::Preview(c.id, key, 0.8));
        }
    }

    pub fn set_pattern(&mut self, i: usize) {
        self.cur_pattern = i.min(self.project.patterns.len() - 1);
        _ = self.tx.try_send(Cmd::Pattern(self.cur_pattern));
    }

    pub fn play(&mut self) {
        let from = if self.song_mode { self.song_from as f64 * BAR } else { 0.0 };
        let count_in = self.count_in && self.recording;
        _ = self.tx.try_send(Cmd::Play { song: self.song_mode, pattern: self.cur_pattern, from, count_in });
        self.playing = true;
        self.rec_pending.clear();
    }

    pub fn stop(&mut self) {
        _ = self.tx.try_send(Cmd::Stop);
        self.playing = false;
    }

    pub fn toggle_play(&mut self) {
        if self.playing { self.stop() } else { self.play() }
    }

    /// Playhead in steps within the current pattern, when it is meaningful to show one.
    pub fn pattern_playhead(&self) -> Option<f64> {
        (self.playing && !self.song_mode).then(|| self.shared.pos())
    }

    pub fn load_sample_dialog(&mut self, ch: usize) {
        let Some(path) = rfd::FileDialog::new().add_filter("WAV audio", &["wav", "wave"]).pick_file() else { return };
        self.set_sample(ch, &path);
    }

    pub fn set_sample(&mut self, ch: usize, path: &Path) {
        match sounds::load_wav(path) {
            Ok(s) => {
                let src = path.to_string_lossy().to_string();
                self.cache.insert(src.clone(), s);
                self.set_source(ch, &src);
            }
            Err(e) => self.status = format!("Could not load {}: {e}", path.display()),
        }
    }

    /// Points channel `ch` at a file path or built-in sound, keeping its sampler settings
    /// (except that built-in 808s come pre-tuned).
    pub fn set_source(&mut self, ch: usize, source: &str) {
        let fresh = SamplerParams::for_source(source);
        if let Some(c) = self.project.channels.get_mut(ch) {
            let keep = match &c.inst {
                Instrument::Sampler(p) if fresh.one_shot => SamplerParams { source: source.into(), ..p.clone() },
                _ => fresh,
            };
            c.inst = Instrument::Sampler(keep);
            c.name = display_name(source);
        }
        self.status = format!("Loaded {}", display_name(source));
    }

    /// Adds the core sounds of a built-in kit as new channels.
    pub fn load_kit(&mut self, kit: &str) {
        let first = self.project.channels.len();
        for sound in crate::kits::starter_set(kit) {
            if self.project.channels.len() >= crate::project::MAX_CHANNELS {
                break;
            }
            let src = format!("builtin:{kit}/{sound}");
            self.project.add_channel(sound, Instrument::Sampler(SamplerParams::for_source(&src)), 0);
        }
        self.sel_channel = first.min(self.project.channels.len().saturating_sub(1));
        self.status = format!("Added the {kit} kit to the Channel Rack.");
    }

    // ---- audio sync ----

    fn sample(&mut self, source: &str) -> Arc<Sample> {
        if let Some(s) = self.cache.get(source) {
            return s.clone();
        }
        let loaded = match source.strip_prefix("builtin:") {
            Some(name) => sounds::builtin(name),
            None if source.is_empty() => None,
            None => sounds::load_wav(Path::new(source)).map_err(|e| self.status = format!("Missing sample {source}: {e}")).ok(),
        };
        let s = loaded.unwrap_or_else(|| self.empty.clone());
        self.cache.insert(source.to_string(), s.clone());
        s
    }

    fn build_snapshot(&mut self) -> Arc<Snapshot> {
        let sources: Vec<Option<String>> = self
            .project
            .channels
            .iter()
            .map(|c| match &c.inst {
                Instrument::Sampler(p) => Some(p.source.clone()),
                Instrument::Synth(_) => None,
            })
            .collect();
        let mut samples = Vec::with_capacity(sources.len());
        for s in sources {
            samples.push(match s {
                Some(s) => self.sample(&s),
                None => self.empty.clone(),
            });
        }
        let audio: Vec<Option<String>> = self.project.playlist.iter().map(|c| c.audio.as_ref().map(|a| a.source.clone())).collect();
        let clip_samples = audio.into_iter().map(|s| s.map(|s| self.sample(&s))).collect();
        Arc::new(Snapshot { project: self.project.clone(), samples, clip_samples })
    }

    fn send(&mut self, cmd: Cmd) -> bool {
        match self.tx.try_send(cmd) {
            Ok(()) => true,
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                self.audio_ok = false;
                false
            }
            Err(_) => false, // queue full: retry next frame
        }
    }

    fn sync_audio(&mut self) {
        while self.garbage.try_recv().is_ok() {}
        if !self.audio_ok || self.sent.as_ref() == Some(&self.project) {
            return;
        }
        for t in 0..MIXER_TRACKS {
            for slot in 0..MAX_FX {
                let kind = self.project.mixer[t].fx.get(slot).map(|e| e.kind);
                if kind != self.fx_sent[t][slot] {
                    if let Some(k) = kind {
                        if !self.send(Cmd::Fx(t, slot, FxState::new(k, self.sr))) {
                            return;
                        }
                    }
                    self.fx_sent[t][slot] = kind;
                }
            }
        }
        let snap = self.build_snapshot();
        if self.send(Cmd::Snapshot(snap)) {
            self.sent = Some(self.project.clone());
        }
    }

    // ---- history & files ----

    fn clamp_selection(&mut self) {
        self.sel_channel = self.sel_channel.min(self.project.channels.len().saturating_sub(1));
        if self.cur_pattern >= self.project.patterns.len() {
            self.set_pattern(self.project.patterns.len() - 1);
        }
    }

    fn commit_history(&mut self, ctx: &egui::Context) {
        if self.project != self.committed && !ctx.input(|i| i.pointer.any_down()) {
            self.undo.push(std::mem::replace(&mut self.committed, self.project.clone()));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.committed, prev.clone()));
            self.project = prev;
            self.clamp_selection();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.committed, next.clone()));
            self.project = next;
            self.clamp_selection();
        }
    }

    fn dirty(&self) -> bool {
        self.project != self.saved
    }

    fn confirm_discard(&self) -> bool {
        !self.dirty()
            || rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("Unsaved changes")
                .set_description("Discard unsaved changes to this project?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }

    fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.stop();
        self.project = p;
        self.committed = self.project.clone();
        self.saved = self.project.clone();
        self.undo.clear();
        self.redo.clear();
        self.path = path;
        self.sel_channel = 0;
        self.set_pattern(0);
    }

    fn new_file(&mut self) {
        if self.confirm_discard() {
            self.load_project(new_project(), None);
            self.status = "New project.".into();
        }
    }

    fn open(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        let Some(path) = rfd::FileDialog::new().add_filter("Beat Rack project", &["beatrack"]).pick_file() else { return };
        self.open_path(path);
    }

    fn open_path(&mut self, path: PathBuf) {
        let parsed = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Project>(&s).map_err(|e| e.to_string()));
        match parsed {
            Ok(mut p) => {
                p.sanitize();
                self.load_project(p, Some(path.clone()));
                self.push_recent(&path);
                self.status = format!("Opened {}", path.display());
            }
            Err(e) => self.status = format!("Could not open {}: {e}", path.display()),
        }
    }

    fn save(&mut self, save_as: bool) {
        let path = match (&self.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => match rfd::FileDialog::new().add_filter("Beat Rack project", &["beatrack"]).set_file_name("Untitled.beatrack").save_file() {
                Some(p) => p,
                None => return,
            },
        };
        let json = serde_json::to_string_pretty(&self.project).expect("project serializes");
        match std::fs::write(&path, json) {
            Ok(()) => {
                self.saved = self.project.clone();
                self.status = format!("Saved {}", path.display());
                self.push_recent(&path);
                self.path = Some(path);
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn export(&mut self, song: bool) {
        let Some(path) = rfd::FileDialog::new().add_filter("WAV audio", &["wav"]).set_file_name(if song { "song.wav" } else { "pattern.wav" }).save_file() else {
            return;
        };
        let snap = self.build_snapshot();
        let pattern = self.cur_pattern;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let msg = match sounds::export_wav(&path, snap, song, pattern, 24) {
                Ok(secs) => format!("Exported {secs:.1} s to {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            };
            _ = tx.send(msg);
        });
        self.export_rx = Some(rx);
        self.status = "Exporting…".into();
    }

    // ---- input ----

    fn record(&mut self, key: u8, vel: f32, on: bool) {
        if !(self.recording && self.playing && !self.song_mode) {
            return;
        }
        let pos = self.shared.pos();
        if on {
            self.rec_pending.insert(key, (pos, vel));
            return;
        }
        let Some((start, vel)) = self.rec_pending.remove(&key) else { return };
        let Some(id) = self.project.channels.get(self.sel_channel).map(|c| c.id) else { return };
        let snap = self.piano.snap;
        let pat = self.pattern();
        let plen = pat.len as f64;
        let mut len = pos - start;
        if len <= 0.0 {
            len += plen;
        }
        let q = |x: f64| if snap > 0.0 { (x / snap).round() * snap } else { x };
        let note = Note { start: q(start) % plen, len: q(len).max(snap.max(0.05)), key, vel };
        pat.notes.entry(id).or_default().push(note);
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.midi_rx.try_recv() {
            self.record(m.key, m.vel, m.on);
        }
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
        for (k, v) in [(Key::F5, View::Playlist), (Key::F6, View::Rack), (Key::F7, View::PianoRoll), (Key::F9, View::Mixer)] {
            if pressed(Modifiers::NONE, k) {
                self.view = v;
            }
        }
        if !self.typing_keys {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            let egui::Event::Key { key, pressed, repeat: false, modifiers, .. } = e else { continue };
            if !modifiers.is_none() {
                continue;
            }
            let Some(&(_, offset)) = KEYMAP.iter().find(|(k, _)| *k == key) else { continue };
            let note = (48 + self.key_octave * 12 + offset as i32).clamp(0, 127) as u8;
            let Some(id) = self.project.channels.get(self.sel_channel).map(|c| c.id) else { continue };
            _ = self.tx.try_send(if pressed { Cmd::NoteOn(id, note, 0.8) } else { Cmd::NoteOff(id, note) });
            self.record(note, 0.8, pressed);
        }
    }

    // ---- layout ----

    /// The toolbar doubles as the title bar: drag it to move the window, double-click to zoom.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        use egui::{Align, Layout, UiBuilder, pos2, vec2};
        use theme::Glyph;
        let row = ui.available_rect_before_wrap();
        let bg = ui.interact(row, ui.scope_id().with("titlebar"), egui::Sense::click_and_drag());
        if bg.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if bg.double_clicked() {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        let ltr = Layout::left_to_right(Align::Center);

        // Leave room for the window's close/minimize/zoom buttons.
        let left = egui::Rect::from_min_max(row.min + vec2(80.0, 0.0), pos2(row.center().x - 290.0, row.max.y));
        ui.scope_builder(UiBuilder::new().max_rect(left).layout(ltr), |ui| {
            theme::segmented(ui, &mut self.view, &[(View::Playlist, "Playlist"), (View::Rack, "Channel Rack"), (View::PianoRoll, "Piano Roll"), (View::Mixer, "Mixer")]);
        });

        let center = egui::Rect::from_center_size(row.center(), vec2(560.0, row.height()));
        ui.scope_builder(UiBuilder::new().max_rect(center).layout(ltr), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if theme::transport_button(ui, Glyph::ToStart, false, theme::TEXT).on_hover_text("Back to the start").clicked() {
                self.song_from = 0;
                if self.playing {
                    self.play();
                }
            }
            let glyph = if self.playing { Glyph::Stop } else { Glyph::Play };
            if theme::transport_button(ui, glyph, self.playing, theme::GREEN).on_hover_text("Play / stop (Space)").clicked() {
                self.toggle_play();
            }
            if theme::transport_button(ui, Glyph::Record, self.recording, theme::RED).on_hover_text("Record into the current pattern (⌘R)").clicked() {
                self.recording ^= true;
            }
            ui.add_space(8.0);
            self.lcd(ui);
        });

        let right = egui::Rect::from_min_max(pos2(row.center().x + 290.0, row.min.y), row.max - vec2(4.0, 0.0));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if self.typing_keys {
                ui.add(egui::DragValue::new(&mut self.key_octave).range(-3..=4).prefix("Oct "));
            }
            theme::pill_toggle(ui, &mut self.typing_keys, "Keys").on_hover_text("Play the selected channel with Z–M and Q–I");
            theme::pill_toggle(ui, &mut self.count_in, "Count-in").on_hover_text("One bar of clicks before recording");
            let mut metro = self.metronome;
            if theme::pill_toggle(ui, &mut metro, "Metronome").changed() {
                self.set_metronome(metro);
            }
        });
    }

    /// The black transport display: position, tempo, swing, pattern/song mode.
    fn lcd(&mut self, ui: &mut egui::Ui) {
        let caption = |ui: &mut egui::Ui, t: &str| ui.label(egui::RichText::new(t).size(9.0).color(theme::TEXT3).strong());
        egui::Frame::new()
            .fill(theme::LCD)
            .corner_radius(9)
            .inner_margin(egui::Margin::symmetric(14, 3))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(46, 46, 50)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(16.0, 0.0);
                    let counting = self.shared.counting_in.load(Ordering::Relaxed);
                    let pos = if self.playing { self.shared.pos() } else if self.song_mode { self.song_from as f64 * BAR } else { 0.0 };
                    let text = if counting {
                        " COUNT".to_string()
                    } else {
                        format!("{:>3}.{}.{}", (pos / BAR) as u32 + 1, (pos % BAR / 4.0) as u32 + 1, (pos % 4.0) as u32 + 1)
                    };
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "POSITION");
                        theme::lcd_text(ui, &text, 19.0, if counting { theme::ORANGE } else { theme::TEXT });
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "TEMPO");
                        let w = &mut ui.visuals_mut().widgets;
                        w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                        w.inactive.bg_fill = egui::Color32::TRANSPARENT;
                        w.hovered.weak_bg_fill = egui::Color32::from_white_alpha(12);
                        ui.style_mut().override_font_id = Some(egui::FontId::monospace(19.0));
                        ui.spacing_mut().button_padding = egui::vec2(0.0, 0.0);
                        ui.add(egui::DragValue::new(&mut self.project.bpm).range(40.0..=300.0).speed(0.2).fixed_decimals(1))
                            .on_hover_text("Drag or double-click to change the tempo");
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        caption(ui, "SWING");
                        ui.spacing_mut().slider_width = 64.0;
                        ui.add(egui::Slider::new(&mut self.project.swing, 0.0..=1.0).show_value(false));
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        caption(ui, "MODE");
                        let mut song = self.song_mode;
                        if theme::segmented(ui, &mut song, &[(false, "PAT"), (true, "SONG")]) {
                            self.set_song_mode(song);
                        }
                    });
                });
            });
    }

    fn update_meters(&mut self) {
        for t in 0..MIXER_TRACKS {
            for side in 0..2 {
                let m = &mut self.meters[t * 2 + side];
                *m = self.shared.take_meter(t, side).max(*m * 0.85);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.commit_history(&ctx);
        self.handle_menu(&ctx);
        self.handle_input(&ctx);
        self.update_meters();
        if let Some(c) = self.project.channels.get(self.sel_channel) {
            self.sel_ch_id.store(c.id, Ordering::Relaxed);
        }
        if let Some(msg) = self.export_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.status = msg;
            self.export_rx = None;
        }
        if let Some(t) = self.auto_request.take() {
            self.create_automation(t);
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let (View::Playlist, Some((row, bar))) = (self.view, self.playlist.hover) {
                self.add_audio_clip(&f.path().to_string_lossy(), Some(row), bar);
                continue;
            }
            if self.project.channels.is_empty() {
                self.project.add_channel("Sample", Instrument::Sampler(SamplerParams::new("")), 0);
            }
            self.set_sample(self.sel_channel, f.path());
        }

        let side = egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(10));
        egui::Panel::top("toolbar").exact_size(54.0).frame(egui::Frame::new().fill(theme::CARD).inner_margin(egui::Margin::symmetric(10, 0))).show(ui, |ui| {
            self.toolbar(ui);
        });
        egui::Panel::bottom("status").exact_size(24.0).frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::symmetric(12, 4))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&self.status).size(11.0).color(theme::TEXT2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let audio = if self.audio_ok { format!("{:.1} kHz", self.sr / 1000.0) } else { "No audio".into() };
                    ui.label(egui::RichText::new(format!("{}  ·  {audio}", self.title.trim_end_matches(" — Beat Rack"))).size(11.0).color(theme::TEXT3));
                });
            });
        });
        egui::Panel::left("patterns").resizable(true).default_size(210.0).frame(side).show(ui, |ui| {
            theme::segmented(ui, &mut self.browser_tab, &[(false, "Patterns"), (true, "Browser")]);
            ui.add_space(6.0);
            if self.browser_tab { ui::browser::show(self, ui) } else { ui::side::patterns(self, ui) }
        });
        egui::Panel::right("inspector").resizable(true).default_size(290.0).frame(side).show(ui, |ui| ui::side::inspector(self, ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(egui::Color32::from_rgb(22, 22, 24)).inner_margin(egui::Margin::same(10))).show(ui, |ui| match self.view {
            View::Playlist => ui::playlist::show(self, ui),
            View::Rack => ui::rack::show(self, ui),
            View::PianoRoll => ui::piano_roll::show(self, ui),
            View::Mixer => ui::mixer::show(self, ui),
        });

        self.shortcuts_window(&ctx);
        self.clamp_selection();
        self.sync_audio();
        self.commit_history(&ctx);
        self.autosave();

        if ctx.input(|i| i.viewport().close_requested()) && !self.confirm_discard() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or("Untitled".into(), |n| n.to_string_lossy().to_string());
        let title = format!("{name}{} — Beat Rack", if self.dirty() { " •" } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if self.playing || self.export_rx.is_some() || self.meters.iter().any(|&m| m > 0.001) {
            ctx.request_repaint();
        } else if self.dirty() {
            ctx.request_repaint_after(AUTOSAVE_EVERY);
        }
    }

    /// Only runs on a clean quit, so a leftover autosave means the last session crashed.
    fn on_exit(&mut self) {
        _ = std::fs::remove_file(autosave_path());
    }
}
