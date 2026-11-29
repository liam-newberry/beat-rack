use crate::engine::{Engine, Snapshot};
use std::path::Path;
use std::sync::Arc;

const SR: f32 = 44_100.0;

/// A mono sound and the rate it was recorded at; playback resamples to the device rate.
pub struct Sample {
    pub data: Vec<f32>,
    pub rate: f32,
    /// Multi-sample instruments: recorded notes laid end to end in `data`. Empty for plain sounds.
    pub zones: Vec<Zone>,
}

/// One recorded note of a multi-sample instrument: `data[start..end]`, recorded at `key`.
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub key: u8,
    pub loud: bool,
    pub start: usize,
    pub end: usize,
}

/// Velocity above which the loud recordings play (80 of 127, as in the source SFZ).
pub const LOUD_VEL: f32 = 0.63;

impl Sample {
    /// The recording nearest to `key` in the layer `vel` picks (the other layer if that one is empty).
    pub fn zone(&self, key: u8, vel: f32) -> Option<Zone> {
        let loud = vel > LOUD_VEL;
        let near = |want: bool| self.zones.iter().filter(|z| z.loud == want).min_by_key(|z| z.key.abs_diff(key)).copied();
        near(loud).or_else(|| near(!loud))
    }

    /// What the browser plays: for an instrument just its loud middle C, otherwise the sound itself.
    pub fn preview(self: &Arc<Self>) -> Arc<Sample> {
        match self.zone(60, 1.0) {
            Some(z) => Arc::new(Sample { data: self.data[z.start..z.end].to_vec(), rate: self.rate, zones: vec![] }),
            None => self.clone(),
        }
    }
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
    Ok(Arc::new(Sample { data, rate: spec.sample_rate as f32, zones: vec![] }))
}

/// Renders the song (or the current pattern once) plus a reverb tail, with the same engine as live playback.
/// Renders the song (or the current pattern once) plus a reverb tail with the same engine as live
/// playback, handing interleaved stereo chunks to `sink`. Returns the length in seconds.
fn render_offline(snap: Arc<Snapshot>, song: bool, pattern: usize, mut sink: impl FnMut(&[f32]) -> Result<(), String>) -> Result<f32, String> {
    let mut engine = Engine::new(SR, snap, None);
    engine.looping = false;
    engine.play(song, pattern, 0.0);
    let frames = (engine.loop_len() * engine.samples_per_step() + 2.5 * SR as f64) as usize;
    let mut buf = vec![0.0f32; 4096 * 2];
    let mut done = 0;
    while done < frames {
        let n = (frames - done).min(4096);
        engine.render(&mut buf[..n * 2]);
        engine.to_free.clear(); // offline: nothing real-time to protect
        sink(&buf[..n * 2])?;
        done += n;
    }
    Ok(frames as f32 / SR)
}

pub fn export_wav(path: &Path, snap: Arc<Snapshot>, song: bool, pattern: usize, bits: u16) -> Result<f32, String> {
    let spec = hound::WavSpec { channels: 2, sample_rate: SR as u32, bits_per_sample: bits, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    let scale = ((1i64 << (bits - 1)) - 1) as f32;
    let secs = render_offline(snap, song, pattern, |chunk| {
        for &s in chunk {
            w.write_sample((s.clamp(-1.0, 1.0) * scale) as i32).map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    w.finalize().map_err(|e| e.to_string())?;
    Ok(secs)
}

/// 320 kbps stereo MP3 via LAME (LGPL-3.0).
pub fn export_mp3(path: &Path, snap: Arc<Snapshot>, song: bool, pattern: usize) -> Result<f32, String> {
    use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, InterleavedPcm, Quality};
    let mut b = Builder::new().ok_or("could not start the MP3 encoder")?;
    b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(SR as u32).map_err(|e| format!("{e:?}"))?;
    b.set_brate(Bitrate::Kbps320).map_err(|e| format!("{e:?}"))?;
    b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
    let mut mp3 = vec![];
    let secs = render_offline(snap, song, pattern, |chunk| {
        let clipped: Vec<f32> = chunk.iter().map(|s| s.clamp(-1.0, 1.0)).collect();
        // LAME writes into spare capacity and treats zero as "unbounded", so reserve the worst case first.
        mp3.reserve(mp3lame_encoder::max_required_buffer_size(clipped.len() / 2));
        enc.encode_to_vec(InterleavedPcm(&clipped), &mut mp3).map(|_| ()).map_err(|e| format!("{e:?}"))
    })?;
    mp3.reserve(7200); // the most a final flush can write
    enc.flush_to_vec::<FlushNoGap>(&mut mp3).map_err(|e| format!("{e:?}"))?;
    std::fs::write(path, mp3).map_err(|e| e.to_string())?;
    Ok(secs)
}
