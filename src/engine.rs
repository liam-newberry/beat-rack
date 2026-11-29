use std::sync::Arc;

pub const CHANNELS: usize = 8;
pub const STEPS: usize = 16;

/// A mono sound and the rate it was recorded at; playback resamples to the device rate.
pub struct Sample {
    pub data: Vec<f32>,
    pub rate: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Channel {
    pub steps: [bool; STEPS],
    pub vol: f32,
    pub pan: f32,
    pub pitch: f32, // semitones
    pub mute: bool,
}

/// Plain Copy data so the UI can hand the audio thread a full snapshot without allocating.
#[derive(Clone, Copy, PartialEq)]
pub struct Pattern {
    pub channels: [Channel; CHANNELS],
    pub bpm: f32,
    pub master: f32,
    pub playing: bool,
}

impl Default for Pattern {
    fn default() -> Self {
        let ch = Channel { steps: [false; STEPS], vol: 0.8, pan: 0.0, pitch: 0.0, mute: false };
        let mut p = Pattern { channels: [ch; CHANNELS], bpm: 120.0, master: 0.8, playing: false };
        // A starter beat: kick, snare, closed hat, bass.
        for (c, steps) in [(0, &[0, 4, 8, 12][..]), (1, &[4, 12]), (3, &[0, 2, 4, 6, 8, 10, 12, 14]), (6, &[0, 3, 6, 10])] {
            for &s in steps {
                p.channels[c].steps[s] = true;
            }
        }
        p
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    pos: f64,
    inc: f64,
    on: bool,
}

pub struct Engine {
    sr: f32,
    pub pattern: Pattern,
    pub samples: [Arc<Sample>; CHANNELS],
    voices: [Voice; CHANNELS],
    step: usize,
    until_next: f64,
}

impl Engine {
    pub fn new(sr: f32, samples: [Arc<Sample>; CHANNELS], pattern: Pattern) -> Self {
        Engine { sr, pattern, samples, voices: [Voice::default(); CHANNELS], step: 0, until_next: 0.0 }
    }

    pub fn set_pattern(&mut self, p: Pattern) {
        if p.playing && !self.pattern.playing {
            self.step = 0;
            self.until_next = 0.0;
        }
        self.pattern = p;
    }

    /// The step that most recently played.
    pub fn current_step(&self) -> usize {
        (self.step + STEPS - 1) % STEPS
    }

    fn samples_per_step(&self) -> f64 {
        self.sr as f64 * 60.0 / self.pattern.bpm.max(1.0) as f64 / 4.0
    }

    fn trigger(&mut self, step: usize) {
        for (i, ch) in self.pattern.channels.iter().enumerate() {
            if ch.steps[step] && !ch.mute {
                let ratio = self.samples[i].rate / self.sr * 2f32.powf(ch.pitch / 12.0);
                self.voices[i] = Voice { pos: 0.0, inc: ratio as f64, on: true };
            }
        }
    }

    /// Fills interleaved stereo frames. Real-time safe: no allocation, no locks.
    pub fn render(&mut self, out: &mut [f32]) {
        for frame in out.chunks_exact_mut(2) {
            if self.pattern.playing {
                if self.until_next <= 0.0 {
                    self.trigger(self.step);
                    self.step = (self.step + 1) % STEPS;
                    self.until_next += self.samples_per_step();
                }
                self.until_next -= 1.0;
            }
            let (mut l, mut r) = (0.0, 0.0);
            for i in 0..CHANNELS {
                let v = &mut self.voices[i];
                if !v.on {
                    continue;
                }
                let data = &self.samples[i].data;
                let idx = v.pos as usize;
                if idx + 1 >= data.len() {
                    v.on = false;
                    continue;
                }
                let frac = (v.pos - idx as f64) as f32;
                let s = data[idx] + (data[idx + 1] - data[idx]) * frac;
                v.pos += v.inc;
                let ch = &self.pattern.channels[i];
                let angle = (ch.pan + 1.0) * std::f32::consts::FRAC_PI_4; // equal-power pan
                l += s * ch.vol * angle.cos();
                r += s * ch.vol * angle.sin();
            }
            frame[0] = (l * self.pattern.master).tanh();
            frame[1] = (r * self.pattern.master).tanh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_land_on_exact_sample_indices() {
        let impulse = || Arc::new(Sample { data: vec![1.0, 0.0, 0.0], rate: 48_000.0 });
        let mut p = Pattern::default();
        for ch in &mut p.channels {
            ch.steps = [false; STEPS];
        }
        p.channels[0].steps[0] = true;
        p.channels[0].steps[5] = true;
        p.playing = true;
        let mut e = Engine::new(48_000.0, std::array::from_fn(|_| impulse()), p);

        // 120 BPM at 48 kHz: 6000 samples per 16th step, so one bar = 96000 frames.
        let mut out = vec![0.0; 96_000 * 2];
        e.render(&mut out);
        let hits: Vec<usize> = (0..96_000).filter(|&f| out[f * 2] > 0.1).collect();
        assert_eq!(hits, vec![0, 5 * 6000]);
        assert_eq!(e.current_step(), 15);
    }
}
