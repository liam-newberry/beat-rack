use super::App;
use crate::audio::{self, AudioPrefs};
use crate::engine::{Cmd, Garbage, Snapshot};
use crate::fx::FxState;
use crate::project::{Instrument, MAX_FX, MIXER_TRACKS, PluginParams, Tempo};
use crate::sounds::{self, Sample, display_name};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

impl App {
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
    pub(super) fn build_snapshot(&mut self, settling: bool) -> Arc<Snapshot> {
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
    pub(super) fn sync_audio(&mut self, held: bool) {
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

    /// Opens the output stream with the saved device/buffer prefs and syncs engine state.
    pub(super) fn launch_audio(&mut self, rx: Receiver<Cmd>, garbage_tx: SyncSender<Garbage>) {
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
    pub(super) fn restart_audio(&mut self) {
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
}
