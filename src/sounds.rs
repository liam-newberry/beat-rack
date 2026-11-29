use crate::engine::{Engine, Snapshot};
use std::path::Path;
use std::sync::Arc;

const SR: f32 = 44_100.0;

/// A mono sound and the rate it was recorded at; playback resamples to the device rate.
pub struct Sample {
    pub data: Vec<f32>,
    pub rate: f32,
}

/// A built-in kit sound, "Kit/Sound" (see `kits`).
pub fn builtin(name: &str) -> Option<Arc<Sample>> {
    crate::kits::render(name)
}

pub fn load_wav(path: &Path) -> Result<Arc<Sample>, hound::Error> {
    decode_wav(hound::WavReader::open(path)?)
}

/// Mixes any WAV down to mono f32.
pub fn decode_wav<R: std::io::Read>(mut r: hound::WavReader<R>) -> Result<Arc<Sample>, hound::Error> {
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
