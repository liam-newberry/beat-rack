use super::{App, View};
use crate::project::{Instrument, Project, SamplerParams, SynthParams};
use crate::sounds;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

impl Settings {
    fn path() -> PathBuf {
        data_dir().join("settings.json")
    }

    /// The saved settings, or the defaults when there are none (or they can't be read).
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let json = serde_json::to_string_pretty(self).expect("settings serialize");
        // Settings are a convenience; failing to write them isn't worth interrupting anyone.
        _ = std::fs::create_dir_all(data_dir()).and_then(|_| std::fs::write(Self::path(), json));
    }
}

pub(super) fn recordings_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Music/Beat Rack/Recordings")
}

/// The first "`stem` N.wav" in the recordings folder that isn't taken, and its N.
pub(super) fn next_recording(stem: &str) -> (u32, PathBuf) {
    let dir = recordings_dir();
    let path = |n: u32| dir.join(format!("{stem} {n}.wav"));
    let n = (1..).find(|&n| !path(n).exists()).unwrap_or(1);
    (n, path(n))
}

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join("Library/Application Support/Beat Rack")
}

pub(super) fn autosave_path() -> PathBuf {
    data_dir().join("autosave.beatrack")
}

/// Where your own presets of one kind are kept.
pub fn preset_dir(kind: &str) -> PathBuf {
    data_dir().join("Presets").join(kind)
}

pub(super) const AUTOSAVE_EVERY: Duration = Duration::from_secs(60);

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
    pub(super) fn offer_recovery(&mut self) {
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

    pub(super) fn autosave(&mut self) {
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

    fn push_recent(&mut self, path: &Path) {
        let p = path.to_string_lossy().to_string();
        self.settings.recent.retain(|r| *r != p);
        self.settings.recent.insert(0, p);
        self.settings.recent.truncate(10);
        self.settings.save();
        self.refresh_recent_menu();
    }

    pub(super) fn refresh_recent_menu(&mut self) {
        if let Some(m) = &mut self.menu {
            m.set_recent(&self.settings.recent);
        }
    }

    pub(super) fn load_demo(&mut self, make: fn() -> Project, name: &str) {
        if self.confirm_discard() {
            self.load_project(make(), None);
            self.song_mode = true;
            self.view = View::Playlist;
            self.status = format!("Loaded the {name} demo. Press Space.");
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.project != self.saved
    }

    pub(super) fn confirm_discard(&self) -> bool {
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

    pub(super) fn new_file(&mut self) {
        if self.confirm_discard() {
            self.load_project(new_project(), None);
            self.status = "New project.".into();
        }
    }

    pub(super) fn open(&mut self) {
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

    pub(super) fn open_path(&mut self, path: PathBuf) {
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

    pub(super) fn save(&mut self, save_as: bool) {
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

    /// Copies the project's samples into a folder beside it and saves.
    pub(super) fn collect_samples(&mut self) {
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
}
