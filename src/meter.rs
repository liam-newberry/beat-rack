//! Loudness (ITU-R BS.1770, in LUFS) and the spectrum of the master output.

use std::f64::consts::PI;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Audio-thread half: K-weights the master and sums its power into 100 ms blocks. No allocation.
pub struct Weighting {
    stages: [[Biquad; 2]; 2],
    sum: f64,
    count: usize,
    block: usize,
}

impl Weighting {
    pub fn new(sr: f64) -> Self {
        // The standard's two filters (a high shelf, then a high-pass), computed for any sample rate.
        let k = (PI * 1_681.974_450_955_532 / sr).tan();
        let (q, vh) = (0.7071752369554196, 10f64.powf(3.99984385397 / 20.0));
        let vb = vh.powf(0.499666774155);
        let a0 = 1.0 + k / q + k * k;
        let shelf = Biquad {
            b: [
                (vh + vb * k / q + k * k) / a0,
                2.0 * (k * k - vh) / a0,
                (vh - vb * k / q + k * k) / a0,
            ],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        };
        let k = (PI * 38.13547087613982 / sr).tan();
        let q = 0.5003270373238773;
        let a0 = 1.0 + k / q + k * k;
        let high = Biquad {
            b: [1.0, -2.0, 1.0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        };
        Weighting {
            stages: [[shelf, high]; 2],
            sum: 0.0,
            count: 0,
            block: ((sr * 0.1) as usize).max(1),
        }
    }

    /// Returns the weighted mean-square power (both channels summed) each time a block fills.
    pub fn push(&mut self, l: f32, r: f32) -> Option<f32> {
        for (stage, x) in self.stages.iter_mut().zip([l, r]) {
            let y = stage[0].process(x as f64);
            let y = stage[1].process(y);
            self.sum += y * y;
        }
        self.count += 1;
        (self.count == self.block).then(|| {
            let power = (self.sum / self.block as f64) as f32;
            (self.sum, self.count) = (0.0, 0);
            power
        })
    }
}

fn lufs(power: f32) -> f32 {
    -0.691 + 10.0 * power.max(1e-12).log10()
}

fn mean(x: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = x.fold((0.0f64, 0usize), |(s, n), x| (s + x as f64, n + 1));
    (n > 0).then_some((sum / n as f64) as f32)
}

/// UI-thread half: the blocks since the last reset.
#[derive(Default)]
pub struct Loudness {
    blocks: Vec<f32>,
}

impl Loudness {
    pub fn push(&mut self, power: f32) {
        self.blocks.push(power);
    }

    pub fn reset(&mut self) {
        self.blocks.clear();
    }

    /// Loudness of the last `n` blocks: 4 = momentary (400 ms), 30 = short-term (3 s).
    pub fn last(&self, n: usize) -> Option<f32> {
        (self.blocks.len() >= n)
            .then(|| mean(self.blocks[self.blocks.len() - n..].iter().copied()).map(lufs))
            .flatten()
    }

    /// Gated loudness of everything: 400 ms windows, leaving out near-silence and passages more
    /// than 10 LU under the rest.
    pub fn integrated(&self) -> Option<f32> {
        let windows = || {
            self.blocks
                .windows(4)
                .filter_map(|w| mean(w.iter().copied()))
                .filter(|&p| lufs(p) > -70.0)
        };
        let gate = lufs(mean(windows())?) - 10.0;
        mean(windows().filter(|&p| lufs(p) > gate)).map(lufs)
    }
}

/// Levels in dB of `data` (a power-of-two length) at each frequency bin up to half the rate;
/// a full-scale sine reads about 0.
pub fn spectrum(data: &[f32]) -> Vec<f32> {
    let n = data.len();
    debug_assert!(n.is_power_of_two());
    let mut re: Vec<f32> = data
        .iter()
        .enumerate()
        .map(|(i, &x)| x * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()))
        .collect();
    let mut im = vec![0.0f32; n];
    // Radix-2 FFT: bit-reversal, then butterflies.
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
        }
    }
    let roots: Vec<_> = (0..n / 2)
        .map(|k| (-std::f32::consts::TAU * k as f32 / n as f32).sin_cos())
        .collect();
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (s, c) = roots[k * (n / len)];
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        len *= 2;
    }
    (0..n / 2)
        .map(|i| {
            20.0 * ((re[i] * re[i] + im[i] * im[i]).sqrt() * 4.0 / n as f32)
                .max(1e-9)
                .log10()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_matches_the_standard() {
        // A full-scale 997 Hz sine reads -3.01 LUFS in one channel and 0 in both.
        for (right, want) in [(0.0, -3.01), (1.0, 0.0)] {
            let mut w = Weighting::new(48_000.0);
            let mut l = Loudness::default();
            for i in 0..48_000 * 4 {
                let x = (i as f64 * 997.0 * 2.0 * PI / 48_000.0).sin() as f32;
                if let Some(p) = w.push(x, x * right) {
                    l.push(p);
                }
            }
            for got in [l.last(4), l.last(30), l.integrated()] {
                assert!((got.unwrap() - want).abs() < 0.1, "{got:?} vs {want}");
            }
            // Silence afterwards doesn't pull the gated figure down.
            (0..100).for_each(|_| l.push(0.0));
            assert!((l.integrated().unwrap() - want).abs() < 0.3);
        }
    }

    #[test]
    fn spectrum_peaks_at_the_tone() {
        let data: Vec<f32> = (0..2048)
            .map(|i| (std::f32::consts::TAU * 100.0 * i as f32 / 2048.0).sin())
            .collect();
        let s = spectrum(&data);
        let peak = (0..s.len()).max_by(|&a, &b| s[a].total_cmp(&s[b])).unwrap();
        assert_eq!(peak, 100);
        assert!(
            s[100].abs() < 0.5 && s[400] < -80.0,
            "{} {}",
            s[100],
            s[400]
        );
    }
}
