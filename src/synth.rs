use crate::fx::Svf;
use crate::project::{Adsr, FilterMode, Instrument, Wave};
use crate::sounds::Sample;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
    #[default]
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// Linear attack, exponential decay/release (reaches -60 dB in the set time).
#[derive(Clone, Copy, Default)]
struct Env {
    stage: Stage,
    level: f32,
    a_inc: f32,
    d_coef: f32,
    s: f32,
    r_coef: f32,
}

fn decay_coef(secs: f32, sr: f32) -> f32 {
    (-6.9 / (secs.max(1e-4) * sr)).exp()
}

impl Env {
    fn start(&mut self, adsr: &Adsr, sr: f32) {
        self.s = adsr.s.clamp(0.0, 1.0);
        self.d_coef = decay_coef(adsr.d, sr);
        self.r_coef = decay_coef(adsr.r, sr);
        if adsr.a <= 0.0 {
            self.level = 1.0;
            self.stage = Stage::Decay;
        } else {
            self.a_inc = 1.0 / (adsr.a * sr);
            self.level = 0.0;
            self.stage = Stage::Attack;
        }
    }

    fn release(&mut self) {
        if self.stage != Stage::Off {
            self.stage = Stage::Release;
        }
    }

    fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += self.a_inc;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = self.s + (self.level - self.s) * self.d_coef;
                if (self.level - self.s).abs() < 1e-4 {
                    self.stage = if self.s < 1e-4 { Stage::Off } else { Stage::Sustain };
                }
            }
            Stage::Sustain => self.level = self.s,
            Stage::Release => {
                self.level *= self.r_coef;
                if self.level < 1e-4 {
                    self.stage = Stage::Off;
                }
            }
            Stage::Off => self.level = 0.0,
        }
        self.level
    }
}

fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// Band-limited (PolyBLEP) oscillator sample at phase `t` in [0, 1).
fn osc(wave: Wave, t: f32, dt: f32) -> f32 {
    match wave {
        Wave::Saw => 2.0 * t - 1.0 - blep(t, dt),
        Wave::Square => {
            let sq = if t < 0.5 { 1.0 } else { -1.0 };
            sq + blep(t, dt) - blep((t + 0.5) % 1.0, dt)
        }
        Wave::Triangle => 4.0 * (t - 0.5).abs() - 1.0,
        Wave::Sine => (t * TAU).sin(),
    }
}

pub const LIVE_GATE: i64 = i64::MAX;

#[derive(Clone, Copy, Default)]
pub struct Voice {
    pub on: bool,
    pub ch: usize,
    pub ch_id: u32,
    pub key: u8,
    pub age: u64,
    /// Frames until note-off; LIVE_GATE for held keys.
    pub gate: i64,
    vel: f32,
    amp: Env,
    fenv: Env,
    pos: f64,
    inc: f64,
    phase: [f32; 3],
    dphase: [f32; 3],
    rng: u32,
    svf: Svf,
    tick: u32,
}

impl Voice {
    #[allow(clippy::too_many_arguments)]
    pub fn start(&mut self, ch: usize, ch_id: u32, key: u8, vel: f32, gate: i64, age: u64, inst: &Instrument, sample: &Sample, sr: f32) {
        *self = Voice { on: true, ch, ch_id, key, age, gate: gate.max(1), vel, rng: 0x9E37_79B9 ^ (age as u32).wrapping_mul(2_654_435_761), ..Default::default() };
        match inst {
            Instrument::Sampler(p) => {
                let ratio = sample.rate as f64 / sr as f64 * 2f64.powf((key as f64 - 60.0 + p.tune as f64) / 12.0);
                if p.reverse {
                    self.pos = sample.data.len().saturating_sub(2) as f64;
                    self.inc = -ratio;
                } else {
                    self.inc = ratio;
                }
                self.amp.start(&Adsr { a: p.attack, d: 0.0, s: 1.0, r: p.release }, sr);
            }
            Instrument::Synth(p) => {
                let f = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
                let f2 = f * 2f32.powf((p.osc2_semi + p.osc2_detune / 100.0) / 12.0);
                self.dphase = [f / sr, f2 / sr, f * 0.5 / sr];
                self.phase = [0.0, 0.37, 0.0]; // offset osc2 so detuned saws do not start phase-locked
                self.amp.start(&p.amp, sr);
                self.fenv.start(&p.fenv, sr);
            }
        }
    }

    pub fn release(&mut self) {
        self.gate = 1;
    }

    pub fn next(&mut self, inst: &Instrument, sample: &Sample, sr: f32) -> f32 {
        if self.gate != LIVE_GATE {
            self.gate -= 1;
            if self.gate == 0 && !matches!(inst, Instrument::Sampler(p) if p.one_shot) {
                self.amp.release();
                self.fenv.release();
            }
        }
        let out = match inst {
            Instrument::Sampler(_) => {
                let data = &sample.data;
                let idx = self.pos.floor();
                if idx < 0.0 || idx as usize + 1 >= data.len() {
                    self.on = false;
                    return 0.0;
                }
                let i = idx as usize;
                let frac = (self.pos - idx) as f32;
                self.pos += self.inc;
                data[i] + (data[i + 1] - data[i]) * frac
            }
            Instrument::Synth(p) => {
                let [t1, t2, t3] = self.phase;
                let [d1, d2, _] = self.dphase;
                let mut s = osc(p.osc1, t1, d1) * (1.0 - p.osc_mix) + osc(p.osc2, t2, d2) * p.osc_mix;
                s += (t3 * TAU).sin() * p.sub;
                if p.noise > 0.0 {
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 17;
                    self.rng ^= self.rng << 5;
                    s += (self.rng as f32 / u32::MAX as f32 * 2.0 - 1.0) * p.noise;
                }
                for (ph, d) in self.phase.iter_mut().zip(self.dphase) {
                    *ph = (*ph + d).fract();
                }
                let fe = self.fenv.next();
                if self.tick % 8 == 0 {
                    self.svf.set(p.cutoff * 2f32.powf(p.env_amt * fe), p.res, sr);
                }
                self.tick = self.tick.wrapping_add(1);
                let (lp, bp, hp) = self.svf.process(s);
                let f = match p.filter {
                    FilterMode::LowPass => lp,
                    FilterMode::HighPass => hp,
                    FilterMode::BandPass => bp,
                };
                f * p.gain
            }
        };
        let a = self.amp.next();
        if self.amp.stage == Stage::Off {
            self.on = false;
        }
        out * a * self.vel
    }
}
