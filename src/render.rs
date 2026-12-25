//! Offline rendering with the live engine: bounces, WAV and MP3 export.

use crate::engine::{Engine, Snapshot};
use std::path::Path;
use std::sync::Arc;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Default)]
pub struct Progress {
    pub percent: AtomicUsize,
    pub cancelled: AtomicBool,
}

const SR: f32 = 44_100.0;

/// What to render: the sample rate, and for songs a step range to cut out.
#[derive(Clone)]
pub struct Render {
    pub dither: bool,
    pub normalize: bool,
    pub progress: Arc<Progress>,
    pub part: usize,
    pub parts: usize,
    pub rate: u32,
    pub range: Option<(f64, f64)>,
}

impl Default for Render {
    fn default() -> Self {
        Render {
            dither: false,
            normalize: false,
            progress: Arc::default(),
            part: 0,
            parts: 1,
            rate: SR as u32,
            range: None,
        }
    }
}

/// Renders the song (or the current pattern once) plus a reverb tail with the same engine as live
/// playback, handing interleaved stereo chunks to `sink`. A range gives exactly that stretch of
/// the song. Returns the length in seconds.
fn render_offline(
    snap: Arc<Snapshot>,
    song: bool,
    pattern: usize,
    options: Render,
    mut sink: impl FnMut(&[f32]) -> Result<(), String>,
) -> Result<f32, String> {
    if options.normalize {
        // A disk pass keeps memory bounded and avoids playing randomized instruments twice.
        use std::io::{Read, Seek, Write};
        let mut file = tempfile::tempfile().map_err(|e| e.to_string())?;
        let mut peak = 0.0f32;
        let mut count = 0usize;
        let mut bytes = Vec::with_capacity(8192 * 4);
        let progress = options.progress.clone();
        let seconds = render_raw(
            snap,
            song,
            pattern,
            Render {
                normalize: false,
                parts: 2,
                ..options
            },
            |chunk| {
                bytes.clear();
                for &sample in chunk {
                    if !sample.is_finite() {
                        return Err("Non-finite sample in mix".into());
                    }
                    peak = peak.max(sample.abs());
                    bytes.extend_from_slice(&sample.to_le_bytes());
                }
                count += chunk.len();
                file.write_all(&bytes).map_err(|e| e.to_string())
            },
        )?;
        file.rewind().map_err(|e| e.to_string())?;
        let gain = if peak > 1e-9 {
            10.0f32.powf(-1.0 / 20.0) / peak
        } else {
            1.0
        };
        let mut buf = vec![0.0f32; 8192];
        for start in (0..count).step_by(buf.len()) {
            if progress.cancelled.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            let n = (count - start).min(buf.len());
            bytes.resize(n * 4, 0);
            file.read_exact(&mut bytes).map_err(|e| e.to_string())?;
            for (out, b) in buf.iter_mut().zip(bytes.as_chunks::<4>().0) {
                *out = f32::from_le_bytes(*b) * gain;
            }
            sink(&buf[..n])?;
            progress
                .percent
                .store(50 + 50 * (start + n) / count, Ordering::Relaxed);
        }
        return Ok(seconds);
    }
    render_raw(snap, song, pattern, options, sink)
}

fn render_raw(
    snap: Arc<Snapshot>,
    song: bool,
    pattern: usize,
    options: Render,
    mut sink: impl FnMut(&[f32]) -> Result<(), String>,
) -> Result<f32, String> {
    let sr = options.rate as f32;
    let mut engine = crate::au::offline(|| Engine::new(sr, snap.clone(), None));
    engine.looping = false;
    engine.play(song, pattern, 0.0);
    let secs = |step: f64| {
        if song {
            snap.project.secs_between(0.0, step) * sr as f64
        } else {
            step * engine.samples_per_step()
        }
    };
    // The frames wanted: [first, last).
    let (first, last) = match options.range.filter(|_| song) {
        Some((from, to)) => (secs(from).round() as usize, secs(to).round() as usize),
        None => (0, (secs(engine.loop_len()) + 2.5 * sr as f64) as usize),
    };
    let mut buf = vec![0.0f32; 4096 * 2];
    let mut done = 0;
    // Latent effects start the output with that much silence, which a file shouldn't have.
    let mut skip = 0;
    while done < last + skip {
        if options.progress.cancelled.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = (last + skip - done).min(4096);
        engine.render(&mut buf[..n * 2]);
        engine.to_free.clear(); // offline: nothing real-time to protect
        if done == 0 {
            skip = engine.latency().min(n);
        }
        let from = (first + skip).saturating_sub(done).min(n);
        if from < n {
            sink(&buf[from * 2..n * 2])?;
        }
        if options.progress.cancelled.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        done += n;
        let fraction = done as f64 / (last + skip) as f64;
        options.progress.percent.store(
            ((options.part as f64 + fraction) * 100.0 / options.parts as f64) as usize,
            Ordering::Relaxed,
        );
    }
    Ok(last.saturating_sub(first) as f32 / sr)
}

/// Renders the song and returns it from `from` steps up to `to` steps plus any tail that is still
/// sounding, as interleaved stereo at 44.1 kHz.
pub fn bounce(snap: Arc<Snapshot>, from: f64, to: f64) -> Result<Vec<f32>, String> {
    let frame = |step: f64| (snap.project.secs_between(0.0, step) * SR as f64).round() as usize;
    let (start, end) = (frame(from), frame(to));
    let mut out = vec![];
    let mut discard = start.saturating_mul(2);
    render_offline(snap, true, 0, Render::default(), |chunk| {
        let skip = discard.min(chunk.len());
        discard -= skip;
        out.extend_from_slice(&chunk[skip..]);
        Ok(())
    })?;

    // Trim the tail where it has died away.
    let sounding = out
        .iter()
        .rposition(|x| x.abs() > 1e-4)
        .map_or(0, |i| i / 2 + 1);
    out.resize(sounding.max(end - start) * 2, 0.0);
    Ok(out)
}

pub const BOUNCE_RATE: u32 = SR as u32;

/// Writes interleaved `samples` to a 32-bit float WAV at `path`, creating its folder.
pub fn write_float_wav(
    path: &Path,
    channels: u16,
    rate: u32,
    samples: impl IntoIterator<Item = f32>,
) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::atomic::publish(path, |path| {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
        samples
            .into_iter()
            .try_for_each(|x| w.write_sample(x))
            .map_err(|e| e.to_string())?;
        w.finalize().map_err(|e| e.to_string())
    })
}

pub fn export_wav(
    path: &Path,
    snap: Arc<Snapshot>,
    song: bool,
    pattern: usize,
    bits: u16,
    options: Render,
) -> Result<f32, String> {
    crate::atomic::publish(path, |path| {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: options.rate,
            bits_per_sample: bits,
            sample_format: if bits == 32 {
                hound::SampleFormat::Float
            } else {
                hound::SampleFormat::Int
            },
        };
        let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
        let scale = ((1i64 << (bits - 1)) - 1) as f64;
        let dither = options.dither;
        let mut seed = 0x71eefad1u32.wrapping_add(options.part as u32);
        let mut uniform = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f64 / 4294967296.
        };
        let secs = render_offline(snap, song, pattern, options, |chunk| {
            for &s in chunk {
                if bits == 32 {
                    w.write_sample(s)
                } else {
                    let noise = if dither { uniform() - uniform() } else { 0. };
                    w.write_sample(
                        (s as f64 * scale + noise).round().clamp(-scale - 1., scale) as i32
                    )
                }
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        })?;
        w.finalize().map_err(|e| e.to_string())?;
        Ok(secs)
    })
}

/// 320 kbps stereo MP3 via LAME (LGPL-3.0).
pub fn export_mp3(
    path: &Path,
    snap: Arc<Snapshot>,
    song: bool,
    pattern: usize,
    options: Render,
) -> Result<f32, String> {
    crate::atomic::publish(path, |path| {
        use mp3lame_encoder::{Bitrate, Builder, FlushGap, InterleavedPcm, Quality};
        let mut b = Builder::new().ok_or("could not start the MP3 encoder")?;
        b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
        b.set_sample_rate(options.rate)
            .map_err(|e| format!("{e:?}"))?;
        b.set_brate(Bitrate::Kbps320)
            .map_err(|e| format!("{e:?}"))?;
        b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
        let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
        use std::io::Write;
        let mut output =
            std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
        let mut mp3 = vec![];
        let secs = render_offline(snap, song, pattern, options, |chunk| {
            let clipped: Vec<f32> = chunk.iter().map(|s| s.clamp(-1.0, 1.0)).collect();
            // LAME writes into spare capacity and treats zero as "unbounded", so reserve the worst case first.
            mp3.reserve(mp3lame_encoder::max_required_buffer_size(clipped.len() / 2));
            enc.encode_to_vec(InterleavedPcm(&clipped), &mut mp3)
                .map_err(|e| format!("{e:?}"))?;
            output.write_all(&mp3).map_err(|e| e.to_string())?;
            mp3.clear();
            Ok(())
        })?;
        mp3.reserve(7200); // the most a final flush can write
        enc.flush_to_vec::<FlushGap>(&mut mp3)
            .map_err(|e| format!("{e:?}"))?;
        output
            .write_all(&mp3)
            .and_then(|_| output.flush())
            .map_err(|e| e.to_string())?;
        Ok(secs)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Instrument, Project};
    use crate::sounds::Sample;

    #[test]
    fn bounce_starts_at_the_selection() {
        use crate::project::{Clip, Note, SamplerParams};
        let mut p = Project::empty();
        p.bpm = 120.0;
        let ch = p.add_channel("Click", Instrument::Sampler(SamplerParams::new("x")), 0);
        let id = p.channels[ch].id;
        p.patterns[0]
            .notes
            .insert(id, vec![Note::new(4.0, 1.0, 60, 1.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 2, 1)];
        let click = Arc::new(Sample {
            data: vec![1.0, 0.0, 0.0],
            right: vec![],
            rate: SR,
            zones: vec![],
        });
        let out = bounce(
            Arc::new(Snapshot {
                project: p,
                samples: vec![click],
                clip_samples: vec![None],
            }),
            32.0,
            48.0,
        )
        .unwrap();
        // One bar (2 s), with the hit a beat quarter in: 0.5 s.
        assert_eq!(out.len(), 88_200 * 2);
        assert_eq!(
            out.iter().position(|x| x.abs() > 0.1).map(|i| i / 2),
            Some(22_050)
        );
    }

    #[test]
    fn a_bounce_keeps_the_tail_and_the_last_automation() {
        use crate::fx::FxKind;
        use crate::project::{AutoTarget, Automation, Clip, Effect, Note, SamplerParams};
        let click = Arc::new(Sample {
            data: vec![1.0; 2000],
            right: vec![],
            rate: SR,
            zones: vec![],
        });
        // A hit just before the end of a one-bar song, through an echo; `fade` ends in silence.
        let tail = |fade: bool| {
            let mut p = Project::empty();
            p.bpm = 120.0;
            let ch = p.add_channel("Click", Instrument::Sampler(SamplerParams::new("x")), 1);
            let id = p.channels[ch].id;
            p.patterns[0]
                .notes
                .insert(id, vec![Note::new(15.0, 1.0, 60, 1.0)]);
            p.mixer[1].fx = vec![Effect::new(FxKind::Delay)];
            p.playlist = vec![Clip::pattern(0, 0, 0, 1)];
            if fade {
                let auto = Automation {
                    target: AutoTarget::TrackVol(1),
                    points: vec![(0.0, 1.0), (15.5, 0.0)],
                    curves: vec![],
                };
                p.playlist.push(Clip {
                    auto: Some(auto),
                    ..Clip::pattern(0, 1, 0, 1)
                });
            }
            let snap = Snapshot {
                clip_samples: vec![None; p.playlist.len()],
                project: p,
                samples: vec![click.clone()],
            };
            let out = bounce(Arc::new(snap), 0.0, 16.0).unwrap();
            let after = &out[88_200 * 2..]; // the song is 2 s long
            after.iter().fold(0.0f32, |m, x| m.max(x.abs()))
        };
        assert!(tail(false) > 0.05, "the echo rings on after the last bar");
        assert!(tail(true) < 1e-3, "a faded-out song stays faded out");
    }

    #[test]
    fn export_cuts_the_range_at_the_chosen_rate() {
        use crate::project::{Clip, Note, SamplerParams};
        let mut p = Project::empty();
        p.bpm = 120.0;
        let ch = p.add_channel("Click", Instrument::Sampler(SamplerParams::new("x")), 0);
        let id = p.channels[ch].id;
        p.patterns[0]
            .notes
            .insert(id, vec![Note::new(4.0, 1.0, 60, 1.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 0, 3)];
        let click = Arc::new(Sample {
            data: vec![1.0, 1.0, 0.0],
            right: vec![],
            rate: 96_000.0,
            zones: vec![],
        });
        let mut out = vec![];
        let snap = Arc::new(Snapshot {
            project: p,
            samples: vec![click],
            clip_samples: vec![None],
        });
        let folder = tempfile::tempdir().unwrap();
        let mp3 = folder.path().join("mix.mp3");
        export_mp3(
            &mp3,
            snap.clone(),
            true,
            0,
            Render {
                range: Some((0., 8.)),
                ..Default::default()
            },
        )
        .unwrap();
        let decoded = crate::sounds::load(&mp3).unwrap();
        assert!(decoded.data.len() > 40_000 && decoded.data.iter().any(|v| v.abs() > 0.01));
        for bits in [16, 24, 32] {
            let path = folder.path().join(format!("{bits}.wav"));
            let options = Render {
                dither: true,
                range: Some((0., 1.)),
                ..Default::default()
            };
            export_wav(&path, snap.clone(), true, 0, bits, options).unwrap();
            let mut reader = hound::WavReader::open(path).unwrap();
            assert_eq!(reader.spec().bits_per_sample, bits);
            if bits == 32 {
                assert!(reader.samples::<f32>().all(|v| v.unwrap() == 0.));
            } else {
                let values = reader
                    .samples::<i32>()
                    .map(Result::unwrap)
                    .collect::<Vec<_>>();
                assert!(
                    values.iter().all(|v| v.abs() <= 1)
                        && values.contains(&1)
                        && values.contains(&-1)
                );
            }
        }
        let mix = folder.path().join("mix.wav");
        std::fs::write(&mix, b"previous").unwrap();
        let cancelled = Render::default();
        cancelled.progress.cancelled.store(true, Ordering::Relaxed);
        assert_eq!(
            export_wav(&mix, snap.clone(), true, 0, 24, cancelled).unwrap_err(),
            "Cancelled"
        );
        assert_eq!(std::fs::read(mix).unwrap(), b"previous");
        let mut peak = 0.0f32;
        let options = Render {
            normalize: true,
            rate: 96000,
            range: Some((16., 32.)),
            ..Default::default()
        };
        let progress = options.progress.clone();
        render_offline(snap.clone(), true, 0, options, |chunk| {
            for sample in chunk {
                peak = peak.max(sample.abs());
            }
            Ok(())
        })
        .unwrap();
        assert!((20. * peak.log10() + 1.).abs() < 0.001);
        assert_eq!(progress.percent.load(Ordering::Relaxed), 100);
        // The second bar only, at 96 kHz.
        render_offline(
            snap,
            true,
            0,
            Render {
                rate: 96_000,
                range: Some((16.0, 32.0)),
                ..Default::default()
            },
            |c| {
                out.extend_from_slice(c);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(out.len(), 192_000 * 2);
        assert_eq!(
            out.iter().position(|x| x.abs() > 0.1).map(|i| i / 2),
            Some(48_000)
        );
    }
}
