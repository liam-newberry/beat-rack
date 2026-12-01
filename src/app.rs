use crate::audio::{self, AudioPrefs, InChunk, MidiMsg};
use crate::engine::{Cmd, Garbage, Shared, Snapshot};
use crate::fx::{FxKind, FxState};
use crate::menu::NativeMenu;
use crate::project::{
    AudioClip, AutoTarget, Automation, Clip, Instrument, MAX_FX, MIXER_TRACKS, Note, PLAYLIST_ROWS,
    Pattern, PluginParams, Project, SamplerParams, SynthParams, Tempo,
};
use crate::sounds::{self, Sample};
use crate::ui::ControlAction;
use crate::ui::{
    self, browser::BrowserState, piano_roll::PianoState, playlist::PlaylistState, theme,
};
use eframe::egui::{self, Key, Modifiers};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Playlist,
    Rack,
    PianoRoll,
    Mixer,
}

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

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub recent: Vec<String>,
    pub browser_root: Option<String>,
    #[serde(default)]
    pub audio_device: Option<String>,
    #[serde(default)]
    pub buffer_size: Option<u32>,
    #[serde(default)]
    pub input_device: Option<String>,
    #[serde(default)]
    pub midi_out: Option<String>,
    /// Send MIDI clock, start and stop to the MIDI output.
    #[serde(default)]
    pub midi_clock: bool,
    /// Export sample rate; 0 = 44.1 kHz.
    #[serde(default)]
    pub export_rate: u32,
    /// Export just the loop region in song mode.
    #[serde(default)]
    pub export_loop: bool,
    /// Record inputs 1 and 2 as left and right instead of mixing the input to mono.
    #[serde(default)]
    pub record_stereo: bool,
}

/// The armed audio input and the take being recorded from it.
#[derive(Default)]
struct AudioIn {
    stream: Option<cpal::Stream>,
    rx: Option<Receiver<InChunk>>,
    rate: f32,
    take: Vec<[f32; 2]>,
    stereo: bool,
    /// Song position (steps) the take starts at.
    from: f64,
    /// Loop recording: the loop region in bars (each pass is a take) and the takes' group id.
    punch: Option<(u32, u32)>,
    group: u32,
    /// This recording's loop takes so far: playlist index and whether it filled its pass.
    takes: Vec<(usize, bool)>,
}

/// Appends a captured chunk to the take. The first chunk is padded with silence for however far
/// the song had already moved past `from`, so the take lines up with the bar it starts on.
/// With `pass` (frames per loop pass), a take that fills the pass is cut there and the rest is
/// returned: the start of the next pass's take.
fn append_take(
    take: &mut Vec<[f32; 2]>,
    c: &InChunk,
    from: f64,
    frames_per_step: f64,
    pass: Option<usize>,
) -> Option<Vec<[f32; 2]>> {
    if take.is_empty() {
        take.resize(
            ((c.pos - from) * frames_per_step).max(0.0) as usize,
            [0.0; 2],
        );
    }
    take.extend(
        c.data
            .iter()
            .zip(&c.right)
            .take(c.frames)
            .map(|(&l, &r)| [l, r]),
    );
    // shortcut: passes are cut by frame count, not re-synced to the song position; fine unless input and output clocks drift over very long sessions,
    // or a tempo jump inside the loop (the engine applies it up to a block late, so each pass drifts by under a block's length × the tempo ratio).
    pass.filter(|&n| take.len() > n).map(|n| take.split_off(n))
}

fn recordings_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Music/Beat Rack/Recordings")
}

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join("Library/Application Support/Beat Rack")
}

fn autosave_path() -> PathBuf {
    data_dir().join("autosave.beatrack")
}

/// Samples in each spectrum frame.
pub const SCOPE_LEN: usize = 4096;

/// Where your own presets of one kind are kept.
pub fn preset_dir(kind: &str) -> PathBuf {
    data_dir().join("Presets").join(kind)
}

const AUTOSAVE_EVERY: Duration = Duration::from_secs(60);

pub struct App {
    pub project: Project,
    committed: Project,
    saved: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    sent: Option<Project>,
    /// Each slot's effect kind and plugin settings as last sent to the audio thread.
    fx_sent: [[Option<(FxKind, Option<PluginParams>)>; MAX_FX]; MIXER_TRACKS],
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
    device_list: Vec<String>,
    sel_ch_id: Arc<AtomicU32>,
    rec_pending: HashMap<u8, (f64, f32)>,
    /// Sustain pedal down, and the recorded keys it is holding.
    pedal: bool,
    pedal_held: Vec<u8>,
    path: Option<PathBuf>,
    pub status: String,
    export_rx: Option<Receiver<String>>,
    title: String,
    _stream: Option<cpal::Stream>,
    mic: AudioIn,
    pub input_list: Vec<String>,
    midi_outputs: Vec<String>,
    /// Installed plugins by kind, and parameter lists by plugin, both filled on first use.
    plugin_lists: HashMap<u32, Arc<Vec<(crate::au::Plugin, String)>>>,
    /// Plugin settings as last sent to the audio thread, by channel id.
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

/// Reads a MIDI file into (track name, notes in steps) per track that has notes, plus its first tempo.
pub fn parse_midi(bytes: &[u8]) -> Result<(Vec<(String, Vec<Note>)>, Option<f32>), String> {
    use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
    let smf = Smf::parse(bytes).map_err(|e| format!("not a readable MIDI file ({e})"))?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("timecode-based MIDI files aren't supported".into());
    };
    let ticks_per_step = ppq.as_int() as f64 / 4.0;
    let mut tempo = None;
    let mut out = vec![];
    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut name = format!("MIDI {}", ti + 1);
        let (mut tick, mut open, mut notes) = (0u64, HashMap::<u8, (u64, f32)>::new(), vec![]);
        for ev in track {
            tick += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) if !n.is_empty() => {
                    name = String::from_utf8_lossy(n).trim().to_string()
                }
                TrackEventKind::Meta(MetaMessage::Tempo(us)) if tempo.is_none() => {
                    tempo = Some(60_000_000.0 / us.as_int() as f32)
                }
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { key, vel },
                    ..
                } if vel.as_int() > 0 => {
                    open.insert(key.as_int(), (tick, vel.as_int() as f32 / 127.0));
                }
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. },
                    ..
                } => {
                    if let Some((on, vel)) = open.remove(&key.as_int()) {
                        let len = ((tick - on) as f64 / ticks_per_step).max(0.1);
                        notes.push(Note {
                            start: on as f64 / ticks_per_step,
                            len,
                            key: key.as_int(),
                            vel,
                            slide: false,
                            pan: 0.0,
                            fine: 0.0,
                        });
                    }
                }
                _ => {}
            }
        }
        if !notes.is_empty() {
            out.push((name, notes));
        }
    }
    Ok((out, tempo))
}

/// A type-1 MIDI file of one pattern: a tempo track, then one track per channel with notes.
pub fn midi_bytes(project: &Project, pattern: usize) -> Vec<u8> {
    use midly::num::{u4, u7, u15, u24, u28};
    use midly::{
        Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind,
    };
    const TPS: u32 = 24; // ticks per 16th step at 96 PPQ
    let pat = &project.patterns[pattern];
    let tempo = u24::new((60_000_000.0 / project.bpm) as u32);
    let mut tracks = vec![vec![
        TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::Tempo(tempo)),
        },
        TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::TimeSignature(
                project.time_sig.0 as u8,
                project.time_sig.1.trailing_zeros() as u8,
                24,
                8,
            )),
        },
        TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        },
    ]];
    for (id, notes) in &pat.notes {
        let Some(ch) = project.channel_index(*id) else {
            continue;
        };
        let mut evs: Vec<(u32, bool, u8, u8)> = vec![]; // tick, is note-on, key, velocity
        for n in notes {
            let on = (n.start * TPS as f64).round() as u32;
            let off = ((n.start + n.len) * TPS as f64)
                .round()
                .max(on as f64 + 1.0) as u32;
            evs.push((
                on,
                true,
                n.key.min(127),
                (n.vel * 127.0).round().clamp(1.0, 127.0) as u8,
            ));
            evs.push((off, false, n.key.min(127), 0));
        }
        evs.sort_by_key(|e| (e.0, e.1)); // note-offs before note-ons at the same tick
        let mut track = vec![TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::TrackName(
                project.channels[ch].name.as_bytes(),
            )),
        }];
        let mut last = 0;
        for (tick, on, key, vel) in evs {
            let message = if on {
                MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(vel),
                }
            } else {
                MidiMessage::NoteOff {
                    key: u7::new(key),
                    vel: u7::new(0),
                }
            };
            track.push(TrackEvent {
                delta: u28::new(tick - last),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message,
                },
            });
            last = tick;
        }
        track.push(TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        });
        tracks.push(track);
    }
    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(u15::new(96))),
        tracks,
    };
    let mut out = vec![];
    smf.write_std(&mut out).expect("writing to memory");
    out
}

/// Slice points at the attacks of a loop: where short-window energy jumps well above the
/// previous window, at least 80 ms apart. Always starts with 0.
pub fn auto_slices(s: &Sample) -> Vec<u32> {
    const WIN: usize = 256;
    let levels: Vec<f32> = s.levels().collect();
    let energy: Vec<f32> = levels
        .chunks(WIN)
        .map(|c| c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32)
        .collect();
    let loudest = energy.iter().cloned().fold(0.0, f32::max);
    let min_gap = (0.08 * s.rate) as usize / WIN;
    let mut out = vec![0u32];
    let mut last = 0usize;
    for i in 1..energy.len() {
        let rising = energy[i] > energy[i - 1] * 4.0 && energy[i] > loudest * 0.02;
        if rising && i - last >= min_gap.max(1) && out.len() < crate::project::MAX_SLICES {
            out.push((i * WIN) as u32);
            last = i;
        }
    }
    out
}

/// "builtin:Trap Hard/Kick" → "Kick"; "/path/to/Snare 2.wav" → "Snare 2".
pub fn display_name(source: &str) -> String {
    match source.strip_prefix("builtin:") {
        Some(b) => b.rsplit('/').next().unwrap_or(b).to_string(),
        None => Path::new(source)
            .file_stem()
            .map_or("Sample".into(), |n| n.to_string_lossy().to_string()),
    }
}

fn new_project() -> Project {
    let mut p = Project::empty();
    for name in ["Kick", "Clap", "Closed Hat", "Snare"] {
        p.add_channel(
            name,
            Instrument::Sampler(SamplerParams::new(format!("builtin:Trap Hard/{name}"))),
            0,
        );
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
        let empty = Arc::new(Sample {
            data: vec![0.0; 2],
            rate: 44_100.0,
            zones: vec![],
            right: vec![],
        });
        let sel_ch_id = Arc::new(AtomicU32::new(project.channels[0].id));
        let (midi_tx, midi_rx) = channel();

        let mut app = App {
            committed: project.clone(),
            saved: project.clone(),
            project,
            undo: vec![],
            redo: vec![],
            sent: None,
            fx_sent: Default::default(),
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
            loop_bars: None,
            loop_sent: None,
            piano: PianoState::default(),
            playlist: PlaylistState::default(),
            browser: BrowserState::default(),
            browser_tab: false,
            settings: std::fs::read_to_string(data_dir().join("settings.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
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
            shared: shared.clone(),
            tx: tx.clone(),
            garbage,
            audio_ok: false,
            sr: 44_100.0,
            midi_rx,
            midi_audio: Arc::new(std::sync::Mutex::new(tx.clone())),
            midi_names: vec![],
            learning: None,
            last_cc: Instant::now(),
            device_name: String::new(),
            show_audio_settings: false,
            device_list: vec![],
            sel_ch_id: sel_ch_id.clone(),
            rec_pending: HashMap::new(),
            pedal: false,
            pedal_held: vec![],
            path: None,
            status: String::new(),
            export_rx: None,
            title: String::new(),
            _stream: None,
            mic: AudioIn::default(),
            input_list: vec![],
            midi_outputs: vec![],
            plugin_lists: HashMap::new(),
            plugins_sent: vec![],
            plugin_filter: String::new(),
            last_bpm: 0.0,
            bpm_changed: Instant::now(),
            stretch_pending: false,
            loading: HashMap::new(),
            pending_audition: None,
            _midi: vec![],
        };

        drop(shared);
        app.launch_audio(rx, garbage_tx);
        let repaint_ctx = ctx.clone();
        let (conns, names) =
            audio::start_midi(app.midi_audio.clone(), midi_tx, sel_ch_id, move || {
                repaint_ctx.request_repaint()
            });
        if !names.is_empty() {
            app.status += &format!(" MIDI: {}", names.join(", "));
        }
        app._midi = conns;
        app.midi_names = names;
        drop(tx);
        app.menu = Some(NativeMenu::install(ctx));
        app.refresh_recent_menu();
        app.offer_recovery();
        app
    }

    // ---- autosave, recovery, settings ----

    fn offer_recovery(&mut self) {
        let path = autosave_path();
        let Ok(json) = std::fs::read_to_string(&path) else {
            return;
        };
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
        self.capture_plugin_state();
        let json = serde_json::to_string(&self.project).expect("project serializes");
        if let Err(e) =
            std::fs::create_dir_all(data_dir()).and_then(|_| std::fs::write(autosave_path(), json))
        {
            self.status = format!("Autosave failed: {e}");
        }
    }

    pub fn save_settings(&self) {
        let json = serde_json::to_string_pretty(&self.settings).expect("settings serialize");
        _ = std::fs::create_dir_all(data_dir())
            .and_then(|_| std::fs::write(data_dir().join("settings.json"), json));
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
                "export_stems" => self.export_stems(),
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
                "export_midi" => self.export_midi(),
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
                    let text = arboard::Clipboard::new()
                        .and_then(|mut c| c.get_text())
                        .unwrap_or_default();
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
                "help_readme" => {
                    _ = std::process::Command::new("open")
                        .arg("https://github.com/Writing-For-Rights/audio-mixer-clone#readme")
                        .spawn()
                }
                "help_shortcuts" => self.show_shortcuts = true,
                r => {
                    if let Some(path) = r
                        .strip_prefix("recent:")
                        .and_then(|i| i.parse::<usize>().ok())
                        .and_then(|i| self.settings.recent.get(i).cloned())
                    {
                        if self.confirm_discard() {
                            self.open_path(PathBuf::from(path));
                        }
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
            self.browser_tab,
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

    // ---- samples for the browser and audio clips ----

    /// `source` is a file path or "builtin:Kit/Sound".
    pub fn audition(&mut self, source: &str) {
        // shortcut: every auditioned file stays in the sample cache until quit; add eviction if browsing huge libraries.
        let s = self.sample(source).preview();
        if self.loading.contains_key(source) {
            self.pending_audition = Some(source.to_string()); // plays when it finishes loading
            return;
        }
        _ = self.tx.try_send(Cmd::Audition(Some(s)));
    }

    /// Picks up instruments that finished loading in the background.
    fn poll_loading(&mut self) {
        let done: Vec<(String, Result<Arc<Sample>, String>)> = self
            .loading
            .iter()
            .filter_map(|(k, rx)| rx.try_recv().ok().map(|r| (k.clone(), r)))
            .collect();
        for (key, result) in done {
            self.loading.remove(&key);
            match result {
                Ok(s) => {
                    self.status = format!("Loaded {}.", display_name(&key));
                    self.cache.insert(key.clone(), s);
                    self.sent = None; // rebuild the audio snapshot with the real instrument
                    if self.pending_audition.as_deref() == Some(key.as_str()) {
                        self.pending_audition = None;
                        self.audition(&key);
                    }
                }
                Err(e) => {
                    self.status = format!("Could not load {}: {e}", display_name(&key));
                    self.cache.insert(key, self.empty.clone());
                }
            }
        }
    }

    pub fn add_audio_clip(&mut self, source: &str, row: Option<u32>, start: f64) {
        let src = source.to_string();
        let s = self.sample(&src);
        if s.data.len() <= 2 {
            return; // load failed; `sample` set the status
        }
        if !s.zones.is_empty() {
            self.status = format!(
                "{} is an instrument: load it into a channel instead.",
                display_name(source)
            );
            return;
        }
        let secs = s.data.len() as f64 / s.rate as f64;
        let end = self
            .project
            .bar_at(self.project.step_after(self.project.at(start), secs));
        let len = (end - start - 1e-6).ceil().max(1.0);
        let row = row.unwrap_or_else(|| self.free_row(start, len));
        let track = self
            .project
            .channels
            .get(self.sel_channel)
            .map_or(0, |c| c.track);
        let source_bpm = sounds::bpm_from_name(&src).unwrap_or(0.0);
        let audio = AudioClip {
            source: src,
            gain: 1.0,
            track,
            source_bpm,
            ..Default::default()
        };
        self.project.playlist.push(Clip {
            audio: Some(audio),
            ..Clip::pattern(0, row, start, len)
        });
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        self.status = format!(
            "Added {} to the playlist at bar {}",
            display_name(source),
            start as u32 + 1
        );
    }

    /// Renders the selected clips (with the song's automation and their insert effects) to one
    /// audio clip that takes their place.
    pub fn bounce_selection(&mut self) {
        let picked: Vec<usize> = self
            .playlist
            .sel
            .iter()
            .copied()
            .filter(|&i| {
                self.project
                    .playlist
                    .get(i)
                    .is_some_and(|c| c.auto.is_none())
            })
            .collect();
        if picked.is_empty() {
            self.status = "Select pattern or audio clips to bounce.".into();
            return;
        }
        let start = picked
            .iter()
            .map(|&i| self.project.playlist[i].start)
            .fold(f64::INFINITY, f64::min);
        let end = picked
            .iter()
            .map(|&i| self.project.playlist[i].start + self.project.playlist[i].len)
            .fold(0.0, f64::max);
        let (from, to) = (self.project.at(start), self.project.at(end));
        // A copy of the song with only the picked clips and the automation, and the master left
        // out: the new clip plays through it again.
        let mut copy = self.project.clone();
        let mut i = 0;
        copy.playlist.retain(|c| {
            i += 1;
            c.auto.as_ref().is_some_and(|a| {
                !matches!(
                    a.target,
                    AutoTarget::TrackVol(0)
                        | AutoTarget::TrackPan(0)
                        | AutoTarget::Fx { track: 0, .. }
                        | AutoTarget::PluginFx { track: 0, .. }
                )
            }) || picked.contains(&(i - 1))
        });
        copy.mixer[0].fx.clear();
        (copy.mixer[0].vol, copy.mixer[0].pan) = (1.0, 0.0);
        copy.rows.iter_mut().for_each(|r| r.solo = false);
        let live = std::mem::replace(&mut self.project, copy);
        let snap = self.build_snapshot(false);
        self.project = live;
        let dir = recordings_dir();
        let n = (1..)
            .find(|n| !dir.join(format!("Bounce {n}.wav")).exists())
            .unwrap_or(1);
        let path = dir.join(format!("Bounce {n}.wav"));
        // shortcut: renders on the UI thread, which stalls it for long selections.
        let written = sounds::bounce(snap, from, to).and_then(|audio| {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: sounds::BOUNCE_RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut w = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
            audio
                .iter()
                .try_for_each(|&x| w.write_sample(x))
                .map_err(|e| e.to_string())?;
            w.finalize().map_err(|e| e.to_string())
        });
        self.sent = None; // the cache was rebuilt for the copy
        if let Err(e) = written {
            self.status = format!("Couldn't bounce ({e}).");
            return;
        }
        let row = picked
            .iter()
            .map(|&i| self.project.playlist[i].row)
            .min()
            .unwrap_or(0);
        let mut i = 0;
        self.project.playlist.retain(|_| {
            i += 1;
            !picked.contains(&(i - 1))
        });
        let src = path.to_string_lossy().to_string();
        self.add_audio_clip(&src, Some(row), start);
        if let Some(c) = self.project.playlist.last_mut() {
            if let Some(a) = &mut c.audio {
                a.track = 0;
            }
        }
        self.status = format!(
            "Bounced to Bounce {n}.wav in ~/Music/Beat Rack/Recordings. Undo brings the clips back."
        );
    }

    fn free_row(&self, start: f64, len: f64) -> u32 {
        (0..PLAYLIST_ROWS)
            .find(|&r| {
                !self
                    .project
                    .playlist
                    .iter()
                    .any(|c| c.row == r && c.start < start + len && start < c.start + c.len)
            })
            .unwrap_or(PLAYLIST_ROWS - 1)
    }

    /// Peak envelope (one value per 256 frames) for drawing waveforms.
    /// Also returns the sample's rate, to map peaks to time.
    pub fn peaks(&mut self, source: &str) -> (Arc<Vec<f32>>, f32) {
        let s = self.sample(source);
        if let Some(p) = self.peaks.get(source) {
            return (p.clone(), s.rate);
        }
        let levels: Vec<f32> = s.levels().collect();
        let p = Arc::new(
            levels
                .chunks(256)
                .map(|c| c.iter().copied().fold(0.0f32, f32::max))
                .collect(),
        );
        self.peaks.insert(source.to_string(), Arc::clone(&p));
        (p, s.rate)
    }

    fn create_automation(&mut self, target: AutoTarget) {
        // A plugin parameter starts from what the plugin is playing now (its window may have changed it).
        let live = match target {
            AutoTarget::Plugin { ch, param, .. } => {
                crate::au::param_of(crate::au::Slot::Chan(ch), param)
            }
            AutoTarget::PluginFx {
                track, slot, param, ..
            } => crate::au::param_of(crate::au::Slot::Fx(track, slot), param),
            _ => None,
        };
        let v = live
            .or_else(|| target.current(&self.project))
            .map_or(0.5, |x| target.norm(x));
        let (start, len) = (self.song_from as f64, 4.0);
        let row = self.free_row(start, len);
        let steps = self.project.at(start + len) - self.project.at(start);
        let auto = Automation {
            target,
            points: vec![(0.0, v), (steps, v)],
            curves: vec![],
        };
        self.project.playlist.push(Clip {
            auto: Some(auto),
            ..Clip::pattern(0, row, start, len)
        });
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        self.view = View::Playlist;
        self.status = format!(
            "Automation clip for {} added at bar {}. Edit its points below the playlist.",
            target.name(&self.project),
            self.song_from + 1
        );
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
        let from = if self.song_mode {
            self.project.at(self.song_from as f64)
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
        self.end_takes();
        self.mic.from = from;
        // With a loop region in song mode, recording covers just that section, one take per pass.
        self.mic.punch = self.loop_bars.filter(|(a, b)| self.song_mode && b > a);
        if let Some((a, _)) = self.mic.punch {
            self.mic.from = self.project.at(a as f64);
            self.mic.group = self
                .project
                .playlist
                .iter()
                .filter_map(|c| c.audio.as_ref())
                .map(|a| a.take)
                .max()
                .unwrap_or(0)
                + 1;
        }
    }

    pub fn stop(&mut self) {
        _ = self.tx.try_send(Cmd::Stop);
        self.playing = false;
        self.end_takes();
    }

    // ---- plugins ----

    /// Installed Audio Units of `kind` (au::INSTRUMENT or au::EFFECT), scanned once.
    pub fn plugin_list(&mut self, kind: u32) -> Arc<Vec<(crate::au::Plugin, String)>> {
        self.plugin_lists
            .entry(kind)
            .or_insert_with(|| Arc::new(crate::au::list(kind)))
            .clone()
    }

    /// A plugin's parameters, read once from a throwaway instance.
    pub fn plugin_params(&mut self, p: crate::au::Plugin) -> Arc<Vec<crate::au::ParamInfo>> {
        crate::au::params_of(p)
    }

    /// Copies what users changed inside plugin windows (presets, knobs) from the running instances
    /// into the project, so saving and reopening keeps it. Slider values are refreshed too, since
    /// they're applied on top of the saved state.
    /// shortcut: runs on save, autosave and audio restart only, so undo doesn't see window edits and they alone don't mark the project unsaved.
    pub fn capture_plugin_state(&mut self) {
        use crate::au::{Slot, param_of, state_of};
        // Automation may be holding parameters, and those values aren't the plugin's own.
        // shortcut: a save during song playback keeps the previous capture of window edits.
        if self.playing && self.song_mode {
            return;
        }
        let mut slots: Vec<(Slot, crate::au::Plugin)> = self
            .project
            .channels
            .iter()
            .filter_map(|c| {
                if let Instrument::Plugin(p) = &c.inst {
                    Some((Slot::Chan(c.id), p.id()))
                } else {
                    None
                }
            })
            .collect();
        for (t, tr) in self.project.mixer.iter().enumerate() {
            slots.extend(
                tr.fx
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| e.plugin.as_ref().map(|p| (Slot::Fx(t, i), p.id()))),
            );
        }
        for (slot, id) in slots {
            let Some(state) = state_of(slot) else {
                continue;
            };
            let info = self.plugin_params(id);
            let params: Vec<(u32, f32)> = info
                .iter()
                .filter_map(|x| {
                    param_of(slot, x.id)
                        .filter(|v| (v - x.default).abs() > 1e-6)
                        .map(|v| (x.id, v))
                })
                .collect();
            let p = match slot {
                Slot::Chan(cid) => self
                    .project
                    .channels
                    .iter_mut()
                    .find(|c| c.id == cid)
                    .and_then(|c| {
                        if let Instrument::Plugin(p) = &mut c.inst {
                            Some(p)
                        } else {
                            None
                        }
                    }),
                Slot::Fx(t, i) => self.project.mixer[t]
                    .fx
                    .get_mut(i)
                    .and_then(|e| e.plugin.as_mut()),
            };
            if let Some(p) = p.filter(|p| p.id() == id) {
                let b64 = crate::project::b64_encode(&state);
                if p.state.as_deref() != Some(b64.as_str()) {
                    p.state = Some(b64);
                }
                if p.params != params {
                    p.params = params;
                }
            }
        }
    }

    /// Opens new plugin instances, closes removed ones and forwards parameter changes to the audio thread.
    fn sync_plugins(&mut self) -> bool {
        let wanted: Vec<(u32, PluginParams)> = self
            .project
            .channels
            .iter()
            .filter_map(|c| {
                if let Instrument::Plugin(p) = &c.inst {
                    Some((c.id, p.clone()))
                } else {
                    None
                }
            })
            .collect();
        for (id, sent) in std::mem::take(&mut self.plugins_sent) {
            if !wanted.iter().any(|(w, p)| *w == id && p.id() == sent.id()) {
                if !self.send(Cmd::Plugin(id, None)) {
                    self.plugins_sent.push((id, sent));
                    return false;
                }
            } else {
                self.plugins_sent.push((id, sent));
            }
        }
        for (id, p) in wanted {
            match self
                .plugins_sent
                .iter()
                .position(|(s, sp)| *s == id && sp.id() == p.id())
            {
                Some(i) => {
                    let mut changes: Vec<(u32, f32)> = p
                        .params
                        .iter()
                        .copied()
                        .filter(|x| !self.plugins_sent[i].1.params.contains(x))
                        .collect();
                    // Parameters dropped from the list (Reset) go back to their defaults.
                    let dropped: Vec<u32> = self.plugins_sent[i]
                        .1
                        .params
                        .iter()
                        .map(|x| x.0)
                        .filter(|pid| !p.params.iter().any(|x| x.0 == *pid))
                        .collect();
                    if !dropped.is_empty() {
                        let info = self.plugin_params(p.id());
                        changes.extend(dropped.iter().filter_map(|pid| {
                            info.iter()
                                .find(|x| x.id == *pid)
                                .map(|x| (*pid, x.default))
                        }));
                    }
                    for (param, v) in changes {
                        if !self.send(Cmd::PluginParam(id, param, v)) {
                            return false;
                        }
                    }
                    self.plugins_sent[i].1 = p;
                }
                None => match p.open(
                    self.sr,
                    crate::engine::BLOCK as u32,
                    crate::au::Slot::Chan(id),
                ) {
                    Ok(au) => {
                        if !self.send(Cmd::Plugin(id, Some(Box::new(au)))) {
                            return false;
                        }
                        self.plugins_sent.push((id, p));
                    }
                    Err(e) => {
                        self.status = format!("Couldn't open {} ({e}).", p.name);
                        self.plugins_sent.push((id, p)); // don't retry every frame
                    }
                },
            }
        }
        true
    }

    // ---- audio recording ----

    pub fn mic_armed(&self) -> bool {
        self.mic.stream.is_some()
    }

    /// Opens or releases the audio input. While armed, Record in song mode captures it.
    pub fn set_mic(&mut self, on: bool) {
        self.end_takes();
        self.mic = AudioIn::default(); // drops any open stream, releasing the mic
        if !on {
            self.shared.monitor_on.store(false, Ordering::Relaxed);
            return;
        }
        let stereo = self.settings.record_stereo;
        match audio::start_input(
            self.settings.input_device.as_deref(),
            stereo,
            self.shared.clone(),
            self.sr,
        ) {
            Ok((stream, rx, rate, name)) => {
                self.mic = AudioIn {
                    stream: Some(stream),
                    rx: Some(rx),
                    rate,
                    stereo,
                    ..Default::default()
                };
                let note = if rate != self.sr {
                    format!(
                        " Monitoring is off: the input runs at {rate} Hz and the output at {} Hz.",
                        self.sr
                    )
                } else {
                    String::new()
                };
                self.status = format!(
                    "Input armed: {name}. In song mode, press Record then Play to record a take.{note}"
                );
            }
            Err(e) => self.status = format!("Couldn't open the audio input ({e})."),
        }
    }

    /// Moves captured input into the take while song-mode recording is rolling.
    fn drain_mic(&mut self) {
        let Some(rx) = &self.mic.rx else { return };
        let chunks: Vec<InChunk> = rx.try_iter().collect();
        // Frames per 16th step where the take starts; only the first chunk's lead-in padding uses it.
        let fps = self.mic.rate as f64 * 15.0 / self.project.bpm_at(self.mic.from) as f64;
        let pass = self.pass_frames();
        for c in chunks {
            if self.recording && self.song_mode && self.playing && c.pos >= 0.0 {
                if let Some(rest) = append_take(&mut self.mic.take, &c, self.mic.from, fps, pass) {
                    self.finish_take();
                    self.mic.take = rest;
                }
            } else if self.playing && c.pos >= 0.0 {
                self.end_takes(); // Record was switched off mid-song
            }
        }
    }

    /// Frames in one loop pass while loop recording.
    fn pass_frames(&self) -> Option<usize> {
        self.mic.punch.map(|(a, b)| {
            (self
                .project
                .secs_between(self.project.at(a as f64), self.project.at(b as f64))
                * self.mic.rate as f64) as usize
        })
    }

    /// Ends a recording: saves the last take and, after loop recording, plays the last pass that
    /// was recorded in full (the stub from pressing Stop mid-pass stays muted).
    fn end_takes(&mut self) {
        self.finish_take();
        let takes = std::mem::take(&mut self.mic.takes);
        if let Some(&(i, _)) = takes.iter().rev().find(|t| t.1).or(takes.last()) {
            self.project.pick_take(i);
            if takes.len() > 1 {
                self.status = format!(
                    "Recorded {} takes; the last full one plays. Select another and press Use this take to swap.",
                    takes.len()
                );
            }
        }
    }

    /// Saves the take as a WAV in ~/Music/Beat Rack/Recordings and places it on the playlist.
    fn finish_take(&mut self) {
        // An unarmed input has rate 0, which made "shorter than 0.1 s" false for an empty take.
        if self.mic.take.is_empty() || self.mic.take.len() < (self.mic.rate * 0.1) as usize {
            self.mic.take.clear();
            return;
        }
        let take = std::mem::take(&mut self.mic.take);
        let full = self.pass_frames().is_some_and(|n| take.len() >= n);
        let dir = recordings_dir();
        let n = (1..)
            .find(|n| !dir.join(format!("Take {n}.wav")).exists())
            .unwrap_or(1);
        let path = dir.join(format!("Take {n}.wav"));
        let channels = if self.mic.stereo { 2 } else { 1 };
        let spec = hound::WavSpec {
            channels,
            sample_rate: self.mic.rate as u32,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let written = std::fs::create_dir_all(&dir)
            .map_err(|e| e.to_string())
            .and_then(|_| {
                let mut w = hound::WavWriter::create(&path, spec).map_err(|e| e.to_string())?;
                take.iter()
                    .flat_map(|f| &f[..channels as usize])
                    .try_for_each(|&x| w.write_sample(x))
                    .map_err(|e| e.to_string())?;
                w.finalize().map_err(|e| e.to_string())
            });
        if let Err(e) = written {
            self.status = format!("Couldn't save the recording ({e}).");
            return;
        }
        // A hair of rounding up, so a take starting on a bar line isn't filed just before it.
        let bar = ((self.project.bar_at(self.mic.from) + 1e-6) as u32) as f64;
        let count = self.project.playlist.len();
        self.add_audio_clip(&path.to_string_lossy(), None, bar);
        self.status = format!(
            "Recorded Take {n} ({:.1} s) at bar {}. Saved in ~/Music/Beat Rack/Recordings.",
            take.len() as f32 / self.mic.rate,
            bar as u32 + 1
        );
        if let (Some((a, b)), true) = (self.mic.punch, self.project.playlist.len() > count) {
            // A loop take: exactly the loop's length, grouped with the other passes. It stays muted
            // while recording goes on, so earlier passes don't play into the mic; end_takes picks one.
            let clip = &mut self.project.playlist[count];
            clip.len = (b - a) as f64;
            if let Some(au) = &mut clip.audio {
                au.take = self.mic.group;
                au.muted = true;
            }
            self.mic.takes.push((count, full));
        }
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

    pub fn load_sample_dialog(&mut self, ch: usize) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Sound or SFZ instrument", crate::ui::browser::SOUND_EXTS)
            .pick_file()
        else {
            return;
        };
        self.set_sample(ch, &path);
    }

    pub fn set_sample(&mut self, ch: usize, path: &Path) {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sfz"))
        {
            self.set_source(ch, &path.to_string_lossy()); // loads in the background
            return;
        }
        match sounds::load(path) {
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
        // A slicer keeps being a slicer: load the new loop and chop it.
        if let Some(Instrument::Slicer(_)) = self.project.channels.get(ch).map(|c| &c.inst) {
            let slices = auto_slices(&self.sample(source));
            if let Some(c) = self.project.channels.get_mut(ch) {
                if let Instrument::Slicer(p) = &mut c.inst {
                    p.source = source.into();
                    p.slices = slices;
                }
                c.name = display_name(source);
            }
            self.status = format!("Loaded {} into the slicer", display_name(source));
            return;
        }
        let fresh = SamplerParams::for_source(source);
        if let Some(c) = self.project.channels.get_mut(ch) {
            let keep = match &c.inst {
                Instrument::Sampler(p) if fresh.one_shot => SamplerParams {
                    source: source.into(),
                    ..p.clone()
                },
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
            self.project.add_channel(
                sound,
                Instrument::Sampler(SamplerParams::for_source(&src)),
                0,
            );
        }
        self.sel_channel = first.min(self.project.channels.len().saturating_sub(1));
        self.status = format!("Added the {kit} kit to the Channel Rack.");
    }

    // ---- audio sync ----

    pub fn sample(&mut self, source: &str) -> Arc<Sample> {
        if let Some(s) = self.cache.get(source) {
            return s.clone();
        }
        // A fitted version of another source (see `AudioClip::play_source`).
        if let Some((base, spec)) = source.split_once(crate::project::STRETCH_TAG) {
            let s = self.sample(base);
            let fitted = sounds::fit(&s, spec);
            self.cache.insert(source.to_string(), fitted.clone());
            return fitted;
        }
        if let Some(base) = source.strip_suffix(crate::project::REVERSE_TAG) {
            let s = self.sample(base);
            let back = |d: &[f32]| d.iter().rev().copied().collect();
            let flipped = Arc::new(Sample {
                data: back(&s.data),
                right: back(&s.right),
                rate: s.rate,
                zones: vec![],
            });
            // Not cached while the source is still loading.
            if s.data.len() > 2 {
                self.cache.insert(source.to_string(), flipped.clone());
            }
            return flipped;
        }
        // SFZ instruments can be hundreds of files: decode them off the UI thread. Until then the
        // channel is silent (the empty sample is returned but not cached).
        if source.to_ascii_lowercase().ends_with(".sfz") && !source.starts_with("builtin:") {
            if !self.loading.contains_key(source) {
                let (tx, rx) = channel();
                let path = PathBuf::from(source);
                std::thread::spawn(move || _ = tx.send(sounds::load(&path)));
                self.loading.insert(source.to_string(), rx);
                self.status = format!("Loading {}…", display_name(source));
            }
            return self.empty.clone();
        }
        let loaded = match source.strip_prefix("builtin:") {
            Some(name) => sounds::builtin(name),
            None if source.is_empty() => None,
            None => sounds::load(Path::new(source))
                .map_err(|e| self.status = format!("Missing sample {source}: {e}"))
                .ok(),
        };
        let s = loaded.unwrap_or_else(|| self.empty.clone());
        self.cache.insert(source.to_string(), s.clone());
        s
    }

    /// `settling`: the tempo or a drag is still moving, so clip fits that aren't computed yet play
    /// an instant preview instead. Exports pass false.
    fn build_snapshot(&mut self, settling: bool) -> Arc<Snapshot> {
        let sources: Vec<Option<String>> = self
            .project
            .channels
            .iter()
            .map(|c| match &c.inst {
                Instrument::Sampler(p) => Some(p.source.clone()),
                Instrument::Slicer(p) => Some(p.source.clone()),
                Instrument::Synth(_) | Instrument::Plugin(_) => None,
            })
            .collect();
        let mut samples = Vec::with_capacity(sources.len());
        for s in sources {
            samples.push(match s {
                Some(s) => self.sample(&s),
                None => self.empty.clone(),
            });
        }
        let bpm = self.project.bpm;
        let full: Vec<Option<String>> = self
            .project
            .playlist
            .iter()
            .map(|c| {
                c.audio
                    .as_ref()
                    .map(|a| a.play_source(&self.project.clip_tempo(c)))
            })
            .collect();
        // Stretching takes a moment, so it waits until the change has settled.
        let audio: Vec<Option<String>> = self
            .project
            .playlist
            .iter()
            .zip(&full)
            .map(|(c, key)| {
                let (a, key) = (c.audio.as_ref()?, key.as_ref()?);
                Some(if settling && !self.cache.contains_key(key) {
                    a.preview().play_source(&Tempo::steady(bpm))
                } else {
                    key.clone()
                })
            })
            .collect();
        self.stretch_pending = full != audio;
        let clip_samples = audio
            .iter()
            .map(|s| s.as_ref().map(|s| self.sample(s)))
            .collect();
        // Forget fitted versions nothing plays any more (the audio thread keeps its own Arcs).
        self.cache.retain(|k, _| {
            !k.contains(crate::project::STRETCH_TAG) || audio.iter().flatten().any(|a| a == k)
        });
        Arc::new(Snapshot {
            project: self.project.clone(),
            samples,
            clip_samples,
        })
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

    /// `held`: a mouse button is down.
    fn sync_audio(&mut self, held: bool) {
        while self.garbage.try_recv().is_ok() {}
        self.poll_loading();
        let want = self
            .loop_bars
            .map(|(a, b)| (self.project.at(a as f64), self.project.at(b as f64)));
        if want != self.loop_sent && self.send(Cmd::LoopRange(want)) {
            self.loop_sent = want;
        }
        if self.project.bpm != self.last_bpm {
            self.last_bpm = self.project.bpm;
            self.bpm_changed = Instant::now();
        }
        let settling = held || self.bpm_changed.elapsed() < Duration::from_millis(400);
        let stretch_due = self.stretch_pending && !settling;
        if !self.audio_ok || (self.sent.as_ref() == Some(&self.project) && !stretch_due) {
            return;
        }
        for t in 0..MIXER_TRACKS {
            for slot in 0..MAX_FX {
                let now = self.project.mixer[t]
                    .fx
                    .get(slot)
                    .map(|e| (e.kind, e.plugin.clone()));
                if now == self.fx_sent[t][slot] {
                    continue;
                }
                let same_plugin = matches!((&now, &self.fx_sent[t][slot]), (Some((_, Some(a))), Some((_, Some(b)))) if a.id() == b.id());
                if same_plugin {
                    // Same plugin, new parameter values: set them on the running instance.
                    let (Some((_, Some(a))), Some((_, Some(b)))) = (&now, &self.fx_sent[t][slot])
                    else {
                        unreachable!()
                    };
                    let mut changes: Vec<(u32, f32)> = a
                        .params
                        .iter()
                        .copied()
                        .filter(|x| !b.params.contains(x))
                        .collect();
                    let dropped: Vec<u32> = b
                        .params
                        .iter()
                        .map(|x| x.0)
                        .filter(|pid| !a.params.iter().any(|x| x.0 == *pid))
                        .collect();
                    let id = a.id();
                    if !dropped.is_empty() {
                        let info = self.plugin_params(id);
                        changes.extend(dropped.iter().filter_map(|pid| {
                            info.iter()
                                .find(|x| x.id == *pid)
                                .map(|x| (*pid, x.default))
                        }));
                    }
                    for (param, v) in changes {
                        if !self.send(Cmd::FxParam(t, slot, param, v)) {
                            return;
                        }
                    }
                } else if let Some(e) = self.project.mixer[t].fx.get(slot) {
                    let st = FxState::for_effect(e, self.sr, crate::au::Slot::Fx(t, slot));
                    if !self.send(Cmd::Fx(t, slot, st)) {
                        return;
                    }
                }
                self.fx_sent[t][slot] = now;
            }
        }
        if !self.sync_plugins() {
            return;
        }
        let snap = self.build_snapshot(settling);
        if self.send(Cmd::Snapshot(snap)) {
            self.sent = Some(self.project.clone());
        }
    }

    // ---- history & files ----

    fn clamp_selection(&mut self) {
        self.sel_channel = self
            .sel_channel
            .min(self.project.channels.len().saturating_sub(1));
        if self.cur_pattern >= self.project.patterns.len() {
            self.set_pattern(self.project.patterns.len() - 1);
        }
    }

    /// Brings edits made in plugin windows into the project, so they can be undone.
    // shortcut: noticed by parameter values, so a window change that moves none of them (some preset loads) only reaches the project on save.
    fn capture_window_edits(&mut self) {
        if self.window_checked.elapsed() < Duration::from_secs(1) || !crate::au::any_window_open() {
            return;
        }
        self.window_checked = Instant::now();
        let before = self.project.clone();
        self.capture_plugin_state();
        // Some plugins save different bytes every time; that alone isn't an edit.
        if self
            .project
            .plugins()
            .map(|p| &p.1.params)
            .eq(before.plugins().map(|p| &p.1.params))
        {
            self.project = before;
        }
    }

    /// After undo or redo, gives running plugins the state the project now holds.
    fn restore_plugins(&self, was: &Project) {
        for (slot, now) in self.project.plugins() {
            let changed = was
                .plugins()
                .any(|(s, old)| s == slot && old.id() == now.id() && old.state != now.state);
            if let Some(bytes) = now
                .state
                .as_deref()
                .filter(|_| changed)
                .and_then(crate::project::b64_decode)
            {
                crate::au::restore(slot, &bytes);
            }
        }
    }

    fn commit_history(&mut self, ctx: &egui::Context) {
        // A knob turned on a MIDI controller is one edit, not one per message.
        let turning = self.last_cc.elapsed() < Duration::from_millis(400);
        if self.project != self.committed && !ctx.input(|i| i.pointer.any_down()) && !turning {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.project.clone()));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.committed, prev.clone()));
            let was = std::mem::replace(&mut self.project, prev);
            self.restore_plugins(&was);
            self.clamp_selection();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo
                .push(std::mem::replace(&mut self.committed, next.clone()));
            let was = std::mem::replace(&mut self.project, next);
            self.restore_plugins(&was);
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
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Beat Rack project", &["beatrack"])
            .pick_file()
        else {
            return;
        };
        self.open_path(path);
    }

    fn open_path(&mut self, path: PathBuf) {
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str::<Project>(&s).map_err(|e| e.to_string()));
        match parsed {
            Ok(mut p) => {
                p.sanitize();
                sounds::relocate_samples(&mut p, &path);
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
            _ => match rfd::FileDialog::new()
                .add_filter("Beat Rack project", &["beatrack"])
                .set_file_name("Untitled.beatrack")
                .save_file()
            {
                Some(p) => p,
                None => return,
            },
        };
        self.capture_plugin_state();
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

    // ---- audio engine, settings, MIDI learn ----

    /// Opens the output stream with the saved device/buffer prefs and syncs engine state.
    fn launch_audio(&mut self, rx: Receiver<Cmd>, garbage_tx: SyncSender<Garbage>) {
        let prefs = AudioPrefs {
            device: self.settings.audio_device.clone(),
            buffer: self.settings.buffer_size,
            midi_out: self.settings.midi_out.clone(),
        };
        // The old instances are about to go: keep what was set in their windows, then close them.
        self.capture_plugin_state();
        crate::au::close_windows();
        let snap = self.build_snapshot(false);
        match audio::start(snap, rx, garbage_tx, self.shared.clone(), &prefs) {
            Ok((stream, sr, name)) => {
                self._stream = Some(stream);
                self.sr = sr;
                self.audio_ok = true;
                self.device_name = name;
                self.sent = Some(self.project.clone());
                self.fx_sent = Default::default();
                // The new engine opened every plugin itself.
                self.plugins_sent = self
                    .project
                    .channels
                    .iter()
                    .filter_map(|c| {
                        if let Instrument::Plugin(p) = &c.inst {
                            Some((c.id, p.clone()))
                        } else {
                            None
                        }
                    })
                    .collect();
                for (t, track) in self.project.mixer.iter().enumerate() {
                    for (slot, e) in track.fx.iter().enumerate() {
                        self.fx_sent[t][slot] = Some((e.kind, e.plugin.clone()));
                    }
                }
                self.loop_sent = None;
                if self.metronome {
                    _ = self.tx.try_send(Cmd::Metronome(true));
                }
                _ = self.tx.try_send(Cmd::MidiClock(self.settings.midi_clock));
                self.status = format!(
                    "Audio running on {} at {sr} Hz. Space = play/stop.",
                    self.device_name
                );
            }
            Err(e) => {
                self.audio_ok = false;
                self.status = format!("Audio unavailable ({e}). Editing and export still work.");
            }
        }
    }

    /// Rebuilds the audio engine, e.g. after changing the output device or buffer size.
    fn restart_audio(&mut self) {
        self.stop();
        self._stream = None; // drops the old engine on this thread
        let (tx, rx) = sync_channel(256);
        let (garbage_tx, garbage) = sync_channel(256);
        if let Ok(mut m) = self.midi_audio.lock() {
            *m = tx.clone();
        }
        self.tx = tx;
        self.garbage = garbage;
        self.launch_audio(rx, garbage_tx);
    }

    /// Writes a control being moved into its automation clip, when recording over the playing song.
    fn record_automation(&mut self, target: AutoTarget) {
        // Recording the tempo would move the song under the writing.
        if !(self.recording && self.song_mode && self.playing)
            || self.shared.counting_in.load(Ordering::Relaxed)
            || target == AutoTarget::Tempo
        {
            return;
        }
        let Some(value) = target.current(&self.project) else {
            return;
        };
        let (pos, v) = (self.shared.pos(), target.norm(value));
        let p = &self.project;
        let covering = p.playlist.iter().position(|c| {
            c.auto.as_ref().is_some_and(|a| a.target == target)
                && !p.row_silent(c.row)
                && (p.span(c).0..p.span(c).1).contains(&pos)
        });
        let i = match covering {
            Some(i) => i,
            // A clip this recording made grows as the playhead leaves it; otherwise start a new one.
            None => match self.auto_rec.get(&target.key()).map(|r| r.0).filter(|&i| {
                p.playlist.get(i).is_some_and(|c| {
                    c.auto.as_ref().is_some_and(|a| a.target == target) && p.span(c).0 <= pos
                })
            }) {
                Some(i) => {
                    let end = p.bar_at(pos).floor() + 1.0;
                    let c = &mut self.project.playlist[i];
                    c.len = end - c.start;
                    i
                }
                None => {
                    let start = p.bar_at(pos).floor();
                    let row = self.free_row(start, 1.0);
                    // Before the first move the clip holds what the control was set to.
                    let before = target
                        .current(&self.committed)
                        .map_or(v, |x| target.norm(x));
                    let auto = Automation {
                        target,
                        points: vec![(0.0, before)],
                        curves: vec![],
                    };
                    self.project.playlist.push(Clip {
                        auto: Some(auto),
                        ..Clip::pattern(0, row, start, 1.0)
                    });
                    self.project.playlist.len() - 1
                }
            },
        };
        let x = pos - self.project.origin(&self.project.playlist[i]);
        // Moves less than half a second apart are one gesture: everything between them is replaced.
        let since = match self.auto_rec.get(&target.key()) {
            Some(&(j, at, when))
                if j == i && at <= x && when.elapsed() < Duration::from_millis(500) =>
            {
                at
            }
            _ => x - 1e-6,
        };
        if let Some(a) = &mut self.project.playlist[i].auto {
            a.write(since, x, v);
        }
        self.auto_rec.insert(target.key(), (i, x, Instant::now()));
        self.status = format!("Recording {}", target.name(&self.project));
    }

    fn midi_cc(&mut self, cc: u8, value: u8) {
        self.last_cc = Instant::now();
        if cc == 64 {
            // Notes the pedal holds are recorded as long as they sound.
            self.pedal = value >= 64;
            if !self.pedal {
                for key in std::mem::take(&mut self.pedal_held) {
                    self.record(key, 0.0, false);
                }
            }
        }
        if let Some(t) = self.learning.take() {
            self.project.midi_map.retain(|m| m.0 != cc);
            self.project.midi_map.push((cc, t));
            self.status = format!("CC {cc} now controls {}", t.name(&self.project));
            return;
        }
        let targets: Vec<AutoTarget> = self
            .project
            .midi_map
            .iter()
            .filter(|m| m.0 == cc)
            .map(|m| m.1)
            .collect();
        for t in targets {
            let v = t.denorm(value as f32 / 127.0);
            t.set(&mut self.project, v);
            self.record_automation(t);
        }
    }

    fn audio_settings_window(&mut self, ctx: &egui::Context) {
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
                self.save_settings();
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
            self.save_settings();
        }
        if apply {
            self.save_settings();
            self.restart_audio();
        }
        self.show_audio_settings = open;
    }

    /// MP3 encodes directly with LAME; AAC and FLAC render a temporary WAV and use macOS's `afconvert`.
    /// The chosen export sample rate and, when asked for, the loop region in steps.
    fn render_options(&self, song: bool) -> sounds::Render {
        let range = self
            .loop_bars
            .filter(|(a, b)| song && self.settings.export_loop && b > a)
            .map(|(a, b)| (self.project.at(a as f64), self.project.at(b as f64)));
        let rate = if [44_100, 48_000, 96_000].contains(&self.settings.export_rate) {
            self.settings.export_rate
        } else {
            44_100
        };
        sounds::Render { rate, range }
    }

    /// Copies the project's samples into a folder beside it and saves.
    fn collect_samples(&mut self) {
        if self.path.is_none() {
            self.save(false);
        }
        let Some(path) = self.path.clone() else {
            return;
        };
        let dir = sounds::samples_dir(&path);
        let (moved, problems) = sounds::collect_samples(&mut self.project, &dir);
        self.save(false);
        if self.project != self.saved {
            return; // the save failed and says so
        }
        self.status = match problems.first() {
            None => format!("Collected {moved} samples into {}", dir.display()),
            Some(first) => format!(
                "Collected {moved} samples; {} couldn't be copied ({first}).",
                problems.len()
            ),
        };
    }

    fn export_compressed(&mut self, ext: &'static str) {
        let kind = match ext {
            "m4a" => "AAC audio",
            "mp3" => "MP3 audio",
            _ => "FLAC audio",
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter(kind, &[ext])
            .set_file_name(format!("song.{ext}"))
            .save_file()
        else {
            return;
        };
        let snap = self.build_snapshot(false);
        let (song, pattern) = (self.song_mode, self.cur_pattern);
        let mut options = self.render_options(song);
        if ext == "mp3" {
            options.rate = options.rate.min(48_000); // MP3 stops there
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            if ext == "mp3" {
                _ = tx.send(
                    match sounds::export_mp3(&path, snap, song, pattern, options) {
                        Ok(secs) => format!("Exported {secs:.1} s to {}", path.display()),
                        Err(e) => format!("Export failed: {e}"),
                    },
                );
                return;
            }
            let wav = path.with_extension("render.wav");
            let result =
                sounds::export_wav(&wav, snap, song, pattern, 24, options).and_then(|_| {
                    let args: &[&str] = if ext == "m4a" {
                        &["-f", "m4af", "-d", "aac", "-b", "256000"]
                    } else {
                        &["-f", "flac", "-d", "flac"]
                    };
                    let out = std::process::Command::new("/usr/bin/afconvert")
                        .args(args)
                        .arg(&wav)
                        .arg(&path)
                        .output()
                        .map_err(|e| e.to_string())?;
                    if out.status.success() {
                        Ok(())
                    } else {
                        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
                    }
                });
            _ = std::fs::remove_file(&wav);
            _ = tx.send(match result {
                Ok(()) => format!("Exported {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            });
        });
        self.export_rx = Some(rx);
        self.status = "Exporting…".into();
    }

    // ---- slicer ----

    fn slicer_source(&self, ch: usize) -> Option<String> {
        match self.project.channels.get(ch).map(|c| &c.inst) {
            Some(Instrument::Slicer(p)) if !p.source.is_empty() => Some(p.source.clone()),
            _ => None,
        }
    }

    fn set_slices(&mut self, ch: usize, slices: Vec<u32>) {
        if let Some(Instrument::Slicer(p)) = self.project.channels.get_mut(ch).map(|c| &mut c.inst)
        {
            p.slices = slices;
            p.slices.sort_unstable();
            p.slices.dedup();
            p.slices.truncate(crate::project::MAX_SLICES);
        }
    }

    pub fn slicer_auto(&mut self, ch: usize) {
        if let Some(src) = self.slicer_source(ch) {
            let slices = auto_slices(&self.sample(&src));
            self.status = format!("Found {} slices", slices.len());
            self.set_slices(ch, slices);
        }
    }

    pub fn slicer_equal(&mut self, ch: usize, n: u32) {
        if let Some(src) = self.slicer_source(ch) {
            let len = self.sample(&src).data.len() as u64;
            self.set_slices(
                ch,
                (0..n as u64).map(|i| (len * i / n as u64) as u32).collect(),
            );
        }
    }

    /// Writes one note per slice into the current pattern, timed so the loop plays back as recorded.
    pub fn slicer_fill(&mut self, ch: usize) {
        let Some(src) = self.slicer_source(ch) else {
            return;
        };
        let s = self.sample(&src);
        let Some(Instrument::Slicer(p)) = self.project.channels.get(ch).map(|c| c.inst.clone())
        else {
            return;
        };
        let id = self.project.channels[ch].id;
        let step_frames =
            s.rate as f64 * 60.0 / self.project.bpm as f64 / 4.0 / 2f64.powf(p.tune as f64 / 12.0);
        let len = s.data.len() as u32;
        let notes: Vec<Note> = p
            .slices
            .iter()
            .enumerate()
            .map(|(i, &start)| {
                let end = p.slices.get(i + 1).copied().unwrap_or(len);
                Note {
                    start: start as f64 / step_frames,
                    len: ((end - start) as f64 / step_frames).max(0.25),
                    key: crate::project::SLICE_ROOT + i as u8,
                    vel: 0.85,
                    slide: false,
                    pan: 0.0,
                    fine: 0.0,
                }
            })
            .collect();
        let total = len as f64 / step_frames;
        let bar = self.project.bar();
        let pat = self.pattern();
        pat.len = pat.len.max(((total / bar).ceil() * bar).min(512.0) as u32);
        pat.notes.insert(id, notes);
        self.status = format!("Filled the pattern with {} slices", p.slices.len());
    }

    // ---- MIDI files and stems ----

    fn import_midi(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI file", &["mid", "midi"])
            .pick_file()
        else {
            return;
        };
        let parsed = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| parse_midi(&b));
        let (tracks, tempo) = match parsed {
            Ok(t) => t,
            Err(e) => return self.status = format!("Could not import {}: {e}", path.display()),
        };
        let mut pattern = Pattern::new(
            path.file_stem()
                .map_or("MIDI".into(), |n| n.to_string_lossy().to_string()),
            16,
        );
        let mut added = 0;
        for (name, notes) in tracks {
            if self.project.channels.len() >= crate::project::MAX_CHANNELS {
                break;
            }
            let ch =
                self.project
                    .add_channel(name, Instrument::Synth(SynthParams::preset("Keys")), 0);
            let end = notes.iter().map(|n| n.start + n.len).fold(0.0, f64::max);
            pattern.len = pattern
                .len
                .max(((end / self.project.bar()).ceil() * self.project.bar()).min(512.0) as u32);
            pattern.notes.insert(self.project.channels[ch].id, notes);
            added += 1;
        }
        if added == 0 {
            return self.status = "No notes found in that MIDI file.".into();
        }
        self.project.patterns.push(pattern);
        self.set_pattern(self.project.patterns.len() - 1);
        self.view = View::PianoRoll;
        self.status = match tempo {
            Some(t) => format!(
                "Imported {added} MIDI tracks as channels. The file's tempo is {t:.1} BPM (yours is unchanged)."
            ),
            None => format!("Imported {added} MIDI tracks as channels."),
        };
    }

    fn export_midi(&mut self) {
        let name = self.project.patterns[self.cur_pattern].name.clone();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI file", &["mid"])
            .set_file_name(format!("{name}.mid"))
            .save_file()
        else {
            return;
        };
        self.status = match std::fs::write(&path, midi_bytes(&self.project, self.cur_pattern)) {
            Ok(()) => format!("Exported {name} to {}", path.display()),
            Err(e) => format!("MIDI export failed: {e}"),
        };
    }

    /// One WAV per mixer insert that has something routed to it, rendered soloed.
    fn export_stems(&mut self) {
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Choose a folder for the stems")
            .pick_folder()
        else {
            return;
        };
        let snap = self.build_snapshot(false);
        let p = &self.project;
        let used: Vec<usize> = (1..MIXER_TRACKS)
            .filter(|&t| {
                p.channels.iter().any(|c| c.track == t)
                    || p.playlist
                        .iter()
                        .any(|c| c.audio.as_ref().is_some_and(|a| a.track == t))
                    || p.mixer
                        .iter()
                        .any(|m| m.route == t || m.sends.iter().any(|s| s.0 == t))
            })
            .collect();
        if used.is_empty() {
            return self.status =
                "Nothing is routed to a mixer insert yet; stems are per insert.".into();
        }
        let song = self.song_mode;
        let pattern = self.cur_pattern;
        let options = self.render_options(song);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut done = vec![];
            for t in used {
                let mut project = snap.project.clone();
                for (i, m) in project.mixer.iter_mut().enumerate() {
                    m.solo = i == t;
                }
                let name = format!("{t:02} {}.wav", project.mixer[t].name.replace('/', "-"));
                let stem = Arc::new(Snapshot {
                    project,
                    samples: snap.samples.clone(),
                    clip_samples: snap.clip_samples.clone(),
                });
                if let Err(e) =
                    sounds::export_wav(&dir.join(&name), stem, song, pattern, 24, options)
                {
                    _ = tx.send(format!("Stem export failed on {name}: {e}"));
                    return;
                }
                done.push(name);
            }
            _ = tx.send(format!(
                "Exported {} stems to {}",
                done.len(),
                dir.display()
            ));
        });
        self.export_rx = Some(rx);
        self.status = "Exporting stems…".into();
    }

    fn export(&mut self, song: bool) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV audio", &["wav"])
            .set_file_name(if song { "song.wav" } else { "pattern.wav" })
            .save_file()
        else {
            return;
        };
        let snap = self.build_snapshot(false);
        let pattern = self.cur_pattern;
        let options = self.render_options(song);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let msg = match sounds::export_wav(&path, snap, song, pattern, 24, options) {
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
        if !on && self.pedal && self.rec_pending.contains_key(&key) {
            if !self.pedal_held.contains(&key) {
                self.pedal_held.push(key);
            }
            return;
        }
        // Re-striking a held key ends the earlier note here.
        if on && self.pedal_held.contains(&key) {
            self.pedal_held.retain(|&k| k != key);
            let pedal = std::mem::replace(&mut self.pedal, false);
            self.record(key, 0.0, false);
            self.pedal = pedal;
        }
        if on {
            self.rec_pending.insert(key, (pos, vel));
            return;
        }
        let Some((start, vel)) = self.rec_pending.remove(&key) else {
            return;
        };
        let Some(id) = self.project.channels.get(self.sel_channel).map(|c| c.id) else {
            return;
        };
        let snap = self.piano.snap;
        let pat = self.pattern();
        let plen = pat.len as f64;
        let mut len = pos - start;
        if len <= 0.0 {
            len += plen;
        }
        let q = |x: f64| {
            if snap > 0.0 {
                (x / snap).round() * snap
            } else {
                x
            }
        };
        let note = Note {
            start: q(start) % plen,
            len: q(len).max(snap.max(0.05)),
            key,
            vel,
            slide: false,
            pan: 0.0,
            fine: 0.0,
        };
        pat.notes.entry(id).or_default().push(note);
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

    fn handle_input(&mut self, ctx: &egui::Context) {
        self.drain_mic();
        self.drain_meters();
        while let Ok(m) = self.midi_rx.try_recv() {
            match m {
                MidiMsg::Note { key, vel, on } => self.record(key, vel, on),
                MidiMsg::Cc { cc, value } => self.midi_cc(cc, value),
            }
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
        if !self.typing_keys {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            let egui::Event::Key {
                key,
                pressed,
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
            _ = self.tx.try_send(if pressed {
                Cmd::NoteOn(id, note, 0.8)
            } else {
                Cmd::NoteOff(id, note)
            });
            self.record(note, 0.8, pressed);
        }
    }

    // ---- layout ----

    /// The toolbar doubles as the title bar: drag it to move the window, double-click to zoom.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        use egui::{Align, Layout, UiBuilder, pos2, vec2};
        use theme::Glyph;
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
            theme::segmented(
                ui,
                &mut self.view,
                &[
                    (View::Playlist, "Playlist"),
                    (View::Rack, "Channel Rack"),
                    (View::PianoRoll, "Piano Roll"),
                    (View::Mixer, "Mixer"),
                ],
            );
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
            if theme::transport_button(ui, Glyph::Record, self.recording, theme::RED).on_hover_text("Record notes into the current pattern, or, in song mode with Input armed, record audio (⌘R)").clicked() {
                self.recording ^= true;
            }
            ui.add_space(8.0);
            self.lcd(ui);
        });

        let right = egui::Rect::from_min_max(
            pos2(row.center().x + 290.0, row.min.y),
            row.max - vec2(4.0, 0.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if self.typing_keys {
                ui.add(egui::DragValue::new(&mut self.key_octave).range(-3..=4).prefix("Oct "));
            }
            theme::pill_toggle(ui, &mut self.typing_keys, "Keys").on_hover_text("Play the selected channel with Z–M and Q–I");
            let mut armed = self.mic_armed();
            if theme::pill_toggle(ui, &mut armed, "Input").on_hover_text("Arm the audio input. In song mode, Record + Play captures a take onto the playlist").changed() {
                self.set_mic(armed);
            }
            if self.mic_armed() {
                let mut mon = self.shared.monitor_on.load(Ordering::Relaxed);
                if theme::pill_toggle(ui, &mut mon, "Monitor").on_hover_text("Hear the input through the output. Use headphones, or the speakers will feed back into the mic").changed() {
                    self.shared.monitor_on.store(mon, Ordering::Relaxed);
                }
            }
            theme::pill_toggle(ui, &mut self.count_in, "Count-in").on_hover_text("One bar of clicks before recording");
            let mut metro = self.metronome;
            if theme::pill_toggle(ui, &mut metro, "Metronome").changed() {
                self.set_metronome(metro);
            }
        });
    }

    /// The black transport display: position, tempo, swing, pattern/song mode.
    fn lcd(&mut self, ui: &mut egui::Ui) {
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
            .inner_margin(egui::Margin::symmetric(14, 3))
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(46, 46, 50)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(16.0, 0.0);
                    let counting = self.shared.counting_in.load(Ordering::Relaxed);
                    let p = &self.project;
                    let pos = if self.playing { self.shared.pos() } else if self.song_mode { p.at(self.song_from as f64) } else { 0.0 };
                    // The bar the position is in, the steps into it, and that bar's beat length.
                    let (n, into, beat) = if self.song_mode {
                        let n = (p.bar_at(pos) + 1e-6).floor().max(0.0);
                        (n as u32, (pos - p.at(n)).max(0.0), crate::project::beat_steps(p.sig_at(n as u32)))
                    } else {
                        ((pos / p.bar()) as u32, pos % p.bar(), p.beat())
                    };
                    let text = if counting {
                        " COUNT".to_string()
                    } else {
                        format!("{:>3}.{}.{}", n + 1, (into / beat) as u32 + 1, (into % beat) as u32 + 1)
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
                        let bpm = ui.add(egui::DragValue::new(&mut self.project.bpm).range(40.0..=300.0).speed(0.2).fixed_decimals(1))
                            .on_hover_text("Drag or double-click to change the tempo. Right-click → Create automation clip for tempo changes in the song");
                        crate::ui::automatable(bpm, &mut self.auto_request, AutoTarget::Tempo);
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        caption(ui, "TIME");
                        let (n, d) = self.project.time_sig;
                        egui::ComboBox::from_id_salt("time_sig").width(52.0).selected_text(format!("{n}/{d}")).show_ui(ui, |ui| {
                            for t in crate::project::TIME_SIGS {
                                ui.selectable_value(&mut self.project.time_sig, t, format!("{}/{}", t.0, t.1));
                            }
                        }).response.on_hover_text("Opening time signature (also used by patterns). Right-click the playlist ruler to change it mid-song. Clips stay on their bar numbers.");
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
        self.capture_window_edits();
        self.commit_history(&ctx);
        self.handle_menu(&ctx);
        self.handle_input(&ctx);
        self.update_meters();
        if !self.loading.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100)); // notice when a background load finishes
        }
        if let Some(c) = self.project.channels.get(self.sel_channel) {
            self.sel_ch_id.store(c.id, Ordering::Relaxed);
        }
        if let Some(msg) = self.export_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.status = msg;
            self.export_rx = None;
        }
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
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let (View::Playlist, Some((row, bar))) = (self.view, self.playlist.hover) {
                self.add_audio_clip(&f.path().to_string_lossy(), Some(row), bar);
                continue;
            }
            if self.project.channels.is_empty() {
                self.project
                    .add_channel("Sample", Instrument::Sampler(SamplerParams::new("")), 0);
            }
            self.set_sample(self.sel_channel, f.path());
        }

        let side = egui::Frame::new()
            .fill(theme::PANEL)
            .inner_margin(egui::Margin::same(10));
        egui::Panel::top("toolbar")
            .exact_size(54.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::CARD)
                    .inner_margin(egui::Margin::symmetric(10, 0)),
            )
            .show(ui, |ui| {
                self.toolbar(ui);
            });
        egui::Panel::bottom("status")
            .exact_size(24.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.status)
                            .size(11.0)
                            .color(theme::TEXT2),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let audio = if self.audio_ok {
                            format!("{:.1} kHz", self.sr / 1000.0)
                        } else {
                            "No audio".into()
                        };
                        let cpu = self.shared.load() * 100.0;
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
                                self.title.trim_end_matches(" — Beat Rack")
                            ))
                            .size(11.0)
                            .color(theme::TEXT3),
                        );
                    });
                });
            });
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
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(290.0)
            .frame(side)
            .show(ui, |ui| ui::side::inspector(self, ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(22, 22, 24))
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| match self.view {
                View::Playlist => ui::playlist::show(self, ui),
                View::Rack => ui::rack::show(self, ui),
                View::PianoRoll => ui::piano_roll::show(self, ui),
                View::Mixer => ui::mixer::show(self, ui),
            });

        self.shortcuts_window(&ctx);
        self.audio_settings_window(&ctx);
        self.clamp_selection();
        self.sync_audio(ctx.input(|i| i.pointer.any_down()));
        self.commit_history(&ctx);
        self.autosave();

        if ctx.input(|i| i.viewport().close_requested()) && !self.confirm_discard() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map_or("Untitled".into(), |n| n.to_string_lossy().to_string());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_is_padded_to_line_up_with_its_bar() {
        let chunk = |pos, frames| InChunk {
            frames,
            data: [1.0; audio::IN_CHUNK],
            right: [1.0; audio::IN_CHUNK],
            pos,
        };
        let mut take = vec![];
        // Recording from bar 2 (step 32); the first chunk arrives a quarter step late at 100 frames/step.
        append_take(&mut take, &chunk(32.25, 10), 32.0, 100.0, None);
        assert_eq!(take.len(), 25 + 10);
        assert!(
            take[..25].iter().all(|&x| x == [0.0; 2]) && take[25..].iter().all(|&x| x == [1.0; 2])
        );
        // Later chunks just append.
        append_take(&mut take, &chunk(40.0, 5), 32.0, 100.0, None);
        assert_eq!(take.len(), 40);
        // A chunk stamped before `from` (shouldn't happen) never pads negatively.
        let mut early = vec![];
        append_take(&mut early, &chunk(31.0, 3), 32.0, 100.0, None);
        assert_eq!(early.len(), 3);
    }

    #[test]
    fn loop_passes_split_into_takes_and_the_picked_take_plays() {
        let chunk = |pos, frames| InChunk {
            frames,
            data: [1.0; audio::IN_CHUNK],
            right: [1.0; audio::IN_CHUNK],
            pos,
        };
        // A 40-frame pass: a 30-frame chunk, then a 30-frame chunk that spills 20 frames into the next pass.
        let mut take = vec![];
        assert!(append_take(&mut take, &chunk(0.0, 30), 0.0, 100.0, Some(40)).is_none());
        let rest = append_take(&mut take, &chunk(0.3, 30), 0.0, 100.0, Some(40)).unwrap();
        assert_eq!((take.len(), rest.len()), (40, 20));
        // Exactly filling a pass waits for the next chunk, so the next take never starts empty (and re-padded).
        let mut exact = vec![];
        assert!(append_take(&mut exact, &chunk(0.0, 40), 0.0, 100.0, Some(40)).is_none());
        assert_eq!(
            append_take(&mut exact, &chunk(0.4, 5), 0.0, 100.0, Some(40))
                .unwrap()
                .len(),
            5
        );

        let mut p = crate::project::Project::empty();
        let take_clip = |row, start, take| Clip {
            audio: Some(crate::project::AudioClip {
                take,
                gain: 1.0,
                ..Default::default()
            }),
            ..Clip::pattern(0, row, start, 2)
        };
        p.playlist = vec![
            take_clip(0, 4, 1),
            take_clip(1, 4, 1),
            take_clip(2, 4, 2),
            take_clip(3, 8, 1),
        ];
        p.pick_take(0);
        let muted: Vec<bool> = p
            .playlist
            .iter()
            .map(|c| c.audio.as_ref().unwrap().muted)
            .collect();
        // The other pass goes silent; another group and a non-overlapping take are left alone.
        assert_eq!(muted, [false, true, false, false]);
        p.pick_take(1);
        assert!(
            p.playlist[0].audio.as_ref().unwrap().muted
                && !p.playlist[1].audio.as_ref().unwrap().muted
        );
    }

    #[test]
    fn midi_round_trips_a_pattern() {
        let p = Project::demo();
        let bytes = midi_bytes(&p, 3); // the arp pattern
        let (tracks, tempo) = parse_midi(&bytes).unwrap();
        assert_eq!(tempo.map(|t| t.round()), Some(p.bpm.round()));
        let (name, notes) = &tracks[0];
        let original = p.patterns[3].notes.values().next().unwrap();
        assert_eq!(name, "Pluck");
        assert_eq!(notes.len(), original.len());
        for (a, b) in notes.iter().zip(original) {
            assert_eq!((a.key, a.start), (b.key, b.start));
            assert!((a.len - b.len).abs() < 0.05);
        }
    }

    #[test]
    fn auto_slices_find_each_hit() {
        let mut data = vec![0.0f32; 48_000];
        for hit in [0usize, 12_000, 24_000, 36_000] {
            for i in 0..2000 {
                data[hit + i] = 0.8 * (-(i as f32) / 400.0).exp();
            }
        }
        let slices = auto_slices(&Sample {
            data,
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        assert_eq!(slices.len(), 4, "{slices:?}");
        for (s, want) in slices.iter().zip([0u32, 12_000, 24_000, 36_000]) {
            assert!((*s as i64 - want as i64).abs() <= 256, "{s} vs {want}");
        }
    }
}
