use super::files::recordings_dir;
use super::{App, View};
use crate::engine::Snapshot;
use crate::midi_file::{midi_bytes, parse_midi};
use crate::project::{AutoTarget, Instrument, MIXER_TRACKS, Pattern, SynthParams};
use crate::sounds;
use std::sync::Arc;
use std::sync::mpsc::channel;

impl App {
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
        if let Some(c) = self.project.playlist.last_mut()
            && let Some(a) = &mut c.audio
        {
            a.track = 0;
        }
        self.status = format!(
            "Bounced to Bounce {n}.wav in ~/Music/Beat Rack/Recordings. Undo brings the clips back."
        );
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

    pub(super) fn export(&mut self, song: bool) {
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

    pub(super) fn export_compressed(&mut self, ext: &'static str) {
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

    /// One WAV per mixer insert that has something routed to it, rendered soloed.
    pub(super) fn export_stems(&mut self) {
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

    pub(super) fn import_midi(&mut self) {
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

    pub(super) fn export_midi(&mut self) {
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
}
