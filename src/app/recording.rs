use super::App;
use super::files::save_recording;
use crate::audio::{self, InChunk};
use crate::project::{AutoTarget, Automation, Clip, Note};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Retain the original audio if every automatic recording folder failed.
pub(super) struct PendingTake {
    pub(super) samples: Vec<f32>,
    pub(super) rate: u32,
    pub(super) channels: u16,
    pub(super) bar: f64,
}

impl PendingTake {
    pub(super) fn save(&self, path: &std::path::Path) -> Result<(), String> {
        crate::render::write_float_wav(path, self.channels, self.rate, self.samples.iter().copied())
    }
}

/// The armed audio input and the take being recorded from it.
#[derive(Default)]
pub(super) struct AudioIn {
    stream: Option<cpal::Stream>,
    rx: Option<Receiver<InChunk>>,
    rate: f32,
    skip: usize,
    aligned: bool,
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

impl App {
    /// Readies the input for a new recording when playback starts at step `from`.
    pub(super) fn start_takes(&mut self, from: f64) {
        self.end_takes();
        self.mic.from = from;
        self.mic.skip = 0;
        self.mic.aligned = false;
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
    pub(super) fn drain_mic(&mut self) {
        let Some(rx) = &self.mic.rx else { return };
        let chunks: Vec<InChunk> = rx.try_iter().collect();
        // Frames per 16th step where the take starts; only the first chunk's lead-in padding uses it.
        let fps = self.mic.rate as f64 * 15.0 / self.project.bpm_at(self.mic.from) as f64;
        let pass = self.pass_frames();
        for mut c in chunks {
            if self.recording && self.song_mode && self.playing && c.pos >= 0.0 {
                if !self.mic.aligned {
                    let align = ((c.pos - self.mic.from) * fps).max(0.).round() as i64
                        + (self.settings.recording_offset_ms.clamp(-500, 500) as f64
                            * self.mic.rate as f64
                            / 1000.)
                            .round() as i64;
                    self.mic.skip = (-align).max(0) as usize;
                    self.mic.take.resize(align.max(0) as usize, [0.; 2]);
                    self.mic.aligned = true;
                }
                if self.mic.take.is_empty() {
                    let skip = self.mic.skip.min(c.frames);
                    self.mic.skip -= skip;
                    if skip == c.frames {
                        continue;
                    }
                    c.data.copy_within(skip..c.frames, 0);
                    c.right.copy_within(skip..c.frames, 0);
                    c.frames -= skip;
                    c.pos = self.mic.from;
                }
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
    pub(super) fn end_takes(&mut self) {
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
        let channels = if self.mic.stereo { 2 } else { 1 };
        let samples: Vec<f32> = take
            .iter()
            .flat_map(|f| f[..channels as usize].iter().copied())
            .collect();
        let (n, path) = match save_recording("Take", channels, self.mic.rate as u32, &samples) {
            Ok(saved) => saved,
            Err(e) => {
                self.pending_takes.push_back(PendingTake {
                    samples,
                    rate: self.mic.rate as u32,
                    channels,
                    bar: self.project.bar_at(self.mic.from),
                });
                self.status = format!("Couldn't save the recording anywhere ({e}).");
                return;
            }
        };
        // A hair of rounding up, so a take starting on a bar line isn't filed just before it.
        let bar = ((self.project.bar_at(self.mic.from) + 1e-6) as u32) as f64;
        let count = self.project.playlist.len();
        self.add_audio_clip(&path.to_string_lossy(), None, bar);
        self.status = format!(
            "Recorded Take {n} ({:.1} s) at bar {}. Saved as {}.",
            take.len() as f32 / self.mic.rate,
            bar as u32 + 1,
            path.display()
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

    pub(super) fn unsaved_takes_window(&mut self, ctx: &eframe::egui::Context) {
        let Some(take) = self.pending_takes.front() else {
            return;
        };
        let mut saved = None;
        let mut discard = false;
        eframe::egui::Window::new("Recording needs a save location")
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_max_width(360.);
                ui.label(format!(
                    "{} unsaved take(s) in memory. The usual recording folders failed. \
                     Choose a writable drive before quitting.",
                    self.pending_takes.len()
                ));
                ui.label(format!(
                    "Next take: {:.1} seconds at {} Hz",
                    take.samples.len() as f64 / take.channels as f64 / take.rate as f64,
                    take.rate
                ));
                if ui.button("Save take as WAV…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("WAV", &["wav"])
                        .set_file_name("Recovered take.wav")
                        .save_file()
                {
                    match take.save(&path) {
                        Ok(()) => saved = Some((path, take.bar)),
                        Err(e) => self.status = format!("Take still in memory: {e}"),
                    }
                }
                if ui.small_button("Discard this take…").clicked() {
                    discard = rfd::MessageDialog::new()
                        .set_title("Discard recording?")
                        .set_description("Discard this take permanently?")
                        .set_buttons(rfd::MessageButtons::OkCancelCustom(
                            "Cancel".into(),
                            "Discard".into(),
                        ))
                        .show()
                        == rfd::MessageDialogResult::Custom("Discard".into());
                }
            });
        if saved.is_some() || discard {
            self.pending_takes.pop_front();
        }
        if let Some((path, bar)) = saved {
            self.cache.remove(path.to_string_lossy().as_ref());
            self.add_audio_clip(&path.to_string_lossy(), None, bar);
            self.status = format!("Saved recording to {}", path.display());
        }
    }

    pub(super) fn record(&mut self, key: u8, vel: f32, on: bool) {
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
        let note = Note::new(q(start) % plen, q(len).max(snap.max(0.05)), key, vel);
        pat.notes.entry(id).or_default().push(note);
    }

    /// Writes a control being moved into its automation clip, when recording over the playing song.
    pub(super) fn record_automation(&mut self, target: AutoTarget) {
        if let Some(value) = target.current(&self.project) {
            self.record_value(target, value);
        }
    }

    /// [`Self::record_automation`] for a control whose position the project doesn't keep, such as
    /// the pitch wheel.
    pub(super) fn record_value(&mut self, target: AutoTarget, value: f32) {
        // Recording the tempo would move the song under the writing; a deleted channel's control
        // has nowhere to go.
        if !(self.recording && self.song_mode && self.playing)
            || self.shared.counting_in.load(Ordering::Relaxed)
            || target == AutoTarget::Tempo
            || target.current(&self.project).is_none()
        {
            return;
        }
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

    pub(super) fn midi_cc(&mut self, cc: u8, value: u8) {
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
            self.project.midi_map.retain(|m| m.0 != cc && m.1 != t);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_handles_multiple_buffers_and_stereo() {
        for offset in [-15, 15] {
            let (tx, _) = std::sync::mpsc::sync_channel(256);
            let (_, garbage) = std::sync::mpsc::sync_channel(1);
            let (_, midi) = std::sync::mpsc::channel();
            let mut app = App::offline(tx, garbage, midi);
            let (send, rx) = std::sync::mpsc::channel();
            app.settings.recording_offset_ms = offset;
            app.mic.rate = 1000.;
            app.mic.rx = Some(rx);
            app.playing = true;
            app.recording = true;
            app.song_mode = true;
            for value in [1., 2., 3.] {
                send.send(InChunk {
                    pos: 0.,
                    frames: 10,
                    data: [value; audio::IN_CHUNK],
                    right: [-value; audio::IN_CHUNK],
                })
                .unwrap();
            }
            app.drain_mic();
            let take = &app.mic.take;
            assert_eq!(take.len(), (30 + offset) as usize);
            assert_eq!(take[0], if offset < 0 { [2., -2.] } else { [0., 0.] });
            assert_eq!(take.last(), Some(&[3., -3.]));
        }
    }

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
}
