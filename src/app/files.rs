use super::{App, View};
use crate::project::{Instrument, Project, SamplerParams, SynthParams};
use crate::sounds;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub hide_patterns: bool,
    #[serde(default)]
    pub hide_inspector: bool,
    #[serde(default)]
    pub scroll_speed: Option<f32>,
    #[serde(default)]
    pub favorites: Vec<String>,
    #[serde(default)]
    pub accent: Option<u8>,
    #[serde(default)]
    pub theme: usize,
    pub recent: Vec<String>,
    #[serde(default)]
    pub tool_keys: [u8; 6],
    #[serde(default)]
    pub recording_offset_ms: i32,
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
    #[serde(default)]
    pub wav_bits: u16,
    #[serde(default)]
    pub dither: bool,
    /// Export just the loop region in song mode.
    #[serde(default)]
    pub export_loop: bool,
    #[serde(default)]
    pub normalize: bool,
    /// Record inputs 1 and 2 as left and right instead of mixing the input to mono.
    #[serde(default)]
    pub record_stereo: bool,
    /// The first-launch welcome card has been dismissed for good.
    #[serde(default)]
    pub welcome_seen: bool,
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
        _ = write_atomic(&Self::path(), json.as_bytes());
    }
}

pub(super) fn recordings_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Music/Beat Rack/Recordings")
}

/// The first "`stem` N.wav" in the recordings folder that isn't taken, and its N.
pub(super) fn next_recording(stem: &str) -> (u32, PathBuf) {
    #[cfg(not(test))]
    {
        next_in(&recordings_dir(), stem)
    }
    #[cfg(test)]
    {
        thread_local! {static DIR:tempfile::TempDir=tempfile::tempdir().unwrap();}
        DIR.with(|dir| next_in(dir.path(), stem))
    }
}

fn next_in(dir: &Path, stem: &str) -> (u32, PathBuf) {
    let path = |n: u32| dir.join(format!("{stem} {n}.wav"));
    let n = (1..).find(|&n| !path(n).exists()).unwrap_or(1);
    (n, path(n))
}

/// Saves a recording as the next "`stem` N.wav" in the recordings folder or, if that can't be
/// written, in Application Support or the temporary folder, so a take is never thrown away.
pub(super) fn save_recording(
    stem: &str,
    channels: u16,
    rate: u32,
    samples: &[f32],
) -> Result<(u32, PathBuf), String> {
    let dirs = [
        recordings_dir(),
        data_dir().join("Recordings"),
        std::env::temp_dir().join("Beat Rack Recordings"),
    ];
    save_in(&dirs, stem, channels, rate, samples)
}

fn save_in(
    dirs: &[PathBuf],
    stem: &str,
    channels: u16,
    rate: u32,
    samples: &[f32],
) -> Result<(u32, PathBuf), String> {
    let mut errors = vec![];
    for dir in dirs {
        let (n, path) = next_in(dir, stem);
        match crate::render::write_float_wav(&path, channels, rate, samples.iter().copied()) {
            Ok(()) => return Ok((n, path)),
            Err(e) => {
                errors.push(format!("{}: {e}", dir.display()));
            }
        }
    }
    Err(errors.join("; "))
}

#[cfg(test)]
fn data_dir() -> PathBuf {
    thread_local! { static FOLDER:tempfile::TempDir=tempfile::tempdir().unwrap(); }
    FOLDER.with(|d| d.path().to_owned())
}

#[cfg(not(test))]
fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join("Library/Application Support/Beat Rack")
}

/// Writes `bytes` to a file beside `path` and then moves it into place, so a crash or full disk
/// mid-write leaves the old file whole instead of a cut-off one. Creates the folder if needed.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic::publish(path, |tmp| {
        std::fs::write(tmp, bytes).map_err(|e| e.to_string())
    })
    .map_err(std::io::Error::other)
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
        let choice = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Recover project?")
            .set_description(
                "Beat Rack did not quit cleanly. Recover the unsaved project from \
                 your last session?",
            )
            .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
                "Recover".into(),
                "Recover without Audio Units".into(),
                "Discard".into(),
            ))
            .show();
        if choice == rfd::MessageDialogResult::Custom("Recover without Audio Units".into()) {
            crate::au::disable_plugins();
        }
        if choice != rfd::MessageDialogResult::Custom("Discard".into()) {
            match serde_json::from_str::<Project>(&json) {
                Ok(mut p) => {
                    p.sanitize();
                    self.load_project(p, None);
                    self.saved = Project::empty(); // recovered work counts as unsaved
                    self.status = "Recovered the autosaved project. Save it with ⌘S.".into();
                }
                Err(e) => {
                    let damaged = path.with_file_name(format!(
                        "Unreadable-{}.beatrack",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos()
                    ));
                    self.status = match std::fs::rename(&path, &damaged) {
                        Ok(()) => {
                            format!("Invalid autosave preserved at {}: {e}", damaged.display())
                        }
                        Err(err) => {
                            format!("Autosave unreadable: {e}. Could not preserve it: {err}")
                        }
                    };
                }
            }
        } else {
            _ = std::fs::remove_file(path);
        }
    }

    pub(super) fn autosave(&mut self) {
        if self.last_autosave.elapsed() < AUTOSAVE_EVERY || !self.dirty() {
            return;
        }
        self.last_autosave = Instant::now();
        self.capture_plugin_state();
        let json = serde_json::to_string(&self.project).expect("project serializes");
        if let Err(e) = write_atomic(&autosave_path(), json.as_bytes()) {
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
            _ = std::fs::remove_file(autosave_path());
            self.load_project(make(), None);
            self.song_mode = true;
            self.view = View::Playlist;
            self.status = format!("Loaded the {name} demo. Press Space.");
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.project != self.saved
    }

    pub(super) fn confirm_discard(&mut self) -> bool {
        if self.bouncing.is_some() {
            self.status =
                "Wait for the bounce to finish before switching projects or quitting.".into();
            return false;
        }
        // Finalize any take before comparing the project with its saved copy.
        if self.playing && (self.recording || self.mic_armed()) {
            self.stop();
        }
        if !self.pending_takes.is_empty() {
            self.status = "Save or discard outstanding recordings first.".into();
            return false;
        }
        self.capture_plugin_state();
        if !self.dirty() {
            return true;
        }
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled");
        match rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Unsaved changes")
            .set_description(format!("Save changes to “{name}” before continuing?"))
            .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
                "Save".into(),
                "Don’t Save".into(),
                "Cancel".into(),
            ))
            .show()
        {
            rfd::MessageDialogResult::Custom(choice) if choice == "Save" => {
                self.save(false);
                !self.dirty()
            }
            rfd::MessageDialogResult::Custom(choice) => choice == "Don’t Save",
            _ => false,
        }
    }

    pub(super) fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.stop();
        self.paused_at = None;
        self.studio = Default::default();
        self.bus_members.fill(false);
        self.show_welcome = false;
        let retired = |s: &str| {
            s.strip_prefix("builtin:")
                .and_then(|v| v.split_once('/'))
                .is_some_and(|(kit, _)| kit == crate::kits::LEGACY_KIT)
        };
        self.legacy_drums = p
            .channels
            .iter()
            .any(|c| c.inst.source().is_some_and(retired))
            || p.playlist
                .iter()
                .chain(p.rows.iter().flat_map(|r| &r.frozen))
                .any(|c| c.audio.as_ref().is_some_and(|a| retired(&a.source)));
        // Its plugins may sit where the last project's did, and must not keep those settings.
        let old: Vec<_> = self.project.plugins().map(|p| p.0).collect();
        for slot in old {
            self.reopen_plugin(slot);
        }
        self.project = p;
        self.committed = self.project.clone();
        self.saved = self.project.clone();
        self.undo.clear();
        self.redo.clear();
        self.disk_version = None;
        self.path = path;
        self.sel_channel = 0;
        // Project-relative selections, loop range and pending input must not cross files.
        self.playlist = Default::default();
        self.piano = Default::default();
        self.clip_clip.clear();
        self.loop_bars = None;
        self.song_from = 0;
        self.play_at = None;
        self.recording = false;
        self.auto_request = None;
        self.learning = None;
        self.auto_rec.clear();
        self.rec_pending.clear();
        self.pedal_held.clear();
        self.pedal = false;
        self.pending_audition = None;
        self.loading.clear();
        self.cache.clear();
        self.previews.clear();
        self.peaks.clear();
        self.sent = None;
        self.loudness.reset();
        self.set_pattern(0);
    }

    pub(super) fn start_keys(&mut self, preset: &str) {
        if !self.confirm_discard() {
            return;
        }
        let mut p = Project::empty();
        p.add_channel(preset, Instrument::Synth(SynthParams::preset(preset)), 0);
        _ = std::fs::remove_file(autosave_path());
        self.load_project(p, None);
        self.set_song_mode(false);
        self.view = View::PianoRoll;
        self.status = format!("{preset} template ready.");
    }

    pub(super) fn new_file(&mut self) {
        if self.confirm_discard() {
            _ = std::fs::remove_file(autosave_path());
            self.load_project(new_project(), None);
            self.view = View::Rack;
            self.set_song_mode(false);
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
        let parsed = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                serde_json::from_slice::<Project>(&bytes)
                    .map(|p| (p, bytes))
                    .map_err(|e| e.to_string())
            });
        match parsed {
            Ok((mut p, bytes)) => {
                p.sanitize();
                sounds::relocate_samples(&mut p, &path);
                _ = std::fs::remove_file(autosave_path());
                self.load_project(p, Some(path.clone()));
                self.disk_version = Some(bytes);
                self.push_recent(&path);
                let count = missing(&mut self.project).len();
                self.status = if count == 0 {
                    format!("Opened {}", path.display())
                } else {
                    format!("{count} missing samples. Use File → Relink Missing Samples…")
                };
            }
            Err(e) => {
                self.status = format!("Could not open {}: {e}", path.display());
                if let Some((mut project, backup)) =
                    recover_backup(&data_dir().join("Backups"), &path)
                    && rfd::MessageDialog::new()
                        .set_title("Open the most recent readable backup?")
                        .set_description(format!(
                            "{} could not be opened. Restore {} as an untitled copy? The original \
                             stays untouched.",
                            path.display(),
                            backup.display()
                        ))
                        .set_buttons(rfd::MessageButtons::YesNo)
                        .show()
                        == rfd::MessageDialogResult::Yes
                {
                    project.sanitize();
                    sounds::relocate_samples(&mut project, &path);
                    self.load_project(project, None);
                    self.saved = Project::empty();
                    self.status = "Recovered a backup. Use Save As to keep a separate copy.".into();
                }
            }
        }
    }

    pub(super) fn save_template(&mut self) {
        let dir = data_dir().join("Templates");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = e.to_string();
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_directory(dir)
            .add_filter("Beat Rack template", &["beatrack"])
            .set_file_name("Template.beatrack")
            .save_file()
        else {
            return;
        };
        if self.path.as_ref() == Some(&path) {
            self.status = "Choose a separate file for your template.".into();
            return;
        }
        self.capture_plugin_state();
        self.status = match write_atomic(
            &path,
            &serde_json::to_vec_pretty(&self.project).expect("project serializes"),
        ) {
            Ok(()) => format!("Saved template {}", path.display()),
            Err(e) => format!("Template save failed: {e}"),
        };
    }

    pub(super) fn open_copy(&mut self, backup: bool) {
        let mut dir = data_dir().join(if backup { "Backups" } else { "Templates" });
        if backup && let Some(path) = &self.path {
            let folder = history_dir(&dir, path);
            if folder.is_dir() {
                dir = folder;
            }
        }
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = e.to_string();
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_directory(dir)
            .add_filter("Beat Rack project", &["beatrack"])
            .pick_file()
        else {
            return;
        };
        if !self.confirm_discard() {
            return;
        }
        match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| serde_json::from_slice::<Project>(&bytes).map_err(|e| e.to_string()))
        {
            Ok(mut project) => {
                project.sanitize();
                sounds::relocate_samples(&mut project, &path);
                _ = std::fs::remove_file(autosave_path());
                self.load_project(project, None);
                self.saved = Project::empty();
                self.status = "Opened an untitled copy. Press ⌘S to save it separately.".into();
            }
            Err(e) => self.status = format!("Could not open copy: {e}"),
        }
    }

    pub(super) fn relink(&mut self) {
        let paths = missing(&mut self.project);
        let mut folder = None;
        let mut count = 0;
        for old in paths {
            let mut dialog = rfd::FileDialog::new()
                .set_title(format!("Locate {old}"))
                .add_filter("Sound or SFZ instrument", crate::ui::browser::SOUND_EXTS);
            if let Some(dir) = &folder {
                dialog = dialog.set_directory(dir);
            }
            let Some(path) = dialog.pick_file() else {
                break;
            };
            folder = path.parent().map(Path::to_owned);
            let new = path.to_string_lossy();
            for source in sounds::sources(&mut self.project) {
                if *source == old {
                    *source = new.to_string();
                }
            }
            count += 1;
        }
        // A missing file may also have been restored at its original path.
        // What was made from its silence goes too.
        self.cache.retain(|k, s| {
            !std::sync::Arc::ptr_eq(s, &self.empty)
                && !k.contains(crate::project::STRETCH_TAG)
                && !k.ends_with(crate::project::REVERSE_TAG)
        });
        self.peaks.clear();
        self.sent = None;
        let left = missing(&mut self.project).len();
        self.status = format!("Relinked {count} samples. {left} missing.");
    }

    pub(super) fn save(&mut self, save_as: bool) {
        let name = self.path.as_ref().and_then(|p| p.file_name());
        let name = name.map_or("Untitled.beatrack".into(), |n| n.to_string_lossy());
        let path = match (&self.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => match rfd::FileDialog::new()
                .add_filter("Beat Rack project", &["beatrack"])
                .set_file_name(name)
                .save_file()
            {
                Some(p) => p,
                None => return,
            },
        };
        self.capture_plugin_state();
        let json = serde_json::to_string_pretty(&self.project).expect("project serializes");
        if self.path.as_ref() == Some(&path) && disk_changed(&path, self.disk_version.as_deref()) {
            self.status =
                "Project changed outside Beat Rack. Save a copy under a different name.".into();
            if !save_as
                && rfd::MessageDialog::new()
                    .set_title("The project changed on disk")
                    .set_description(
                        "Save your edits as a separate file? The other version will be preserved.",
                    )
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    == rfd::MessageDialogResult::Yes
            {
                self.save(true);
            }
            return;
        }
        // Save As can race an external editor too. Snapshot its destination before staging.
        let original;
        let expected = if self.path.as_ref() == Some(&path) {
            self.disk_version.as_deref()
        } else {
            original = match std::fs::read(&path) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    self.status = format!("Cannot inspect the destination: {e}");
                    return;
                }
            };
            original.as_deref()
        };
        let backup = backup_previous(&data_dir().join("Backups"), &path, json.as_bytes());
        match crate::atomic::publish_checked(
            &path,
            |tmp| std::fs::write(tmp, json.as_bytes()).map_err(|e| e.to_string()),
            || {
                if disk_changed(&path, expected) {
                    Err("File changed during save. Use Save As to keep your copy.".into())
                } else {
                    Ok(())
                }
            },
        ) {
            Ok(()) => {
                // The autosave is now older than this file; recovering it would lose work.
                _ = std::fs::remove_file(autosave_path());
                self.saved = self.project.clone();
                self.status = match backup {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(e) => format!("Saved, but could not back up the previous version: {e}"),
                };
                self.push_recent(&path);
                self.disk_version = Some(json.into_bytes());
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

#[cfg(test)]
mod tests {
    #[test]
    fn saving_replaces_the_file_whole() {
        let dir = std::env::temp_dir().join(format!("beat-rack-atomic-{}", std::process::id()));
        let path = dir.join("sub/song.beatrack");
        super::write_atomic(&path, b"old").unwrap();
        super::write_atomic(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let left: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1, "no temporary file is left behind");
        // A failed write (here: the target is a folder) leaves what was there.
        std::fs::create_dir_all(dir.join("folder.beatrack")).unwrap();
        assert!(super::write_atomic(&dir.join("folder.beatrack"), b"x").is_err());
        assert!(!dir.join("folder.beatrack.saving").exists());
        _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_recording_falls_back_to_a_folder_it_can_write() {
        let base = std::env::temp_dir().join(format!("beat-rack-save-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        // A folder "inside" a file can't be created.
        let blocked = base.join("file");
        std::fs::write(&blocked, b"x").unwrap();
        let dirs = [blocked.join("Recordings"), base.join("fallback")];
        let (n, path) = super::save_in(&dirs, "Take", 1, 48_000, &[0.5; 100]).unwrap();
        assert_eq!((n, path.clone()), (1, base.join("fallback/Take 1.wav")));
        assert_eq!(hound::WavReader::open(&path).unwrap().len(), 100);
        let (n, _) = super::save_in(&dirs, "Take", 1, 48_000, &[0.5; 100]).unwrap();
        assert_eq!(n, 2, "the next take doesn't overwrite it");
        assert!(super::save_in(&dirs[..1], "Take", 1, 48_000, &[0.5]).is_err());
        _ = std::fs::remove_dir_all(&base);
    }
}

fn missing(project: &mut Project) -> std::collections::BTreeSet<String> {
    sounds::sources(project)
        .filter(|s| !Path::new(s.as_str()).is_file())
        .map(|s| s.clone())
        .collect()
}

fn history_dir(root: &Path, path: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut key = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut key);
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(44)
        .collect::<String>();
    root.join(format!("{stem}-{:016x}", key.finish()))
}

/// Keep the last ten distinct on-disk versions per project, outside the user's project folder.
fn backup_previous(root: &Path, path: &Path, next: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let old = match std::fs::read(path) {
        Ok(old) => old,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if old == next {
        return Ok(());
    }
    let dir = history_dir(root, path);
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    tmp.write_all(&old)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(dir.join(format!("{stamp:020}.beatrack")))?;
    let mut versions = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "beatrack")
                && p.file_stem()
                    .and_then(|x| x.to_str())
                    .is_some_and(|s| s.len() == 20 && s.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect::<Vec<_>>();
    versions.sort();
    for file in versions.iter().rev().skip(10) {
        std::fs::remove_file(file)?;
    }
    Ok(())
}

#[test]
fn backups_rotate_without_touching_the_live_project() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("mix.beatrack");
    for n in 0..12u8 {
        std::fs::write(&path, [n]).unwrap();
        backup_previous(root.path(), &path, &[n + 1]).unwrap();
    }
    backup_previous(root.path(), &path, &[11]).unwrap();
    let mut versions = history_dir(root.path(), &path)
        .read_dir()
        .unwrap()
        .map(|e| std::fs::read(e.unwrap().path()).unwrap()[0])
        .collect::<Vec<_>>();
    versions.sort();
    assert_eq!(versions, (2..12).collect::<Vec<_>>());
    assert_eq!(std::fs::read(path).unwrap(), [11]);
}

#[test]
fn missing_sources_are_unique_and_ignore_builtins() {
    let mut p = new_project();
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("kick.wav");
    for _ in 0..2 {
        p.add_channel(
            "kick",
            Instrument::Sampler(SamplerParams::new(source.to_string_lossy())),
            0,
        );
    }
    assert_eq!(missing(&mut p).len(), 1);
    std::fs::write(source, b"sound").unwrap();
    assert!(missing(&mut p).is_empty());
}

fn disk_changed(path: &Path, expected: Option<&[u8]>) -> bool {
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes.as_slice()) != expected,
        Err(e) => expected.is_some() || e.kind() != std::io::ErrorKind::NotFound,
    }
}
fn recover_backup(root: &Path, path: &Path) -> Option<(Project, PathBuf)> {
    let mut paths = history_dir(root, path)
        .read_dir()
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "beatrack"))
        .collect::<Vec<_>>();
    paths.sort();
    paths.into_iter().rev().find_map(|file| {
        let project = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
        Some((project, file))
    })
}

#[test]
fn external_edits_and_corrupt_backups_are_handled() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("mix.beatrack");
    let bytes = serde_json::to_vec(&new_project()).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    assert!(!disk_changed(&path, Some(&bytes)));
    assert!(disk_changed(&path, None));
    assert!(!disk_changed(&root.path().join("unused"), None));
    backup_previous(root.path(), &path, b"bad").unwrap();
    std::fs::write(&path, b"bad").unwrap();
    backup_previous(root.path(), &path, b"other").unwrap();
    assert!(disk_changed(&path, Some(&bytes)));
    assert!(recover_backup(root.path(), &path).unwrap().0 == new_project());
}
