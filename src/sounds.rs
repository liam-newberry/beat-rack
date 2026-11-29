use crate::engine::{Engine, Snapshot};
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

const SR: f32 = 44_100.0;

/// A mono sound and the rate it was recorded at; playback resamples to the device rate.
pub struct Sample {
    pub data: Vec<f32>,
    pub rate: f32,
}

pub const BUILTINS: [&str; 8] = ["Kick", "Snare", "Clap", "Closed Hat", "Open Hat", "Tom", "Rim", "808"];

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

pub fn builtin(name: &str) -> Option<Arc<Sample>> {
    Some(match name {
        "Kick" => sweep(0.5, 160.0, 45.0, 30.0, 7.0),
        "Snare" => synth(0.25, |t, n| n * 0.6 * (-t * 18.0).exp() + (t * 185.0 * TAU).sin() * 0.5 * (-t * 30.0).exp()),
        "Clap" => synth(0.3, |t, n| {
            let burst = if t < 0.03 { (-(t % 0.01) * 300.0).exp() } else { (-(t - 0.03) * 15.0).exp() };
            n * 0.7 * burst
        }),
        "Closed Hat" => hat(0.08, 60.0),
        "Open Hat" => hat(0.45, 9.0),
        "Tom" => sweep(0.35, 220.0, 110.0, 12.0, 9.0),
        "Rim" => synth(0.05, |t, n| ((t * 1700.0 * TAU).sin() * 0.6 + n * 0.3) * (-t * 90.0).exp()),
        "808" => sweep(1.4, 90.0, 55.0, 25.0, 2.2),
        _ => return None,
    })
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

/// Renders the song (or the current pattern once) plus a reverb tail, with the same engine as live playback.
pub fn export_wav(path: &Path, snap: Arc<Snapshot>, song: bool, pattern: usize, bits: u16) -> Result<f32, String> {
    let mut engine = Engine::new(SR, snap, None);
    engine.looping = false;
    engine.play(song, pattern, 0.0);
    let frames = (engine.loop_len() * engine.samples_per_step() + 2.5 * SR as f64) as usize;

    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: bits, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    let scale = ((1i64 << (bits - 1)) - 1) as f32;
    let mut buf = vec![0.0f32; 4096 * 2];
    let mut done = 0;
    while done < frames {
        let n = (frames - done).min(4096);
        engine.render(&mut buf[..n * 2]);
        engine.to_free.clear(); // offline: nothing real-time to protect
        for &s in &buf[..n * 2] {
            w.write_sample((s.clamp(-1.0, 1.0) * scale) as i32).map_err(|e| e.to_string())?;
        }
        done += n;
    }
    w.finalize().map_err(|e| e.to_string())?;
    Ok(frames as f32 / SR)
}
