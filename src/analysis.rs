//! Offline estimates for an auditioned sound. The FFT and onset envelope run off the audio thread.
use crate::{meter::spectrum, project::Note, sounds::Sample};
pub struct Estimate {
    pub bpm: Option<u32>,
    pub key: String,
    pub melody: Vec<(f64, f64, u8)>,
}

fn tempo(data: &[f32], rate: f32) -> Option<u32> {
    let hop = (rate / 200.).round().max(1.) as usize;
    let mut last = 0.;
    let env: Vec<f32> = data
        .chunks(hop)
        .map(|x| {
            let level = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            let onset = (level - last).max(0.);
            last = level;
            onset
        })
        .collect();
    // Spread each transient over adjacent frames so fractional beat periods
    // still correlate. Interpolate the peak below for sub-frame precision.
    let env: Vec<f32> = env.windows(3).map(|w| w[0] + 2. * w[1] + w[2]).collect();
    let energy = env.iter().map(|v| v * v).sum::<f32>();
    if energy < 0.0001 {
        return None;
    }
    let mut best = (0.24, None);
    let correlation =
        |lag: usize| env.iter().zip(&env[lag..]).map(|(a, b)| a * b).sum::<f32>() / energy;
    for lag in 2..(env.len() / 2).min((rate * 60. / (65. * hop as f32)) as usize + 2) {
        let bpm = 60. * rate / (lag * hop) as f32;
        if !(64.0..=192.0).contains(&bpm) {
            continue;
        }
        let score = correlation(lag);
        // A multiple of the beat can line up better with integer frames.
        // Prefer the shorter period when the peaks are almost tied.
        if score > best.0 && (best.1.is_none() || score > best.0 * 1.12) {
            let (left, right) = (correlation(lag - 1), correlation(lag + 1));
            if score < left || score < right {
                continue;
            }
            let delta = 0.5 * (right - left) / (2. * score - left - right).max(f32::EPSILON);
            let precise = (60. * rate / ((lag as f32 + delta) * hop as f32)).round() as u32;
            if (65..=190).contains(&precise) {
                best = (score, Some(precise));
            }
        }
    }
    best.1
}

fn key_name(chroma: [f32; 12]) -> String {
    let names = [
        "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
    ];
    let sum = chroma.iter().sum::<f32>();
    if sum < 0.001 || chroma.iter().all(|&v| v < sum * 0.12) {
        return "Unknown".into();
    }
    let mut best = (0., String::from("Unknown"));
    for root in 0..12 {
        if chroma[root] > sum * 0.75 {
            return format!("{} (pitch)", names[root]);
        }
        for (mode, third, scale) in [
            ("major", 4, [0, 2, 4, 5, 7, 9, 11]),
            ("minor", 3, [0, 2, 3, 5, 7, 8, 10]),
        ] {
            let at = |d: usize| chroma[(root + d) % 12];
            let score = scale.into_iter().map(at).sum::<f32>()
                + 0.6 * at(0)
                + 0.5 * at(third)
                + 0.7 * at(0).min(at(third)).min(at(7))
                + 0.45 * at(7);
            if score > best.0 {
                best = (score, format!("{} {mode}", names[root]));
            }
        }
    }
    best.1
}

pub fn analyze(sample: &Sample, cancel: &std::sync::atomic::AtomicBool) -> Estimate {
    let rate = sample.rate;
    let strength = |x: &[f32]| {
        x.iter()
            .take((rate * 60.) as usize)
            .step_by(31)
            .map(|v| v * v)
            .sum::<f32>()
    };
    let channel = if strength(&sample.right) > strength(&sample.data) {
        &sample.right
    } else {
        &sample.data
    };
    let data = &channel[..channel.len().min((rate * 60.) as usize)];
    let bpm = tempo(data, rate);
    let mut chroma = [0.; 12];
    let mut melody: Vec<(f64, f64, u8)> = vec![];
    let n = if rate > 64000. { 8192 } else { 4096 };
    let hop = n / 4;
    let dt = hop as f64 / rate as f64;
    let mut frame = vec![0.; n];
    for (j, start) in (0..data.len()).step_by(hop).enumerate() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let len = (data.len() - start).min(n);
        frame.fill(0.);
        frame[..len].copy_from_slice(&data[start..start + len]);
        let bins = spectrum(&frame);
        let mut loudest = (-54., 0u8);
        for k in 1..bins.len() - 1 {
            let (a, b, c) = (bins[k - 1], bins[k], bins[k + 1]);
            if b < -54. || b <= a || b < c {
                continue;
            }
            let freq = (k as f32 + 0.5 * (a - c) / (a - 2. * b + c)) * rate / n as f32;
            if !(55.0..=2000.).contains(&freq) {
                continue;
            }
            let pitch = (69. + 12. * (freq / 440.).log2()).round() as u8;
            chroma[pitch as usize % 12] += 10f32.powf(b / 20.);
            if b > loudest.0 {
                loudest = (b, pitch);
            }
        }
        if loudest.1 == 0 {
            continue;
        }
        let t = j as f64 * dt;
        if let Some((_, end, key)) = melody.last_mut()
            && *key == loudest.1
            && t - *end < dt * 0.5
        {
            *end = t + dt;
        } else {
            melody.push((t, t + dt, loudest.1));
        }
    }
    melody.retain(|(a, b, _)| b - a >= 0.055);
    Estimate {
        bpm,
        key: key_name(chroma),
        melody,
    }
}

impl Estimate {
    pub fn notes(&self, bpm: f32) -> Vec<Note> {
        let steps = bpm as f64 / 15.;
        self.melody
            .iter()
            .map(|&(a, b, key)| Note::new(a * steps, (b - a) * steps, key, 0.8))
            .collect()
    }
}

#[test]
fn recognizes_pitch_pulses_chords_and_silence() {
    let mut sample = Sample {
        data: vec![0.; 44100 * 4],
        right: vec![],
        rate: 44100.,
        zones: vec![],
    };
    let silent = analyze(&sample, &Default::default());
    assert!(silent.bpm.is_none() && silent.melody.is_empty());
    for (i, x) in sample.data.iter_mut().enumerate() {
        if i % 22050 < 11025 {
            *x = (std::f32::consts::TAU * 440. * i as f32 / 44100.).sin();
        }
    }
    let result = analyze(&sample, &Default::default());
    assert_eq!(result.bpm, Some(120));
    assert_eq!(result.key, "A (pitch)");
    assert_eq!(result.notes(120.)[0].key, 69);
    assert_eq!(
        key_name([1., 0., 0., 0., 1., 0., 0., 1., 0., 0., 0., 0.]),
        "C major"
    );
}

#[test]
fn fractional_tempo_and_minor_triad() {
    for rate in [44100, 48000] {
        for bpm in [87, 123, 137, 173] {
            let mut samples = vec![0.; rate * 8];
            for beat in 0..32 {
                if let Some(x) = samples.get_mut(beat * 60 * rate / bpm) {
                    *x = 1.;
                }
            }
            assert_eq!(tempo(&samples, rate as f32), Some(bpm as u32));
        }
    }
    assert_eq!(
        key_name([1., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 0.]),
        "C minor"
    );
    assert_eq!(key_name([1.; 12]), "Unknown");
}
