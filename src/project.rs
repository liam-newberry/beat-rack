use crate::fx::FxKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MIXER_TRACKS: usize = 25; // master + 24 inserts
pub const MAX_FX: usize = 8;
pub const MAX_CHANNELS: usize = 128;
/// Steps in a 4/4 bar (demo songs and defaults); playback uses `Project::bar()`.
pub const BAR: f64 = 16.0;
pub const PLAYLIST_ROWS: u32 = 64;
pub const TIME_SIGS: [(u32, u32); 8] = [
    (2, 4),
    (3, 4),
    (4, 4),
    (5, 4),
    (6, 8),
    (7, 8),
    (9, 8),
    (12, 8),
];

/// Times are in 16th-note steps.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub start: f64,
    pub len: f64,
    pub key: u8,
    pub vel: f32,
    /// Glide from the channel's previous note and cut it (808-style slide).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slide: bool,
    /// This note's own pan, -1..1, on top of the channel's.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub pan: f32,
    /// This note's own pitch offset in cents.
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub fine: f32,
}

impl Note {
    /// A plain note: no slide, centred, in tune.
    pub fn new(start: f64, len: f64, key: u8, vel: f32) -> Self {
        Note {
            start,
            len,
            key,
            vel,
            slide: false,
            pan: 0.0,
            fine: 0.0,
        }
    }
}

fn is_zero_f32(x: &f32) -> bool {
    *x == 0.0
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
    /// Morphs through built-in waveforms as the position moves.
    Wavetable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum LfoShape {
    #[default]
    Sine,
    Triangle,
    Square,
    Saw,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum LfoTarget {
    #[default]
    Off,
    Pitch,
    Cutoff,
    Volume,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[expect(
    clippy::enum_variant_names,
    reason = "the variant names are the saved file format"
)]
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
    // Added in v0.4; defaults keep older projects sounding the same.
    #[serde(default)]
    pub lfo_shape: LfoShape,
    #[serde(default)]
    pub lfo_target: LfoTarget,
    #[serde(default)]
    pub lfo_rate: f32, // Hz
    #[serde(default)]
    pub lfo_depth: f32, // semitones (pitch), octaves (cutoff) or 0..1 (volume)
    #[serde(default)]
    pub glide: f32, // seconds
    #[serde(default)]
    pub unison: u8, // 0 or 1 = off, up to 7 voices
    #[serde(default)]
    pub unison_detune: f32, // cents, total spread
    /// Phase modulation of oscillator 1 by a sine at oscillator 2's pitch; 0 = off.
    #[serde(default)]
    pub fm: f32,
    /// Where in the wavetable the wavetable oscillators read, 0..1.
    #[serde(default)]
    pub wt_pos: f32,
}

pub const SYNTH_PRESETS: [&str; 6] = ["Bass", "Lead", "Pad", "Pluck", "Keys", "Bell"];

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
            lfo_shape: LfoShape::Sine,
            lfo_target: LfoTarget::Off,
            lfo_rate: 5.0,
            lfo_depth: 0.0,
            glide: 0.0,
            unison: 1,
            unison_detune: 20.0,
            fm: 0.0,
            wt_pos: 0.0,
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
            // Sine plus a quiet sine an octave and a fifth up: a dark music-box bell.
            "Bell" => SynthParams {
                osc1: Wave::Sine,
                osc2: Wave::Sine,
                osc2_semi: 19.0,
                osc2_detune: 0.0,
                osc_mix: 0.22,
                cutoff: 8000.0,
                res: 0.0,
                env_amt: 0.0,
                amp: adsr(0.002, 1.1, 0.0, 0.6),
                gain: 0.55,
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
    /// Repeat the part between `loop_start` and `loop_end` (fractions of the sound) while a note
    /// is held. Needs one-shot and reverse off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looping: bool,
    #[serde(default)]
    pub loop_start: f32,
    /// 0 = the end of the sound.
    #[serde(default)]
    pub loop_end: f32,
    /// Low-pass cutoff in Hz; 0 = no filter.
    #[serde(default)]
    pub cutoff: f32,
    #[serde(default)]
    pub res: f32,
    /// Each note starts this many semitones off and slides to pitch over `pitch_decay` seconds.
    #[serde(default)]
    pub pitch_env: f32,
    #[serde(default)]
    pub pitch_decay: f32,
}

impl SamplerParams {
    pub fn new(source: impl Into<String>) -> Self {
        SamplerParams {
            source: source.into(),
            tune: 0.0,
            one_shot: true,
            attack: 0.0,
            release: 0.05,
            reverse: false,
            looping: false,
            loop_start: 0.0,
            loop_end: 0.0,
            cutoff: 0.0,
            res: 0.0,
            pitch_env: 0.0,
            pitch_decay: 0.05,
        }
    }

    /// Like `new`, but a built-in 808 comes tuned to play real pitches and gated by note length.
    pub fn for_source(source: &str) -> Self {
        let bass = source
            .strip_prefix("builtin:")
            .is_some_and(|n| crate::kits::is_bass(n.rsplit('/').next().unwrap_or(n)));
        if bass {
            SamplerParams {
                tune: crate::kits::BASS_TUNE,
                one_shot: false,
                release: 0.08,
                ..Self::new(source)
            }
        } else if source.starts_with(&format!("builtin:{}/", crate::kits::INSTRUMENTS))
            || source.to_ascii_lowercase().ends_with(".sfz")
        {
            Self::piano(source)
        } else {
            Self::new(source)
        }
    }

    /// A multi-sample instrument: held for the note's length, with a natural damper-like release.
    pub fn piano(source: &str) -> Self {
        SamplerParams {
            one_shot: false,
            release: 0.3,
            ..Self::new(source)
        }
    }
}

/// Chops one sample into slices: C4 plays slice 1, C#4 slice 2, and so on.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SlicerParams {
    pub source: String,
    /// Slice start positions, in frames of the source sample.
    pub slices: Vec<u32>,
    pub tune: f32,
}

pub const SLICE_ROOT: u8 = 60;
pub const MAX_SLICES: usize = 64;

/// An Audio Unit plugin, identified by its component codes, and the parameter values set on it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PluginParams {
    pub name: String,
    pub kind: u32,
    pub sub: u32,
    pub maker: u32,
    /// (parameter id, value) for every parameter changed from its default.
    #[serde(default)]
    pub params: Vec<(u32, f32)>,
    /// The plugin's full saved state (presets picked in its own window), base64 plist bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() {
                B64[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for b in s.bytes().filter(|&b| b != b'=') {
        acc = acc << 6 | B64.iter().position(|&x| x == b)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

impl PluginParams {
    pub fn new(name: &str, p: crate::au::Plugin) -> Self {
        PluginParams {
            name: name.to_string(),
            kind: p.kind,
            sub: p.sub,
            maker: p.maker,
            params: vec![],
            state: None,
        }
    }

    pub fn id(&self) -> crate::au::Plugin {
        crate::au::Plugin {
            kind: self.kind,
            sub: self.sub,
            maker: self.maker,
        }
    }

    /// Opens the plugin with the saved parameter values applied. Call off the audio thread.
    /// Opens an instance for `slot`: saved state first, then the slider values on top.
    pub fn open(
        &self,
        sr: f32,
        max_frames: u32,
        slot: crate::au::Slot,
    ) -> Result<crate::au::Au, String> {
        let mut au = crate::au::Au::new(self.id(), sr, max_frames)?;
        if let Some(bytes) = self.state.as_deref().and_then(b64_decode) {
            au.set_state(&bytes);
        }
        for &(id, v) in &self.params {
            au.set_param(id, v);
        }
        au.tag(slot);
        Ok(au)
    }

    pub fn set(&mut self, id: u32, v: f32) {
        match self.params.iter_mut().find(|p| p.0 == id) {
            Some(p) => p.1 = v,
            None => self.params.push((id, v)),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Instrument {
    Sampler(SamplerParams),
    Synth(SynthParams),
    Slicer(SlicerParams),
    Plugin(PluginParams),
}

impl Instrument {
    /// The Audio Unit, for a plugin instrument.
    pub fn plugin(&self) -> Option<&PluginParams> {
        match self {
            Instrument::Plugin(p) => Some(p),
            _ => None,
        }
    }

    pub fn plugin_mut(&mut self) -> Option<&mut PluginParams> {
        match self {
            Instrument::Plugin(p) => Some(p),
            _ => None,
        }
    }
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
    /// MIDI channel (1–16) the channel's notes are also sent out on; 0 = none.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub midi_out: u8,
}

fn is_zero_u8(x: &u8) -> bool {
    *x == 0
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
        Pattern {
            name: name.into(),
            len,
            notes: BTreeMap::new(),
        }
    }
    /// Bars this pattern spans with `bar` steps per bar.
    pub fn bars(&self, bar: f64) -> u32 {
        self.len.div_ceil(bar as u32).max(1)
    }
}

/// Something a playlist clip can control over time. Values are stored normalized to 0..1.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum AutoTarget {
    ChannelVol(u32),
    ChannelPan(u32),
    Cutoff(u32),
    Resonance(u32),
    TrackVol(usize),
    TrackPan(usize),
    Fx {
        track: usize,
        slot: usize,
        param: usize,
        kind: FxKind,
    },
    /// A plugin instrument's parameter; its range is copied in so the audio thread needs no lookup.
    /// `sub` is the plugin's component code, so a clip ignores a different plugin in that place.
    Plugin {
        ch: u32,
        sub: u32,
        param: u32,
        min: f32,
        max: f32,
    },
    /// A plugin effect's parameter.
    PluginFx {
        track: usize,
        slot: usize,
        sub: u32,
        param: u32,
        min: f32,
        max: f32,
    },
    /// The song tempo (BPM) while the clip plays; the toolbar tempo applies outside tempo clips.
    Tempo,
}

pub fn plugin_on(p: &Project, ch: u32) -> Option<&PluginParams> {
    p.channels[p.channel_index(ch)?].inst.plugin()
}

pub fn plugin_fx(p: &Project, track: usize, slot: usize) -> Option<&PluginParams> {
    p.mixer
        .get(track)
        .and_then(|t| t.fx.get(slot))
        .and_then(|e| e.plugin.as_ref())
}

impl AutoTarget {
    /// (min, max, logarithmic)
    fn range(&self) -> (f32, f32, bool) {
        match *self {
            AutoTarget::ChannelVol(_) | AutoTarget::TrackVol(_) => (0.0, 1.25, false),
            AutoTarget::ChannelPan(_) | AutoTarget::TrackPan(_) => (-1.0, 1.0, false),
            AutoTarget::Cutoff(_) => (20.0, 20000.0, true),
            AutoTarget::Resonance(_) => (0.0, 1.0, false),
            AutoTarget::Fx { kind, param, .. } => kind
                .params()
                .get(param)
                .map_or((0.0, 1.0, false), |s| (s.min, s.max, s.log)),
            AutoTarget::Plugin { min, max, .. } | AutoTarget::PluginFx { min, max, .. } => {
                (min, max.max(min + 1e-6), false)
            }
            AutoTarget::Tempo => (40.0, 300.0, false),
        }
    }

    pub fn denorm(&self, v: f32) -> f32 {
        let (lo, hi, log) = self.range();
        let v = v.clamp(0.0, 1.0);
        if log {
            lo * (hi / lo).powf(v)
        } else {
            lo + (hi - lo) * v
        }
    }

    pub fn norm(&self, x: f32) -> f32 {
        let (lo, hi, log) = self.range();
        let v = if log {
            (x.max(lo) / lo).ln() / (hi / lo).ln()
        } else {
            (x - lo) / (hi - lo)
        };
        v.clamp(0.0, 1.0)
    }

    /// A hashable name for the control.
    pub fn key(&self) -> String {
        format!("{self:?}")
    }

    /// The control's current (un-automated) value.
    pub fn current(&self, p: &Project) -> Option<f32> {
        let ch = |id: u32| p.channel_index(id).map(|i| &p.channels[i]);
        let synth = |id: u32| match ch(id).map(|c| &c.inst) {
            Some(Instrument::Synth(s)) => Some(*s),
            _ => None,
        };
        match *self {
            AutoTarget::ChannelVol(id) => ch(id).map(|c| c.vol),
            AutoTarget::ChannelPan(id) => ch(id).map(|c| c.pan),
            AutoTarget::Cutoff(id) => synth(id).map(|s| s.cutoff),
            AutoTarget::Resonance(id) => synth(id).map(|s| s.res),
            AutoTarget::TrackVol(t) => p.mixer.get(t).map(|t| t.vol),
            AutoTarget::TrackPan(t) => p.mixer.get(t).map(|t| t.pan),
            AutoTarget::Fx {
                track,
                slot,
                param,
                kind,
            } => p
                .mixer
                .get(track)
                .and_then(|t| t.fx.get(slot))
                .filter(|e| e.kind == kind)
                .and_then(|e| e.p.get(param).copied()),
            // Only values moved off their default are stored; the app asks the running plugin otherwise.
            AutoTarget::Plugin { ch, param, .. } => plugin_on(p, ch)?
                .params
                .iter()
                .find(|x| x.0 == param)
                .map(|x| x.1),
            AutoTarget::PluginFx {
                track, slot, param, ..
            } => plugin_fx(p, track, slot)?
                .params
                .iter()
                .find(|x| x.0 == param)
                .map(|x| x.1),
            AutoTarget::Tempo => Some(p.bpm),
        }
    }

    /// Sets the control to a real (not normalized) value.
    pub fn set(&self, p: &mut Project, v: f32) {
        match *self {
            AutoTarget::ChannelVol(id) => {
                if let Some(i) = p.channel_index(id) {
                    p.channels[i].vol = v;
                }
            }
            AutoTarget::ChannelPan(id) => {
                if let Some(i) = p.channel_index(id) {
                    p.channels[i].pan = v;
                }
            }
            AutoTarget::Cutoff(id) | AutoTarget::Resonance(id) => {
                if let Some(Instrument::Synth(s)) =
                    p.channel_index(id).map(|i| &mut p.channels[i].inst)
                {
                    if matches!(self, AutoTarget::Cutoff(_)) {
                        s.cutoff = v
                    } else {
                        s.res = v
                    }
                }
            }
            AutoTarget::TrackVol(t) => {
                if let Some(m) = p.mixer.get_mut(t) {
                    m.vol = v;
                }
            }
            AutoTarget::TrackPan(t) => {
                if let Some(m) = p.mixer.get_mut(t) {
                    m.pan = v;
                }
            }
            AutoTarget::Fx {
                track,
                slot,
                param,
                kind,
            } => {
                if let Some(x) = p
                    .mixer
                    .get_mut(track)
                    .and_then(|t| t.fx.get_mut(slot))
                    .filter(|e| e.kind == kind)
                    .and_then(|e| e.p.get_mut(param))
                {
                    *x = v;
                }
            }
            AutoTarget::Plugin { ch, param, .. } => {
                if let Some(pp) = p
                    .channel_index(ch)
                    .and_then(|i| p.channels[i].inst.plugin_mut())
                {
                    pp.set(param, v);
                }
            }
            AutoTarget::PluginFx {
                track, slot, param, ..
            } => {
                if let Some(pp) = p
                    .mixer
                    .get_mut(track)
                    .and_then(|t| t.fx.get_mut(slot))
                    .and_then(|e| e.plugin.as_mut())
                {
                    pp.set(param, v);
                }
            }
            AutoTarget::Tempo => p.bpm = v,
        }
    }

    pub fn name(&self, p: &Project) -> String {
        let ch = |id: u32| {
            p.channel_index(id)
                .map_or("?".to_string(), |i| p.channels[i].name.clone())
        };
        let tr = |t: usize| {
            if t == 0 {
                "Master".to_string()
            } else {
                p.mixer.get(t).map_or("?".into(), |m| m.name.clone())
            }
        };
        match *self {
            AutoTarget::ChannelVol(id) => format!("{} volume", ch(id)),
            AutoTarget::ChannelPan(id) => format!("{} pan", ch(id)),
            AutoTarget::Cutoff(id) => format!("{} cutoff", ch(id)),
            AutoTarget::Resonance(id) => format!("{} resonance", ch(id)),
            AutoTarget::TrackVol(t) => format!("{} fader", tr(t)),
            AutoTarget::TrackPan(t) => format!("{} pan", tr(t)),
            AutoTarget::Fx {
                track, param, kind, ..
            } => {
                format!(
                    "{} {} {}",
                    tr(track),
                    kind.name(),
                    kind.params().get(param).map_or("?", |s| s.name)
                )
            }
            AutoTarget::Plugin { ch: c, param, .. } => format!(
                "{} {}",
                ch(c),
                plugin_on(p, c).map_or("?".into(), |pp| param_name(pp, param))
            ),
            AutoTarget::PluginFx {
                track, slot, param, ..
            } => {
                let pp = plugin_fx(p, track, slot);
                format!(
                    "{} {} {}",
                    tr(track),
                    pp.map_or("?", |pp| pp.name.rsplit(": ").next().unwrap_or(&pp.name)),
                    pp.map_or("?".into(), |pp| param_name(pp, param))
                )
            }
            AutoTarget::Tempo => "Tempo".into(),
        }
    }
}

fn param_name(pp: &PluginParams, id: u32) -> String {
    crate::au::params_of(pp.id())
        .iter()
        .find(|x| x.id == id)
        .map_or_else(|| format!("param {id}"), |x| x.name.clone())
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Automation {
    pub target: AutoTarget,
    /// (steps from clip start, normalized value), sorted by position.
    pub points: Vec<(f64, f32)>,
    /// Bend of the segment after each point, -1..1 (0 = straight; positive starts slowly).
    /// May be shorter than `points`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<f32>,
}

impl Automation {
    pub fn value_at(&self, x: f64) -> f32 {
        let pts = &self.points;
        match pts.iter().position(|p| p.0 > x) {
            None => pts.last().map_or(0.5, |p| p.1),
            Some(0) => pts[0].1,
            Some(i) => {
                let (a, b) = (pts[i - 1], pts[i]);
                let t = ((x - a.0) / (b.0 - a.0).max(1e-9)) as f32;
                a.1 + (b.1 - a.1) * bend(t, self.curve(i - 1))
            }
        }
    }

    pub fn curve(&self, seg: usize) -> f32 {
        self.curves.get(seg).copied().unwrap_or(0.0)
    }

    pub fn set_curve(&mut self, seg: usize, c: f32) {
        self.curves.resize(self.curves.len().max(seg + 1), 0.0);
        self.curves[seg] = c.clamp(-1.0, 1.0);
    }

    /// Inserts a point at index `k`; the segment it splits keeps its bend on the left half.
    pub fn insert(&mut self, k: usize, point: (f64, f32)) {
        self.points.insert(k, point);
        if k < self.curves.len() {
            self.curves.insert(k, 0.0);
        }
    }

    pub fn remove(&mut self, k: usize) {
        self.points.remove(k);
        if k < self.curves.len() {
            self.curves.remove(k);
        }
    }

    /// Records a control held at `v` at `x` steps into the clip, replacing what was there since
    /// the previous write at `since`.
    pub fn write(&mut self, since: f64, x: f64, v: f32) {
        for k in (0..self.points.len()).rev() {
            if self.points[k].0 > since && self.points[k].0 <= x {
                self.remove(k);
            }
        }
        let k = self.points.partition_point(|p| p.0 <= x);
        // A held value needs only the ends of its flat stretch.
        if k >= 2 && self.points[k - 1].1 == v && self.points[k - 2].1 == v {
            self.points[k - 1].0 = x;
        } else {
            self.insert(k, (x, v));
        }
    }
}

/// Bends 0..1 progress along a segment.
fn bend(t: f32, c: f32) -> f32 {
    if c > 0.0 {
        t.powf(1.0 + 4.0 * c)
    } else if c < 0.0 {
        1.0 - (1.0 - t).powf(1.0 - 4.0 * c)
    } else {
        t
    }
}

/// How an audio clip follows the project tempo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Stretch {
    /// Plays at its recorded speed.
    #[default]
    Off,
    /// Speeds up or slows down with the tempo, pitch following (like a turntable).
    Tape,
    /// Follows the tempo and keeps its pitch.
    KeepPitch,
}

/// Marks a sample cache key as a fitted (stretched, pitched or warped) version of the source before it.
pub const STRETCH_TAG: &str = "\u{1}stretch:";
/// Marks a sample cache key as the source before it, reversed.
pub const REVERSE_TAG: &str = "\u{2}reverse";

pub const MAX_PITCH: f32 = 24.0; // semitones either way
/// How far a warp segment may slow down or speed up.
const WARP_SPEEDS: (f64, f64) = (0.1, 10.0);

/// Maps time through warp anchors (output, input), both ascending: straight lines between them, then
/// `tail` input per output after the last one (or from the start when there are none).
pub fn warp_at(anchors: &[(f64, f64)], tail: f64, t: f64) -> f64 {
    match anchors.iter().position(|a| a.0 > t) {
        Some(0) => anchors[0].1,
        Some(k) => {
            let (a, b) = (anchors[k - 1], anchors[k]);
            a.1 + (t - a.0) * (b.1 - a.1) / (b.0 - a.0)
        }
        None => {
            let (o, i) = anchors.last().copied().unwrap_or_default();
            i + (t - o) * tail
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct AudioClip {
    pub source: String,
    pub gain: f32,
    pub track: usize,
    #[serde(default)]
    pub fade_in: f32, // seconds
    #[serde(default)]
    pub fade_out: f32,
    #[serde(default)]
    pub stretch: Stretch,
    /// The tempo the audio was recorded at; 0 = unknown.
    #[serde(default)]
    pub source_bpm: f32,
    /// Loop-recording group: takes recorded over the same section share it (0 = not a take).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub take: u32,
    /// Silenced, e.g. a take that wasn't picked for the comp.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// Pitch shift in semitones; the clip's timing doesn't change.
    #[serde(default)]
    pub pitch: f32,
    /// Warp markers, ascending: (seconds into the source, steps after the audio's start where that
    /// moment plays). Used when `stretch` is KeepPitch.
    #[serde(default)]
    pub warp: Vec<(f64, f64)>,
    /// Played backwards. Warp markers then refer to the reversed audio.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Pitch shifting keeps the formants (the voice's character) where they were.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub formant: bool,
}

/// How time runs under an audio clip: the seconds at which each step after its audio starts plays.
pub struct Tempo {
    /// The tempo past the end of `map`; the whole clip's tempo when no tempo clip touches it.
    pub bpm: f32,
    /// (step, seconds) where the tempo changes, from (0, 0); empty for a steady tempo.
    map: Vec<(f64, f64)>,
}

impl Tempo {
    pub fn steady(bpm: f32) -> Self {
        Tempo { bpm, map: vec![] }
    }

    pub fn secs(&self, step: f64) -> f64 {
        warp_at(&self.map, 15.0 / self.bpm as f64, step)
    }
}

impl AudioClip {
    /// Playback speed at tempo `bpm` (1 when not following the tempo), outside warped parts.
    pub fn speed(&self, bpm: f32) -> f64 {
        if self.follows() {
            (bpm / self.source_bpm) as f64
        } else {
            1.0
        }
    }

    fn follows(&self) -> bool {
        self.stretch != Stretch::Off && self.source_bpm > 0.0
    }

    /// The time map as (seconds after the audio starts, seconds into the source): the warp markers,
    /// then every tempo change a tempo-following clip runs through. Empty when one speed covers it
    /// all. The start stays put unless the first marker is dragged onto it, which trims what comes
    /// before that marker.
    pub fn anchors(&self, tempo: &Tempo) -> Vec<(f64, f64)> {
        let warped = self.stretch == Stretch::KeepPitch && !self.warp.is_empty();
        let changing = self.follows() && !tempo.map.is_empty();
        if !warped && !changing {
            return vec![];
        }
        let mut out = vec![];
        // Source seconds and step of the last moment pinned so far.
        let mut pinned = (0.0, 0.0);
        if !warped || self.warp[0].1 > 0.0 {
            out.push((0.0, 0.0));
        }
        if warped {
            for &(src, step) in &self.warp {
                let mut t = tempo.secs(step);
                if let Some(&(t0, s0)) = out.last() {
                    t = t
                        .max(t0 + (src - s0) / WARP_SPEEDS.1)
                        .min(t0 + (src - s0) / WARP_SPEEDS.0);
                }
                out.push((t, src));
                pinned = (src, step);
            }
        }
        if changing {
            for &(step, secs) in tempo.map.iter().filter(|m| m.0 > pinned.1) {
                out.push((
                    secs,
                    pinned.0 + (step - pinned.1) * 15.0 / self.source_bpm as f64,
                ));
            }
        }
        out
    }

    /// Pins the audio that plays (and is drawn) `step` steps after the audio's start to that step,
    /// then turns Stretch on. Returns the new marker's index.
    pub fn add_warp(&mut self, step: f64, tempo: &Tempo) -> Option<usize> {
        // Read before switching modes: switching can change the clip's speed.
        let src = warp_at(
            &self.anchors(tempo),
            self.speed(tempo.bpm),
            tempo.secs(step),
        );
        let k = self.warp.partition_point(|m| m.1 < step);
        let after_prev = src > k.checked_sub(1).map_or(0.0, |j| self.warp[j].0);
        let before_next = self.warp.get(k).is_none_or(|n| n.0 > src && n.1 > step);
        if !(step > 0.0 && after_prev && before_next) {
            return None;
        }
        self.stretch = Stretch::KeepPitch;
        self.warp.insert(k, (src, step));
        Some(k)
    }

    /// Moves marker `k` to `step`, keeping it between its neighbours and within the speed limits.
    pub fn move_warp(&mut self, k: usize, step: f64, tempo: &Tempo) {
        // shortcut: the limits use one tempo; `anchors` clamps again under changing tempo.
        let per_sec = tempo.bpm as f64 / 15.0;
        let src = self.warp[k].0;
        let (ps, pt) = k.checked_sub(1).map_or((0.0, 0.0), |j| self.warp[j]);
        let mut lo = pt + (src - ps) * per_sec / WARP_SPEEDS.1;
        let mut hi = pt + (src - ps) * per_sec / WARP_SPEEDS.0;
        if let Some(&(ns, nt)) = self.warp.get(k + 1) {
            lo = lo.max(nt - (ns - src) * per_sec / WARP_SPEEDS.0);
            hi = hi.min(nt - (ns - src) * per_sec / WARP_SPEEDS.1);
        }
        self.warp[k].1 = if k == 0 && step <= 0.0 {
            0.0
        } else {
            step.max(lo).min(hi)
        };
    }

    /// The sample-cache key of the audio the clip works on: the source, or it reversed.
    pub fn content(&self) -> String {
        if self.reverse {
            format!("{}{REVERSE_TAG}", self.source)
        } else {
            self.source.clone()
        }
    }

    /// Drops a marker on every hit (source seconds), either where it already plays or, with
    /// `quantize`, moved to the nearest 1/16. Replaces the markers there were. `steps` is how far
    /// after the audio's start the clip reaches. Returns how many were placed.
    pub fn mark_hits(&mut self, hits: &[f64], tempo: &Tempo, steps: f64, quantize: bool) -> usize {
        let (anchors, speed) = (self.anchors(tempo), self.speed(tempo.bpm));
        // The step each source moment plays on now, found by halving.
        let step_of = |src: f64| {
            let (mut lo, mut hi) = (0.0, steps);
            for _ in 0..40 {
                let mid = (lo + hi) / 2.0;
                if warp_at(&anchors, speed, tempo.secs(mid)) < src {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            hi
        };
        let mut warp: Vec<(f64, f64)> = vec![];
        for &src in hits.iter().filter(|&&s| s > 0.0) {
            let mut step = step_of(src);
            if step >= steps - 1e-6 {
                break;
            }
            if quantize {
                step = step.round();
            }
            // Markers must keep climbing, within the speeds stretching can do.
            let (ps, pt) = warp.last().copied().unwrap_or((0.0, 0.0));
            let rate = (src - ps) / (tempo.secs(step) - tempo.secs(pt));
            if step > pt && (WARP_SPEEDS.0..=WARP_SPEEDS.1).contains(&rate) {
                warp.push((src, step));
            }
        }
        self.stretch = Stretch::KeepPitch;
        self.warp = warp;
        self.warp.len()
    }

    /// The sample-cache key to play: the source itself, or "<source><tag>[v]<rate>:<tail>[:<out>,<in>]*",
    /// meaning: time-stretch along the anchors (then `tail` input per output), play `rate` times
    /// faster. With `v` (tape through tempo changes) the anchors resample the audio instead.
    /// A leading `f` keeps formants where they were through the pitch shift.
    pub fn play_source(&self, tempo: &Tempo) -> String {
        let speed = self.speed(tempo.bpm);
        let anchors = self.anchors(tempo);
        let varispeed = self.stretch == Stretch::Tape && !anchors.is_empty();
        // Tape moves pitch with speed; stretching makes up whatever timing the rate change doesn't.
        let rate = 2f64.powf(self.pitch as f64 / 12.0)
            * if self.stretch == Stretch::Tape && !varispeed {
                speed
            } else {
                1.0
            };
        let tail = if varispeed { speed } else { speed / rate };
        if anchors.is_empty() && (rate - 1.0).abs() < 1e-4 && (tail - 1.0).abs() < 1e-4 {
            return self.content();
        }
        let scale = if varispeed { 1.0 } else { rate };
        let anchors: String = anchors
            .iter()
            .map(|&(t, s)| format!(":{:.7},{s:.7}", t * scale))
            .collect();
        let v = if varispeed {
            "v"
        } else if self.formant && self.pitch != 0.0 {
            "f"
        } else {
            ""
        };
        // The formant pass needs to know how much of the rate is pitch.
        let f = if v == "f" {
            format!("{:.6}:", 2f64.powf(self.pitch as f64 / 12.0))
        } else {
            String::new()
        };
        format!(
            "{}{STRETCH_TAG}{v}{f}{rate:.6}:{tail:.6}{anchors}",
            self.content()
        )
    }

    /// An instant stand-in while the real fit is still changing: tape speed, no pitch shift or warp.
    pub fn preview(&self) -> AudioClip {
        let stretch = if self.stretch == Stretch::Off {
            Stretch::Off
        } else {
            Stretch::Tape
        };
        AudioClip {
            stretch,
            pitch: 0.0,
            warp: vec![],
            formant: false,
            ..self.clone()
        }
    }
}

/// A playlist clip, in bars. Plays a pattern (looping to fill `len`), unless it carries automation or audio.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub pattern: usize,
    pub row: u32,
    pub start: f64,
    pub len: f64,
    /// Bars into the pattern / audio / automation where this clip begins (set by splitting).
    #[serde(default, skip_serializing_if = "is_zero_bars")]
    pub offset: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<Automation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioClip>,
}

impl Clip {
    pub fn pattern(pattern: usize, row: u32, start: impl Into<f64>, len: impl Into<f64>) -> Self {
        Clip {
            pattern,
            row,
            start: start.into(),
            len: len.into(),
            offset: 0.0,
            auto: None,
            audio: None,
        }
    }
    pub fn is_pattern(&self) -> bool {
        self.auto.is_none() && self.audio.is_none()
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub kind: FxKind,
    pub on: bool,
    pub p: [f32; 6],
    /// For FxKind::Plugin: the Audio Unit and its parameter values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginParams>,
}

impl Effect {
    pub fn new(kind: FxKind) -> Self {
        let mut p = [0.0; 6];
        for (v, spec) in p.iter_mut().zip(kind.params()) {
            *v = spec.default;
        }
        Effect {
            kind,
            on: true,
            p,
            plugin: None,
        }
    }

    pub fn plugin(p: PluginParams) -> Self {
        Effect {
            plugin: Some(p),
            ..Effect::new(FxKind::Plugin)
        }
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
    /// Output: 0 = master, or a higher-numbered insert.
    #[serde(default)]
    pub route: usize,
    /// Post-fader sends to higher-numbered inserts: (track, amount).
    #[serde(default)]
    pub sends: Vec<(usize, f32)>,
}

fn is_zero_bars(x: &f64) -> bool {
    *x == 0.0
}

fn is_zero(x: &u32) -> bool {
    *x == 0
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct PlaylistRow {
    pub name: String,
    pub mute: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solo: bool,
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
    #[serde(default)]
    pub rows: Vec<PlaylistRow>,
    /// MIDI learn: controller CC number → control.
    #[serde(default)]
    pub midi_map: Vec<(u8, AutoTarget)>,
    /// Time signature (beats, beat unit 4 or 8) from the start of the song, and of every pattern.
    #[serde(default = "four_four", skip_serializing_if = "is_four_four")]
    pub time_sig: (u32, u32),
    /// Later time-signature changes: (bar they start at, counted from 0, signature), ascending.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sigs: Vec<(u32, (u32, u32))>,
    /// Named song sections: (bar, name), ascending.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<(f64, String)>,
}

fn valid_sig(t: (u32, u32)) -> (u32, u32) {
    (t.0.clamp(1, 16), if t.1 == 8 { 8 } else { 4 })
}

/// Steps per beat of a signature.
pub fn beat_steps(t: (u32, u32)) -> f64 {
    if t.1 == 8 { 2.0 } else { 4.0 }
}

/// Steps per bar of a signature.
pub fn bar_steps(t: (u32, u32)) -> f64 {
    t.0.clamp(1, 16) as f64 * beat_steps(t)
}

fn four_four() -> (u32, u32) {
    (4, 4)
}

fn is_four_four(t: &(u32, u32)) -> bool {
    *t == (4, 4)
}

impl Project {
    /// Comping: clip `i` plays, and the other takes of its group that overlap it in time go silent.
    pub fn pick_take(&mut self, i: usize) {
        let Some((take, s, e)) = self
            .playlist
            .get(i)
            .and_then(|c| Some((c.audio.as_ref()?.take, c.start, c.start + c.len)))
        else {
            return;
        };
        for (j, c) in self.playlist.iter_mut().enumerate() {
            let overlaps = c.start < e && s < c.start + c.len;
            if let Some(a) = c
                .audio
                .as_mut()
                .filter(|a| take != 0 && a.take == take && overlaps)
            {
                a.muted = j != i;
            }
        }
    }

    /// Fades between audio clips `i` and `j` over the time they overlap. False when neither runs
    /// into the other.
    // shortcut: straight-line fades, so unrelated material dips a little mid-fade; add an equal-power curve if that is heard.
    pub fn crossfade(&mut self, i: usize, j: usize) -> bool {
        let (Some(a), Some(b)) = (self.playlist.get(i), self.playlist.get(j)) else {
            return false;
        };
        let (i, j, a, b) = if a.start <= b.start {
            (i, j, a, b)
        } else {
            (j, i, b, a)
        };
        if a.audio.is_none()
            || b.audio.is_none()
            || !(b.start > a.start
                && b.start < a.start + a.len
                && b.start + b.len > a.start + a.len)
        {
            return false;
        }
        let secs = self.secs_between(self.at(b.start), self.at(a.start + a.len)) as f32;
        if let Some(x) = &mut self.playlist[i].audio {
            x.fade_out = secs;
        }
        if let Some(x) = &mut self.playlist[j].audio {
            x.fade_in = secs;
        }
        true
    }

    pub fn empty() -> Self {
        let mixer = (0..MIXER_TRACKS)
            .map(|i| MixerTrack {
                name: if i == 0 {
                    "Master".into()
                } else {
                    format!("Insert {i}")
                },
                vol: if i == 0 { 1.0 } else { 0.8 },
                pan: 0.0,
                mute: false,
                solo: false,
                fx: vec![],
                route: 0,
                sends: vec![],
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
            rows: vec![PlaylistRow::default(); PLAYLIST_ROWS as usize],
            midi_map: vec![],
            time_sig: four_four(),
            sigs: vec![],
            markers: vec![],
        }
    }

    /// Steps (16ths) in a bar of the opening time signature (also what patterns count in).
    pub fn bar(&self) -> f64 {
        bar_steps(self.time_sig)
    }

    /// Steps per beat in the opening time signature: a quarter note, or an eighth in x/8 time.
    pub fn beat(&self) -> f64 {
        beat_steps(self.time_sig)
    }

    /// The time signature of song bar `bar`.
    pub fn sig_at(&self, bar: u32) -> (u32, u32) {
        self.sigs
            .iter()
            .take_while(|c| c.0 <= bar)
            .last()
            .map_or(self.time_sig, |c| c.1)
    }

    /// Sets (or with None removes) the time-signature change at `bar`; bar 0 sets the opening one.
    pub fn set_sig(&mut self, bar: u32, sig: Option<(u32, u32)>) {
        if bar == 0 {
            self.time_sig = sig.unwrap_or(self.time_sig);
            return;
        }
        self.sigs.retain(|c| c.0 != bar);
        if let Some(sig) = sig {
            self.sigs
                .insert(self.sigs.partition_point(|c| c.0 < bar), (bar, sig));
        }
    }

    /// The song step at bar position `bar` (fractions are part-way through that bar). Real-time safe.
    pub fn at(&self, bar: f64) -> f64 {
        let (mut from, mut step, mut len) = (0.0, 0.0, self.bar());
        for &(change, sig) in &self.sigs {
            if bar <= change as f64 {
                break;
            }
            step += (change as f64 - from) * len;
            (from, len) = (change as f64, bar_steps(sig));
        }
        step + (bar - from) * len
    }

    /// The bar position of song step `step` (the inverse of `at`). Real-time safe.
    pub fn bar_at(&self, step: f64) -> f64 {
        let (mut from, mut at, mut len) = (0.0, 0.0, self.bar());
        for &(change, sig) in &self.sigs {
            let next = at + (change as f64 - from) * len;
            if step <= next {
                break;
            }
            (from, at, len) = (change as f64, next, bar_steps(sig));
        }
        from + (step - at) / len
    }

    /// A clip's first and last song steps.
    pub fn span(&self, c: &Clip) -> (f64, f64) {
        (self.at(c.start), self.at(c.start + c.len))
    }

    /// The song step where a clip's content starts: before the clip itself when it was split.
    pub fn origin(&self, c: &Clip) -> f64 {
        self.at(c.start - c.offset)
    }

    /// Whether row `row` is silenced for notes and audio: muted, or another row is soloed.
    pub fn row_silent(&self, row: u32) -> bool {
        let r = self.rows.get(row as usize);
        r.is_some_and(|r| r.mute)
            || (!r.is_some_and(|r| r.solo) && self.rows.iter().any(|r| r.solo))
    }

    /// Makes loaded files safe to use: right number of mixer tracks, valid references.
    pub fn sanitize(&mut self) {
        let fresh = Project::empty();
        self.mixer.truncate(MIXER_TRACKS);
        while self.mixer.len() < MIXER_TRACKS {
            self.mixer.push(fresh.mixer[self.mixer.len()].clone());
        }
        for (i, t) in self.mixer.iter_mut().enumerate() {
            t.fx.truncate(MAX_FX);
            for e in &mut t.fx {
                // Out of range, a feedback amount can make a delay or reverb blow up.
                for (x, spec) in e.p.iter_mut().zip(e.kind.params()) {
                    *x = x.clamp(spec.min, spec.max);
                }
            }
            if t.route != 0 && t.route <= i {
                t.route = 0; // routing only flows to higher-numbered inserts
            }
            t.route = t.route.min(MIXER_TRACKS - 1);
            t.sends.retain(|&(d, _)| d > i && d < MIXER_TRACKS);
        }
        self.rows
            .resize(PLAYLIST_ROWS as usize, PlaylistRow::default());
        self.channels.truncate(MAX_CHANNELS);
        for c in &mut self.channels {
            c.track = c.track.min(MIXER_TRACKS - 1);
            c.midi_out = c.midi_out.min(16);
        }
        if self.patterns.is_empty() {
            self.patterns.push(Pattern::new("Pattern 1", 16));
        }
        let n = self.patterns.len();
        self.playlist.retain(|c| {
            c.len > 0.0
                && c.len.is_finite()
                && c.start >= 0.0
                && c.start.is_finite()
                && (!c.is_pattern() || c.pattern < n)
        });
        for c in &mut self.playlist {
            if !(c.offset >= 0.0 && c.offset.is_finite()) {
                c.offset = 0.0;
            }
            if let Some(a) = &mut c.audio {
                a.track = a.track.min(MIXER_TRACKS - 1);
                a.pitch = if a.pitch.is_finite() {
                    a.pitch.clamp(-MAX_PITCH, MAX_PITCH)
                } else {
                    0.0
                };
                // Warp markers must climb in both the audio and the timeline.
                let mut last = (0.0, -1.0);
                a.warp.retain(|&(src, step)| {
                    let ok = src > last.0 && step >= 0.0 && step > last.1;
                    if ok {
                        last = (src, step);
                    }
                    ok
                });
            }
            if let Some(a) = &mut c.auto {
                if !a.points.is_sorted_by(|x, y| x.0 <= y.0) {
                    a.points.sort_by(|x, y| x.0.total_cmp(&y.0));
                    a.curves.clear();
                }
                a.curves.truncate(a.points.len());
                a.curves.iter_mut().for_each(|c| {
                    *c = if c.is_finite() {
                        c.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                });
            }
        }
        self.next_id = self
            .next_id
            .max(self.channels.iter().map(|c| c.id + 1).max().unwrap_or(1));
        self.bpm = self.bpm.clamp(20.0, 999.0);
        self.time_sig = valid_sig(self.time_sig);
        self.sigs.retain(|c| c.0 > 0);
        self.sigs.sort_by_key(|c| c.0);
        self.sigs.dedup_by_key(|c| c.0);
        self.sigs.iter_mut().for_each(|c| c.1 = valid_sig(c.1));
        self.markers.retain(|m| m.0 >= 0.0 && m.0.is_finite());
        self.markers.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    /// Every plugin in the project, with where it runs.
    pub fn plugins(&self) -> impl Iterator<Item = (crate::au::Slot, &PluginParams)> {
        let channels = self
            .channels
            .iter()
            .filter_map(|c| Some((crate::au::Slot::Chan(c.id), c.inst.plugin()?)));
        let effects = self.mixer.iter().enumerate().flat_map(|(t, m)| {
            m.fx.iter()
                .enumerate()
                .filter_map(move |(i, e)| e.plugin.as_ref().map(|p| (crate::au::Slot::Fx(t, i), p)))
        });
        channels.chain(effects)
    }

    pub fn channel_index(&self, id: u32) -> Option<usize> {
        self.channels.iter().position(|c| c.id == id)
    }

    pub fn add_channel(
        &mut self,
        name: impl Into<String>,
        inst: Instrument,
        track: usize,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.channels.push(Channel {
            id,
            name: name.into(),
            inst,
            vol: 0.8,
            pan: 0.0,
            mute: false,
            solo: false,
            track,
            midi_out: 0,
        });
        self.channels.len() - 1
    }

    pub fn remove_channel(&mut self, idx: usize) {
        let id = self.channels.remove(idx).id;
        for p in &mut self.patterns {
            p.notes.remove(&id);
        }
        self.playlist.retain(|c| {
            !matches!(c.auto.as_ref().map(|a| a.target),
                Some(AutoTarget::ChannelVol(i) | AutoTarget::ChannelPan(i) | AutoTarget::Cutoff(i) | AutoTarget::Resonance(i) | AutoTarget::Plugin { ch: i, .. }) if i == id)
        });
    }

    pub fn remove_pattern(&mut self, idx: usize) {
        if self.patterns.len() <= 1 {
            return;
        }
        self.patterns.remove(idx);
        self.playlist
            .retain(|c| !(c.is_pattern() && c.pattern == idx));
        for c in &mut self.playlist {
            if c.is_pattern() && c.pattern > idx {
                c.pattern -= 1;
            }
        }
    }

    /// Song tempo at step `pos`: the first unmuted tempo clip under it, else `bpm`. Real-time safe.
    pub fn bpm_at(&self, pos: f64) -> f32 {
        for c in &self.playlist {
            let Some(a) = c.auto.as_ref().filter(|a| a.target == AutoTarget::Tempo) else {
                continue;
            };
            let (cs, ce) = self.span(c);
            if pos >= cs && pos < ce && !self.rows.get(c.row as usize).is_some_and(|r| r.mute) {
                return a.target.denorm(a.value_at(pos - self.origin(c)));
            }
        }
        self.bpm.max(1.0)
    }

    fn has_tempo_clips(&self) -> bool {
        self.playlist.iter().any(|c| {
            c.auto
                .as_ref()
                .is_some_and(|a| a.target == AutoTarget::Tempo)
        })
    }

    /// Seconds from song step `a` to `b` (0 if `b <= a`), following tempo clips.
    pub fn secs_between(&self, a: f64, b: f64) -> f64 {
        if !self.has_tempo_clips() {
            return (b - a).max(0.0) * 15.0 / self.bpm.max(1.0) as f64;
        }
        // shortcut: one step at a time at the step's mid tempo; exact for steady tempo, close for ramps.
        let (mut x, mut secs) = (a, 0.0);
        while x < b {
            let n = (x.floor() + 1.0).min(b);
            secs += (n - x) * 15.0 / self.bpm_at((x + n) / 2.0) as f64;
            x = n;
        }
        secs
    }

    /// The song step `secs` seconds after step `a`, following tempo clips.
    pub fn step_after(&self, a: f64, secs: f64) -> f64 {
        if !self.has_tempo_clips() || !secs.is_finite() {
            return a + secs * self.bpm.max(1.0) as f64 / 15.0;
        }
        let (mut x, mut left) = (a, secs);
        loop {
            let n = x.floor() + 1.0;
            let per = 15.0 / self.bpm_at((x + n) / 2.0) as f64; // seconds per step here
            if left <= (n - x) * per {
                return x + left / per;
            }
            left -= (n - x) * per;
            x = n;
        }
    }

    /// The tempo an audio clip's content runs at, from where its audio starts to the clip's end.
    pub fn clip_tempo(&self, c: &Clip) -> Tempo {
        if !self.has_tempo_clips() {
            return Tempo::steady(self.bpm.max(1.0));
        }
        let (origin, end) = (self.origin(c), self.span(c).1);
        let (mut map, mut x, mut secs, mut bpm) = (vec![(0.0, 0.0)], origin, 0.0, 0.0);
        while x < end - 1e-9 {
            let next = (x.floor() + 1.0).min(end);
            let here = self.bpm_at((x + next) / 2.0);
            if here != bpm && x > origin {
                map.push((x - origin, secs));
            }
            bpm = here;
            secs += (next - x) * 15.0 / here as f64;
            x = next;
        }
        map.push((end - origin, secs));
        Tempo {
            bpm: if bpm > 0.0 { bpm } else { self.bpm.max(1.0) },
            map,
        }
    }

    /// Song length in steps (0 when the playlist is empty).
    pub fn song_len(&self) -> f64 {
        self.playlist
            .iter()
            .map(|c| self.span(c).1)
            .fold(0.0, f64::max)
    }

    fn put_v(
        &mut self,
        pat: usize,
        ch: usize,
        notes: impl IntoIterator<Item = (f64, f64, u8, f32)>,
    ) {
        let id = self.channels[ch].id;
        let list = self.patterns[pat].notes.entry(id).or_default();
        list.extend(
            notes
                .into_iter()
                .map(|(start, len, key, vel)| Note::new(start, len, key, vel)),
        );
    }

    fn put(&mut self, pat: usize, ch: usize, notes: &[(f64, f64, u8)], vel: f32) {
        let id = self.channels[ch].id;
        let list = self.patterns[pat].notes.entry(id).or_default();
        list.extend(
            notes
                .iter()
                .map(|&(start, len, key)| Note::new(start, len, key, vel)),
        );
    }

    /// The project a new session opens with: a short arranged house loop.
    pub fn demo() -> Self {
        let mut p = Project::empty();
        let names = ["Drums", "Bass", "Synths", "Kick"];
        for (i, n) in names.iter().enumerate() {
            p.mixer[i + 1].name = n.to_string();
        }
        // Kick gets its own track so bass and synths can duck to it (sidechain from track 4).
        let mut pump = Effect::new(FxKind::Compressor);
        pump.p = [-30.0, 8.0, 1.0, 160.0, 2.0, 4.0];
        p.mixer[1].fx.push(Effect::new(FxKind::Compressor));
        p.mixer[2].fx.push(Effect::new(FxKind::Eq));
        p.mixer[2].fx.push(pump.clone());
        p.mixer[3].fx.push(pump);
        p.mixer[3].fx.push(Effect::new(FxKind::Delay));
        p.mixer[3].fx.push(Effect::new(FxKind::Reverb));
        p.mixer[0].fx.push(Effect::new(FxKind::Limiter));
        p.mixer[1].vol = 1.1;
        p.mixer[2].vol = 1.0;
        p.mixer[3].vol = 1.0;
        p.mixer[4].vol = 1.2;

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel(
            "Kick",
            sampler("TR-808 (Fischer)/Kick (tone 7.5, decay 5)"),
            4,
        );
        let clap = p.add_channel("Clap", sampler("TR-808 (Fischer)/Clap"), 1);
        let hat = p.add_channel("Closed Hat", sampler("TR-808 (Fischer)/Closed Hat"), 1);
        let ohat = p.add_channel(
            "Open Hat",
            sampler("TR-808 (Fischer)/Open Hat (decay 5)"),
            1,
        );
        let bass = p.add_channel("Bass", Instrument::Synth(SynthParams::preset("Bass")), 2);
        let pad = p.add_channel("Pad", Instrument::Synth(SynthParams::preset("Pad")), 3);
        let pluck = p.add_channel("Pluck", Instrument::Synth(SynthParams::preset("Pluck")), 3);
        p.channels[hat].vol = 0.5;
        p.channels[ohat].vol = 0.45;
        p.channels[pad].vol = 1.0;
        p.channels[pluck].vol = 0.55;

        p.patterns = vec![
            Pattern::new("Beat", 16),
            Pattern::new("Bassline", 64),
            Pattern::new("Chords", 64),
            Pattern::new("Arp", 64),
        ];
        p.put(
            0,
            kick,
            &[
                (0.0, 1.0, 60),
                (4.0, 1.0, 60),
                (8.0, 1.0, 60),
                (12.0, 1.0, 60),
            ],
            0.9,
        );
        p.put(0, clap, &[(4.0, 1.0, 60), (12.0, 1.0, 60)], 0.8);
        p.put(
            0,
            hat,
            &[(2.0, 1.0, 60), (6.0, 1.0, 60), (10.0, 1.0, 60)],
            0.8,
        );
        p.put(
            0,
            hat,
            &[
                (1.0, 1.0, 60),
                (3.0, 1.0, 60),
                (5.0, 1.0, 60),
                (7.0, 1.0, 60),
                (9.0, 1.0, 60),
                (11.0, 1.0, 60),
                (13.0, 1.0, 60),
                (15.0, 1.0, 60),
            ],
            0.4,
        );
        p.put(0, ohat, &[(14.0, 1.0, 60)], 0.7);

        // Am - F - C - G, one bar each.
        let roots = [45u8, 41, 48, 43];
        let chords = [[57u8, 60, 64], [53, 57, 60], [55, 60, 64], [55, 59, 62]];
        for (bar, (&root, chord)) in roots.iter().zip(&chords).enumerate() {
            let b = bar as f64 * BAR;
            let bassline: Vec<_> = [2.0, 6.0, 10.0, 14.0]
                .iter()
                .map(|&s| (b + s, 1.5, root))
                .collect();
            p.put(1, bass, &bassline, 0.85);
            p.put(2, pad, &chord.map(|k| (b, 16.0, k)), 0.7);
            let arp: Vec<_> = (0..8)
                .map(|i| (b + i as f64 * 2.0, 1.0, chord[[0, 1, 2, 1][i % 4]] + 12))
                .collect();
            p.put(3, pluck, &arp, 0.75);
        }

        p.playlist = vec![
            Clip::pattern(2, 2, 0, 16),
            Clip::pattern(0, 0, 4, 12),
            Clip::pattern(1, 1, 4, 12),
            Clip::pattern(3, 3, 8, 8),
        ];
        // Open the pad's filter over the 4-bar intro.
        let target = AutoTarget::Cutoff(p.channels[pad].id);
        let sweep = Automation {
            target,
            points: vec![(0.0, target.norm(600.0)), (4.0 * BAR, target.norm(2500.0))],
            curves: vec![],
        };
        p.playlist.push(Clip {
            auto: Some(sweep),
            ..Clip::pattern(0, 4, 0, 4)
        });
        p
    }

    /// A 140 BPM half-time trap beat in C minor: 808s, hat rolls, bells, an intro filter sweep.
    pub fn trap() -> Self {
        let mut p = Project::empty();
        p.bpm = 140.0;
        for (i, n) in ["Drums", "808", "Melody", "Kick"].iter().enumerate() {
            p.mixer[i + 1].name = n.to_string();
        }
        let fx = |kind, vals: &[f32]| {
            let mut e = Effect::new(kind);
            e.p[..vals.len()].copy_from_slice(vals);
            e
        };
        p.mixer[1]
            .fx
            .push(fx(FxKind::Compressor, &[-14.0, 3.0, 3.0, 80.0, 2.0, 0.0]));
        // 808: grit, a little low end, and a duck under the kick so they don't fight.
        p.mixer[2]
            .fx
            .push(fx(FxKind::Distortion, &[10.0, 0.35, -3.0]));
        p.mixer[2].fx.push(fx(FxKind::Eq, &[3.0, -2.0, 400.0, 0.0]));
        p.mixer[2]
            .fx
            .push(fx(FxKind::Compressor, &[-24.0, 4.0, 1.0, 90.0, 1.0, 4.0]));
        // Melody: filter (swept open in the intro), ping-pong delay, big reverb.
        p.mixer[3].fx.push(fx(FxKind::Filter, &[0.0, 20000.0, 0.1]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Delay, &[3.0, 0.35, 0.22, 1.0]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Reverb, &[0.85, 0.4, 1.0, 0.3]));
        p.mixer[0].fx.push(fx(FxKind::Limiter, &[-0.3, 60.0]));
        p.mixer[1].vol = 0.6;
        p.mixer[2].vol = 0.42;
        p.mixer[4].vol = 0.6;

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel("Kick", sampler("Sonic Pi Drums/Heavy Kick"), 4);
        // The built-in 808 settles at 55 Hz; +27 st tuning makes note numbers play their real pitch.
        let e808 = p.add_channel(
            "808",
            Instrument::Sampler(SamplerParams {
                tune: 27.0,
                one_shot: false,
                release: 0.08,
                ..SamplerParams::new("builtin:Trap Hard/808 Long")
            }),
            2,
        );
        let clap = p.add_channel("Clap", sampler("TR-808 (Fischer)/Clap"), 1);
        let snare = p.add_channel("Snare", sampler("Sonic Pi Drums/Snare Hard"), 1);
        let hat = p.add_channel("Closed Hat", sampler("TR-808 (Fischer)/Closed Hat"), 1);
        let ohat = p.add_channel(
            "Open Hat",
            sampler("TR-808 (Fischer)/Open Hat (decay 2.5)"),
            1,
        );
        let bell = p.add_channel("Bell", Instrument::Synth(SynthParams::preset("Bell")), 3);
        let pad = p.add_channel("Pad", Instrument::Synth(SynthParams::preset("Pad")), 3);
        p.channels[e808].vol = 0.9;
        p.channels[snare].vol = 0.55;
        p.channels[hat].vol = 0.45;
        p.channels[ohat].vol = 0.35;
        p.channels[pad].vol = 0.4;
        p.channels[bell].pan = 0.1;

        p.patterns = vec![
            Pattern::new("Drums", 32),
            Pattern::new("808", 64),
            Pattern::new("Bells", 64),
            Pattern::new("Pad", 64),
            Pattern::new("Intro Hats", 32),
        ];

        // Drums, 2 bars. Half-time: clap + snare on beat 3.
        p.put(
            0,
            kick,
            &[
                (0.0, 1.0, 60),
                (11.0, 1.0, 60),
                (16.0, 1.0, 60),
                (19.0, 1.0, 60),
                (27.0, 1.0, 60),
            ],
            0.95,
        );
        p.put(0, clap, &[(8.0, 1.0, 60), (24.0, 1.0, 60)], 0.9);
        p.put(0, snare, &[(8.0, 1.0, 60), (24.0, 1.0, 60)], 0.8);
        p.put(0, ohat, &[(10.0, 1.0, 60), (26.0, 1.0, 60)], 0.7);
        let mut hats: Vec<(f64, f64, u8, f32)> = vec![];
        for s in (0..32).step_by(2) {
            let s = s as f64;
            let rolled = (12.0..16.0).contains(&s) || (28.0..32.0).contains(&s);
            if !rolled && s != 10.0 && s != 26.0 {
                hats.push((s, 1.0, 60, if s % 4.0 == 0.0 { 0.85 } else { 0.6 }));
            }
        }
        hats.extend([(21.0, 1.0, 60, 0.5), (23.0, 1.0, 60, 0.55)]); // 16th pickups
        hats.extend((0..6).map(|i| (12.0 + i as f64 * 2.0 / 3.0, 0.5, 60, 0.45 + i as f32 * 0.07))); // 16th-triplet roll
        hats.extend((0..8).map(|i| (28.0 + i as f64 * 0.5, 0.5, 60, 0.4 + i as f32 * 0.07))); // 32nd roll into the turnaround
        p.put_v(0, hat, hats);

        // Cm - Ab - Eb - Bb, one bar each.
        let roots = [36u8, 32, 39, 34];
        let pads = [[48u8, 51, 55], [44, 48, 51], [51, 55, 58], [46, 50, 53]];
        let bells: [[u8; 9]; 4] = [
            [79, 75, 72, 79, 80, 79, 75, 74, 75],
            [84, 80, 75, 84, 82, 80, 75, 79, 80],
            [82, 79, 75, 82, 84, 82, 79, 77, 79],
            [86, 82, 77, 86, 87, 86, 82, 77, 74],
        ];
        let rhythm = [0.0, 2.0, 4.0, 6.0, 7.0, 8.0, 10.0, 12.0, 14.0];
        for bar in 0..4 {
            let b = bar as f64 * BAR;
            let r = roots[bar];
            p.put_v(
                1,
                e808,
                [
                    (0.0, 2.5, r, 1.0),
                    (3.0, 2.5, r, 0.9),
                    (6.0, 3.5, r, 0.95),
                    (10.0, 1.0, r, 0.85),
                    (11.0, 2.5, r, 0.9),
                    (14.0, 2.0, r + 12, 0.85),
                ]
                .map(|(s, l, k, v)| (b + s, l, k, v)),
            );
            p.put_v(
                2,
                bell,
                rhythm
                    .iter()
                    .zip(bells[bar])
                    .map(|(&s, k)| (b + s, 1.5, k, if s % 4.0 == 0.0 { 0.85 } else { 0.62 })),
            );
            p.put(3, pad, &pads[bar].map(|k| (b, 16.0, k)), 0.5);
        }
        p.put_v(
            4,
            hat,
            (0..16).map(|i| (i as f64 * 2.0, 1.0, 60, if i % 2 == 0 { 0.6 } else { 0.42 })),
        );

        // Intro 4 · drop 8 · break 4 · drop 8 · outro 2.
        let c = Clip::pattern;
        p.playlist = vec![
            c(2, 2, 0, 24),
            c(3, 3, 0, 24),
            c(2, 2, 24, 2),
            c(0, 0, 4, 8),
            c(1, 1, 4, 8),
            c(4, 0, 12, 4),
            c(0, 0, 16, 8),
            c(1, 1, 16, 8),
        ];
        let target = AutoTarget::Fx {
            track: 3,
            slot: 0,
            param: 1,
            kind: FxKind::Filter,
        };
        let sweep = Automation {
            target,
            points: vec![(0.0, target.norm(300.0)), (4.0 * BAR, target.norm(20000.0))],
            curves: vec![],
        };
        p.playlist.push(Clip {
            auto: Some(sweep),
            ..c(0, 4, 0, 4)
        });
        p
    }

    /// A Bay Area "mob music" slap in the Mike Sherm style: 96 BPM, F harmonic minor, menacing
    /// piano riff, swung slap drums, bouncing 808s ducked under the kick, whistle lead on the hook.
    pub fn sherm() -> Self {
        let mut p = Project::empty();
        p.bpm = 96.0;
        p.swing = 0.22; // pushes the off-beat 16ths for the Bay bounce
        for (i, n) in ["Drums", "808", "Piano", "Kick", "Whistle", "Pad"]
            .iter()
            .enumerate()
        {
            p.mixer[i + 1].name = n.to_string();
        }
        let fx = |kind, vals: &[f32]| {
            let mut e = Effect::new(kind);
            e.p[..vals.len()].copy_from_slice(vals);
            e
        };
        p.mixer[1]
            .fx
            .push(fx(FxKind::Compressor, &[-16.0, 4.0, 2.0, 70.0, 3.0, 0.0]));
        p.mixer[2]
            .fx
            .push(fx(FxKind::Distortion, &[8.0, 0.3, -2.0]));
        p.mixer[2].fx.push(fx(FxKind::Eq, &[2.5, -3.0, 350.0, 0.0]));
        p.mixer[2]
            .fx
            .push(fx(FxKind::Compressor, &[-26.0, 5.0, 1.0, 80.0, 1.0, 4.0]));
        // Piano: filter (swept open in the intro), a touch of presence, short room.
        p.mixer[3]
            .fx
            .push(fx(FxKind::Filter, &[0.0, 20000.0, 0.15]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Eq, &[-2.0, 0.0, 1000.0, 2.5]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Reverb, &[0.55, 0.5, 0.8, 0.16]));
        p.mixer[4].fx.push(fx(FxKind::Eq, &[2.0, -2.5, 300.0, 1.5]));
        p.mixer[5]
            .fx
            .push(fx(FxKind::Delay, &[3.0, 0.42, 0.3, 1.0]));
        p.mixer[5]
            .fx
            .push(fx(FxKind::Reverb, &[0.85, 0.35, 1.0, 0.35]));
        p.mixer[6].fx.push(fx(FxKind::Filter, &[0.0, 1800.0, 0.05]));
        p.mixer[6]
            .fx
            .push(fx(FxKind::Reverb, &[0.9, 0.5, 1.0, 0.4]));
        p.mixer[0].fx.push(fx(FxKind::Limiter, &[-0.3, 70.0]));
        p.mixer[1].vol = 0.55;
        p.mixer[2].vol = 0.6;
        p.mixer[3].vol = 1.0;
        p.mixer[4].vol = 0.6;
        p.mixer[5].vol = 0.7;
        p.mixer[6].vol = 0.7;

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel("Kick", sampler("Sonic Pi Drums/Kick Klub"), 4);
        let e808 = p.add_channel(
            "808",
            Instrument::Sampler(SamplerParams {
                tune: 27.0,
                one_shot: false,
                release: 0.07,
                ..SamplerParams::new("builtin:Bay Slap/808")
            }),
            2,
        );
        let clap = p.add_channel("Clap", sampler("TR-808 (Fischer)/Clap"), 1);
        let snare = p.add_channel("Snare", sampler("Sonic Pi Drums/Snare Hard"), 1);
        let rim = p.add_channel("Snap", sampler("Sonic Pi Electronic/Perc Snap2"), 1);
        let hat = p.add_channel("Closed Hat", sampler("Sonic Pi Drums/Cymbal Closed"), 1);
        let ohat = p.add_channel(
            "Open Hat",
            sampler("TR-808 (Fischer)/Open Hat (decay 2.5)"),
            1,
        );
        let adsr = |a, d, s, r| Adsr { a, d, s, r };
        // Recorded upright: accents (velocity above 80/127) hit the loud layer, the rest the soft one.
        let piano = p.add_channel(
            "Piano",
            Instrument::Sampler(SamplerParams::piano("builtin:Instruments/Upright Piano")),
            3,
        );
        let whistle = p.add_channel(
            "Whistle",
            Instrument::Synth(SynthParams {
                osc1: Wave::Sine,
                osc2: Wave::Sine,
                osc2_semi: 12.0,
                osc2_detune: 3.0,
                osc_mix: 0.1,
                cutoff: 9000.0,
                res: 0.0,
                env_amt: 0.0,
                amp: adsr(0.03, 0.2, 0.85, 0.35),
                gain: 0.38,
                ..SynthParams::preset("Lead")
            }),
            5,
        );
        let pad = p.add_channel("Strings", Instrument::Synth(SynthParams::preset("Pad")), 6);
        p.channels[e808].vol = 0.95;
        p.channels[snare].vol = 0.45;
        p.channels[rim].vol = 0.55;
        p.channels[hat].vol = 0.42;
        p.channels[ohat].vol = 0.32;
        p.channels[hat].pan = 0.15;
        p.channels[rim].pan = -0.2;
        p.channels[piano].vol = 0.95;

        p.patterns = vec![
            Pattern::new("Slap", 32),
            Pattern::new("808", 64),
            Pattern::new("Piano", 64),
            Pattern::new("Whistle", 64),
            Pattern::new("Strings", 64),
            Pattern::new("Intro Hats", 16),
        ];

        // Drums, 2 bars at full time: claps on 2 and 4, a bouncing kick, snaps as pickups.
        let kicks: [(f64, f32); 9] = [
            (0.0, 1.0),
            (3.0, 0.85),
            (6.0, 0.9),
            (10.0, 0.95),
            (16.0, 1.0),
            (19.0, 0.85),
            (23.0, 0.9),
            (26.0, 0.95),
            (30.0, 0.8),
        ];
        p.put_v(0, kick, kicks.map(|(s, v)| (s, 1.0, 60, v)));
        p.put(
            0,
            clap,
            &[
                (4.0, 1.0, 60),
                (12.0, 1.0, 60),
                (20.0, 1.0, 60),
                (28.0, 1.0, 60),
            ],
            0.95,
        );
        p.put(
            0,
            snare,
            &[
                (4.0, 1.0, 60),
                (12.0, 1.0, 60),
                (20.0, 1.0, 60),
                (28.0, 1.0, 60),
            ],
            0.7,
        );
        p.put_v(
            0,
            rim,
            [
                (7.0, 1.0, 60, 0.5),
                (15.0, 1.0, 60, 0.7),
                (27.0, 1.0, 60, 0.45),
                (31.0, 1.0, 60, 0.75),
            ],
        );
        let mut hats: Vec<(f64, f64, u8, f32)> = (0..16)
            .map(|i| (i as f64 * 2.0, 1.0, 60, if i % 2 == 0 { 0.8 } else { 0.55 }))
            .filter(|h| h.0 != 14.0 && h.0 != 30.0)
            .collect();
        hats.extend([5.0, 13.0, 21.0, 25.0, 29.0].map(|s| (s, 1.0, 60, 0.38)));
        p.put_v(0, hat, hats);
        p.put(0, ohat, &[(14.0, 1.0, 60), (30.0, 1.0, 60)], 0.6);
        p.put_v(
            5,
            hat,
            (0..8).map(|i| (i as f64 * 2.0, 1.0, 60, if i % 2 == 0 { 0.6 } else { 0.4 })),
        );
        p.put(5, rim, &[(15.0, 1.0, 60)], 0.5);

        // F harmonic minor: Fm - Db - Bbm - C (the C major's E natural is where the menace lives).
        let roots = [29u8, 37, 34, 36];
        let lows = [53u8, 49, 46, 48];
        let riffs: [[(f64, u8); 10]; 4] = [
            [
                (0.0, 77),
                (2.0, 72),
                (3.0, 68),
                (4.0, 72),
                (6.0, 77),
                (8.0, 77),
                (10.0, 80),
                (11.0, 79),
                (12.0, 77),
                (14.0, 72),
            ],
            [
                (0.0, 77),
                (2.0, 73),
                (3.0, 68),
                (4.0, 73),
                (6.0, 77),
                (8.0, 80),
                (10.0, 77),
                (11.0, 76),
                (12.0, 73),
                (14.0, 72),
            ],
            [
                (0.0, 77),
                (2.0, 73),
                (3.0, 70),
                (4.0, 73),
                (6.0, 77),
                (8.0, 82),
                (10.0, 80),
                (11.0, 79),
                (12.0, 77),
                (14.0, 73),
            ],
            [
                (0.0, 76),
                (2.0, 72),
                (3.0, 67),
                (4.0, 72),
                (6.0, 76),
                (8.0, 79),
                (10.0, 76),
                (11.0, 77),
                (12.0, 76),
                (14.0, 72),
            ],
        ];
        // An octave under the piano riff so the two don't mask each other.
        let strings = [[53u8, 56, 60], [53, 56, 61], [53, 58, 61], [52, 55, 60]];
        let whistles: [&[(f64, f64, u8)]; 4] = [
            &[
                (8.0, 2.0, 84),
                (10.0, 1.0, 85),
                (11.0, 1.0, 84),
                (12.0, 4.0, 80),
            ],
            &[(8.0, 3.0, 89), (12.0, 2.0, 88), (14.0, 2.0, 84)],
            &[
                (8.0, 2.0, 85),
                (10.0, 1.0, 84),
                (11.0, 1.0, 82),
                (12.0, 4.0, 80),
            ],
            &[
                (8.0, 2.0, 79),
                (10.0, 1.0, 80),
                (11.0, 1.0, 82),
                (12.0, 4.0, 84),
            ],
        ];
        for bar in 0..4 {
            let b = bar as f64 * BAR;
            let r = roots[bar];
            p.put_v(
                1,
                e808,
                [
                    (0.0, 2.5, r, 1.0),
                    (3.0, 3.0, r, 0.9),
                    (6.0, 1.0, r, 0.85),
                    (7.0, 2.5, r, 0.9),
                    (10.0, 4.0, r, 0.95),
                    (14.0, 2.0, r + 12, 0.85),
                ]
                .map(|(s, l, k, v)| (b + s, l, k, v)),
            );
            p.put_v(
                2,
                piano,
                riffs[bar].iter().map(|&(s, k)| {
                    (
                        b + s,
                        0.9,
                        k,
                        if s == 0.0 || s == 8.0 {
                            0.9
                        } else if s == 6.0 {
                            0.8
                        } else {
                            0.62
                        },
                    )
                }),
            );
            p.put_v(
                2,
                piano,
                [(b, 8.0, lows[bar], 0.55), (b + 8.0, 8.0, lows[bar], 0.45)],
            );
            p.put_v(
                3,
                whistle,
                whistles[bar].iter().map(|&(s, l, k)| (b + s, l, k, 0.8)),
            );
            p.put(4, pad, &strings[bar].map(|k| (b, 16.0, k)), 0.45);
        }
        // Loosen the piano off the grid (~6 ms at 96 BPM) so it plays like hands, not a sequencer.
        if let Some(keys) = p.patterns[2].notes.get_mut(&p.channels[piano].id) {
            let all: Vec<usize> = (0..keys.len()).collect();
            humanize(keys, &all, 0.04, 0.06, 96);
        }

        // Intro 4 · hook 8 · verse 8 · hook 8 · outro 2.
        let c = Clip::pattern;
        p.playlist = vec![
            c(2, 2, 0, 30),
            c(4, 4, 0, 30),
            c(0, 0, 4, 24),
            c(1, 1, 4, 24),
            c(3, 3, 4, 8),
            c(3, 3, 20, 8),
            c(5, 0, 2, 2),
            c(5, 0, 28, 2),
        ];
        let target = AutoTarget::Fx {
            track: 3,
            slot: 0,
            param: 1,
            kind: FxKind::Filter,
        };
        let sweep = Automation {
            target,
            points: vec![
                (0.0, target.norm(900.0)),
                (3.0 * BAR, target.norm(4000.0)),
                (4.0 * BAR, target.norm(20000.0)),
            ],
            curves: vec![],
        };
        p.playlist.push(Clip {
            auto: Some(sweep),
            ..c(0, 5, 0, 4)
        });
        p
    }
}

// ---- note tools (piano roll) ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArpPattern {
    Up,
    Down,
    UpDown,
    Random,
}

/// Groups the chosen notes into chords: notes that start together. Returns indices, low key first.
fn chords(notes: &[Note], sel: &[usize]) -> Vec<Vec<usize>> {
    let mut idx: Vec<usize> = sel.iter().copied().filter(|&i| i < notes.len()).collect();
    idx.sort_by(|&a, &b| {
        notes[a]
            .start
            .total_cmp(&notes[b].start)
            .then(notes[a].key.cmp(&notes[b].key))
    });
    let mut out: Vec<Vec<usize>> = vec![];
    for i in idx {
        match out.last_mut() {
            Some(c) if (notes[c[0]].start - notes[i].start).abs() < 1e-6 => c.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

struct Rng(u32);

impl Rng {
    /// Uniform in [-1, 1).
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Rolls each chord: every next note starts `amount` steps later (low to high, or high to low
/// when `down`), keeping the chord's end where it was.
pub fn strum(notes: &mut [Note], sel: &[usize], amount: f64, down: bool) {
    for mut chord in chords(notes, sel) {
        if down {
            chord.reverse();
        }
        for (k, &i) in chord.iter().enumerate() {
            let shift = k as f64 * amount;
            let n = &mut notes[i];
            n.start += shift;
            n.len = (n.len - shift).max(0.05);
        }
    }
}

/// Nudges start times and velocities by random amounts up to `timing` steps and `velocity`.
pub fn humanize(notes: &mut [Note], sel: &[usize], timing: f64, velocity: f32, seed: u32) {
    let mut r = Rng(seed | 1);
    let count = notes.len();
    for &i in sel.iter().filter(|&&i| i < count) {
        let n = &mut notes[i];
        n.start = (n.start + r.next() as f64 * timing).max(0.0);
        n.vel = (n.vel + r.next() * velocity).clamp(0.05, 1.0);
    }
}

/// Replaces each chosen chord with an arpeggio of its notes, one every `rate` steps, for as long
/// as the chord lasted. Returns the new note list and the indices of the arpeggio notes.
pub fn arpeggiate(
    notes: &[Note],
    sel: &[usize],
    rate: f64,
    pattern: ArpPattern,
    seed: u32,
) -> (Vec<Note>, Vec<usize>) {
    let groups = chords(notes, sel);
    let chosen: std::collections::HashSet<usize> = groups.iter().flatten().copied().collect();
    let mut out: Vec<Note> = notes
        .iter()
        .enumerate()
        .filter(|(i, _)| !chosen.contains(i))
        .map(|(_, n)| *n)
        .collect();
    let first = out.len();
    let mut r = Rng(seed | 1);
    for chord in groups {
        let keys: Vec<u8> = chord.iter().map(|&i| notes[i].key).collect();
        let seq: Vec<u8> = match pattern {
            ArpPattern::Up | ArpPattern::Random => keys.clone(),
            ArpPattern::Down => keys.iter().rev().copied().collect(),
            // Bounce without repeating the top and bottom notes.
            ArpPattern::UpDown => keys
                .iter()
                .copied()
                .chain(
                    keys.iter()
                        .rev()
                        .skip(1)
                        .take(keys.len().saturating_sub(2))
                        .copied(),
                )
                .collect(),
        };
        let start = notes[chord[0]].start;
        let len = chord.iter().map(|&i| notes[i].len).fold(0.0, f64::max);
        let vel = chord.iter().map(|&i| notes[i].vel).sum::<f32>() / chord.len() as f32;
        let steps = ((len / rate).round() as usize).max(1);
        for k in 0..steps {
            let key = if pattern == ArpPattern::Random {
                seq[((r.next() + 1.0) / 2.0 * seq.len() as f32) as usize % seq.len()]
            } else {
                seq[k % seq.len()]
            };
            out.push(Note::new(start + k as f64 * rate, rate * 0.9, key, vel));
        }
    }
    let new = (first..out.len()).collect();
    (out, new)
}

#[cfg(test)]
mod note_tool_tests {
    use super::*;

    #[test]
    fn crossfades_and_hit_markers() {
        let mut p = Project::empty();
        p.bpm = 120.0;
        let audio = |start: f64| Clip {
            audio: Some(AudioClip {
                source: "x".into(),
                ..Default::default()
            }),
            ..Clip::pattern(0, 0, start, 2.0)
        };
        p.playlist = vec![audio(1.5), audio(0.0)];
        assert!(p.crossfade(0, 1));
        // They share half a bar: 1 s at 120 BPM.
        assert_eq!(
            (
                p.playlist[1].audio.as_ref().unwrap().fade_out,
                p.playlist[0].audio.as_ref().unwrap().fade_in
            ),
            (1.0, 1.0)
        );
        p.playlist = vec![audio(0.0), audio(4.0)];
        assert!(!p.crossfade(0, 1), "no overlap");
        let mut a = AudioClip {
            source: "x".into(),
            ..Default::default()
        };
        let t = Tempo::steady(120.0);
        // Hits slightly off the grid: marking keeps them, quantizing moves each to a 1/16.
        assert_eq!(a.mark_hits(&[0.0, 0.52, 0.99], &t, 16.0, false), 2);
        assert!(
            (a.warp[0].1 - 4.16).abs() < 1e-6 && (a.warp[1].1 - 7.92).abs() < 1e-6,
            "{:?}",
            a.warp
        );
        assert_eq!(a.mark_hits(&[0.52, 0.99, 9.0], &t, 16.0, true), 2);
        assert_eq!(a.warp, [(0.52, 4.0), (0.99, 8.0)]);
        a.reverse = true;
        assert!(
            a.play_source(&t)
                .starts_with(&format!("x{REVERSE_TAG}{STRETCH_TAG}"))
        );
    }

    #[test]
    fn automation_curves_and_records() {
        let mut a = Automation {
            target: AutoTarget::TrackVol(0),
            points: vec![(0.0, 0.0), (8.0, 1.0)],
            curves: vec![],
        };
        assert_eq!(a.value_at(4.0), 0.5);
        a.set_curve(0, 0.5);
        assert!(
            (a.value_at(4.0) - 0.125).abs() < 1e-6,
            "starts slowly: {}",
            a.value_at(4.0)
        );
        a.set_curve(0, -0.5);
        assert!((a.value_at(4.0) - 0.875).abs() < 1e-6);
        // Inserting keeps the bend with the left half.
        a.insert(1, (4.0, 0.2));
        assert_eq!((a.curve(0), a.curve(1)), (-0.5, 0.0));
        // Recording replaces what it passes over and keeps held values to two points.
        let mut r = Automation {
            target: AutoTarget::TrackVol(0),
            points: vec![(0.0, 0.1), (3.0, 0.9), (5.0, 0.9), (12.0, 0.3)],
            curves: vec![],
        };
        for (since, x) in [(1.999, 2.0), (2.0, 4.0), (4.0, 6.0)] {
            r.write(since, x, 0.5);
        }
        assert_eq!(r.points, [(0.0, 0.1), (2.0, 0.5), (6.0, 0.5), (12.0, 0.3)]);
    }

    #[test]
    fn audio_clips_fit_the_tempo_only_when_asked() {
        let mut a = AudioClip {
            source: "loop.wav".into(),
            gain: 1.0,
            source_bpm: 90.0,
            ..Default::default()
        };
        assert_eq!(
            (a.speed(120.0), a.play_source(&Tempo::steady(120.0))),
            (1.0, "loop.wav".to_string()),
            "off by default"
        );
        a.stretch = Stretch::Tape;
        assert!((a.speed(120.0) - 120.0 / 90.0).abs() < 1e-6);
        assert_eq!(
            a.play_source(&Tempo::steady(120.0)),
            format!("loop.wav{STRETCH_TAG}1.333333:1.000000")
        );
        a.stretch = Stretch::KeepPitch;
        assert_eq!(
            a.play_source(&Tempo::steady(90.0)),
            "loop.wav",
            "no stretch at its own tempo"
        );
        a.source_bpm = 0.0;
        assert_eq!(
            a.play_source(&Tempo::steady(120.0)),
            "loop.wav",
            "unknown tempo plays as recorded"
        );
        // Old project files without the new fields still load.
        let old: AudioClip =
            serde_json::from_str(r#"{"source":"x.wav","gain":1.0,"track":0}"#).unwrap();
        assert_eq!((old.stretch, old.source_bpm), (Stretch::Off, 0.0));
        assert_eq!((old.pitch, old.warp.len()), (0.0, 0));
    }

    #[test]
    fn warp_markers_pin_move_and_survive_loading() {
        let mut a = AudioClip {
            source: "x".into(),
            ..Default::default()
        };
        // 120 BPM: 8 steps per second. A new marker pins the audio where it already is.
        assert_eq!(a.add_warp(8.0, &Tempo::steady(120.0)), Some(0));
        assert_eq!(a.add_warp(16.0, &Tempo::steady(120.0)), Some(1));
        assert_eq!(
            (a.stretch, a.warp.clone()),
            (Stretch::KeepPitch, vec![(1.0, 8.0), (2.0, 16.0)])
        );
        assert_eq!(
            a.add_warp(8.0, &Tempo::steady(120.0)),
            None,
            "no two markers on one spot"
        );
        a.move_warp(0, 12.0, &Tempo::steady(120.0));
        assert_eq!(
            a.anchors(&Tempo::steady(120.0)),
            [(0.0, 0.0), (1.5, 1.0), (2.0, 2.0)]
        );
        assert_eq!(
            warp_at(&a.anchors(&Tempo::steady(120.0)), 1.0, 1.75),
            1.5,
            "twice as fast between the markers"
        );
        assert_eq!(
            warp_at(&a.anchors(&Tempo::steady(120.0)), 1.0, 3.0),
            3.0,
            "own speed after the last one"
        );
        // It can't pass its neighbour; the first marker can be dragged to the start to trim.
        a.move_warp(0, 40.0, &Tempo::steady(120.0));
        assert!(a.warp[0].1 < 16.0);
        a.move_warp(0, -3.0, &Tempo::steady(120.0));
        assert_eq!(a.anchors(&Tempo::steady(120.0))[0], (0.0, 1.0));
        // Markers are ignored (but kept) outside Stretch mode.
        a.stretch = Stretch::Off;
        assert_eq!(a.play_source(&Tempo::steady(120.0)), "x");
        let mut p = Project::empty();
        a.warp = vec![(1.0, 8.0), (0.5, 12.0), (2.0, 4.0), (3.0, 20.0)];
        a.pitch = 99.0;
        p.playlist = vec![Clip {
            audio: Some(a),
            ..Clip::pattern(0, 0, 0, 1)
        }];
        p.sanitize();
        let a = p.playlist[0].audio.as_ref().unwrap();
        assert_eq!(
            (a.pitch, a.warp.clone()),
            (MAX_PITCH, vec![(1.0, 8.0), (3.0, 20.0)])
        );
        // Pinning an unstretched clip keeps the audio that was under the cursor, whatever the tempo.
        let mut b = AudioClip {
            source: "x".into(),
            source_bpm: 90.0,
            ..Default::default()
        };
        assert_eq!(b.add_warp(8.0, &Tempo::steady(120.0)), Some(0));
        assert_eq!(b.warp, [(1.0, 8.0)]);
    }

    #[test]
    fn control_targets_set_what_they_read() {
        let mut p = Project::demo();
        let pad = p.channels.iter().find(|c| c.name == "Pad").unwrap().id;
        let targets = [
            AutoTarget::ChannelVol(pad),
            AutoTarget::ChannelPan(pad),
            AutoTarget::Cutoff(pad),
            AutoTarget::Resonance(pad),
            AutoTarget::TrackVol(3),
            AutoTarget::TrackPan(3),
            AutoTarget::Fx {
                track: 3,
                slot: 2,
                param: 0,
                kind: crate::fx::FxKind::Reverb,
            },
        ];
        for t in targets {
            let want = t.denorm(0.3);
            t.set(&mut p, want);
            assert_eq!(t.current(&p), Some(want), "{t:?}");
        }
        // A saved target naming a parameter the effect doesn't have reads nothing and sets nothing.
        let bad = AutoTarget::Fx {
            track: 3,
            slot: 2,
            param: 99,
            kind: crate::fx::FxKind::Reverb,
        };
        let before = p.mixer[3].fx[2].p;
        bad.set(&mut p, 0.5);
        assert_eq!((bad.current(&p), p.mixer[3].fx[2].p), (None, before));
    }

    #[test]
    fn loading_clamps_effect_settings_into_range() {
        let mut p = Project::demo();
        let reverb = &mut p.mixer[3].fx[2];
        assert_eq!(reverb.kind, crate::fx::FxKind::Reverb);
        reverb.p[0] = 40.0; // room size: feedback past 1 would grow without end
        reverb.p[3] = -2.0;
        p.sanitize();
        let p = p.mixer[3].fx[2].p;
        assert_eq!((p[0], p[3]), (1.0, 0.0));
    }

    fn n(start: f64, key: u8) -> Note {
        Note::new(start, 4.0, key, 0.8)
    }

    #[test]
    fn strum_rolls_chords_and_keeps_their_end() {
        let mut notes = vec![n(0.0, 60), n(0.0, 64), n(0.0, 67), n(8.0, 72)];
        strum(&mut notes, &[0, 1, 2, 3], 0.25, false);
        assert_eq!(
            notes.iter().map(|x| x.start).collect::<Vec<_>>(),
            vec![0.0, 0.25, 0.5, 8.0]
        );
        assert!(
            notes
                .iter()
                .take(3)
                .all(|x| (x.start + x.len - 4.0).abs() < 1e-9)
        );
        let mut down = vec![n(0.0, 60), n(0.0, 64)];
        strum(&mut down, &[0, 1], 0.5, true);
        assert_eq!((down[0].start, down[1].start), (0.5, 0.0)); // high note first
    }

    #[test]
    fn arpeggiate_turns_a_chord_into_steps() {
        let notes = vec![n(0.0, 60), n(0.0, 64), n(0.0, 67), n(16.0, 50)];
        let (out, new) = arpeggiate(&notes, &[0, 1, 2], 1.0, ArpPattern::UpDown, 1);
        assert_eq!(out.len(), 1 + 4); // the untouched note plus a 4-step arpeggio
        let keys: Vec<u8> = new.iter().map(|&i| out[i].key).collect();
        assert_eq!(keys, vec![60, 64, 67, 64]);
        assert_eq!(
            new.iter().map(|&i| out[i].start).collect::<Vec<_>>(),
            vec![0.0, 1.0, 2.0, 3.0]
        );
    }

    #[test]
    fn humanize_stays_in_bounds() {
        let mut notes: Vec<Note> = (0..50).map(|i| n(i as f64, 60)).collect();
        let sel: Vec<usize> = (0..50).collect();
        humanize(&mut notes, &sel, 0.1, 0.2, 7);
        for (i, x) in notes.iter().enumerate() {
            assert!((x.start - i as f64).abs() <= 0.1 + 1e-9 && (0.05..=1.0).contains(&x.vel));
        }
    }
}
