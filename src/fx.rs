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
    Param { name, min, max, default, log, step }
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
    p("Sidechain from", 0.0, 12.0, 0.0, false, 1.0),
];
const DISTORTION: &[Param] = &[
    p("Drive dB", 0.0, 36.0, 12.0, false, 0.0),
    p("Mix", 0.0, 1.0, 1.0, false, 0.0),
    p("Output dB", -24.0, 6.0, -6.0, false, 0.0),
];
const LIMITER: &[Param] = &[p("Ceiling dB", -12.0, 0.0, -0.3, false, 0.0), p("Release ms", 10.0, 500.0, 80.0, true, 0.0)];

impl FxKind {
    pub const ALL: [FxKind; 7] = [FxKind::Eq, FxKind::Filter, FxKind::Delay, FxKind::Reverb, FxKind::Compressor, FxKind::Distortion, FxKind::Limiter];

    pub fn name(self) -> &'static str {
        match self {
            FxKind::Eq => "3-Band EQ",
            FxKind::Filter => "Filter",
            FxKind::Delay => "Delay",
            FxKind::Reverb => "Reverb",
            FxKind::Compressor => "Compressor",
            FxKind::Distortion => "Distortion",
            FxKind::Limiter => "Limiter",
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
            Shape::Peak => (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a),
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

/// Per-slot DSP state. Allocated on the UI thread, then owned by the audio thread.
pub enum FxState {
    Eq([Biquad; 6]),
    Filter { svf: [Svf; 2], mode: u8 },
    Delay { l: Vec<f32>, r: Vec<f32>, idx: usize, len: usize, fb: f32, mix: f32, ping: bool },
    Reverb { combs: Vec<Comb>, aps: Vec<Allpass>, fb: f32, damp: f32, wet1: f32, wet2: f32, dry: f32 },
    Compressor { env: f32, thr: f32, ratio: f32, att: f32, rel: f32, makeup: f32 },
    Distortion { drive: f32, mix: f32, out: f32 },
    Limiter { gain: f32, ceil: f32, rel: f32 },
}

impl FxState {
    pub fn new(kind: FxKind, sr: f32) -> Box<FxState> {
        let scale = |n: usize| ((n as f32 * sr / 44_100.0) as usize).max(1);
        Box::new(match kind {
            FxKind::Eq => FxState::Eq([Biquad::default(); 6]),
            FxKind::Filter => FxState::Filter { svf: [Svf::default(); 2], mode: 0 },
            FxKind::Delay => {
                let n = (MAX_DELAY_SECS * sr) as usize;
                FxState::Delay { l: vec![0.0; n], r: vec![0.0; n], idx: 0, len: 1, fb: 0.0, mix: 0.0, ping: false }
            }
            FxKind::Reverb => {
                // Left channel tunings first, then right (offset by SPREAD).
                let combs = [0, SPREAD]
                    .iter()
                    .flat_map(|&off| COMBS.iter().map(move |&n| Comb { buf: vec![0.0; scale(n + off)], idx: 0, store: 0.0 }))
                    .collect();
                let aps = [0, SPREAD]
                    .iter()
                    .flat_map(|&off| ALLPASSES.iter().map(move |&n| Allpass { buf: vec![0.0; scale(n + off)], idx: 0 }))
                    .collect();
                FxState::Reverb { combs, aps, fb: 0.0, damp: 0.0, wet1: 0.0, wet2: 0.0, dry: 1.0 }
            }
            FxKind::Compressor => FxState::Compressor { env: 0.0, thr: 0.0, ratio: 1.0, att: 0.0, rel: 0.0, makeup: 1.0 },
            FxKind::Distortion => FxState::Distortion { drive: 1.0, mix: 1.0, out: 1.0 },
            FxKind::Limiter => FxState::Limiter { gain: 1.0, ceil: 1.0, rel: 0.0 },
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
        }
    }

    /// Turns user parameters into DSP coefficients. Called once per audio block.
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
            FxState::Delay { l, len, fb, mix, ping, .. } => {
                let samples = p[0].round() * sr * 60.0 / bpm.max(1.0) / 4.0;
                *len = (samples as usize).clamp(1, l.len() - 1);
                *fb = p[1];
                *mix = p[2];
                *ping = p[3] >= 0.5;
            }
            FxState::Reverb { fb, damp, wet1, wet2, dry, .. } => {
                *fb = p[0] * 0.28 + 0.7;
                *damp = p[1] * 0.4;
                let wet = p[3] * 3.0;
                *wet1 = wet * (p[2] / 2.0 + 0.5);
                *wet2 = wet * ((1.0 - p[2]) / 2.0);
                *dry = 1.0 - p[3];
            }
            FxState::Compressor { thr, ratio, att, rel, makeup, .. } => {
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
            FxState::Delay { l: bl, r: br, idx, len, fb, mix, ping } => {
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
            FxState::Reverb { combs, aps, fb, damp, wet1, wet2, dry } => {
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
                (ol * *wet1 + or * *wet2 + l * *dry, or * *wet1 + ol * *wet2 + r * *dry)
            }
            FxState::Compressor { env, thr, ratio, att, rel, makeup } => {
                let (kl, kr) = key.unwrap_or((l, r));
                let x = kl.abs().max(kr.abs());
                let c = if x > *env { *att } else { *rel };
                *env = x + (*env - x) * c;
                let over = 20.0 * env.max(1e-6).log10() - *thr;
                let reduction = if over > 0.0 { over * (1.0 - 1.0 / *ratio) } else { 0.0 };
                let g = db(*makeup - reduction);
                (l * g, r * g)
            }
            FxState::Distortion { drive, mix, out } => {
                let shape = |x: f32| (x * *drive).tanh() * *out;
                (l + (shape(l) - l) * *mix, r + (shape(r) - r) * *mix)
            }
            FxState::Limiter { gain, ceil, rel } => {
                // shortcut: no lookahead, so the fastest transients are hard-clipped at the ceiling; add a lookahead buffer if that is audible.
                let peak = l.abs().max(r.abs());
                let target = if peak > *ceil { *ceil / peak } else { 1.0 };
                *gain = if target < *gain { target } else { target + (*gain - target) * *rel };
                ((l * *gain).clamp(-*ceil, *ceil), (r * *gain).clamp(-*ceil, *ceil))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                assert!(l.is_finite() && r.is_finite() && l.abs() < 20.0 && r.abs() < 20.0, "{kind:?} blew up");
            }
        }
    }
}
