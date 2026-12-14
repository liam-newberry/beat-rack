use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FxKind {
    Eq,
    Filter,
    Delay,
    Reverb,
    Compressor,
    Distortion,
    Limiter,
    Chorus,
    Flanger,
    Phaser,
    ParamEq,
    Saturator,
    Bitcrusher,
    Transient,
    Width,
    /// An Audio Unit effect; which one lives in `Effect::plugin`. Not in ALL (it comes from the plugin list).
    Plugin,
}

pub struct Param {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub log: bool,
    pub step: f32, // 0 = continuous
}

const fn p(name: &'static str, min: f32, max: f32, default: f32, log: bool, step: f32) -> Param {
    Param {
        name,
        min,
        max,
        default,
        log,
        step,
    }
}

const EQ: &[Param] = &[
    p("Low dB", -18.0, 18.0, 0.0, false, 0.0),
    p("Mid dB", -18.0, 18.0, 0.0, false, 0.0),
    p("Mid Hz", 200.0, 8000.0, 1000.0, true, 0.0),
    p("High dB", -18.0, 18.0, 0.0, false, 0.0),
];
const FILTER: &[Param] = &[
    p("Mode LP/HP/BP", 0.0, 2.0, 0.0, false, 1.0),
    p("Cutoff Hz", 20.0, 20000.0, 2000.0, true, 0.0),
    p("Resonance", 0.0, 1.0, 0.2, false, 0.0),
];
const DELAY: &[Param] = &[
    p("Time (steps)", 1.0, 16.0, 3.0, false, 1.0),
    p("Feedback", 0.0, 0.95, 0.4, false, 0.0),
    p("Mix", 0.0, 1.0, 0.25, false, 0.0),
    p("Ping-pong", 0.0, 1.0, 1.0, false, 1.0),
];
const REVERB: &[Param] = &[
    p("Size", 0.0, 1.0, 0.7, false, 0.0),
    p("Damping", 0.0, 1.0, 0.5, false, 0.0),
    p("Width", 0.0, 1.0, 1.0, false, 0.0),
    p("Mix", 0.0, 1.0, 0.25, false, 0.0),
];
const COMPRESSOR: &[Param] = &[
    p("Threshold dB", -60.0, 0.0, -18.0, false, 0.0),
    p("Ratio", 1.0, 20.0, 4.0, true, 0.0),
    p("Attack ms", 0.1, 100.0, 5.0, true, 0.0),
    p("Release ms", 10.0, 1000.0, 120.0, true, 0.0),
    p("Makeup dB", 0.0, 24.0, 3.0, false, 0.0),
    p(
        "Sidechain from",
        0.0,
        (crate::project::MIXER_TRACKS - 1) as f32,
        0.0,
        false,
        1.0,
    ),
];
const DISTORTION: &[Param] = &[
    p("Drive dB", 0.0, 36.0, 12.0, false, 0.0),
    p("Mix", 0.0, 1.0, 1.0, false, 0.0),
    p("Output dB", -24.0, 6.0, -6.0, false, 0.0),
];
const LIMITER: &[Param] = &[
    p("Ceiling dB", -12.0, 0.0, -0.3, false, 0.0),
    p("Release ms", 10.0, 500.0, 80.0, true, 0.0),
];
const CHORUS: &[Param] = &[
    p("Rate Hz", 0.05, 5.0, 0.8, true, 0.0),
    p("Depth ms", 0.0, 10.0, 3.0, false, 0.0),
    p("Delay ms", 5.0, 30.0, 12.0, false, 0.0),
    p("Feedback", 0.0, 0.8, 0.0, false, 0.0),
    p("Mix", 0.0, 1.0, 0.4, false, 0.0),
];
const FLANGER: &[Param] = &[
    p("Rate Hz", 0.05, 5.0, 0.25, true, 0.0),
    p("Depth ms", 0.0, 5.0, 2.0, false, 0.0),
    p("Delay ms", 0.5, 10.0, 1.5, false, 0.0),
    p("Feedback", -0.95, 0.95, 0.6, false, 0.0),
    p("Mix", 0.0, 1.0, 0.5, false, 0.0),
];
const PHASER: &[Param] = &[
    p("Rate Hz", 0.05, 5.0, 0.4, true, 0.0),
    p("Depth", 0.0, 1.0, 0.8, false, 0.0),
    p("Center Hz", 200.0, 4000.0, 900.0, true, 0.0),
    p("Feedback", 0.0, 0.9, 0.5, false, 0.0),
    p("Mix", 0.0, 1.0, 0.5, false, 0.0),
    p("Stages", 2.0, 8.0, 4.0, false, 2.0),
];
const PARAM_EQ: &[Param] = &[
    p("Low Hz", 30.0, 500.0, 100.0, true, 0.0),
    p("Low dB", -18.0, 18.0, 0.0, false, 0.0),
    p("Mid Hz", 200.0, 8000.0, 1000.0, true, 0.0),
    p("Mid dB", -18.0, 18.0, 0.0, false, 0.0),
    p("High Hz", 2000.0, 16000.0, 8000.0, true, 0.0),
    p("High dB", -18.0, 18.0, 0.0, false, 0.0),
];
const SATURATOR: &[Param] = &[
    p("Drive dB", 0.0, 30.0, 8.0, false, 0.0),
    p("Tone Hz", 500.0, 20000.0, 12000.0, true, 0.0),
    p("Mix", 0.0, 1.0, 1.0, false, 0.0),
    p("Output dB", -24.0, 6.0, -3.0, false, 0.0),
    p("Mode soft/hard/tube", 0.0, 2.0, 0.0, false, 1.0),
];
const BITCRUSHER: &[Param] = &[
    p("Bits", 2.0, 16.0, 8.0, false, 1.0),
    p("Downsample", 1.0, 32.0, 4.0, false, 1.0),
    p("Mix", 0.0, 1.0, 1.0, false, 0.0),
];
const TRANSIENT: &[Param] = &[
    p("Attack", -1.0, 1.0, 0.5, false, 0.0),
    p("Sustain", -1.0, 1.0, 0.0, false, 0.0),
    p("Output dB", -12.0, 12.0, 0.0, false, 0.0),
];
const WIDTH: &[Param] = &[
    p("Width", 0.0, 2.0, 1.0, false, 0.0),
    p("Mono below Hz", 0.0, 400.0, 0.0, false, 0.0),
];

impl FxKind {
    pub const ALL: [FxKind; 15] = [
        FxKind::Eq,
        FxKind::ParamEq,
        FxKind::Filter,
        FxKind::Compressor,
        FxKind::Limiter,
        FxKind::Transient,
        FxKind::Distortion,
        FxKind::Saturator,
        FxKind::Bitcrusher,
        FxKind::Chorus,
        FxKind::Flanger,
        FxKind::Phaser,
        FxKind::Delay,
        FxKind::Reverb,
        FxKind::Width,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FxKind::Eq => "3-Band EQ",
            FxKind::Filter => "Filter",
            FxKind::Delay => "Delay",
            FxKind::Reverb => "Reverb",
            FxKind::Compressor => "Compressor",
            FxKind::Distortion => "Distortion",
            FxKind::Limiter => "Limiter",
            FxKind::Chorus => "Chorus",
            FxKind::Flanger => "Flanger",
            FxKind::Phaser => "Phaser",
            FxKind::ParamEq => "Parametric EQ",
            FxKind::Saturator => "Saturator",
            FxKind::Bitcrusher => "Bitcrusher",
            FxKind::Transient => "Transient Shaper",
            FxKind::Width => "Stereo Width",
            FxKind::Plugin => "Plugin",
        }
    }

    pub fn params(self) -> &'static [Param] {
        match self {
            FxKind::Eq => EQ,
            FxKind::Filter => FILTER,
            FxKind::Delay => DELAY,
            FxKind::Reverb => REVERB,
            FxKind::Compressor => COMPRESSOR,
            FxKind::Distortion => DISTORTION,
            FxKind::Limiter => LIMITER,
            FxKind::Chorus => CHORUS,
            FxKind::Flanger => FLANGER,
            FxKind::Phaser => PHASER,
            FxKind::ParamEq => PARAM_EQ,
            FxKind::Saturator => SATURATOR,
            FxKind::Bitcrusher => BITCRUSHER,
            FxKind::Transient => TRANSIENT,
            FxKind::Width => WIDTH,
            FxKind::Plugin => &[],
        }
    }
}

fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}

/// Coefficient for a one-pole smoother that settles in roughly `ms`.
fn coef(ms: f32, sr: f32) -> f32 {
    (-1.0 / (ms.max(0.01) * 0.001 * sr)).exp()
}

/// Topology-preserving state-variable filter (Simper). Stable under fast cutoff changes.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Svf {
    pub fn set(&mut self, cutoff: f32, res: f32, sr: f32) {
        let g = (PI * cutoff.clamp(10.0, sr * 0.45) / sr).tan();
        self.k = 2.0 - 1.95 * res.clamp(0.0, 1.0);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    /// Returns (low, band, high).
    pub fn process(&mut self, v0: f32) -> (f32, f32, f32) {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, v0 - self.k * v1 - v2)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

#[derive(Clone, Copy)]
enum Shape {
    LowShelf,
    Peak,
    HighShelf,
}

impl Biquad {
    // RBJ audio-EQ cookbook.
    fn set(&mut self, shape: Shape, freq: f32, gain_db: f32, q: f32, sr: f32) {
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = TAU * freq.clamp(10.0, sr * 0.45) / sr;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let sa = 2.0 * a.sqrt() * alpha;
        let (b0, b1, b2, a0, a1, a2) = match shape {
            Shape::Peak => (
                1.0 + alpha * a,
                -2.0 * cos,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            ),
            Shape::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * cos + sa),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - sa),
                (a + 1.0) + (a - 1.0) * cos + sa,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - sa,
            ),
            Shape::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * cos + sa),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - sa),
                (a + 1.0) - (a - 1.0) * cos + sa,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - sa,
            ),
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn process(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.buf[self.idx] = x + self.store * feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

pub struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn process(&mut self, x: f32) -> f32 {
        let b = self.buf[self.idx];
        self.buf[self.idx] = x + b * 0.5;
        self.idx = (self.idx + 1) % self.buf.len();
        b - x
    }
}

/// Freeverb tunings at 44.1 kHz.
const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASSES: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;
const MAX_DELAY_SECS: f32 = 6.5; // 16 steps at 40 BPM is 6 s
const LOOKAHEAD_SECS: f32 = 0.0015;

/// Per-slot DSP state. Allocated on the UI thread, then owned by the audio thread.
pub enum FxState {
    Eq([Biquad; 6]),
    Filter {
        svf: [Svf; 2],
        mode: u8,
    },
    Delay {
        l: Vec<f32>,
        r: Vec<f32>,
        idx: usize,
        len: usize,
        fb: f32,
        mix: f32,
        ping: bool,
    },
    Reverb {
        combs: Vec<Comb>,
        aps: Vec<Allpass>,
        fb: f32,
        damp: f32,
        wet1: f32,
        wet2: f32,
        dry: f32,
    },
    Compressor {
        env: f32,
        thr: f32,
        ratio: f32,
        att: f32,
        rel: f32,
        makeup: f32,
    },
    Distortion {
        drive: f32,
        mix: f32,
        out: f32,
    },
    /// Looks `buf.len()` frames ahead: the audio is delayed that long while the gain ramps down to meet each peak.
    Limiter {
        /// Delayed audio.
        buf: Vec<[f32; 2]>,
        /// Gain each of the last `buf.len() + 1` input frames needs.
        want: Vec<f32>,
        /// The last `buf.len()` held gains and their sum; their average is the gain applied.
        held: Vec<f32>,
        sum: f64,
        hold: f32,
        idx: usize,
        wi: usize,
        ceil: f32,
        rel: f32,
    },
    /// Chorus and flanger: a short delay line swept by an LFO.
    ModDelay {
        chorus: bool,
        l: Vec<f32>,
        r: Vec<f32>,
        idx: usize,
        phase: f32,
        inc: f32,
        depth: f32,
        delay: f32,
        fb: f32,
        mix: f32,
    },
    Phaser {
        x1: [[f32; 8]; 2],
        y1: [[f32; 8]; 2],
        phase: f32,
        inc: f32,
        depth: f32,
        center: f32,
        fb: f32,
        mix: f32,
        stages: usize,
        last: [f32; 2],
        sr: f32,
    },
    ParamEq([Biquad; 6]),
    Saturator {
        tone: [Svf; 2],
        drive: f32,
        mix: f32,
        out: f32,
        mode: u8,
    },
    Bitcrusher {
        levels: f32,
        hold: usize,
        count: usize,
        held: [f32; 2],
        mix: f32,
    },
    Transient {
        fast: f32,
        slow: f32,
        fa: f32,
        fr: f32,
        sa: f32,
        sr_: f32,
        attack: f32,
        sustain: f32,
        out: f32,
    },
    Width {
        side_hp: Svf,
        width: f32,
        mono: bool,
    },
    Plugin(Box<crate::au::AuFx>),
    /// Stands in for a plugin that couldn't be opened: passes audio through.
    Bypass,
}

/// Linear-interpolated read `delay` samples behind `idx` in a circular buffer.
fn tap(buf: &[f32], idx: usize, delay: f32) -> f32 {
    let n = buf.len();
    let d = delay.clamp(1.0, (n - 2) as f32);
    let pos = idx as f32 + n as f32 - d;
    let i = pos as usize;
    let frac = pos - i as f32;
    buf[i % n] * (1.0 - frac) + buf[(i + 1) % n] * frac
}

impl FxState {
    /// State for an effect slot, opening its plugin if it has one. Call off the audio thread.
    pub fn for_effect(e: &crate::project::Effect, sr: f32, slot: crate::au::Slot) -> Box<FxState> {
        match &e.plugin {
            Some(p) => match p.open(sr, crate::engine::BLOCK as u32, slot) {
                Ok(au) => Box::new(FxState::Plugin(Box::new(crate::au::AuFx::new(au)))),
                Err(e) => {
                    crate::logfile::line(format!("plugin {}: {e}", p.name));
                    Box::new(FxState::Bypass)
                }
            },
            None => FxState::new(e.kind, sr),
        }
    }

    pub fn new(kind: FxKind, sr: f32) -> Box<FxState> {
        let scale = |n: usize| ((n as f32 * sr / 44_100.0) as usize).max(1);
        Box::new(match kind {
            FxKind::Eq => FxState::Eq([Biquad::default(); 6]),
            FxKind::Filter => FxState::Filter {
                svf: [Svf::default(); 2],
                mode: 0,
            },
            FxKind::Delay => {
                let n = (MAX_DELAY_SECS * sr) as usize;
                FxState::Delay {
                    l: vec![0.0; n],
                    r: vec![0.0; n],
                    idx: 0,
                    len: 1,
                    fb: 0.0,
                    mix: 0.0,
                    ping: false,
                }
            }
            FxKind::Reverb => {
                // Left channel tunings first, then right (offset by SPREAD).
                let combs = [0, SPREAD]
                    .iter()
                    .flat_map(|&off| {
                        COMBS.iter().map(move |&n| Comb {
                            buf: vec![0.0; scale(n + off)],
                            idx: 0,
                            store: 0.0,
                        })
                    })
                    .collect();
                let aps = [0, SPREAD]
                    .iter()
                    .flat_map(|&off| {
                        ALLPASSES.iter().map(move |&n| Allpass {
                            buf: vec![0.0; scale(n + off)],
                            idx: 0,
                        })
                    })
                    .collect();
                FxState::Reverb {
                    combs,
                    aps,
                    fb: 0.0,
                    damp: 0.0,
                    wet1: 0.0,
                    wet2: 0.0,
                    dry: 1.0,
                }
            }
            FxKind::Compressor => FxState::Compressor {
                env: 0.0,
                thr: 0.0,
                ratio: 1.0,
                att: 0.0,
                rel: 0.0,
                makeup: 1.0,
            },
            FxKind::Distortion => FxState::Distortion {
                drive: 1.0,
                mix: 1.0,
                out: 1.0,
            },
            FxKind::Limiter => {
                let n = ((LOOKAHEAD_SECS * sr) as usize).max(1);
                FxState::Limiter {
                    buf: vec![[0.0; 2]; n],
                    want: vec![1.0; n + 1],
                    held: vec![1.0; n],
                    sum: n as f64,
                    hold: 1.0,
                    idx: 0,
                    wi: 0,
                    ceil: 1.0,
                    rel: 0.0,
                }
            }
            FxKind::Chorus | FxKind::Flanger => {
                let n = (0.05 * sr) as usize;
                FxState::ModDelay {
                    chorus: kind == FxKind::Chorus,
                    l: vec![0.0; n],
                    r: vec![0.0; n],
                    idx: 0,
                    phase: 0.0,
                    inc: 0.0,
                    depth: 0.0,
                    delay: 0.0,
                    fb: 0.0,
                    mix: 0.0,
                }
            }
            FxKind::Phaser => FxState::Phaser {
                x1: [[0.0; 8]; 2],
                y1: [[0.0; 8]; 2],
                phase: 0.0,
                inc: 0.0,
                depth: 0.0,
                center: 0.0,
                fb: 0.0,
                mix: 0.0,
                stages: 4,
                last: [0.0; 2],
                sr,
            },
            FxKind::ParamEq => FxState::ParamEq([Biquad::default(); 6]),
            FxKind::Saturator => FxState::Saturator {
                tone: [Svf::default(); 2],
                drive: 1.0,
                mix: 1.0,
                out: 1.0,
                mode: 0,
            },
            FxKind::Bitcrusher => FxState::Bitcrusher {
                levels: 128.0,
                hold: 1,
                count: 0,
                held: [0.0; 2],
                mix: 1.0,
            },
            FxKind::Transient => FxState::Transient {
                fast: 0.0,
                slow: 0.0,
                fa: coef(1.0, sr),
                fr: coef(20.0, sr),
                sa: coef(25.0, sr),
                sr_: coef(250.0, sr),
                attack: 0.0,
                sustain: 0.0,
                out: 1.0,
            },
            FxKind::Width => FxState::Width {
                side_hp: Svf::default(),
                width: 1.0,
                mono: false,
            },
            FxKind::Plugin => FxState::Bypass,
        })
    }

    pub fn kind(&self) -> FxKind {
        match self {
            FxState::Eq(_) => FxKind::Eq,
            FxState::Filter { .. } => FxKind::Filter,
            FxState::Delay { .. } => FxKind::Delay,
            FxState::Reverb { .. } => FxKind::Reverb,
            FxState::Compressor { .. } => FxKind::Compressor,
            FxState::Distortion { .. } => FxKind::Distortion,
            FxState::Limiter { .. } => FxKind::Limiter,
            FxState::ModDelay { chorus: true, .. } => FxKind::Chorus,
            FxState::ModDelay { .. } => FxKind::Flanger,
            FxState::Phaser { .. } => FxKind::Phaser,
            FxState::ParamEq(_) => FxKind::ParamEq,
            FxState::Saturator { .. } => FxKind::Saturator,
            FxState::Bitcrusher { .. } => FxKind::Bitcrusher,
            FxState::Transient { .. } => FxKind::Transient,
            FxState::Width { .. } => FxKind::Width,
            FxState::Plugin(_) | FxState::Bypass => FxKind::Plugin,
        }
    }

    /// Silences the echoes and reverb tail still inside the effect (what Stop does).
    pub fn flush(&mut self) {
        match self {
            FxState::Delay { l, r, .. } | FxState::ModDelay { l, r, .. } => {
                l.fill(0.0);
                r.fill(0.0);
            }
            FxState::Reverb { combs, aps, .. } => {
                for c in combs {
                    c.buf.fill(0.0);
                    c.store = 0.0;
                }
                for a in aps {
                    a.buf.fill(0.0);
                }
            }
            _ => {}
        }
    }

    /// Frames this effect delays its input by.
    pub fn latency(&self) -> usize {
        match self {
            FxState::Limiter { buf, .. } => buf.len(),
            FxState::Plugin(p) => p.latency(),
            _ => 0,
        }
    }

    /// Turns user parameters into DSP coefficients. Called once per audio block.
    // shortcut: a synced delay uses the toolbar tempo, not tempo clips; re-prepare per tempo segment if needed.
    pub fn prepare(&mut self, p: &[f32; 6], sr: f32, bpm: f32) {
        match self {
            FxState::Eq(bq) => {
                for ch in 0..2 {
                    bq[ch * 3].set(Shape::LowShelf, 120.0, p[0], 0.707, sr);
                    bq[ch * 3 + 1].set(Shape::Peak, p[2], p[1], 0.9, sr);
                    bq[ch * 3 + 2].set(Shape::HighShelf, 8000.0, p[3], 0.707, sr);
                }
            }
            FxState::Filter { svf, mode } => {
                *mode = p[0].round() as u8;
                for f in svf {
                    f.set(p[1], p[2], sr);
                }
            }
            FxState::Delay {
                l,
                len,
                fb,
                mix,
                ping,
                ..
            } => {
                let samples = p[0].round() * sr * 60.0 / bpm.max(1.0) / 4.0;
                *len = (samples as usize).clamp(1, l.len() - 1);
                *fb = p[1];
                *mix = p[2];
                *ping = p[3] >= 0.5;
            }
            FxState::Reverb {
                fb,
                damp,
                wet1,
                wet2,
                dry,
                ..
            } => {
                *fb = p[0] * 0.28 + 0.7;
                *damp = p[1] * 0.4;
                let wet = p[3] * 3.0;
                *wet1 = wet * (p[2] / 2.0 + 0.5);
                *wet2 = wet * ((1.0 - p[2]) / 2.0);
                *dry = 1.0 - p[3];
            }
            FxState::Compressor {
                thr,
                ratio,
                att,
                rel,
                makeup,
                ..
            } => {
                *thr = p[0];
                *ratio = p[1].max(1.0);
                *att = coef(p[2], sr);
                *rel = coef(p[3], sr);
                *makeup = p[4];
            }
            FxState::Distortion { drive, mix, out } => {
                *drive = db(p[0]);
                *mix = p[1];
                *out = db(p[2]);
            }
            FxState::Limiter { ceil, rel, .. } => {
                *ceil = db(p[0]);
                *rel = coef(p[1], sr);
            }
            FxState::ModDelay {
                inc,
                depth,
                delay,
                fb,
                mix,
                ..
            } => {
                *inc = p[0] / sr;
                *depth = p[1] * 0.001 * sr;
                *delay = p[2] * 0.001 * sr;
                *fb = p[3];
                *mix = p[4];
            }
            FxState::Phaser {
                inc,
                depth,
                center,
                fb,
                mix,
                stages,
                ..
            } => {
                *inc = p[0] / sr;
                *depth = p[1];
                *center = p[2];
                *fb = p[3];
                *mix = p[4];
                *stages = (p[5].round() as usize).clamp(2, 8);
            }
            FxState::ParamEq(bq) => {
                for ch in 0..2 {
                    bq[ch * 3].set(Shape::LowShelf, p[0], p[1], 0.707, sr);
                    bq[ch * 3 + 1].set(Shape::Peak, p[2], p[3], 1.0, sr);
                    bq[ch * 3 + 2].set(Shape::HighShelf, p[4], p[5], 0.707, sr);
                }
            }
            FxState::Saturator {
                tone,
                drive,
                mix,
                out,
                mode,
            } => {
                *drive = db(p[0]);
                for f in tone {
                    f.set(p[1], 0.0, sr);
                }
                *mix = p[2];
                *out = db(p[3]);
                *mode = p[4].round() as u8;
            }
            FxState::Bitcrusher {
                levels, hold, mix, ..
            } => {
                *levels = (1u32 << (p[0].round() as u32).clamp(2, 16).saturating_sub(1)) as f32;
                *hold = (p[1].round() as usize).max(1);
                *mix = p[2];
            }
            FxState::Transient {
                attack,
                sustain,
                out,
                ..
            } => {
                *attack = p[0];
                *sustain = p[1];
                *out = db(p[2]);
            }
            FxState::Width {
                side_hp,
                width,
                mono,
            } => {
                *width = p[0];
                *mono = p[1] > 1.0;
                side_hp.set(p[1].max(20.0), 0.0, sr);
            }
            FxState::Plugin(_) | FxState::Bypass => {}
        }
    }

    /// `key` is the sidechain input; only the compressor listens to it.
    pub fn process(&mut self, l: f32, r: f32, key: Option<(f32, f32)>) -> (f32, f32) {
        match self {
            FxState::Eq(bq) => {
                let (mut l, mut r) = (l, r);
                for i in 0..3 {
                    l = bq[i].process(l);
                    r = bq[i + 3].process(r);
                }
                (l, r)
            }
            FxState::Filter { svf, mode } => {
                let pick = |(lp, bp, hp): (f32, f32, f32)| match mode {
                    0 => lp,
                    1 => hp,
                    _ => bp,
                };
                (pick(svf[0].process(l)), pick(svf[1].process(r)))
            }
            FxState::Delay {
                l: bl,
                r: br,
                idx,
                len,
                fb,
                mix,
                ping,
            } => {
                let n = bl.len();
                let read = (*idx + n - *len) % n;
                let (dl, dr) = (bl[read], br[read]);
                if *ping {
                    bl[*idx] = (l + r) * 0.5 + dr * *fb;
                    br[*idx] = dl * *fb;
                } else {
                    bl[*idx] = l + dl * *fb;
                    br[*idx] = r + dr * *fb;
                }
                *idx = (*idx + 1) % n;
                (l * (1.0 - *mix) + dl * *mix, r * (1.0 - *mix) + dr * *mix)
            }
            FxState::Reverb {
                combs,
                aps,
                fb,
                damp,
                wet1,
                wet2,
                dry,
            } => {
                let input = (l + r) * 0.015;
                let (cl, cr) = combs.split_at_mut(COMBS.len());
                let mut ol: f32 = cl.iter_mut().map(|c| c.process(input, *fb, *damp)).sum();
                let mut or: f32 = cr.iter_mut().map(|c| c.process(input, *fb, *damp)).sum();
                let (al, ar) = aps.split_at_mut(ALLPASSES.len());
                for a in al {
                    ol = a.process(ol);
                }
                for a in ar {
                    or = a.process(or);
                }
                (
                    ol * *wet1 + or * *wet2 + l * *dry,
                    or * *wet1 + ol * *wet2 + r * *dry,
                )
            }
            FxState::Compressor {
                env,
                thr,
                ratio,
                att,
                rel,
                makeup,
            } => {
                let (kl, kr) = key.unwrap_or((l, r));
                let x = kl.abs().max(kr.abs());
                let c = if x > *env { *att } else { *rel };
                *env = x + (*env - x) * c;
                let over = 20.0 * env.max(1e-6).log10() - *thr;
                let reduction = if over > 0.0 {
                    over * (1.0 - 1.0 / *ratio)
                } else {
                    0.0
                };
                let g = db(*makeup - reduction);
                (l * g, r * g)
            }
            FxState::Distortion { drive, mix, out } => {
                let shape = |x: f32| (x * *drive).tanh() * *out;
                (l + (shape(l) - l) * *mix, r + (shape(r) - r) * *mix)
            }
            FxState::Limiter {
                buf,
                want,
                held,
                sum,
                hold,
                idx,
                wi,
                ceil,
                rel,
            } => {
                let peak = l.abs().max(r.abs());
                want[*wi] = if peak > *ceil { *ceil / peak } else { 1.0 };
                *wi = (*wi + 1) % want.len();
                // The lowest gain wanted by anything still in the delay (or entering it), released slowly.
                let low = want.iter().copied().fold(1.0f32, f32::min);
                *hold = if low < *hold {
                    low
                } else {
                    low + (*hold - low) * *rel
                };
                // Averaging the held gain turns each drop into a ramp that arrives with its peak.
                *sum += (*hold - held[*idx]) as f64;
                held[*idx] = *hold;
                let gain = (*sum / held.len() as f64) as f32;
                let [dl, dr] = std::mem::replace(&mut buf[*idx], [l, r]);
                *idx = (*idx + 1) % buf.len();
                (
                    (dl * gain).clamp(-*ceil, *ceil),
                    (dr * gain).clamp(-*ceil, *ceil),
                )
            }
            FxState::ModDelay {
                chorus,
                l: bl,
                r: br,
                idx,
                phase,
                inc,
                depth,
                delay,
                fb,
                mix,
            } => {
                *phase = (*phase + *inc).fract();
                let lfo = (*phase * TAU).sin();
                // Chorus spreads the two sides with opposite LFO phase for width.
                let (dl, dr) = if *chorus {
                    (*delay + *depth * lfo, *delay - *depth * lfo)
                } else {
                    (
                        *delay + *depth * (0.5 + 0.5 * lfo),
                        *delay + *depth * (0.5 + 0.5 * lfo),
                    )
                };
                let (wl, wr) = (tap(bl, *idx, dl), tap(br, *idx, dr));
                bl[*idx] = l + wl * *fb;
                br[*idx] = r + wr * *fb;
                *idx = (*idx + 1) % bl.len();
                (l * (1.0 - *mix) + wl * *mix, r * (1.0 - *mix) + wr * *mix)
            }
            FxState::Phaser {
                x1,
                y1,
                phase,
                inc,
                depth,
                center,
                fb,
                mix,
                stages,
                last,
                sr,
            } => {
                *phase = (*phase + *inc).fract();
                let lfo = (*phase * TAU).sin();
                let f = (*center * 2f32.powf(*depth * 2.0 * lfo)).clamp(40.0, *sr * 0.45);
                let t = (PI * f / *sr).tan();
                let a = (t - 1.0) / (t + 1.0);
                let mut outs = [0.0; 2];
                for (ch, x) in [l, r].into_iter().enumerate() {
                    let mut s = x + last[ch] * *fb;
                    for st in 0..*stages {
                        let y = a * s + x1[ch][st] - a * y1[ch][st];
                        x1[ch][st] = s;
                        y1[ch][st] = y;
                        s = y;
                    }
                    last[ch] = s;
                    outs[ch] = x * (1.0 - *mix) + s * *mix;
                }
                (outs[0], outs[1])
            }
            FxState::ParamEq(bq) => {
                let (mut l, mut r) = (l, r);
                for i in 0..3 {
                    l = bq[i].process(l);
                    r = bq[i + 3].process(r);
                }
                (l, r)
            }
            FxState::Saturator {
                tone,
                drive,
                mix,
                out,
                mode,
            } => {
                let shape = |x: f32| {
                    let x = x * *drive;
                    match mode {
                        0 => x.tanh(),
                        1 => x.clamp(-1.0, 1.0),
                        _ => {
                            if x >= 0.0 {
                                1.0 - (-x).exp()
                            } else {
                                -(1.0 - x.exp()) * 0.8
                            }
                        } // asymmetric "tube"
                    }
                };
                let wl = tone[0].process(shape(l)).0 * *out;
                let wr = tone[1].process(shape(r)).0 * *out;
                (l + (wl - l) * *mix, r + (wr - r) * *mix)
            }
            FxState::Bitcrusher {
                levels,
                hold,
                count,
                held,
                mix,
            } => {
                if *count == 0 {
                    *held = [
                        (l * *levels).round() / *levels,
                        (r * *levels).round() / *levels,
                    ];
                }
                *count = (*count + 1) % *hold;
                (l + (held[0] - l) * *mix, r + (held[1] - r) * *mix)
            }
            FxState::Transient {
                fast,
                slow,
                fa,
                fr,
                sa,
                sr_,
                attack,
                sustain,
                out,
            } => {
                let x = l.abs().max(r.abs());
                *fast = x + (*fast - x) * if x > *fast { *fa } else { *fr };
                *slow = x + (*slow - x) * if x > *slow { *sa } else { *sr_ };
                // Fast above slow = the hit; slow above fast = the tail.
                let hit = ((*fast - *slow) / (*slow + 1e-4)).clamp(0.0, 3.0);
                let tail = ((*slow - *fast) / (*fast + 1e-4)).clamp(0.0, 3.0);
                let g = ((1.0 + *attack * hit * 0.5) * (1.0 + *sustain * tail * 0.5))
                    .clamp(0.1, 4.0)
                    * *out;
                (l * g, r * g)
            }
            FxState::Width {
                side_hp,
                width,
                mono,
            } => {
                let mid = (l + r) * 0.5;
                let mut side = (l - r) * 0.5 * *width;
                if *mono {
                    side = side_hp.process(side).2; // keep the low end centered
                }
                (mid + side, mid - side)
            }
            FxState::Plugin(fx) => fx.process(l, r),
            FxState::Bypass => (l, r),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flushing_silences_echoes_and_reverb_tails() {
        for kind in [FxKind::Delay, FxKind::Reverb, FxKind::Chorus] {
            let mut s = FxState::new(kind, 48_000.0);
            s.prepare(&crate::project::Effect::new(kind).p, 48_000.0, 120.0);
            for _ in 0..4800 {
                s.process(0.5, 0.5, None);
            }
            s.flush();
            let tail = (0..48_000).fold(0.0f32, |m, _| m.max(s.process(0.0, 0.0, None).0.abs()));
            assert!(tail < 1e-4, "{kind:?} still rings: {tail}");
        }
    }

    #[test]
    fn limiter_ramps_down_before_the_peak() {
        let mut l = FxState::new(FxKind::Limiter, 48_000.0);
        l.prepare(&[-6.0, 80.0, 0.0, 0.0, 0.0, 0.0], 48_000.0, 120.0);
        let late = l.latency();
        // A quiet tone with one loud sample in the middle.
        let input: Vec<f32> = (0..1000)
            .map(|i| if i == 500 { 2.0 } else { 0.1 })
            .collect();
        let out: Vec<f32> = input.iter().map(|&x| l.process(x, x, None).0).collect();
        let ceil = db(-6.0);
        // The peak comes out at the ceiling without being clipped to it: the gain is already there.
        assert!((out[500 + late] - ceil).abs() < 1e-3, "{}", out[500 + late]);
        assert!(
            out[500 + late - 1] < 0.1 * 0.3,
            "ramped down just before: {}",
            out[500 + late - 1]
        );
        assert!(
            out[500 - 1].abs() <= 0.1 + 1e-6 && (out[499] - 0.1).abs() < 1e-3,
            "untouched earlier"
        );
        assert!(out.iter().all(|x| x.abs() <= ceil + 1e-6));
    }

    #[test]
    fn every_effect_stays_finite_and_bounded() {
        for kind in FxKind::ALL {
            let mut st = FxState::new(kind, 48_000.0);
            let mut params = [0.0; 6];
            for (v, s) in params.iter_mut().zip(kind.params()) {
                *v = s.default;
            }
            st.prepare(&params, 48_000.0, 120.0);
            let mut seed = 1u32;
            for _ in 0..48_000 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let x = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
                let (l, r) = st.process(x, -x, None);
                assert!(
                    l.is_finite() && r.is_finite() && l.abs() < 20.0 && r.abs() < 20.0,
                    "{kind:?} blew up"
                );
            }
        }
    }
}
