use super::App;
use crate::audio::{self, AudioPrefs};
use crate::engine::{Cmd, Garbage, Snapshot};
use crate::fx::FxState;
use crate::project::{MAX_FX, MIXER_TRACKS, PluginParams, Tempo};
use crate::sounds::{self, Sample, display_name};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

/// How much browsed audio the sample cache keeps for instant replay.
const PREVIEW_BYTES: usize = 256 << 20;

impl App {
    /// `source` is a file path or "builtin:Kit/Sound".
    pub fn audition(&mut self, source: &str) {
        if !self.cache.contains_key(source) && !self.loading.contains_key(source) {
            self.previews.push_back(source.to_string());
        }
        let s = self.sample(source).preview();
        self.forget_old_previews(PREVIEW_BYTES);
        if self.loading.contains_key(source) {
            self.pending_audition = Some(source.to_string()); // plays when it finishes loading
            return;
        }
        _ = self.tx.try_send(Cmd::Audition(Some(s)));
    }

    /// Drops the oldest browsed sounds from the sample cache while they take more than `budget`
    /// bytes, keeping the newest and any the project now uses. Only sounds nothing else holds go,
    /// so the memory is freed here and never on the audio thread.
    pub(super) fn forget_old_previews(&mut self, budget: usize) {
        let size = |s: &Sample| (s.data.len() + s.right.len()) * size_of::<f32>();
        let mut total: usize = self
            .previews
            .iter()
            .filter_map(|k| self.cache.get(k))
            .map(|s| size(s))
            .sum();
        while total > budget && self.previews.len() > 1 {
            let key = self.previews.pop_front().expect("more than one");
            let Some(s) = self.cache.get(&key) else {
                continue;
            };
            total -= size(s);
            let p = &self.project;
            let used = p.channels.iter().any(|c| c.inst.source() == Some(&key))
                || p.playlist
                    .iter()
                    .any(|c| c.audio.as_ref().is_some_and(|a| a.source == key));
            if !used && Arc::strong_count(s) == 1 {
                self.cache.remove(&key);
                self.peaks.remove(&key);
            }
        }
    }

    /// Picks up instruments that finished loading in the background.
    fn poll_loading(&mut self) {
        let done: Vec<(String, Result<Arc<Sample>, String>)> = self
            .loading
            .iter()
            .filter_map(|(k, rx)| match rx.try_recv() {
                Ok(result) => Some((k.clone(), result)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some((k.clone(), Err("Sample loader stopped".into())))
                }
                Err(_) => None,
            })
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
    pub fn plugin_params(&self, p: crate::au::Plugin) -> Arc<Vec<crate::au::ParamInfo>> {
        crate::au::params_of(p)
    }

    /// The plugin instruments the project wants running, by channel id.
    fn wanted_plugins(&self) -> Vec<(u32, PluginParams)> {
        let chans = self.project.channels.iter();
        chans
            .filter(|c| !self.idle.channels.contains(&c.id))
            .filter_map(|c| Some((c.id, c.inst.plugin()?.clone())))
            .collect()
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
        let slots: Vec<(Slot, crate::au::Plugin)> =
            self.project.plugins().map(|(s, p)| (s, p.id())).collect();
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
                    .and_then(|c| c.inst.plugin_mut()),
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

    /// Has the next sync replace the plugin instance in `slot` with a new one, opened from the
    /// project's saved state.
    pub(super) fn reopen_plugin(&mut self, slot: crate::au::Slot) {
        use crate::au::Slot;
        crate::au::forget(slot);
        // The sync reopens a plugin whose identity differs from the one it last sent.
        match slot {
            Slot::Chan(id) => {
                if let Some((_, sent)) = self.plugins_sent.iter_mut().find(|s| s.0 == id) {
                    sent.sub = 0;
                }
            }
            Slot::Fx(t, i) => {
                if let Some((_, sent)) = &mut self.fx_sent[t][i] {
                    *sent = None;
                }
            }
        }
        self.sent = None;
    }

    /// Opens new plugin instances, closes removed ones and forwards parameter changes to the audio thread.
    fn sync_plugins(&mut self) -> bool {
        let wanted = self.wanted_plugins();
        let mut previous = std::mem::take(&mut self.plugins_sent).into_iter();
        while let Some((id, sent)) = previous.next() {
            if !wanted.iter().any(|(w, p)| *w == id && p.id() == sent.id()) {
                if !self.send(Cmd::Plugin(id, None)) {
                    self.plugins_sent.push((id, sent));
                    self.plugins_sent.extend(previous);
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
                    for (param, v) in param_changes(&self.plugins_sent[i].1, &p) {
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
            let fitted = crate::stretch::fit(&s, spec);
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
            .map(|c| c.inst.source().map(String::from))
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
        let active: std::collections::HashSet<_> = audio.iter().flatten().collect();
        self.cache
            .retain(|k, _| !k.contains(crate::project::STRETCH_TAG) || active.contains(k));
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
        let live = if self.song_mode && !(self.studio.open && self.studio.tab == 0) {
            Some(self.project.channels.get(self.sel_channel).map(|c| c.id))
        } else {
            None
        };
        let mode_changed = self.idle.live != live;
        if !self.audio_ok
            || (self.sent.as_ref() == Some(&self.project) && !stretch_due && !mode_changed)
        {
            return;
        }
        if mode_changed {
            self.sent = None;
        }
        self.idle = Idle::calculate(&self.project, live);
        for t in 0..MIXER_TRACKS {
            for slot in 0..MAX_FX {
                let now = self.project.mixer[t]
                    .fx
                    .get(slot)
                    .filter(|e| e.plugin.is_none() || !self.idle.tracks[t])
                    .map(|e| (e.kind, e.plugin.clone()));
                if now == self.fx_sent[t][slot] {
                    continue;
                }
                // Same plugin, new parameter values: set them on the running instance.
                let retune = match (&now, &self.fx_sent[t][slot]) {
                    (Some((_, Some(new))), Some((_, Some(old)))) if new.id() == old.id() => {
                        Some(param_changes(old, new))
                    }
                    _ => None,
                };
                if let Some(changes) = retune {
                    for (param, v) in changes {
                        if !self.send(Cmd::FxParam(t, slot, param, v)) {
                            return;
                        }
                    }
                } else if now.is_none() {
                    if !self.send(Cmd::DropFx(t, slot)) {
                        return;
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
                self.audio_retry = None;
                self.audio_ok = true;
                self.device_name = name;
                self.sent = Some(self.project.clone());
                self.fx_sent = Default::default();
                // The new engine opened every plugin itself.
                self.idle = Idle::default();
                self.plugins_sent = self.wanted_plugins();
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
                self.audio_retry =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
                self.status = format!("Audio unavailable ({e}). Editing and export still work.");
            }
        }
    }

    pub(super) fn recover_devices(&mut self) {
        use std::sync::atomic::Ordering;
        let output = self.shared.output_lost.swap(false, Ordering::AcqRel);
        let input = self.shared.input_lost.swap(false, Ordering::AcqRel);
        if input && self.mic_armed() {
            self.stop();
            self.set_mic(false);
            self.status =
                "Input disconnected. Recording stopped. Re-arm the input to resume.".into();
        }
        if output
            || self
                .audio_retry
                .is_some_and(|deadline| std::time::Instant::now() >= deadline)
        {
            if self.mic_armed() {
                self.set_mic(false);
            }
            self.restart_audio();
            if self.audio_ok {
                self.status = format!(
                    "Audio reconnected to {}. Press Space to resume.",
                    self.device_name
                );
            }
        }
    }

    /// Rebuilds the audio engine, e.g. after changing the output device or buffer size.
    pub(super) fn restart_audio(&mut self) {
        self.stop();
        self.capture_plugin_state();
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

/// The parameter writes that take a running plugin from `old`'s values to `new`'s: each changed
/// value, plus each parameter `new` dropped (Reset) back at its default.
fn param_changes(old: &PluginParams, new: &PluginParams) -> Vec<(u32, f32)> {
    let mut changes: Vec<(u32, f32)> = new
        .params
        .iter()
        .copied()
        .filter(|x| !old.params.contains(x))
        .collect();
    let dropped: Vec<u32> = old
        .params
        .iter()
        .map(|x| x.0)
        .filter(|id| !new.params.iter().any(|x| x.0 == *id))
        .collect();
    if !dropped.is_empty() {
        let info = crate::au::params_of(new.id());
        let defaults = info.iter().filter(|x| dropped.contains(&x.id));
        changes.extend(defaults.map(|x| (x.id, x.default)));
    }
    changes
}

/// Only suspend signal paths exclusively used by frozen rows. A selected channel
/// stays available for MIDI and live preview. Pattern mode needs every channel.
#[derive(Default)]
pub(super) struct Idle {
    live: Option<Option<u32>>,
    channels: std::collections::HashSet<u32>,
    tracks: [bool; MIXER_TRACKS],
}
impl Idle {
    fn calculate(p: &crate::project::Project, live: Option<Option<u32>>) -> Self {
        let mut result = Self {
            live,
            ..Default::default()
        };
        let Some(selected) = live else {
            return result;
        };
        if !p.rows.iter().any(|r| !r.frozen.is_empty()) {
            return result;
        }
        let mut active = [false; MIXER_TRACKS];
        active[0] = true;
        let mut used = std::collections::HashSet::new();
        let frozen_clips = p.rows.iter().flat_map(|r| &r.frozen).map(|c| (true, c));
        for (frozen, clip) in frozen_clips.chain(p.playlist.iter().map(|c| (false, c))) {
            if let Some(a) = &clip.audio {
                if let Some(slot) = if frozen {
                    result.tracks.get_mut(a.track)
                } else {
                    active.get_mut(a.track)
                } {
                    *slot = true;
                }
            } else if clip.is_pattern()
                && let Some(pat) = p.patterns.get(clip.pattern)
            {
                let ids = pat
                    .notes
                    .iter()
                    .filter_map(|(&id, n)| (!n.is_empty()).then_some(id));
                if frozen {
                    result.channels.extend(ids);
                } else {
                    used.extend(ids);
                }
            }
        }
        result
            .channels
            .retain(|id| !used.contains(id) && Some(*id) != selected);
        for c in &p.channels {
            if result.channels.contains(&c.id) {
                result.tracks[c.track] = true;
            } else {
                active[c.track] = true;
            }
        }
        for flags in [&mut active, &mut result.tracks] {
            for (t, bus) in p.mixer.iter().enumerate().skip(1) {
                if flags[t] {
                    flags[bus.route] = true;
                    for &(dest, _) in &bus.sends {
                        flags[dest] = true;
                    }
                }
            }
        }
        for (idle, needed) in result.tracks.iter_mut().zip(active) {
            *idle &= !needed;
        }
        result
    }
}

#[test]
fn shared_routes_and_live_instruments_remain_awake() {
    use crate::project::*;
    let mut p = Project::empty();
    let ch = p.add_channel("A", Instrument::Synth(SynthParams::preset("Lead")), 1);
    let id = p.channels[ch].id;
    p.patterns[0]
        .notes
        .insert(id, vec![Note::new(0., 1., 60, 1.)]);
    p.rows[0].frozen.push(Clip::pattern(0, 0, 0, 1));
    p.mixer[1].route = 3;
    p.add_channel("B", Instrument::Synth(SynthParams::preset("Lead")), 2);
    p.mixer[2].sends.push((3, 0.2));
    let idle = Idle::calculate(&p, Some(None));
    assert!(idle.channels.contains(&id) && idle.tracks[1] && !idle.tracks[3] && !idle.tracks[0]);
    assert!(!Idle::calculate(&p, Some(Some(id))).channels.contains(&id));
    p.playlist.push(Clip::pattern(0, 1, 0, 1));
    assert!(Idle::calculate(&p, Some(None)).channels.is_empty());
}
