//! The app shell: owns the project and the audio engine's command line, and runs each frame.
//! The `impl App` blocks are split by concern across this module's files.

mod audio_sync;
mod edit;
mod export;
mod files;
mod generate;
mod guide;
mod history;
mod input;
mod recording;
mod studio;
mod windows;

use crate::audio::{self, MidiMsg};
use crate::engine::{Cmd, Garbage, Shared};
use crate::fx::FxKind;
use crate::menu::NativeMenu;
use crate::project::{
    AutoTarget, Clip, Instrument, MAX_FX, MIXER_TRACKS, Note, Pattern, PluginParams, Project,
    SamplerParams,
};
use crate::sounds::Sample;
use crate::ui::{
    self, ControlAction, browser::BrowserState, piano_roll::PianoState, playlist::PlaylistState,
    theme,
};
use eframe::egui;
use files::{AUTOSAVE_EVERY, autosave_path};
pub use files::{Settings, preset_dir};
use recording::AudioIn;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Playlist,
    Rack,
    PianoRoll,
    Mixer,
}

/// Samples in each spectrum frame.
pub const SCOPE_LEN: usize = 4096;

/// An effect slot as last sent to the audio thread: its kind and, for a plugin, its settings.
type SentFx = (FxKind, Option<PluginParams>);

pub struct App {
    generator: generate::Generator,
    pub bus_members: [bool; MIXER_TRACKS],
    detached_mixer: bool,
    studio: studio::Studio,
    pub project: Project,
    committed: Project,
    saved: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    sent: Option<Project>,
    /// Each slot's effect kind and plugin settings as last sent to the audio thread.
    fx_sent: [[Option<SentFx>; MAX_FX]; MIXER_TRACKS],
    cache: HashMap<String, Arc<Sample>>,
    /// Sounds the browser loaded into `cache`, oldest first.
    previews: VecDeque<String>,
    empty: Arc<Sample>,
    pub view: View,
    pub sel_channel: usize,
    pub cur_pattern: usize,
    pub sel_track: usize,
    pub song_mode: bool,
    pub playing: bool,
    pub recording: bool,
    pub typing_keys: bool,
    /// Computer keys playing a note: (key, channel id, note), until each comes up.
    typed_notes: Vec<(egui::Key, u32, u8)>,
    pub key_octave: i32,
    pub song_from: u32,
    /// An exact bar position (from the playlist's Cursor tool) for the next `play`, once.
    pub play_at: Option<f64>,
    /// Where the song was stopped (song step); Play resumes there until a start point is chosen.
    pub paused_at: Option<f64>,
    /// Song-mode loop region in bars [start, end).
    pub loop_bars: Option<(u32, u32)>,
    /// Loop region last sent to the engine, in steps (it moves when the time signature changes).
    loop_sent: Option<(f64, f64)>,
    pub piano: PianoState,
    pub playlist: PlaylistState,
    pub browser: BrowserState,
    pub browser_tab: bool,
    pub settings: Settings,
    pub note_clip: Vec<Note>,
    pub clip_clip: Vec<Clip>,
    pub auto_request: Option<ControlAction>,
    pub metronome: bool,
    pub count_in: bool,
    peaks: HashMap<String, Arc<Vec<f32>>>,
    /// Automation being recorded, by control: (clip, last steps written, when).
    auto_rec: HashMap<String, (usize, f64, Instant)>,
    last_autosave: Instant,
    window_checked: Instant,
    menu: Option<NativeMenu>,
    menu_state: [bool; 6],
    show_shortcuts: bool,
    pub meters: [f32; MIXER_TRACKS * 2],
    pub loudness: crate::meter::Loudness,
    /// The latest master samples, for the spectrum.
    pub scope: Vec<f32>,
    /// Name typed for the preset being saved.
    pub preset_name: String,
    pub shared: Arc<Shared>,
    tx: SyncSender<Cmd>,
    garbage: Receiver<Garbage>,
    audio_retry: Option<Instant>,
    audio_ok: bool,
    pub sr: f32,
    midi_rx: Receiver<MidiMsg>,
    /// The MIDI threads' line to the audio engine; re-pointed when audio restarts.
    midi_audio: Arc<std::sync::Mutex<SyncSender<Cmd>>>,
    midi_names: Vec<String>,
    learning: Option<AutoTarget>,
    last_cc: Instant,
    device_name: String,
    show_audio_settings: bool,
    show_guide: bool,
    show_legal: bool,
    legacy_drums: bool,
    guide: guide::GuideState,
    /// The first-launch welcome card, and its "Don't show this again" box.
    show_welcome: bool,
    welcome_never: bool,
    device_list: Vec<String>,
    sel_ch_id: Arc<AtomicU32>,
    rec_pending: HashMap<u8, (f64, f32)>,
    /// Sustain pedal down, and the recorded keys it is holding.
    pedal: bool,
    pedal_held: Vec<u8>,
    disk_version: Option<Vec<u8>>,
    path: Option<PathBuf>,
    pub status: String,
    export_progress: std::sync::Arc<crate::render::Progress>,
    export_rx: Option<Receiver<String>>,
    pub freeze_request: Option<u32>,
    bouncing: Option<export::Bounce>,
    title: String,
    _stream: Option<cpal::Stream>,
    mic: AudioIn,
    pending_takes: VecDeque<recording::PendingTake>,
    pub input_list: Vec<String>,
    midi_outputs: Vec<String>,
    /// Installed plugins by kind, and parameter lists by plugin, both filled on first use.
    plugin_lists: HashMap<u32, Arc<Vec<(crate::au::Plugin, String)>>>,
    /// Plugin settings as last sent to the audio thread, by channel id.
    idle: audio_sync::Idle,
    plugins_sent: Vec<(u32, PluginParams)>,
    pub plugin_filter: String,
    /// Tempo as last seen and when it changed: clip fits wait until it settles and the mouse is up.
    last_bpm: f32,
    bpm_changed: Instant,
    stretch_pending: bool,
    /// SFZ instruments decoding on background threads, and a preview waiting for one of them.
    loading: HashMap<String, Receiver<Result<Arc<Sample>, String>>>,
    pending_audition: Option<String>,
    _midi: Vec<midir::MidiInputConnection<()>>,
}

impl App {
    pub fn new(ctx: &egui::Context) -> Self {
        let (tx, rx) = sync_channel(256);
        let (garbage_tx, garbage) = sync_channel(256);
        let (midi_tx, midi_rx) = channel();
        let mut app = App::offline(tx, garbage, midi_rx);
        theme::apply(ctx, app.settings.theme);
        app.launch_audio(rx, garbage_tx);
        let repaint_ctx = ctx.clone();
        let sel_ch_id = app.sel_ch_id.clone();
        let (conns, names) =
            audio::start_midi(app.midi_audio.clone(), midi_tx, sel_ch_id, move || {
                repaint_ctx.request_repaint()
            });
        if !names.is_empty() {
            app.status += &format!(" MIDI: {}", names.join(", "));
        }
        app._midi = conns;
        app.midi_names = names;
        app.menu = Some(NativeMenu::install(ctx));
        app.refresh_recent_menu();
        app.offer_recovery();
        app.show_welcome = !app.settings.welcome_seen && !app.dirty();
        app
    }

    /// The app before it opens audio, MIDI, the menu bar or any dialog.
    fn offline(
        tx: SyncSender<Cmd>,
        garbage: Receiver<Garbage>,
        midi_rx: Receiver<MidiMsg>,
    ) -> Self {
        #[cfg(test)]
        let project = Project::demo();
        #[cfg(not(test))]
        let project = Project::empty();
        let empty = Arc::new(Sample {
            data: vec![0.0; 2],
            rate: 44_100.0,
            zones: vec![],
            right: vec![],
        });
        let sel_ch_id = Arc::new(AtomicU32::new(project.channels.first().map_or(0, |c| c.id)));
        App {
            generator: Default::default(),
            bus_members: [false; MIXER_TRACKS],
            detached_mixer: false,
            studio: Default::default(),
            committed: project.clone(),
            saved: project.clone(),
            project,
            undo: vec![],
            redo: vec![],
            sent: None,
            fx_sent: Default::default(),
            cache: HashMap::new(),
            previews: VecDeque::new(),
            empty,
            view: View::Playlist,
            sel_channel: 0,
            cur_pattern: 0,
            sel_track: 1,
            song_mode: true,
            playing: false,
            recording: false,
            typing_keys: false,
            typed_notes: vec![],
            key_octave: 0,
            song_from: 0,
            play_at: None,
            paused_at: None,
            loop_bars: None,
            loop_sent: None,
            piano: PianoState::default(),
            playlist: PlaylistState::default(),
            browser: BrowserState::default(),
            browser_tab: false,
            settings: Settings::load(),
            note_clip: vec![],
            clip_clip: vec![],
            auto_request: None,
            metronome: false,
            count_in: true,
            peaks: HashMap::new(),
            auto_rec: HashMap::new(),
            last_autosave: Instant::now(),
            window_checked: Instant::now(),
            menu: None,
            menu_state: [false; 6],
            show_shortcuts: false,
            meters: [0.0; MIXER_TRACKS * 2],
            loudness: Default::default(),
            scope: vec![],
            preset_name: String::new(),
            shared: Arc::new(Shared::new()),
            midi_audio: Arc::new(Mutex::new(tx.clone())),
            tx,
            garbage,
            audio_retry: None,
            audio_ok: false,
            sr: 44_100.0,
            midi_rx,
            midi_names: vec![],
            learning: None,
            last_cc: Instant::now(),
            device_name: String::new(),
            show_audio_settings: false,
            show_guide: false,
            show_legal: false,
            legacy_drums: false,
            guide: Default::default(),
            show_welcome: false,
            welcome_never: false,
            device_list: vec![],
            sel_ch_id,
            rec_pending: HashMap::new(),
            pedal: false,
            pedal_held: vec![],
            disk_version: None,
            path: None,
            status: String::new(),
            export_progress: Default::default(),
            export_rx: None,
            freeze_request: None,
            bouncing: None,
            title: String::new(),
            _stream: None,
            mic: AudioIn::default(),
            pending_takes: VecDeque::new(),
            input_list: vec![],
            midi_outputs: vec![],
            plugin_lists: HashMap::new(),
            idle: Default::default(),
            plugins_sent: vec![],
            plugin_filter: String::new(),
            last_bpm: 0.0,
            bpm_changed: Instant::now(),
            stretch_pending: false,
            loading: HashMap::new(),
            pending_audition: None,
            _midi: vec![],
        }
    }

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
        let from = if self.song_mode {
            let resume = self
                .paused_at
                .take()
                .filter(|&x| x < self.project.loop_len());
            match self.play_at.take() {
                Some(bar) => self.project.at(bar),
                None => resume.unwrap_or_else(|| self.project.at(self.song_from as f64)),
            }
        } else {
            0.0
        };
        let count_in = self.count_in && self.recording;
        _ = self.tx.try_send(Cmd::Play {
            song: self.song_mode,
            pattern: self.cur_pattern,
            from,
            count_in,
        });
        self.playing = true;
        self.rec_pending.clear();
        self.auto_rec.clear();
        self.loudness.reset();
        self.start_takes(from);
    }

    pub fn stop(&mut self) {
        // Keep what was still being played: notes held down, and the last of the mic's audio.
        let pedal = std::mem::replace(&mut self.pedal, false); // it would hold them on
        self.pedal_held.clear();
        for key in self.rec_pending.keys().copied().collect::<Vec<_>>() {
            self.record(key, 0.0, false);
        }
        self.pedal = pedal;
        self.drain_mic();
        self.paused_at = (self.playing && self.song_mode).then(|| self.shared.pos());
        _ = self.tx.try_send(Cmd::Stop);
        self.playing = false;
        self.end_takes();
    }

    pub fn toggle_play(&mut self) {
        if self.playing {
            self.stop()
        } else {
            self.play()
        }
    }

    /// Playhead in steps within the current pattern, when it is meaningful to show one.
    pub fn pattern_playhead(&self) -> Option<f64> {
        (self.playing && !self.song_mode).then(|| self.shared.pos())
    }

    pub fn set_song_mode(&mut self, song: bool) {
        self.song_mode = song;
        self.paused_at = None;
        if self.playing {
            self.play();
        }
    }

    pub fn set_metronome(&mut self, on: bool) {
        self.metronome = on;
        _ = self.tx.try_send(Cmd::Metronome(on));
    }

    fn update_meters(&mut self) {
        for t in 0..MIXER_TRACKS {
            for side in 0..2 {
                let m = &mut self.meters[t * 2 + side];
                *m = self.shared.take_meter(t, side).max(*m * 0.85);
            }
        }
    }

    fn drain_meters(&mut self) {
        let mut blocks = vec![];
        self.shared.loudness.drain(&mut blocks);
        // Idle blocks aren't part of the measurement.
        if self.playing {
            blocks.into_iter().for_each(|b| self.loudness.push(b));
        }
        self.shared.scope.drain(&mut self.scope);
        self.scope
            .drain(..self.scope.len().saturating_sub(SCOPE_LEN));
    }

    /// The status bar's note that audio has dropped out since the counters were reset.
    fn audio_warning(&self, ui: &mut egui::Ui) {
        let count = |n: &std::sync::atomic::AtomicU64| n.load(Ordering::Relaxed);
        let xruns = count(&self.shared.xruns);
        let late = count(&self.shared.late_buffers);
        let dropped = count(&self.shared.dropped_input);
        let monitor = count(&self.shared.monitor_underruns);
        if xruns + late + dropped + monitor > 0 {
            let hint = format!(
                "{xruns} device xruns, {late} late callbacks, {dropped} dropped input blocks, \
                 {monitor} monitor underruns. Increase the buffer in Audio & MIDI Settings. \
                 Reset in Studio Tools → Diagnostics."
            );
            ui.colored_label(theme::YELLOW, "Audio !")
                .on_hover_text(hint);
        }
    }

    fn clamp_selection(&mut self) {
        self.sel_channel = self
            .sel_channel
            .min(self.project.channels.len().saturating_sub(1));
        if self.cur_pattern >= self.project.patterns.len() {
            self.set_pattern(self.project.patterns.len() - 1);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.run_frame(ui);
    }

    /// Only runs on a clean quit, so a leftover autosave means the last session crashed.
    fn on_exit(&mut self) {
        _ = std::fs::remove_file(autosave_path());
    }
}

impl App {
    /// One frame: input, menus, every panel and window, then audio sync, undo and autosave.
    fn run_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.capture_window_edits();
        self.commit_history(&ctx);
        self.handle_menu(&ctx);
        self.handle_input(&ctx);
        if self._stream.is_some() || self.mic_armed() || self.audio_retry.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
            self.recover_devices();
        }
        self.update_meters();
        if !self.loading.is_empty() || self.bouncing.is_some() {
            // Notice when a background load or bounce finishes.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some(c) = self.project.channels.get(self.sel_channel) {
            self.sel_ch_id.store(c.id, Ordering::Relaxed);
        }
        if let Some(msg) = self.export_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(msg) => Some(msg),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Some("Export stopped unexpectedly.".into())
            }
        }) {
            self.status = msg;
            self.export_rx = None;
        }
        self.poll_bounce();
        match self.auto_request.take() {
            Some(ControlAction::Automate(t)) => self.create_automation(t),
            Some(ControlAction::Touch(t)) => self.record_automation(t),
            Some(ControlAction::Learn(t)) => {
                self.status = format!(
                    "MIDI learn: move a knob or fader on your controller to control {}",
                    t.name(&self.project)
                );
                self.learning = Some(t);
            }
            None => {}
        }
        let dropped = ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files));
        if dropped.len() > 1
            && dropped.iter().any(|f| {
                f.path()
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("beatrack"))
            })
        {
            self.status = "Drop a project by itself to open it.".into();
        } else {
            let mut next_row = self.playlist.hover.map(|(r, _)| r);
            for f in &dropped {
                let path = f.path();
                let ext = |x: &str| path.extension().is_some_and(|v| v.eq_ignore_ascii_case(x));
                if ext("beatrack") {
                    if self.confirm_discard() {
                        self.open_path(path.to_owned());
                    }
                    continue;
                }
                if ext("mid") || ext("midi") {
                    self.import_midi_path(path.to_owned());
                    continue;
                }
                if !ui::browser::is_sound(path) {
                    self.status =
                        "Drop a Beat Rack project, MIDI file, audio sample or SFZ instrument."
                            .into();
                    continue;
                }
                if !ext("sfz")
                    && let (View::Playlist, Some((_, bar)), Some(row)) =
                        (self.view, self.playlist.hover, next_row)
                {
                    if row >= crate::project::PLAYLIST_ROWS {
                        self.status = "No playlist rows left. Remaining files were skipped.".into();
                        break;
                    }
                    let before = self.project.playlist.len();
                    self.add_audio_clip(&path.to_string_lossy(), Some(row), bar);
                    if self.project.playlist.len() > before {
                        self.show_welcome = false;
                        next_row = Some(row + 1);
                    }
                    continue;
                }
                if self.project.channels.is_empty() || dropped.len() > 1 {
                    if self.project.channels.len() >= crate::project::MAX_CHANNELS {
                        self.status = "Channel limit reached. Remaining files were skipped.".into();
                        break;
                    }
                    let source = path.to_string_lossy();
                    if !ext("sfz") && self.sample(&source).data.len() <= 2 {
                        continue;
                    }
                    self.sel_channel = self.project.add_channel(
                        crate::sounds::display_name(&source),
                        Instrument::Sampler(SamplerParams::for_source(&source)),
                        0,
                    );
                    self.show_welcome = false;
                    self.status = format!("Added {}", crate::sounds::display_name(&source));
                } else {
                    self.set_sample(self.sel_channel, path);
                }
            }
        }
        let side = egui::Frame::new()
            .fill(theme::panel())
            .inner_margin(egui::Margin::same(10));
        egui::Panel::top("toolbar")
            .exact_size(62.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::card_fill())
                    .inner_margin(egui::Margin::symmetric(10, 0)),
            )
            .show(ui, |ui| ui::toolbar::show(self, ui));
        egui::Panel::bottom("status")
            .exact_size(24.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::panel())
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
                        ui.label(
                            egui::RichText::new("BETA")
                                .small()
                                .strong()
                                .color(theme::MINT),
                        )
                        .on_hover_text(concat!("Beat Rack ", env!("CARGO_PKG_VERSION")));
                    }
                    if crate::au::safe_mode() {
                        ui.colored_label(theme::YELLOW, "Safe Mode").on_hover_text(
                            "Audio Units disabled until restart. Plugin settings are kept.",
                        );
                    }
                    if self.export_rx.is_some() {
                        let pct = self.export_progress.percent.load(Ordering::Relaxed);
                        ui.add(
                            egui::ProgressBar::new(pct as f32 / 100.0)
                                .desired_width(120.0)
                                .text(format!("Rendering {pct}%")),
                        );
                        if pct == 100 {
                            ui.label("Finishing…");
                        } else if self.export_progress.cancelled.load(Ordering::Relaxed) {
                            ui.label("Cancelling…");
                        } else if ui.small_button("Cancel").clicked() {
                            self.export_progress
                                .cancelled
                                .store(true, Ordering::Relaxed);
                        }
                    } else {
                        ui.add_sized(
                            [ui.available_width() * 0.48, 16.],
                            egui::Label::new(
                                egui::RichText::new(&self.status)
                                    .size(11.)
                                    .color(theme::TEXT2),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&self.status);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let audio = if self.audio_ok {
                            format!("{:.1} kHz", self.sr / 1000.0)
                        } else {
                            "No audio".into()
                        };
                        let cpu = self.shared.load() * 100.0;
                        self.audio_warning(ui);
                        let cpu_color = if cpu > 80.0 {
                            theme::RED
                        } else if cpu > 50.0 {
                            theme::YELLOW
                        } else {
                            theme::TEXT3
                        };
                        ui.label(
                            egui::RichText::new(format!("CPU {cpu:.0}%"))
                                .size(11.0)
                                .color(cpu_color),
                        )
                        .on_hover_text("Share of the audio deadline each buffer uses");
                        ui.label(
                            egui::RichText::new(format!(
                                "{}  ·  {audio}  ·",
                                self.title
                                    .strip_suffix(crate::APP_NAME)
                                    .unwrap_or(&self.title)
                                    .trim_end_matches(" — ")
                            ))
                            .size(11.0)
                            .color(theme::TEXT3),
                        );
                    });
                });
            });
        if !self.settings.hide_patterns {
            egui::Panel::left("patterns")
                .resizable(true)
                .default_size(210.0)
                .frame(side)
                .show(ui, |ui| {
                    theme::segmented(
                        ui,
                        &mut self.browser_tab,
                        &[(false, "Patterns"), (true, "Browser")],
                    );
                    ui.add_space(6.0);
                    if self.browser_tab {
                        ui::browser::show(self, ui)
                    } else {
                        ui::side::patterns(self, ui)
                    }
                });
        }
        if !self.settings.hide_inspector {
            egui::Panel::right("inspector")
                .resizable(true)
                .default_size(290.0)
                .frame(side)
                .show(ui, |ui| ui::side::inspector(self, ui));
        }
        if self.detached_mixer && self.view == View::Mixer {
            self.detached_mixer = false;
        }
        if self.detached_mixer {
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("detached_mixer"),
                egui::ViewportBuilder::default()
                    .with_title("Beat Rack · Mixer")
                    .with_inner_size([1100., 760.]),
                |ui, _| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.detached_mixer = false;
                    }
                    egui::CentralPanel::default().show(ui, |ui| {
                        if ui.small_button("Dock mixer").clicked() {
                            self.detached_mixer = false;
                            self.view = View::Mixer;
                        }
                        ui::mixer::show(self, ui);
                    });
                },
            );
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::canvas_alt())
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| match self.view {
                View::Playlist => ui::playlist::show(self, ui),
                View::Rack => ui::rack::show(self, ui),
                View::PianoRoll => ui::piano_roll::show(self, ui),
                View::Mixer => ui::mixer::show(self, ui),
            });

        if let Some(row) = self.freeze_request.take() {
            self.toggle_freeze(row);
        }
        self.studio_window(&ctx);
        self.shortcuts_window(&ctx);
        self.audio_settings_window(&ctx);
        self.guide_window(&ctx);
        self.legal_window(&ctx);
        self.welcome_window(&ctx);
        self.unsaved_takes_window(&ctx);
        self.clamp_selection();
        self.sync_audio(ctx.input(|i| i.pointer.any_down()));
        self.commit_history(&ctx);
        self.autosave();

        if ctx.input(|i| i.viewport().close_requested())
            && (if self.export_rx.is_some() {
                self.status = "Wait for the export to finish before quitting.".into();
                true
            } else {
                !self.confirm_discard()
            })
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map_or("Untitled".into(), |n| n.to_string_lossy().to_string());
        let title = format!(
            "{name}{} — {}",
            if self.dirty() { " •" } else { "" },
            crate::APP_NAME
        );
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
}

#[cfg(test)]
mod tests;
