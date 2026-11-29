use crate::fx::FxKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MIXER_TRACKS: usize = 13; // master + 12 inserts
pub const MAX_FX: usize = 8;
pub const MAX_CHANNELS: usize = 128;
pub const BAR: f64 = 16.0; // steps per bar
pub const PLAYLIST_ROWS: u32 = 16;

/// Times are in 16th-note steps.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub start: f64,
    pub len: f64,
    pub key: u8,
    pub vel: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Adsr {
    pub a: f32,
    pub d: f32,
    pub s: f32,
    pub r: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Wave {
    Saw,
    Square,
    Triangle,
    Sine,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FilterMode {
    LowPass,
    HighPass,
    BandPass,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct SynthParams {
    pub osc1: Wave,
    pub osc2: Wave,
    pub osc2_semi: f32,
    pub osc2_detune: f32, // cents
    pub osc_mix: f32,     // 0 = osc1 only, 1 = osc2 only
    pub sub: f32,
    pub noise: f32,
    pub filter: FilterMode,
    pub cutoff: f32,
    pub res: f32,
    pub env_amt: f32, // octaves
    pub amp: Adsr,
    pub fenv: Adsr,
    pub gain: f32,
}

pub const SYNTH_PRESETS: [&str; 5] = ["Bass", "Lead", "Pad", "Pluck", "Keys"];

impl SynthParams {
    pub fn preset(name: &str) -> Self {
        let adsr = |a, d, s, r| Adsr { a, d, s, r };
        let base = SynthParams {
            osc1: Wave::Saw,
            osc2: Wave::Saw,
            osc2_semi: 0.0,
            osc2_detune: 10.0,
            osc_mix: 0.5,
            sub: 0.0,
            noise: 0.0,
            filter: FilterMode::LowPass,
            cutoff: 2000.0,
            res: 0.2,
            env_amt: 2.0,
            amp: adsr(0.005, 0.2, 0.8, 0.2),
            fenv: adsr(0.001, 0.3, 0.3, 0.2),
            gain: 0.4,
        };
        match name {
            "Bass" => SynthParams {
                osc2: Wave::Square,
                osc2_detune: 7.0,
                osc_mix: 0.3,
                sub: 0.5,
                cutoff: 300.0,
                res: 0.3,
                env_amt: 3.0,
                amp: adsr(0.002, 0.3, 0.7, 0.08),
                fenv: adsr(0.001, 0.25, 0.0, 0.1),
                gain: 0.6,
                ..base
            },
            "Pad" => SynthParams {
                osc2_detune: 15.0,
                cutoff: 900.0,
                res: 0.1,
                env_amt: 1.0,
                amp: adsr(0.6, 0.5, 0.8, 1.2),
                fenv: adsr(0.8, 1.0, 0.5, 1.0),
                gain: 0.25,
                ..base
            },
            "Pluck" => SynthParams {
                osc1: Wave::Square,
                osc2_semi: 12.0,
                osc_mix: 0.3,
                cutoff: 600.0,
                res: 0.3,
                env_amt: 4.0,
                amp: adsr(0.001, 0.35, 0.0, 0.3),
                fenv: adsr(0.001, 0.2, 0.0, 0.2),
                ..base
            },
            "Keys" => SynthParams {
                osc1: Wave::Triangle,
                osc2: Wave::Sine,
                osc2_semi: 12.0,
                osc2_detune: 0.0,
                osc_mix: 0.3,
                cutoff: 4000.0,
                res: 0.0,
                env_amt: 0.0,
                amp: adsr(0.005, 1.0, 0.3, 0.4),
                gain: 0.5,
                ..base
            },
            _ => base,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SamplerParams {
    /// "builtin:<name>" or a file path.
    pub source: String,
    pub tune: f32, // semitones
    pub one_shot: bool,
    pub attack: f32,
    pub release: f32,
    pub reverse: bool,
}

impl SamplerParams {
    pub fn new(source: impl Into<String>) -> Self {
        SamplerParams { source: source.into(), tune: 0.0, one_shot: true, attack: 0.0, release: 0.05, reverse: false }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Instrument {
    Sampler(SamplerParams),
    Synth(SynthParams),
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Channel {
    pub id: u32,
    pub name: String,
    pub inst: Instrument,
    pub vol: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub track: usize,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub len: u32, // steps
    /// Notes keyed by channel id.
    pub notes: BTreeMap<u32, Vec<Note>>,
}

impl Pattern {
    pub fn new(name: impl Into<String>, len: u32) -> Self {
        Pattern { name: name.into(), len, notes: BTreeMap::new() }
    }
    pub fn bars(&self) -> u32 {
        self.len.div_ceil(BAR as u32).max(1)
    }
}

/// A pattern placed on the playlist, in bars. The pattern loops to fill `len`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub pattern: usize,
    pub row: u32,
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub kind: FxKind,
    pub on: bool,
    pub p: [f32; 6],
}

impl Effect {
    pub fn new(kind: FxKind) -> Self {
        let mut p = [0.0; 6];
        for (v, spec) in p.iter_mut().zip(kind.params()) {
            *v = spec.default;
        }
        Effect { kind, on: true, p }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct MixerTrack {
    pub name: String,
    pub vol: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub fx: Vec<Effect>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub bpm: f32,
    pub swing: f32,
    pub channels: Vec<Channel>,
    pub patterns: Vec<Pattern>,
    pub playlist: Vec<Clip>,
    pub mixer: Vec<MixerTrack>,
    pub next_id: u32,
}

impl Project {
    pub fn empty() -> Self {
        let mixer = (0..MIXER_TRACKS)
            .map(|i| MixerTrack {
                name: if i == 0 { "Master".into() } else { format!("Insert {i}") },
                vol: if i == 0 { 1.0 } else { 0.8 },
                pan: 0.0,
                mute: false,
                solo: false,
                fx: vec![],
            })
            .collect();
        Project {
            bpm: 124.0,
            swing: 0.0,
            channels: vec![],
            patterns: vec![Pattern::new("Pattern 1", 16)],
            playlist: vec![],
            mixer,
            next_id: 1,
        }
    }

    /// Makes loaded files safe to use: right number of mixer tracks, valid references.
    pub fn sanitize(&mut self) {
        let fresh = Project::empty();
        self.mixer.truncate(MIXER_TRACKS);
        while self.mixer.len() < MIXER_TRACKS {
            self.mixer.push(fresh.mixer[self.mixer.len()].clone());
        }
        for t in &mut self.mixer {
            t.fx.truncate(MAX_FX);
        }
        self.channels.truncate(MAX_CHANNELS);
        for c in &mut self.channels {
            c.track = c.track.min(MIXER_TRACKS - 1);
        }
        if self.patterns.is_empty() {
            self.patterns.push(Pattern::new("Pattern 1", 16));
        }
        let n = self.patterns.len();
        self.playlist.retain(|c| c.pattern < n && c.len > 0);
        self.next_id = self.next_id.max(self.channels.iter().map(|c| c.id + 1).max().unwrap_or(1));
        self.bpm = self.bpm.clamp(20.0, 999.0);
    }

    pub fn channel_index(&self, id: u32) -> Option<usize> {
        self.channels.iter().position(|c| c.id == id)
    }

    pub fn add_channel(&mut self, name: impl Into<String>, inst: Instrument, track: usize) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.channels.push(Channel { id, name: name.into(), inst, vol: 0.8, pan: 0.0, mute: false, solo: false, track });
        self.channels.len() - 1
    }

    pub fn remove_channel(&mut self, idx: usize) {
        let id = self.channels.remove(idx).id;
        for p in &mut self.patterns {
            p.notes.remove(&id);
        }
    }

    pub fn remove_pattern(&mut self, idx: usize) {
        if self.patterns.len() <= 1 {
            return;
        }
        self.patterns.remove(idx);
        self.playlist.retain(|c| c.pattern != idx);
        for c in &mut self.playlist {
            if c.pattern > idx {
                c.pattern -= 1;
            }
        }
    }

    /// Song length in steps (0 when the playlist is empty).
    pub fn song_len(&self) -> f64 {
        self.playlist.iter().map(|c| (c.start + c.len) as f64 * BAR).fold(0.0, f64::max)
    }

    fn put(&mut self, pat: usize, ch: usize, notes: &[(f64, f64, u8)], vel: f32) {
        let id = self.channels[ch].id;
        let list = self.patterns[pat].notes.entry(id).or_default();
        list.extend(notes.iter().map(|&(start, len, key)| Note { start, len, key, vel }));
    }

    /// The project a new session opens with: a short arranged house loop.
    pub fn demo() -> Self {
        let mut p = Project::empty();
        let names = ["Drums", "Bass", "Synths"];
        for (i, n) in names.iter().enumerate() {
            p.mixer[i + 1].name = n.to_string();
        }
        p.mixer[1].fx.push(Effect::new(FxKind::Compressor));
        p.mixer[2].fx.push(Effect::new(FxKind::Eq));
        p.mixer[3].fx.push(Effect::new(FxKind::Delay));
        p.mixer[3].fx.push(Effect::new(FxKind::Reverb));
        p.mixer[0].fx.push(Effect::new(FxKind::Limiter));

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel("Kick", sampler("Kick"), 1);
        let clap = p.add_channel("Clap", sampler("Clap"), 1);
        let hat = p.add_channel("Closed Hat", sampler("Closed Hat"), 1);
        let ohat = p.add_channel("Open Hat", sampler("Open Hat"), 1);
        let bass = p.add_channel("Bass", Instrument::Synth(SynthParams::preset("Bass")), 2);
        let pad = p.add_channel("Pad", Instrument::Synth(SynthParams::preset("Pad")), 3);
        let pluck = p.add_channel("Pluck", Instrument::Synth(SynthParams::preset("Pluck")), 3);
        p.channels[hat].vol = 0.5;
        p.channels[ohat].vol = 0.45;
        p.channels[pad].vol = 0.6;
        p.channels[pluck].vol = 0.55;

        p.patterns = vec![Pattern::new("Beat", 16), Pattern::new("Bassline", 64), Pattern::new("Chords", 64), Pattern::new("Arp", 64)];
        p.put(0, kick, &[(0.0, 1.0, 60), (4.0, 1.0, 60), (8.0, 1.0, 60), (12.0, 1.0, 60)], 0.9);
        p.put(0, clap, &[(4.0, 1.0, 60), (12.0, 1.0, 60)], 0.8);
        p.put(0, hat, &[(2.0, 1.0, 60), (6.0, 1.0, 60), (10.0, 1.0, 60)], 0.8);
        p.put(0, hat, &[(1.0, 1.0, 60), (3.0, 1.0, 60), (5.0, 1.0, 60), (7.0, 1.0, 60), (9.0, 1.0, 60), (11.0, 1.0, 60), (13.0, 1.0, 60), (15.0, 1.0, 60)], 0.4);
        p.put(0, ohat, &[(14.0, 1.0, 60)], 0.7);

        // Am - F - C - G, one bar each.
        let roots = [45u8, 41, 48, 43];
        let chords = [[57u8, 60, 64], [53, 57, 60], [55, 60, 64], [55, 59, 62]];
        for (bar, (&root, chord)) in roots.iter().zip(&chords).enumerate() {
            let b = bar as f64 * BAR;
            let bassline: Vec<_> = [2.0, 6.0, 10.0, 14.0].iter().map(|&s| (b + s, 1.5, root)).collect();
            p.put(1, bass, &bassline, 0.85);
            p.put(2, pad, &chord.map(|k| (b, 16.0, k)), 0.7);
            let arp: Vec<_> = (0..8).map(|i| (b + i as f64 * 2.0, 1.0, chord[[0, 1, 2, 1][i % 4]] + 12)).collect();
            p.put(3, pluck, &arp, 0.75);
        }

        let clip = |pattern, row, start, len| Clip { pattern, row, start, len };
        p.playlist = vec![clip(2, 2, 0, 16), clip(0, 0, 4, 12), clip(1, 1, 4, 12), clip(3, 3, 8, 8)];
        p
    }
}
