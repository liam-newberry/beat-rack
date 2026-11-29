use crate::engine::{CHANNELS, Engine, Pattern, STEPS, Sample};
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

const SR: f32 = 44_100.0;

pub const NAMES: [&str; CHANNELS] = ["Kick", "Snare", "Clap", "Closed Hat", "Open Hat", "Tom", "Bass", "Pluck"];

/// Builds a sound of `secs` length from a function of (time, noise).
fn synth(secs: f32, mut f: impl FnMut(f32, f32) -> f32) -> Arc<Sample> {
    let mut seed = 0x1234_5678u32;
    let data = (0..(secs * SR) as usize)
        .map(|i| {
            seed ^= seed << 13; // xorshift noise
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f(i as f32 / SR, seed as f32 / u32::MAX as f32 * 2.0 - 1.0)
        })
        .collect();
    Arc::new(Sample { data, rate: SR })
}

fn sweep(secs: f32, from: f32, to: f32, rate: f32, decay: f32) -> Arc<Sample> {
    let mut phase = 0.0;
    synth(secs, move |t, _| {
        phase += (to + (from - to) * (-t * rate).exp()) / SR;
        (phase * TAU).sin() * (-t * decay).exp()
    })
}

fn hat(secs: f32, decay: f32) -> Arc<Sample> {
    let mut prev = 0.0;
    synth(secs, move |t, n| {
        let hp = n - prev; // crude high-pass
        prev = n;
        hp * 0.4 * (-t * decay).exp()
    })
}

fn saw(secs: f32, freq: f32, decay: f32, cutoff: f32) -> Arc<Sample> {
    let a = 1.0 - (-TAU * cutoff / SR).exp();
    let mut lp = 0.0;
    synth(secs, move |t, _| {
        lp += a * (((t * freq) % 1.0) * 2.0 - 1.0 - lp);
        lp * 0.7 * (-t * decay).exp()
    })
}

pub fn defaults() -> [Arc<Sample>; CHANNELS] {
    [
        sweep(0.5, 160.0, 45.0, 30.0, 7.0),
        synth(0.25, |t, n| n * 0.6 * (-t * 18.0).exp() + (t * 185.0 * TAU).sin() * 0.5 * (-t * 30.0).exp()),
        synth(0.3, |t, n| {
            let burst = if t < 0.03 { (-(t % 0.01) * 300.0).exp() } else { (-(t - 0.03) * 15.0).exp() };
            n * 0.7 * burst
        }),
        hat(0.08, 60.0),
        hat(0.45, 9.0),
        sweep(0.35, 220.0, 110.0, 12.0, 9.0),
        saw(0.4, 55.0, 5.0, 900.0),
        saw(0.35, 440.0, 10.0, 3000.0),
    ]
}

pub fn load_wav(path: &Path) -> Result<Arc<Sample>, hound::Error> {
    let mut r = hound::WavReader::open(path)?;
    let spec = r.spec();
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|s| s as f32 / scale)).collect::<Result<_, _>>()?
        }
    };
    let n = spec.channels.max(1) as usize;
    let data = raw.chunks(n).map(|f| f.iter().sum::<f32>() / n as f32).collect();
    Ok(Arc::new(Sample { data, rate: spec.sample_rate as f32 }))
}

/// Renders `bars` loops of the pattern offline with the same engine as live playback.
pub fn export_wav(path: &Path, samples: &[Arc<Sample>; CHANNELS], mut pattern: Pattern, bars: usize) -> Result<(), hound::Error> {
    pattern.playing = true;
    let mut engine = Engine::new(SR, samples.clone(), pattern);
    let frames = (SR as f64 * 60.0 / pattern.bpm.max(1.0) as f64 / 4.0 * (STEPS * bars) as f64) as usize;
    let mut buf = vec![0.0; frames * 2];
    engine.render(&mut buf);

    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec)?;
    for s in buf {
        w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)?;
    }
    w.finalize()
}
