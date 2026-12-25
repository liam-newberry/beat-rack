use crate::fx::Svf;
use crate::project::{Adsr, FilterMode, Instrument, LfoShape, LfoTarget, SLICE_ROOT, Wave};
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

    /// Moves a freshly started envelope on by `frames`, as if the note had sounded that long.
    fn advance(&mut self, mut frames: f32) {
        if self.stage == Stage::Attack {
            let left = (1.0 - self.level) / self.a_inc;
            if frames < left {
                self.level += frames * self.a_inc;
                return;
            }
            frames -= left;
            self.level = 1.0;
            self.stage = Stage::Decay;
        }
        if self.stage == Stage::Decay {
            self.level = self.s + (self.level - self.s) * self.d_coef.powf(frames);
            if (self.level - self.s).abs() < 1e-4 {
                self.level = self.s;
                self.stage = if self.s < 1e-4 {
                    Stage::Off
                } else {
                    Stage::Sustain
                };
            }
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
                    self.stage = if self.s < 1e-4 {
                        Stage::Off
                    } else {
                        Stage::Sustain
                    };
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

const WT_LEN: usize = 2048;
/// Waveforms the position morphs through: sine, soft, organ, bright.
const WT_FRAMES: usize = 4;
/// Versions of each frame with 512, 256, … 1 harmonics, so high notes don't alias.
const WT_LEVELS: usize = 10;

/// Builds the wavetables on first use. Call once off the audio thread before playing.
pub fn wavetables() -> &'static [f32] {
    static TABLES: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| {
        let sine: Vec<f32> = (0..WT_LEN)
            .map(|i| (i as f32 * TAU / WT_LEN as f32).sin())
            .collect();
        let amp = |frame: usize, k: usize| -> f32 {
            match frame {
                0 => (k == 1) as u8 as f32,
                1 => {
                    if k % 2 == 1 {
                        1.0 / (k * k) as f32
                    } else {
                        0.0
                    }
                }
                2 => {
                    if [1, 2, 3, 4, 6, 8].contains(&k) {
                        0.5
                    } else {
                        0.0
                    }
                }
                _ => (if (6..=10).contains(&k) { 3.0 } else { 1.0 }) / k as f32,
            }
        };
        let mut out = vec![0.0f32; WT_FRAMES * WT_LEVELS * WT_LEN];
        for (f, frame) in out.chunks_mut(WT_LEVELS * WT_LEN).enumerate() {
            let mut sum = vec![0.0f32; WT_LEN];
            // From the fewest harmonics up, each level adding to the one before.
            let mut added = 0;
            for level in (0..WT_LEVELS).rev() {
                for k in added + 1..=(512 >> level) {
                    let a = amp(f, k);
                    if a != 0.0 {
                        sum.iter_mut()
                            .enumerate()
                            .for_each(|(i, x)| *x += a * sine[(k * i) % WT_LEN]);
                    }
                }
                added = 512 >> level;
                frame[level * WT_LEN..(level + 1) * WT_LEN].copy_from_slice(&sum);
            }
            let peak = sum.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
            frame.iter_mut().for_each(|x| *x /= peak);
        }
        out
    })
}

fn wavetable(pos: f32, t: f32, dt: f32) -> f32 {
    let tables = wavetables();
    // The first level whose top harmonic stays under half the sample rate.
    let level = (0..WT_LEVELS - 1)
        .find(|&l| (512 >> l) as f32 * dt <= 0.5)
        .unwrap_or(WT_LEVELS - 1);
    let at = pos.clamp(0.0, 1.0) * (WT_FRAMES - 1) as f32;
    let (frame, mix) = (at as usize, at.fract());
    let x = t * WT_LEN as f32;
    let (i, f) = (x as usize % WT_LEN, x.fract());
    let read = |frame: usize| {
        let table = &tables[(frame * WT_LEVELS + level) * WT_LEN..][..WT_LEN];
        table[i] + (table[(i + 1) % WT_LEN] - table[i]) * f
    };
    let a = read(frame);
    if mix > 0.0 {
        a + (read(frame + 1) - a) * mix
    } else {
        a
    }
}

/// Band-limited (PolyBLEP) oscillator sample at phase `t` in [0, 1).
fn osc(wave: Wave, t: f32, dt: f32, pos: f32) -> f32 {
    match wave {
        Wave::Wavetable => wavetable(pos, t, dt),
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
const MAX_UNISON: usize = 7;

fn lfo_value(shape: LfoShape, t: f32) -> f32 {
    match shape {
        LfoShape::Sine => (t * TAU).sin(),
        LfoShape::Triangle => 4.0 * (t - 0.5).abs() - 1.0,
        LfoShape::Square => {
            if t < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        LfoShape::Saw => 2.0 * t - 1.0,
    }
}

/// How long a sampler loop's seam is crossfaded.
// shortcut: fixed length; add a sampler control if some loop needs a longer or shorter one.
const LOOP_FADE_SECS: f64 = 0.02;

/// A sustain loop over frames [start, end) of the sample. Its last `fade` frames blend into the
/// audio just before `start`, which leads into where playback jumps back to, so the seam doesn't
/// click. A loop of whole periods sounds exactly as it would without the blend.
#[derive(Clone, Copy, Default)]
struct Loop {
    start: f64,
    end: f64,
    fade: f64,
}

impl Loop {
    /// The loop over frames [a, b) of audio that begins at `begin`.
    fn new(begin: f64, a: f64, b: f64, rate: f32) -> Self {
        // The last frame is only read to interpolate towards.
        let end = b - 1.0;
        // shortcut: a loop from the audio's first frame has nothing before it to blend with, so its
        // seam is left as is (blending inside the loop would shorten it); add a short dip there if
        // such loops click.
        let fade = (LOOP_FADE_SECS * rate as f64)
            .min((end - a) / 2.0)
            .min(a - begin);
        Loop {
            start: a,
            end,
            fade,
        }
    }
}

/// Where a new note glides from: the channel's previous note, over `secs`.
#[derive(Clone, Copy)]
pub struct Glide {
    pub from_key: u8,
    pub secs: f32,
}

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
    begin: f64,
    end: f64,
    /// Pitch multiplier that eases to 1.0 for glides.
    ratio: f32,
    ratio_coef: f32,
    lfo_phase: f32,
    phase: [[f32; MAX_UNISON]; 2],
    detune: [f32; MAX_UNISON],
    voices: usize,
    sub_phase: f32,
    dphase: [f32; 3],
    rng: u32,
    svf: Svf,
    /// The sampler's filter for the right channel.
    svf_r: Svf,
    /// A loop in the sample, repeated until the note is released.
    looped: Option<Loop>,
    /// Inside a loop's crossfade, which finishes even if the note is released meanwhile.
    fading: bool,
    /// The sampler's pitch envelope: 1 at the note's start, falling by `penv_coef` per frame.
    penv: f32,
    penv_coef: f32,
    tick: u32,
    /// The key is up but the sustain pedal holds the note.
    pub pedaled: bool,
    /// Stop: a quick fade-out (1 → 0) that overrides the note's own release; 0 = not stopping.
    choke: f32,
    /// The note's own pitch offset (a frequency ratio) and pan.
    pub tune: f32,
    pub pan: f32,
}

impl Voice {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        ch: usize,
        ch_id: u32,
        key: u8,
        vel: f32,
        gate: i64,
        age: u64,
        inst: &Instrument,
        sample: &Sample,
        sr: f32,
        glide: Option<Glide>,
    ) {
        *self = Voice {
            on: true,
            ch,
            ch_id,
            key,
            age,
            gate: gate.max(1),
            vel,
            ratio: 1.0,
            tune: 1.0,
            voices: 1,
            rng: 0x9E37_79B9 ^ (age as u32).wrapping_mul(2_654_435_761),
            ..Default::default()
        };
        if let Some(g) = glide.filter(|g| g.secs > 0.0 && g.from_key != key) {
            self.ratio = 2f32.powf((g.from_key as f32 - key as f32) / 12.0);
            self.ratio_coef = (-6.9 / (g.secs * sr)).exp();
        }
        let len = sample.data.len() as f64;
        match inst {
            // Plugins make their own voices; the engine sends them MIDI instead.
            Instrument::Plugin(_) => self.on = false,
            Instrument::Sampler(p) => {
                // Multi-sample instruments play the nearest recorded note, pitched only the last few semitones.
                let zone = sample.zone(key, vel, age);
                let (begin, end, root) = zone.map_or((0.0, len, 60.0), |z| {
                    (
                        z.start as f64,
                        z.end as f64,
                        z.key as f64 - z.cents as f64 / 100.0,
                    )
                });
                let (begin, end) = if zone.is_none() && len >= 2. {
                    let lo = (p.trim_start.clamp(0., 1.) as f64 * len)
                        .round()
                        .min(len - 2.);
                    let hi = if p.trim_end > 0. {
                        (p.trim_end as f64 * len).round().clamp(lo + 2., len)
                    } else {
                        len
                    };
                    (lo, hi)
                } else {
                    (begin, end)
                };
                let ratio = sample.rate as f64 / sr as f64
                    * 2f64.powf((key as f64 - root + p.tune as f64) / 12.0);
                if p.reverse {
                    self.pos = (end - 2.0).max(begin);
                    self.inc = -ratio;
                } else {
                    self.pos = begin;
                    self.inc = ratio;
                }
                self.begin = begin;
                self.end = end;
                // The instrument file's loop wins; otherwise the channel's, for gated forward notes.
                self.looped = match zone.and_then(|z| z.looped) {
                    Some((a, b)) => Some((begin + a as f64, begin + b as f64)),
                    None => (p.looping && !p.one_shot).then(|| {
                        let to = if p.loop_end > p.loop_start {
                            p.loop_end.min(1.0)
                        } else {
                            1.0
                        };
                        (
                            begin + (end - begin) * p.loop_start.clamp(0.0, 1.0) as f64,
                            begin + (end - begin) * to as f64,
                        )
                    }),
                }
                // At least a few frames long, or the position could never get back inside it.
                .filter(|(a, b)| !p.reverse && b - a >= 4.0)
                .map(|(a, b)| Loop::new(begin, a, b, sample.rate));
                if p.pitch_env != 0.0 {
                    (self.penv, self.penv_coef) = (1.0, decay_coef(p.pitch_decay, sr));
                }
                let (attack, release) = zone.map_or((None, None), |z| (z.attack, z.release));
                self.amp.start(
                    &Adsr {
                        a: attack.unwrap_or(p.attack),
                        d: 0.0,
                        s: 1.0,
                        r: release.unwrap_or(p.release),
                    },
                    sr,
                );
            }
            Instrument::Slicer(p) => {
                let i = key.wrapping_sub(SLICE_ROOT) as usize;
                let Some(&from) = p.slices.get(i) else {
                    self.on = false;
                    return;
                };
                self.pos = from as f64;
                self.end = p.slices.get(i + 1).map_or(len, |&e| e as f64).min(len);
                self.inc = sample.rate as f64 / sr as f64 * 2f64.powf(p.tune as f64 / 12.0);
                self.amp.start(
                    &Adsr {
                        a: 0.0005,
                        d: 0.0,
                        s: 1.0,
                        r: 0.012,
                    },
                    sr,
                );
            }
            Instrument::Synth(p) => {
                let f = 440.0 * 2f32.powf((key as f32 - 69.0) / 12.0);
                let f2 = f * 2f32.powf((p.osc2_semi + p.osc2_detune / 100.0) / 12.0);
                self.dphase = [f / sr, f2 / sr, f * 0.5 / sr];
                self.voices = (p.unison as usize).clamp(1, MAX_UNISON);
                for i in 0..self.voices {
                    // Spread evenly across ±detune/2, with staggered start phases so the stack doesn't flange.
                    let spread = if self.voices > 1 {
                        i as f32 / (self.voices - 1) as f32 - 0.5
                    } else {
                        0.0
                    };
                    self.detune[i] = 2f32.powf(spread * p.unison_detune / 1200.0);
                    self.phase[0][i] = (i as f32 * 0.37).fract();
                    self.phase[1][i] = (i as f32 * 0.61 + 0.37).fract();
                }
                self.amp.start(&p.amp, sr);
                self.fenv.start(&p.fenv, sr);
            }
        }
    }

    #[cfg(test)]
    pub fn pos_frames(&self) -> f64 {
        self.pos
    }

    pub fn release(&mut self) {
        self.gate = 1;
    }

    /// Moves a just-started note on by `frames`, as if it had sounded that long: its envelopes
    /// are part-way through, and a sample is part-way along. Used when a song resumes inside a note.
    pub fn fast_forward(&mut self, frames: f32) {
        self.amp.advance(frames);
        self.fenv.advance(frames);
        self.penv *= self.penv_coef.powf(frames);
        self.ratio = 1.0 + (self.ratio - 1.0) * self.ratio_coef.powf(frames);
        self.pos += self.inc * frames as f64;
        if let Some(lp) = self.looped
            && self.pos >= lp.end
        {
            self.pos = lp.start + (self.pos - lp.start).rem_euclid(lp.end - lp.start);
        }
    }

    /// Cuts the note in about 20 ms, whatever its release (and for one-shot samples, which
    /// otherwise play out in full).
    pub fn choke(&mut self) {
        // One that is fading already carries on: starting over would make it louder again.
        if self.choke == 0.0 {
            self.choke = 1.0;
        }
    }

    /// The next (left, right) frame; synths and mono samples give the same on both sides.
    /// `bend` is the pitch wheel as a frequency ratio.
    pub fn next(&mut self, inst: &Instrument, sample: &Sample, sr: f32, bend: f32) -> (f32, f32) {
        if self.gate != LIVE_GATE {
            self.gate -= 1;
            if self.gate == 0 && !matches!(inst, Instrument::Sampler(p) if p.one_shot) {
                self.amp.release();
                self.fenv.release();
            }
        }
        if self.ratio != 1.0 {
            self.ratio = 1.0 + (self.ratio - 1.0) * self.ratio_coef;
            if (self.ratio - 1.0).abs() < 1e-5 {
                self.ratio = 1.0;
            }
        }
        let mut gain = 1.0;
        let out = match inst {
            Instrument::Plugin(_) => {
                self.on = false;
                return (0.0, 0.0);
            }
            Instrument::Sampler(_) | Instrument::Slicer(_) => {
                let (data, right) = (&sample.data, sample.right());
                let sampler = if let Instrument::Sampler(p) = inst {
                    Some(p)
                } else {
                    None
                };
                let now = self.pos;
                if now.floor() < self.begin || now.floor() + 1.0 >= self.end.min(data.len() as f64)
                {
                    self.on = false;
                    return (0.0, 0.0);
                }
                let mut pitch = self.ratio * bend;
                if self.penv > 1e-4 {
                    pitch *= 2f32.powf(sampler.map_or(0.0, |p| p.pitch_env) * self.penv / 12.0);
                    self.penv *= self.penv_coef;
                }
                self.pos += self.inc * pitch as f64;
                // (weight, position) of the audio the loop's seam is blending into.
                let mut blend = None;
                if let Some(lp) = self.looped {
                    // One-shots ignore note-off, so only gated notes ever leave the loop.
                    let held = self.amp.stage != Stage::Release || self.fading;
                    let len = lp.end - lp.start;
                    if held && now >= lp.end - lp.fade && now < lp.end {
                        self.fading = true;
                        blend = Some(((now - lp.end) / lp.fade + 1.0, now - len));
                    }
                    if held && self.pos >= lp.end {
                        self.pos = lp.start + (self.pos - lp.start).rem_euclid(len);
                        self.fading = false;
                    }
                }
                let at = |d: &[f32], pos: f64| {
                    let (i, frac) = (pos as usize, pos.fract() as f32);
                    d[i] + (d[i + 1] - d[i]) * frac
                };
                let (mut l, mut r) = (at(data, now), at(right, now));
                if let Some((w, from)) = blend {
                    l += (at(data, from) - l) * w as f32;
                    r += (at(right, from) - r) * w as f32;
                }
                match sampler.filter(|p| p.cutoff > 0.0) {
                    Some(p) => {
                        if self.tick.is_multiple_of(32) {
                            self.svf.set(p.cutoff, p.res, sr);
                            self.svf_r.set(p.cutoff, p.res, sr);
                        }
                        self.tick = self.tick.wrapping_add(1);
                        (self.svf.process(l).0, self.svf_r.process(r).0)
                    }
                    None => (l, r),
                }
            }
            Instrument::Synth(p) => {
                let lfo = if p.lfo_target != LfoTarget::Off && p.lfo_depth != 0.0 {
                    self.lfo_phase = (self.lfo_phase + p.lfo_rate / sr).fract();
                    lfo_value(p.lfo_shape, self.lfo_phase)
                } else {
                    0.0
                };
                let mut pitch = self.ratio * bend;
                let mut cutoff_oct = 0.0;
                match p.lfo_target {
                    LfoTarget::Pitch => pitch *= 2f32.powf(p.lfo_depth * lfo / 12.0),
                    LfoTarget::Cutoff => cutoff_oct = p.lfo_depth * lfo,
                    LfoTarget::Volume => {
                        gain = 1.0 - p.lfo_depth.clamp(0.0, 1.0) * (0.5 - 0.5 * lfo)
                    }
                    LfoTarget::Off => {}
                }
                let [d1, d2, d3] = self.dphase;
                let (mut o1, mut o2) = (0.0, 0.0);
                for i in 0..self.voices {
                    let (a, b) = (d1 * pitch * self.detune[i], d2 * pitch * self.detune[i]);
                    let ph = if p.fm > 0.0 {
                        (self.phase[0][i] + p.fm * (self.phase[1][i] * TAU).sin()).rem_euclid(1.0)
                    } else {
                        self.phase[0][i]
                    };
                    o1 += osc(p.osc1, ph, a, p.wt_pos);
                    o2 += osc(p.osc2, self.phase[1][i], b, p.wt_pos);
                    self.phase[0][i] = (self.phase[0][i] + a).fract();
                    self.phase[1][i] = (self.phase[1][i] + b).fract();
                }
                let norm = 1.0 / (self.voices as f32).sqrt();
                let mut s = (o1 * (1.0 - p.osc_mix) + o2 * p.osc_mix) * norm;
                s += (self.sub_phase * TAU).sin() * p.sub;
                self.sub_phase = (self.sub_phase + d3 * pitch).fract();
                if p.noise > 0.0 {
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 17;
                    self.rng ^= self.rng << 5;
                    s += (self.rng as f32 / u32::MAX as f32 * 2.0 - 1.0) * p.noise;
                }
                let fe = self.fenv.next();
                if self.tick.is_multiple_of(8) {
                    self.svf
                        .set(p.cutoff * 2f32.powf(p.env_amt * fe + cutoff_oct), p.res, sr);
                }
                self.tick = self.tick.wrapping_add(1);
                let (lp, bp, hp) = self.svf.process(s);
                let f = match p.filter {
                    FilterMode::LowPass => lp,
                    FilterMode::HighPass => hp,
                    FilterMode::BandPass => bp,
                };
                (f * p.gain, f * p.gain)
            }
        };
        let a = self.amp.next();
        if self.amp.stage == Stage::Off {
            self.on = false;
        }
        let mut g = a * self.vel * gain;
        if self.choke > 0.0 {
            self.choke *= 0.992;
            if self.choke < 1e-3 {
                self.on = false;
            }
            g *= self.choke;
        }
        (out.0 * g, out.1 * g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wavetables_morph_and_stay_band_limited() {
        let dt = 1.0 / 1024.0;
        let at = |pos: f32, t: f32| wavetable(pos, t, dt);
        assert!((at(0.0, 0.25) - 1.0).abs() < 1e-3, "position 0 is a sine");
        let bright = (0..1024)
            .map(|i| (at(1.0, i as f32 * dt) - at(0.0, i as f32 * dt)).abs())
            .fold(0.0f32, f32::max);
        assert!(bright > 0.3, "{bright}");
        // A very high note keeps only its fundamental, whatever the frame.
        let top = wavetable(1.0, 0.25, 0.4);
        for i in 0..16 {
            let t = i as f32 / 16.0;
            let (x, want) = (wavetable(1.0, t, 0.4), top * (t * TAU).sin());
            assert!((x - want).abs() < 1e-3, "{x} vs {want}");
        }
    }

    /// 441 Hz at 44.1 kHz: 100 frames a period.
    fn cosine(n: usize) -> f32 {
        (n as f32 * TAU / 100.0).cos()
    }

    /// A note on a 4000-frame cosine looping over frames [a, b), released after `gate` frames.
    fn play_loop(a: usize, b: usize, gate: i64, frames: usize) -> Vec<f32> {
        let len = 4000;
        let sample = Sample {
            data: (0..len).map(cosine).collect(),
            rate: 44_100.0,
            zones: vec![],
            right: vec![],
        };
        let inst = Instrument::Sampler(crate::project::SamplerParams {
            one_shot: false,
            looping: true,
            loop_start: a as f32 / len as f32,
            loop_end: b as f32 / len as f32,
            ..crate::project::SamplerParams::new("")
        });
        let mut v = Voice::default();
        v.start(0, 1, 60, 1.0, gate, 0, &inst, &sample, 44_100.0, None);
        (0..frames)
            .map(|_| v.next(&inst, &sample, 44_100.0, 1.0).0)
            .collect()
    }

    #[test]
    fn trim_plays_only_the_selected_range_in_both_directions() {
        let sample = Sample {
            data: vec![0.5; 1000],
            right: vec![],
            rate: 44100.,
            zones: vec![],
        };
        for reverse in [false, true] {
            let inst = Instrument::Sampler(crate::project::SamplerParams {
                trim_start: 0.2,
                trim_end: 0.6,
                reverse,
                ..crate::project::SamplerParams::new("")
            });
            let mut v = Voice::default();
            v.start(0, 1, 60, 1., 1000, 0, &inst, &sample, 44100., None);
            assert_eq!((v.begin, v.end), (200., 600.));
            assert_eq!(v.pos, if reverse { 598. } else { 200. });
            for _ in 0..401 {
                v.next(&inst, &sample, 44100., 1.);
            }
            assert!(!v.on);
        }
    }

    fn biggest_step(out: &[f32]) -> f32 {
        out.windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn sampler_loop_seams_crossfade() {
        // 10.5 periods: unblended, the seam would jump from -1 straight to 1.
        assert!((cosine(2050) - cosine(1000)).abs() > 1.9);
        // The cosine itself moves at most 0.063 a frame.
        let step = biggest_step(&play_loop(1000, 2051, LIVE_GATE, 8000));
        assert!(step < 0.08, "held: {step}");
        // Released mid-crossfade (it runs from frame 1525 to 2050): the blend still finishes.
        let step = biggest_step(&play_loop(1000, 2051, 1800, 8000));
        assert!(step < 0.08, "released: {step}");
        // Whole periods: the blend changes nothing, so the note is still a pure cosine.
        let out = play_loop(1000, 2001, LIVE_GATE, 8000);
        let err = (0..8000)
            .map(|n| (out[n] - cosine(n)).abs())
            .fold(0.0, f32::max);
        assert!(err < 1e-3, "{err}");
    }
}
