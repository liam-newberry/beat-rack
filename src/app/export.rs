use super::files::next_recording;
use super::{App, View};
use crate::engine::Snapshot;
use crate::midi_file::{parse_midi, pattern_midi, song_midi};
use crate::project::{AutoTarget, Clip, Instrument, MIXER_TRACKS, Pattern, SynthParams};
use crate::render;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// A bounce rendering on its own thread, and where its clip goes once the file is written.
pub(super) struct Bounce {
    pub(super) freeze: Option<Box<crate::project::Project>>,
    pub(super) done: Receiver<Result<(), String>>,
    pub(super) path: PathBuf,
    /// The number in its file name.
    pub(super) n: u32,
    /// The clips it replaces, as they were when it started.
    pub(super) clips: Vec<Clip>,
    pub(super) row: u32,
    /// Bar position.
    pub(super) start: f64,
}

impl App {
    pub(super) fn toggle_freeze(&mut self, row: u32) {
        let Some(track) = self.project.rows.get(row as usize) else {
            return;
        };
        if self.recording && self.playing || self.bouncing.is_some() {
            self.status = "Finish recording or bouncing before changing a frozen track.".into();
            return;
        }
        if !track.frozen.is_empty() {
            let originals = std::mem::take(&mut self.project.rows[row as usize].frozen);
            self.project
                .playlist
                .retain(|c| c.audio.as_ref().and_then(|a| a.frozen_row) != Some(row));
            self.project.playlist.extend(originals);
            self.project.sanitize();
            self.playlist.sel.clear();
            self.status = "Restored original clips.".into();
            return;
        }
        if track.mute {
            self.status = "Unmute the track and wait for any bounce to finish first.".into();
            return;
        }
        if self.playing && self.song_mode {
            self.status =
                "Stop playback before freezing so plugin settings can be captured.".into();
            return;
        }
        self.capture_plugin_state();
        let selection = std::mem::take(&mut self.playlist.sel);
        self.playlist.sel = self
            .project
            .playlist
            .iter()
            .enumerate()
            .filter_map(|(i, c)| (c.row == row && c.auto.is_none()).then_some(i))
            .collect();
        self.bounce_selection();
        if let Some(b) = &mut self.bouncing {
            b.freeze = Some(Box::new(self.project.clone()));
            self.status = "Freezing track…".into();
        }
        self.playlist.sel = selection;
    }

    fn ready_to_render(&mut self) -> bool {
        let sources: std::collections::BTreeSet<_> = crate::sounds::sources(&mut self.project)
            .map(|s| s.clone())
            .collect();
        let mut failed = vec![];
        for source in sources {
            let sample = self.sample(&source);
            if self.loading.contains_key(&source) {
                self.status =
                    "An instrument is loading. Try the render again when it finishes.".into();
                return false;
            }
            if Arc::ptr_eq(&sample, &self.empty) {
                failed.push(source);
            }
        }
        failed.is_empty()
            || rfd::MessageDialog::new()
                .set_title("Unavailable samples")
                .set_description(format!(
                    "{} files could not be loaded, including {}. Continue with those \
                     sounds silent?",
                    failed.len(),
                    failed[0]
                ))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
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
        if self.bouncing.is_some() {
            self.status = "Still bouncing the last selection.".into();
            return;
        }
        if !self.ready_to_render() {
            return;
        }
        if picked.iter().any(|&i| {
            let audio = self.project.playlist[i].audio.as_ref();
            audio.is_some_and(|a| a.frozen_row.is_some())
        }) {
            self.status = "Unfreeze existing renders first.".into();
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
        copy.mixer[0].mute = false;
        (copy.mixer[0].vol, copy.mixer[0].pan) = (1.0, 0.0);
        copy.rows.iter_mut().for_each(|r| r.solo = false);
        let live = std::mem::replace(&mut self.project, copy);
        let snap = self.build_snapshot(false);
        self.project = live;
        self.sent = None; // the cache was rebuilt for the copy
        let (n, path) = next_recording("Bounce");
        let (tx, done) = channel();
        let out = path.clone();
        std::thread::spawn(move || {
            let audio = render::bounce(snap, from, to);
            _ = tx
                .send(audio.and_then(|a| render::write_float_wav(&out, 2, render::BOUNCE_RATE, a)));
        });
        let clips: Vec<Clip> = picked
            .iter()
            .map(|&i| self.project.playlist[i].clone())
            .collect();
        let row = clips.iter().map(|c| c.row).min().unwrap_or(0);
        self.bouncing = Some(Bounce {
            freeze: None,
            done,
            path,
            n,
            clips,
            row,
            start,
        });
        self.status = "Bouncing…".into();
    }

    /// Puts a finished bounce in place of the clips it rendered, those still as they were.
    pub(super) fn poll_bounce(&mut self) {
        let Some(b) = &self.bouncing else {
            return;
        };
        let written = match b.done.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("the render stopped".into()),
            Ok(written) => written,
        };
        let Some(b) = self.bouncing.take() else {
            return;
        };
        if let Err(e) = written {
            self.status = format!("Couldn't bounce ({e}).");
            return;
        }
        if b.freeze
            .as_deref()
            .is_some_and(|before| before != &self.project)
        {
            self.status = format!(
                "Project changed during freeze. Original clips kept. Render at {}",
                b.path.display()
            );
            return;
        }
        let clips = self.project.playlist.iter().chain(&b.clips);
        let end = clips.map(|c| c.start + c.len).fold(0.0, f64::max);
        let before = self.project.playlist.len();
        self.add_audio_clip(&b.path.to_string_lossy(), Some(b.row), b.start);
        let Some(Clip {
            audio: Some(a),
            len,
            ..
        }) = self.project.playlist.get_mut(before)
        else {
            return; // the file didn't load; `add_audio_clip` said why
        };
        *len = len.min(end - b.start); // its tail mustn't make the song longer
        a.track = 0;
        if b.freeze.is_some() {
            a.frozen_row = Some(b.row);
            self.project.rows[b.row as usize].frozen = b.clips.clone();
        }
        for c in &b.clips {
            if let Some(i) = self.project.playlist.iter().position(|x| x == c) {
                self.project.playlist.remove(i);
            }
        }
        self.playlist.sel = vec![self.project.playlist.len() - 1];
        if b.freeze.is_some() {
            self.status = "Track frozen. Right-click its header to unfreeze.".into();
            return;
        }
        self.status = format!(
            "Bounced to Bounce {}.wav in ~/Music/Beat Rack/Recordings. Undo brings the clips back.",
            b.n
        );
    }

    /// The chosen export sample rate and, when asked for, the loop region in steps.
    fn render_options(&self, song: bool) -> render::Render {
        let range = self
            .loop_bars
            .filter(|(a, b)| song && self.settings.export_loop && b > a)
            .map(|(a, b)| (self.project.at(a as f64), self.project.at(b as f64)));
        let rate = if [44_100, 48_000, 96_000].contains(&self.settings.export_rate) {
            self.settings.export_rate
        } else {
            44_100
        };
        render::Render {
            dither: self.settings.dither,
            normalize: self.settings.normalize,
            rate,
            range,
            ..Default::default()
        }
    }

    fn wav_bits(&self) -> u16 {
        match self.settings.wav_bits {
            16 => 16,
            32 => 32,
            _ => 24,
        }
    }
    pub(super) fn export(&mut self, song: bool) {
        if self.export_rx.is_some() {
            self.status = "An export is already running. Wait for it to finish.".into();
            return;
        }
        if !self.ready_to_render() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV audio", &["wav"])
            .set_file_name(if song { "song.wav" } else { "pattern.wav" })
            .save_file()
        else {
            return;
        };
        let snap = self.build_snapshot(false);
        let pattern = self.cur_pattern;
        let bits = self.wav_bits();
        let options = self.render_options(song);
        self.export_progress = options.progress.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let msg = match render::export_wav(&path, snap, song, pattern, bits, options) {
                Ok(secs) => format!("Exported {secs:.1} s to {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            };
            _ = tx.send(msg);
        });
        self.export_rx = Some(rx);
        self.status = "Exporting…".into();
    }

    /// MP3 encodes directly with LAME; AAC and FLAC go through a temporary WAV and macOS's
    /// `afconvert`.
    pub(super) fn export_compressed(&mut self, ext: &'static str) {
        if self.export_rx.is_some() {
            self.status = "An export is already running. Wait for it to finish.".into();
            return;
        }
        if !self.ready_to_render() {
            return;
        }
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
        let (song, pattern) = (true, self.cur_pattern);
        let mut options = self.render_options(song);
        options.dither = false;
        if ext == "mp3" {
            options.rate = options.rate.min(48_000); // MP3 stops there
        }
        self.export_progress = options.progress.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            if ext == "mp3" {
                _ = tx.send(
                    match render::export_mp3(&path, snap, song, pattern, options) {
                        Ok(secs) => format!("Exported {secs:.1} s to {}", path.display()),
                        Err(e) => format!("Export failed: {e}"),
                    },
                );
                return;
            }
            let result = crate::atomic::publish(&path, |path| {
                let wav = path.with_file_name("source.render.wav");
                render::export_wav(&wav, snap, song, pattern, 24, options)
                    .and_then(|_| convert_audio(&wav, path, ext))
            });
            _ = tx.send(match result {
                Ok(()) => format!("Exported {}", path.display()),
                Err(e) => format!("Export failed: {e}"),
            });
        });
        self.export_rx = Some(rx);
        self.status = "Exporting…".into();
    }

    /// One WAV per mixer insert that has something routed to it, rendered soloed.
    pub(super) fn export_stems(&mut self, channels: bool) {
        if self.export_rx.is_some() {
            self.status = "An export is already running. Wait for it to finish.".into();
            return;
        }
        if !self.ready_to_render() {
            return;
        }
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Choose a folder for the stems")
            .pick_folder()
        else {
            return;
        };
        let snap = self.build_snapshot(false);
        let p = &self.project;
        let used: Vec<usize> = if channels {
            (0..p.channels.len()).collect()
        } else {
            (1..MIXER_TRACKS)
                .filter(|&t| {
                    p.channels.iter().any(|c| c.track == t)
                        || p.playlist
                            .iter()
                            .any(|c| c.audio.as_ref().is_some_and(|a| a.track == t))
                        || p.mixer
                            .iter()
                            .any(|m| m.route == t || m.sends.iter().any(|s| s.0 == t))
                })
                .collect()
        };
        if used.is_empty() {
            if channels {
                self.status = "Add a channel first.".into();
                return;
            }
            return self.status =
                "Nothing is routed to a mixer insert yet; stems are per insert.".into();
        }
        let dir = match stem_folder(&dir) {
            Ok(path) => path,
            Err(e) => {
                self.status = format!("Could not create stems folder: {e}");
                return;
            }
        };
        let song = self.song_mode;
        let pattern = self.cur_pattern;
        let bits = self.wav_bits();
        let options = self.render_options(song);
        self.export_progress = options.progress.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut done = vec![];
            let mut options = options;
            options.normalize = false;
            options.parts = used.len();
            for (part, t) in used.into_iter().enumerate() {
                options.part = part;
                let mut project = snap.project.clone();
                let (number, label) = if channels {
                    isolate_channel(&mut project, t);
                    (t + 1, &project.channels[t].name)
                } else {
                    for (i, m) in project.mixer.iter_mut().enumerate() {
                        m.solo = i == t;
                    }
                    (t, &project.mixer[t].name)
                };
                let name = format!("{number:02} {}.wav", label.replace(['/', '\\', ':'], "-"));
                let stem = Arc::new(Snapshot {
                    project,
                    samples: snap.samples.clone(),
                    clip_samples: snap.clip_samples.clone(),
                });
                if let Err(e) =
                    render::export_wav(&dir.join(&name), stem, song, pattern, bits, options.clone())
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

    pub(super) fn import_midi(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI file", &["mid", "midi"])
            .pick_file()
        else {
            return;
        };
        self.import_midi_path(path);
    }
    pub(super) fn import_midi_path(&mut self, path: PathBuf) {
        let first = self.project.channels.len();
        let parsed = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| parse_midi(&b));
        let (tracks, tempo) = match parsed {
            Ok(t) => t,
            Err(e) => return self.status = format!("Could not import {}: {e}", path.display()),
        };
        if first + tracks.len() > crate::project::MAX_CHANNELS {
            self.status = "Not enough free channels to import all MIDI tracks.".into();
            return;
        }
        if tracks
            .iter()
            .flat_map(|(_, notes)| notes)
            .any(|n| n.start + n.len > 8192.)
        {
            self.status =
                "MIDI exceeds 8192 steps. Split it into shorter sections before import.".into();
            return;
        }
        let mut pattern = Pattern::new(
            path.file_stem()
                .map_or("MIDI".into(), |n| n.to_string_lossy().to_string()),
            16,
        );
        let mut added = 0;
        for (name, notes) in tracks {
            let ch =
                self.project
                    .add_channel(name, Instrument::Synth(SynthParams::preset("Keys")), 0);
            let end = notes.iter().map(|n| n.start + n.len).fold(0.0, f64::max);
            pattern.len = pattern
                .len
                .max(((end / self.project.bar()).ceil() * self.project.bar()) as u32);
            pattern.notes.insert(self.project.channels[ch].id, notes);
            added += 1;
        }
        if added == 0 {
            return self.status = "No notes found in that MIDI file.".into();
        }
        self.show_welcome = false;
        self.sel_channel = first;
        self.project.patterns.push(pattern);
        self.set_pattern(self.project.patterns.len() - 1);
        self.view = View::PianoRoll;
        self.status = match tempo {
            Some(t) => format!(
                "Imported {added} MIDI tracks as channels. The file's tempo is {t:.1} \
                 BPM (yours is unchanged)."
            ),
            None => format!("Imported {added} MIDI tracks as channels."),
        };
    }

    /// Exports the arrangement (`song`) or the current pattern as a MIDI file.
    pub(super) fn export_midi(&mut self, song: bool) {
        let name = if song {
            "song".into()
        } else {
            self.project.patterns[self.cur_pattern].name.clone()
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("MIDI file", &["mid"])
            .set_file_name(format!("{name}.mid"))
            .save_file()
        else {
            return;
        };
        let bytes = if song {
            song_midi(&self.project)
        } else {
            pattern_midi(&self.project, self.cur_pattern)
        };
        self.status = match super::files::write_atomic(&path, &bytes) {
            Ok(()) => format!("Exported {name} to {}", path.display()),
            Err(e) => format!("MIDI export failed: {e}"),
        };
    }
}

/// Never replace a previous set of mixes when the user picks the same folder.
fn stem_folder(parent: &std::path::Path) -> std::io::Result<PathBuf> {
    for n in 1.. {
        let dir = parent.join(if n == 1 {
            "Stems".into()
        } else {
            format!("Stems {n}")
        });
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

#[test]
fn repeated_stem_exports_keep_previous_mixes() {
    let parent = tempfile::tempdir().unwrap();
    let first = stem_folder(parent.path()).unwrap();
    let second = stem_folder(parent.path()).unwrap();
    assert_ne!(first, second);
    assert!(first.is_dir() && second.is_dir());
}

fn convert_audio(wav: &std::path::Path, path: &std::path::Path, ext: &str) -> Result<(), String> {
    let args: &[&str] = if ext == "m4a" {
        &["-f", "m4af", "-d", "aac", "-b", "256000"]
    } else {
        &["-f", "flac", "-d", "flac"]
    };
    let out = std::process::Command::new("/usr/bin/afconvert")
        .args(args)
        .arg(wav)
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[test]
fn mac_audio_converters_produce_readable_files() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("source.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48000,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&wav, spec).unwrap();
    for i in 0..48000 {
        writer
            .write_sample(((i as f32 * 0.04).sin() * 1000000.) as i32)
            .unwrap();
    }
    writer.finalize().unwrap();
    for ext in ["m4a", "flac"] {
        let path = dir.path().join(format!("test mix.{ext}"));
        crate::atomic::publish(&path, |out| convert_audio(&wav, out, ext)).unwrap();
        let info = std::process::Command::new("/usr/bin/afinfo")
            .arg(path)
            .output()
            .unwrap();
        assert!(info.status.success());
        assert!(String::from_utf8_lossy(&info.stdout).contains("48000"));
    }
}

fn isolate_channel(p: &mut crate::project::Project, index: usize) {
    for (i, c) in p.channels.iter_mut().enumerate() {
        c.mute = i != index;
        c.solo = false;
    }
    for clip in &mut p.playlist {
        if let Some(a) = &mut clip.audio {
            a.muted = true;
        }
    }
    for m in &mut p.mixer {
        m.solo = false;
    }
}

#[test]
fn channel_export_silences_other_sources() {
    let mut p = crate::project::Project::demo();
    isolate_channel(&mut p, 1);
    assert!(
        p.channels
            .iter()
            .enumerate()
            .all(|(i, c)| c.mute == (i != 1) && !c.solo)
    );
}
