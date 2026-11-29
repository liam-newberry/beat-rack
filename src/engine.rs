use crate::fx::FxState;
use crate::project::{BAR, MAX_CHANNELS, MAX_FX, MIXER_TRACKS, Project};
use crate::sounds::Sample;
use crate::synth::{LIVE_GATE, Voice};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

const BLOCK: usize = 32;
const MAX_VOICES: usize = 128;
const MAX_EVENTS: usize = 4096;

/// Immutable view of the project handed to the audio thread. `samples` is parallel to `project.channels`.
pub struct Snapshot {
    pub project: Project,
    pub samples: Vec<Arc<Sample>>,
}

pub enum Cmd {
    Snapshot(Arc<Snapshot>),
    Fx(usize, usize, Box<FxState>),
    Play { song: bool, pattern: usize, from: f64 },
    Stop,
    Pattern(usize),
    NoteOn(u32, u8, f32),
    NoteOff(u32, u8),
    Preview(u32, u8, f32),
}

/// Things the audio thread hands back so they are freed off the real-time thread.
pub enum Garbage {
    Snapshot(#[allow(dead_code)] Arc<Snapshot>),
    Fx(#[allow(dead_code)] Box<FxState>),
}

/// Engine state the UI reads without locking.
pub struct Shared {
    pos: AtomicU64,
    pub playing: AtomicBool,
    meters: [AtomicU32; MIXER_TRACKS * 2],
}

impl Shared {
    pub fn new() -> Self {
        Shared { pos: AtomicU64::new(0), playing: AtomicBool::new(false), meters: std::array::from_fn(|_| AtomicU32::new(0)) }
    }
    /// Playback position in steps (pattern-local in pattern mode).
    pub fn pos(&self) -> f64 {
        f64::from_bits(self.pos.load(Ordering::Relaxed))
    }
    /// Peak since the last read, for track `t`, side 0/1.
    pub fn take_meter(&self, t: usize, side: usize) -> f32 {
        f32::from_bits(self.meters[t * 2 + side].swap(0, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy)]
struct Event {
    frame: usize,
    ch: usize,
    key: u8,
    vel: f32,
    len: f64, // frames
}

fn pan_gains(vol: f32, pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (vol * angle.cos() * std::f32::consts::SQRT_2, vol * angle.sin() * std::f32::consts::SQRT_2)
}

/// Swing pushes off-beat 16ths later by up to half a step.
fn swung(start: f64, swing: f32) -> f64 {
    if start.fract() == 0.0 && (start as i64) % 2 == 1 { start + swing as f64 * 0.5 } else { start }
}

/// Finds every note starting in [r0, r1) and pushes it with its frame offset `base + (t - r0) * sps`.
#[allow(clippy::too_many_arguments)]
fn collect(p: &Project, song: bool, pattern: usize, r0: f64, r1: f64, base: f64, sps: f64, frames: usize, out: &mut Vec<Event>) {
    let any_solo = p.channels.iter().any(|c| c.solo);
    // Both bounds shift by a hair so a note exactly on a block boundary always lands in the later
    // block, whichever way float drift in `pos` went.
    const EPS: f64 = 1e-6;
    let mut clip = |pat: usize, cs: f64, ce: f64| {
        let Some(pat) = p.patterns.get(pat) else { return };
        let (a, b) = ((r0 - EPS).max(cs), (r1 - EPS).min(ce));
        let len = pat.len.max(1) as f64;
        if a >= b {
            return;
        }
        for (id, notes) in &pat.notes {
            let Some(ch) = p.channel_index(*id) else { continue };
            let c = &p.channels[ch];
            if c.mute || (any_solo && !c.solo) {
                continue;
            }
            for n in notes {
                if n.start >= len {
                    continue;
                }
                let s = swung(n.start, p.swing);
                let k = ((a - cs - s) / len).ceil().max(0.0);
                let t = cs + k * len + s;
                if t < b && out.len() < MAX_EVENTS {
                    let frame = ((base + (t - r0) * sps) - 1e-6).ceil().max(0.0) as usize;
                    out.push(Event { frame: frame.min(frames - 1), ch, key: n.key, vel: n.vel, len: n.len * sps });
                }
            }
        }
    };
    if song {
        for c in &p.playlist {
            clip(c.pattern, c.start as f64 * BAR, (c.start + c.len) as f64 * BAR);
        }
    } else {
        clip(pattern, 0.0, f64::INFINITY);
    }
}

pub struct Engine {
    sr: f32,
    snap: Arc<Snapshot>,
    fx: Vec<[Option<Box<FxState>>; MAX_FX]>,
    voices: Vec<Voice>,
    age: u64,
    events: Vec<Event>,
    playing: bool,
    song: bool,
    pub looping: bool,
    pattern: usize,
    pos: f64,
    ch_gain: Vec<(f32, f32)>,
    track_gain: [(f32, f32); MIXER_TRACKS],
    peaks: [f32; MIXER_TRACKS * 2],
    shared: Option<Arc<Shared>>,
}

impl Engine {
    /// Allocates effect state for `snap`. Call off the audio thread.
    pub fn new(sr: f32, snap: Arc<Snapshot>, shared: Option<Arc<Shared>>) -> Self {
        let fx = snap
            .project
            .mixer
            .iter()
            .map(|t| std::array::from_fn(|i| t.fx.get(i).map(|e| FxState::new(e.kind, sr))))
            .collect();
        Engine {
            sr,
            snap,
            fx,
            voices: vec![Voice::default(); MAX_VOICES],
            age: 0,
            events: Vec::with_capacity(MAX_EVENTS),
            playing: false,
            song: false,
            looping: true,
            pattern: 0,
            pos: 0.0,
            ch_gain: Vec::with_capacity(MAX_CHANNELS),
            track_gain: [(1.0, 1.0); MIXER_TRACKS],
            peaks: [0.0; MIXER_TRACKS * 2],
            shared,
        }
    }

    pub fn samples_per_step(&self) -> f64 {
        self.sr as f64 * 60.0 / self.snap.project.bpm.max(1.0) as f64 / 4.0
    }

    /// Length of what is looping, in steps.
    pub fn loop_len(&self) -> f64 {
        let p = &self.snap.project;
        if self.song {
            let len = p.song_len();
            if len > 0.0 { len } else { BAR * 4.0 }
        } else {
            p.patterns.get(self.pattern).map_or(BAR, |pat| pat.len.max(1) as f64)
        }
    }

    pub fn play(&mut self, song: bool, pattern: usize, from: f64) {
        self.playing = true;
        self.song = song;
        self.pattern = pattern;
        self.pos = from;
    }

    fn release_all(&mut self) {
        for v in &mut self.voices {
            v.release();
        }
    }

    /// Applies a command; returns anything that must be freed on the UI thread. Real-time safe.
    pub fn handle(&mut self, cmd: Cmd) -> Option<Garbage> {
        match cmd {
            Cmd::Snapshot(s) => {
                // Channels may have been added, removed or reordered: re-point voices by id.
                for v in &mut self.voices {
                    match s.project.channel_index(v.ch_id) {
                        Some(i) if v.on => v.ch = i,
                        _ => v.on = false,
                    }
                }
                return Some(Garbage::Snapshot(std::mem::replace(&mut self.snap, s)));
            }
            Cmd::Fx(t, slot, st) => {
                if let Some(old) = self.fx.get_mut(t).and_then(|slots| slots.get_mut(slot)).and_then(|s| s.replace(st)) {
                    return Some(Garbage::Fx(old));
                }
            }
            Cmd::Play { song, pattern, from } => self.play(song, pattern, from),
            Cmd::Stop => {
                self.playing = false;
                self.release_all();
            }
            Cmd::Pattern(p) => self.pattern = p,
            Cmd::NoteOn(id, key, vel) => self.note_on(id, key, vel, LIVE_GATE),
            Cmd::Preview(id, key, vel) => self.note_on(id, key, vel, (self.sr * 0.3) as i64),
            Cmd::NoteOff(id, key) => {
                for v in &mut self.voices {
                    if v.on && v.ch_id == id && v.key == key && v.gate == LIVE_GATE {
                        v.release();
                    }
                }
            }
        }
        None
    }

    fn note_on(&mut self, id: u32, key: u8, vel: f32, gate: i64) {
        if let Some(ch) = self.snap.project.channel_index(id) {
            self.start_voice(ch, key, vel, gate);
        }
    }

    fn start_voice(&mut self, ch: usize, key: u8, vel: f32, gate: i64) {
        let slot = match self.voices.iter().position(|v| !v.on) {
            Some(i) => i,
            None => (0..self.voices.len()).min_by_key(|&i| self.voices[i].age).unwrap_or(0), // steal the oldest
        };
        self.age += 1;
        let c = &self.snap.project.channels[ch];
        self.voices[slot].start(ch, c.id, key, vel, gate, self.age, &c.inst, &self.snap.samples[ch], self.sr);
    }

    fn schedule(&mut self, frames: usize) {
        let sps = self.samples_per_step();
        let total = self.loop_len();
        if self.pos >= total {
            self.pos %= total;
        }
        let (p0, p1) = (self.pos, self.pos + frames as f64 / sps);
        let p = &self.snap.project;
        collect(p, self.song, self.pattern, p0, p1.min(total), 0.0, sps, frames, &mut self.events);
        if p1 > total && self.looping {
            collect(p, self.song, self.pattern, 0.0, p1 - total, (total - p0) * sps, sps, frames, &mut self.events);
        }
        self.events.sort_unstable_by_key(|e| e.frame);
        self.pos = p1;
        if self.pos >= total {
            if self.looping {
                self.pos -= total;
            } else {
                self.playing = false;
                self.pos = total;
            }
        }
    }

    fn prepare_block(&mut self) {
        let p = &self.snap.project;
        self.ch_gain.clear();
        self.ch_gain.extend(p.channels.iter().map(|c| pan_gains(c.vol, c.pan)));
        let any_solo = p.mixer[1..].iter().any(|t| t.solo);
        for (i, t) in p.mixer.iter().enumerate() {
            let audible = !t.mute && (i == 0 || !any_solo || t.solo);
            self.track_gain[i] = if audible { pan_gains(t.vol, t.pan) } else { (0.0, 0.0) };
            for (slot, e) in t.fx.iter().enumerate() {
                if let Some(st) = &mut self.fx[i][slot] {
                    if st.kind() == e.kind {
                        st.prepare(&e.p, self.sr, p.bpm);
                    }
                }
            }
        }
    }

    /// Fills interleaved stereo frames. Real-time safe: no allocation, no locks.
    pub fn render(&mut self, out: &mut [f32]) {
        for block in out.chunks_mut(BLOCK * 2) {
            let frames = block.len() / 2;
            self.events.clear();
            let was_playing = self.playing;
            if self.playing {
                self.schedule(frames);
            }
            self.prepare_block();
            let mut ev = 0;
            for f in 0..frames {
                while ev < self.events.len() && self.events[ev].frame <= f {
                    let e = self.events[ev];
                    self.start_voice(e.ch, e.key, e.vel, e.len.round() as i64);
                    ev += 1;
                }
                let (l, r) = self.mix_frame();
                block[f * 2] = l;
                block[f * 2 + 1] = r;
            }
            if was_playing && !self.playing {
                self.release_all();
            }
        }
        if let Some(sh) = &self.shared {
            sh.pos.store(self.pos.to_bits(), Ordering::Relaxed);
            sh.playing.store(self.playing, Ordering::Relaxed);
            for (m, p) in sh.meters.iter().zip(&mut self.peaks) {
                let prev = f32::from_bits(m.load(Ordering::Relaxed));
                m.store(prev.max(*p).to_bits(), Ordering::Relaxed);
                *p = 0.0;
            }
        }
    }

    fn mix_frame(&mut self) -> (f32, f32) {
        let p = &self.snap.project;
        let mut bus = [(0.0f32, 0.0f32); MIXER_TRACKS];
        for v in self.voices.iter_mut().filter(|v| v.on) {
            let c = &p.channels[v.ch];
            let s = v.next(&c.inst, &self.snap.samples[v.ch], self.sr);
            let (gl, gr) = self.ch_gain[v.ch];
            let b = &mut bus[c.track];
            b.0 += s * gl;
            b.1 += s * gr;
        }
        let mut master = bus[0];
        for t in (1..MIXER_TRACKS).chain([0]) {
            let (mut l, mut r) = if t == 0 { master } else { bus[t] };
            for (slot, e) in p.mixer[t].fx.iter().enumerate() {
                if let Some(st) = &mut self.fx[t][slot] {
                    if e.on && st.kind() == e.kind {
                        (l, r) = st.process(l, r);
                    }
                }
            }
            let (gl, gr) = self.track_gain[t];
            (l, r) = (l * gl, r * gr);
            self.peaks[t * 2] = self.peaks[t * 2].max(l.abs());
            self.peaks[t * 2 + 1] = self.peaks[t * 2 + 1].max(r.abs());
            if t == 0 {
                return (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0));
            }
            master.0 += l;
            master.1 += r;
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Clip, Instrument, Note, Pattern, SamplerParams};

    fn impulse_project() -> Project {
        let mut p = Project::empty();
        p.bpm = 120.0;
        let ch = p.add_channel("Click", Instrument::Sampler(SamplerParams::new("test")), 0);
        p.channels[ch].vol = 1.0;
        p.patterns = vec![Pattern::new("P", 16)];
        p
    }

    fn hits(p: Project, song: bool, frames: usize) -> Vec<usize> {
        let samples = vec![Arc::new(Sample { data: vec![1.0, 0.0, 0.0], rate: 48_000.0 }); p.channels.len()];
        let mut e = Engine::new(48_000.0, Arc::new(Snapshot { project: p, samples }), None);
        e.play(song, 0, 0.0);
        let mut out = vec![0.0; frames * 2];
        e.render(&mut out);
        (0..frames).filter(|&f| out[f * 2] > 0.5).collect()
    }

    fn note(start: f64) -> Note {
        Note { start, len: 1.0, key: 60, vel: 1.0 }
    }

    // 120 BPM at 48 kHz = 6000 samples per step.
    #[test]
    fn pattern_hits_are_sample_accurate_and_loop() {
        let mut p = impulse_project();
        p.patterns[0].notes.insert(p.channels[0].id, vec![note(0.0), note(5.0)]);
        assert_eq!(hits(p, false, 16 * 6000 + 10), vec![0, 30_000, 96_000]);
    }

    #[test]
    fn swing_delays_offbeat_sixteenths() {
        let mut p = impulse_project();
        p.swing = 0.5;
        p.patterns[0].notes.insert(p.channels[0].id, vec![note(1.0), note(2.0)]);
        assert_eq!(hits(p, false, 16_000), vec![7_500, 12_000]);
    }

    #[test]
    fn song_mode_places_clips_by_bar() {
        let mut p = impulse_project();
        p.patterns[0].notes.insert(p.channels[0].id, vec![note(0.0)]);
        p.playlist = vec![Clip { pattern: 0, row: 0, start: 1, len: 2 }];
        // Song is 3 bars; the clip loops its 1-bar pattern twice from bar 1.
        assert_eq!(hits(p, true, 3 * 96_000), vec![96_000, 192_000]);
    }

    #[test]
    fn muted_channels_are_silent() {
        let mut p = impulse_project();
        p.patterns[0].notes.insert(p.channels[0].id, vec![note(0.0)]);
        p.channels[0].mute = true;
        assert!(hits(p, false, 1000).is_empty());
    }

    #[test]
    fn demo_song_renders_audible_and_finite() {
        let p = Project::demo();
        let samples = p
            .channels
            .iter()
            .map(|c| match &c.inst {
                Instrument::Sampler(s) => crate::sounds::builtin(s.source.trim_start_matches("builtin:")).unwrap(),
                Instrument::Synth(_) => Arc::new(Sample { data: vec![0.0; 2], rate: 44_100.0 }),
            })
            .collect();
        let mut e = Engine::new(44_100.0, Arc::new(Snapshot { project: p, samples }), None);
        e.looping = false;
        e.play(true, 0, 0.0);
        let frames = (e.loop_len() * e.samples_per_step()) as usize;
        let mut out = vec![0.0; frames * 2];
        e.render(&mut out);
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
        assert!(out.iter().all(|s| s.is_finite()));
        assert!(peak > 0.3 && peak <= 1.0, "peak {peak}");
        assert!(rms > 0.03, "rms {rms}");
    }

    #[test]
    fn project_json_round_trips() {
        let p = Project::demo();
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, back);
    }
}
