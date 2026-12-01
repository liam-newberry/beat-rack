use crate::engine::{Engine, Snapshot};
use crate::project::{Instrument, Project, warp_at};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SR: f32 = 44_100.0;

/// A sound and the rate it was recorded at; playback resamples to the device rate.
pub struct Sample {
    /// The only channel of a mono sound, else the left one.
    pub data: Vec<f32>,
    /// Right channel, as long as `data`; empty for mono sounds.
    pub right: Vec<f32>,
    pub rate: f32,
    /// Multi-sample instruments: recorded notes laid end to end in `data`. Empty for plain sounds.
    pub zones: Vec<Zone>,
}

/// One recorded note of a multi-sample instrument: `data[start..end]`, recorded at `key`, played
/// for velocities `vel.0..=vel.1` (0–127).
#[derive(Clone, Copy, Debug, Default)]
pub struct Zone {
    pub key: u8,
    pub vel: (u8, u8),
    pub start: usize,
    pub end: usize,
    /// Tuning in cents.
    pub cents: f32,
    /// Frames (from `start`) repeated while the note is held.
    pub looped: Option<(usize, usize)>,
    /// Envelope times in seconds that override the channel's.
    pub attack: Option<f32>,
    pub release: Option<f32>,
    /// Round robin: this recording is number `turn.0` (from 1) of `turn.1` that take turns; 0 = no turns.
    pub turn: (u8, u8),
}

impl Sample {
    /// The right channel (the same audio as the left for a mono sound).
    pub fn right(&self) -> &[f32] {
        if self.right.is_empty() {
            &self.data
        } else {
            &self.right
        }
    }

    /// Louder of the two channels at each frame, for waveforms and analysis.
    pub fn levels(&self) -> impl Iterator<Item = f32> + '_ {
        self.data
            .iter()
            .zip(self.right())
            .map(|(l, r)| l.abs().max(r.abs()))
    }

    /// The recording nearest to `key` among those whose velocity range holds `vel` (any, if none does).
    // shortcut: nearest root key instead of each region's lokey/hikey; fine for normally mapped instruments, upgrade if an SFZ maps keys far from their roots.
    /// `nth` counts notes, to pick among round-robin recordings.
    pub fn zone(&self, key: u8, vel: f32, nth: u64) -> Option<Zone> {
        let v = (vel.clamp(0.0, 1.0) * 127.0).round() as u8;
        let near = |any: bool| {
            let fits = |z: &&Zone| any || (z.vel.0..=z.vel.1).contains(&v);
            let best = self
                .zones
                .iter()
                .filter(fits)
                .min_by_key(|z| z.key.abs_diff(key))?;
            let turn = |z: &&Zone| {
                z.key == best.key && z.turn.1 > 1 && z.turn.0 as u64 == nth % z.turn.1 as u64 + 1
            };
            Some(*self.zones.iter().filter(fits).find(turn).unwrap_or(best))
        };
        near(false).or_else(|| near(true))
    }

    /// What the browser plays: for an instrument just its loud middle C, otherwise the sound itself.
    pub fn preview(self: &Arc<Self>) -> Arc<Sample> {
        match self.zone(60, 1.0, 0) {
            Some(z) => {
                let right = if self.right.is_empty() {
                    vec![]
                } else {
                    self.right[z.start..z.end].to_vec()
                };
                Arc::new(Sample {
                    data: self.data[z.start..z.end].to_vec(),
                    right,
                    rate: self.rate,
                    zones: vec![],
                })
            }
            None => self.clone(),
        }
    }
}

/// "C4" / "c4" → 60, "D#1" → 27, "eb3" → 51, or a plain MIDI number.
pub fn note_number(name: &str) -> Option<u8> {
    if let Ok(n) = name.parse::<u8>() {
        return (n < 128).then_some(n);
    }
    let lower = name.to_ascii_lowercase();
    let mut c = lower.chars();
    let base: i32 = match c.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = c.as_str();
    let (shift, octave) = match rest.chars().next()? {
        '#' => (1, &rest[1..]),
        'b' => (-1, &rest[1..]),
        _ => (0, rest),
    };
    u8::try_from(12 * (octave.parse::<i32>().ok()? + 1) + base + shift)
        .ok()
        .filter(|&n| n < 128)
}

/// Lays recorded notes end to end in one buffer with a zone table, at the first note's rate
/// (others resampled), normalized as a whole so soft layers stay softer than loud ones.
pub fn assemble(notes: Vec<(Arc<Sample>, Zone, f32)>) -> Option<Arc<Sample>> {
    let rate = notes.first()?.0.rate;
    let stereo = notes.iter().any(|n| !n.0.right.is_empty());
    let (mut data, mut right, mut zones) = (vec![], vec![], vec![]);
    for (s, zone, gain) in notes {
        let start = data.len();
        let append = |out: &mut Vec<f32>, src: &[f32]| {
            if s.rate == rate {
                out.extend_from_slice(src);
            } else {
                let step = s.rate as f64 / rate as f64;
                let n = (src.len() as f64 / step) as usize;
                out.extend((0..n).map(|i| {
                    let x = i as f64 * step;
                    let (j, f) = (x as usize, (x.fract()) as f32);
                    let a = src[j.min(src.len() - 1)];
                    a + (src[(j + 1).min(src.len() - 1)] - a) * f
                }));
            }
        };
        append(&mut data, &s.data);
        if stereo {
            append(&mut right, s.right());
        }
        data[start..].iter_mut().for_each(|x| *x *= gain);
        if stereo {
            right[start..].iter_mut().for_each(|x| *x *= gain);
        }
        // Loop points are given in the recording's own frames.
        let len = data.len() - start;
        let moved = |x: usize| ((x as f64 * rate as f64 / s.rate as f64) as usize).min(len);
        let looped = zone
            .looped
            .map(|(a, b)| (moved(a), moved(b)))
            .filter(|(a, b)| b > a);
        zones.push(Zone {
            start,
            end: data.len(),
            looped,
            ..zone
        });
    }
    let peak = data
        .iter()
        .chain(&right)
        .fold(0.0f32, |m, x| m.max(x.abs()))
        .max(1e-6);
    data.iter_mut()
        .chain(&mut right)
        .for_each(|x| *x *= 0.9 / peak);
    Some(Arc::new(Sample {
        data,
        right,
        rate,
        zones,
    }))
}

/// Any sound file: an SFZ instrument, a WAV, or (through macOS's afconvert) FLAC, AIFF, CAF, MP3, M4A.
pub fn load(path: &Path) -> Result<Arc<Sample>, String> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sfz"))
    {
        return load_sfz(path);
    }
    decode_file(path)
}

fn decode_file(path: &Path) -> Result<Arc<Sample>, String> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("wave"))
    {
        return load_wav(path).map_err(|e| e.to_string());
    }
    // shortcut: decodes other formats by converting to a temp WAV with afconvert (built into macOS); add a decoder crate if this ever runs elsewhere.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tmp = std::env::temp_dir().join(format!(
        "beat-rack-{}-{}.wav",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let ok = std::process::Command::new("/usr/bin/afconvert")
        .args(["-f", "WAVE", "-d", "LEF32"])
        .arg(path)
        .arg(&tmp)
        .status()
        .map_err(|e| e.to_string())?;
    let out = if ok.success() {
        load_wav(&tmp).map_err(|e| e.to_string())
    } else {
        Err(format!("can't decode {}", path.display()))
    };
    _ = std::fs::remove_file(&tmp);
    out
}

/// Reads an SFZ instrument: `<control>` default_path, `<global>`/`<master>`/`<group>` opcodes
/// inherited by each `<region>`, and the opcodes sample, key, pitch_keycenter, lokey, lovel, hivel.
/// Also loop_mode/loop_start/loop_end, tune, transpose, volume, ampeg_attack, ampeg_release and
/// seq_position/seq_length.
// shortcut: ignores #include/#define, filters, key-switches and crossfade layers; add them as real instruments need them.
pub fn load_sfz(path: &Path) -> Result<Arc<Sample>, String> {
    use std::collections::HashMap;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let text: String = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let dir = path.parent().unwrap_or(Path::new("."));
    type Ops = HashMap<String, String>;
    let (mut control, mut global, mut master, mut group) =
        (Ops::new(), Ops::new(), Ops::new(), Ops::new());
    let mut regions: Vec<Ops> = vec![];
    for piece in text.split('<').skip(1) {
        let Some((header, body)) = piece.split_once('>') else {
            continue;
        };
        // Opcode values (sample paths) may contain spaces: a word without '=' continues the previous value.
        let mut ops = Ops::new();
        let mut last: Option<String> = None;
        for word in body.split_whitespace() {
            match word.split_once('=') {
                Some((k, v)) => {
                    ops.insert(k.to_string(), v.to_string());
                    last = Some(k.to_string());
                }
                None => {
                    if let Some(v) = last.as_ref().and_then(|k| ops.get_mut(k)) {
                        v.push(' ');
                        v.push_str(word);
                    }
                }
            }
        }
        match header.trim() {
            "control" => control.extend(ops),
            "global" => (global, master, group) = (ops, Ops::new(), Ops::new()),
            "master" => (master, group) = (ops, Ops::new()),
            "group" => group = ops,
            "region" => {
                let mut r = global.clone();
                r.extend(master.clone());
                r.extend(group.clone());
                r.extend(ops);
                regions.push(r);
            }
            _ => {}
        }
    }
    let base = dir.join(
        control
            .get("default_path")
            .map_or("", |s| s.as_str())
            .replace('\\', "/"),
    );
    let mut decoded: HashMap<PathBuf, Arc<Sample>> = HashMap::new();
    let mut notes = vec![];
    for r in &regions {
        let Some(file) = r.get("sample") else {
            continue;
        };
        let file = base.join(file.trim().replace('\\', "/"));
        let num = |k: &str| r.get(k).and_then(|v| note_number(v.trim()));
        let key = num("pitch_keycenter")
            .or(num("key"))
            .or(num("lokey"))
            .unwrap_or(60);
        let vel = (num("lovel").unwrap_or(0), num("hivel").unwrap_or(127));
        let s = match decoded.get(&file) {
            Some(s) => s.clone(),
            None => {
                let s = decode_file(&file)?;
                decoded.insert(file, s.clone());
                s
            }
        };
        let float = |k: &str| {
            r.get(k)
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|x| x.is_finite())
        };
        let frames = |k: &str| r.get(k).and_then(|v| v.trim().parse::<usize>().ok());
        let looping = matches!(
            r.get("loop_mode").map(|v| v.trim()),
            Some("loop_continuous" | "loop_sustain")
        );
        // `loop_end` names the last frame of the loop.
        let looped = looping.then(|| {
            (
                frames("loop_start").unwrap_or(0),
                frames("loop_end").map_or(s.data.len(), |e| e.saturating_add(1)),
            )
        });
        let zone = Zone {
            key,
            vel,
            cents: float("tune").unwrap_or(0.0) + 100.0 * float("transpose").unwrap_or(0.0),
            looped,
            attack: float("ampeg_attack").map(|x| x.clamp(0.0, 100.0)),
            release: float("ampeg_release").map(|x| x.clamp(0.0, 100.0)),
            turn: (
                num("seq_position").unwrap_or(1),
                num("seq_length").unwrap_or(1),
            ),
            ..Default::default()
        };
        notes.push((
            s,
            zone,
            10f32.powf(float("volume").unwrap_or(0.0).clamp(-144.0, 6.0) / 20.0),
        ));
    }
    assemble(notes).ok_or_else(|| format!("no playable regions in {}", path.display()))
}

/// Builds the buffer a fitted cache key asks for; `spec` is what follows the tag (see
/// `AudioClip::play_source`), with anchors in seconds.
pub fn fit(s: &Sample, spec: &str) -> Arc<Sample> {
    if let Some(spec) = spec.strip_prefix('f') {
        // Fit twice: with the pitch shift, and with the same timing at the original pitch, whose
        // spectral envelope the shifted audio is then given.
        let Some((pitch, spec)) = spec.split_once(':') else {
            return fit(s, spec);
        };
        let pitch: f64 = pitch.parse().unwrap_or(1.0);
        let mut parts = spec.splitn(3, ':');
        let mut num = || {
            parts
                .next()
                .and_then(|x| x.parse::<f64>().ok())
                .unwrap_or(1.0)
        };
        let (rate, tail) = (num(), num());
        let anchors: String = parts
            .next()
            .unwrap_or("")
            .split(':')
            .filter_map(|a| a.split_once(','))
            .map(|(o, i)| format!(":{:.7},{i}", o.parse::<f64>().unwrap_or(0.0) / pitch))
            .collect();
        let shifted = fit(s, spec);
        let plain = fit(
            s,
            &format!("{:.6}:{:.6}{anchors}", rate / pitch, tail * pitch),
        );
        let n = shifted.data.len();
        // Both last equally long, so frame `i` of the shifted audio is this far into the plain one.
        let step = plain.rate as f64 / shifted.rate as f64;
        let like = |d: &[f32]| -> Vec<f32> {
            (0..n)
                .map(|i| d.get((i as f64 * step) as usize).copied().unwrap_or(0.0))
                .collect()
        };
        let data = reshape(&shifted.data, &like(&plain.data), shifted.rate);
        let right = if shifted.right.is_empty() {
            vec![]
        } else {
            reshape(&shifted.right, &like(plain.right()), shifted.rate)
        };
        return Arc::new(Sample {
            data,
            right,
            rate: shifted.rate,
            zones: vec![],
        });
    }
    let (varispeed, spec) = spec
        .strip_prefix('v')
        .map_or((false, spec), |rest| (true, rest));
    let mut parts = spec.split(':');
    let mut num = || {
        parts
            .next()
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(1.0)
    };
    let (rate, tail) = (num(), num());
    let frame = |x: &str| (x.parse::<f64>().unwrap_or(0.0) * s.rate as f64).round();
    let anchors: Vec<(f64, f64)> = parts
        .filter_map(|a| a.split_once(','))
        .map(|(o, i)| (frame(o), frame(i)))
        .collect();
    if varispeed {
        // Tape through tempo changes: resample along the time map, then shift pitch if asked to.
        let (data, right) = (
            resample(&s.data, &anchors, tail),
            resample(&s.right, &anchors, tail),
        );
        let timed = Sample {
            data,
            right,
            rate: s.rate,
            zones: vec![],
        };
        if (rate - 1.0).abs() < 1e-4 {
            return Arc::new(timed);
        }
        return fit(&timed, &format!("{rate:.6}:{:.6}", 1.0 / rate));
    }
    // A plain rate change (tape) needs no stretching.
    // shortcut: it still copies the audio to give it a new rate; share the buffer if memory gets tight.
    let (data, right) = if anchors.is_empty() && (tail - 1.0).abs() < 1e-4 {
        (s.data.clone(), s.right.clone())
    } else {
        stretch(&s.data, &s.right, &anchors, tail, s.rate)
    };
    Arc::new(Sample {
        data,
        right,
        rate: s.rate * rate as f32,
        zones: vec![],
    })
}

/// Linear-prediction coefficients of a window (Levinson–Durbin): `[1, a1, …]` such that filtering
/// by them flattens the window's spectral envelope.
fn lpc(frame: &[f32], order: usize) -> Vec<f64> {
    let r: Vec<f64> = (0..=order)
        .map(|lag| {
            frame
                .iter()
                .zip(&frame[lag.min(frame.len())..])
                .map(|(&a, &b)| a as f64 * b as f64)
                .sum()
        })
        .collect();
    let mut a = vec![0.0; order + 1];
    a[0] = 1.0;
    // A little noise floor keeps pure tones solvable.
    let mut err = r[0] * 1.0001 + 1e-12;
    for i in 1..=order {
        let k = -(r[i] + (1..i).map(|j| a[j] * r[i - j]).sum::<f64>()) / err;
        if !k.is_finite() || k.abs() >= 1.0 {
            break;
        }
        let prev = a.clone();
        for j in 1..i {
            a[j] = prev[j] + k * prev[i - j];
        }
        a[i] = k;
        err *= 1.0 - k * k;
    }
    a
}

/// Gives `shifted` the spectral envelope `plain` has at the same moment: each 30 ms window is
/// flattened by its own linear predictor and filtered through the other's.
fn reshape(shifted: &[f32], plain: &[f32], rate: f32) -> Vec<f32> {
    let win = ((rate * 0.03) as usize).max(64) & !1;
    let (hop, order) = (win / 2, ((rate / 1000.0) as usize + 4).min(64));
    let mut out = vec![0.0f32; shifted.len() + win];
    let hann: Vec<f32> = (0..win)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / win as f32).cos())
        .collect();
    let at = |d: &[f32], i: isize| {
        usize::try_from(i)
            .ok()
            .and_then(|i| d.get(i))
            .copied()
            .unwrap_or(0.0)
    };
    let mut start = -(hop as isize);
    while start < shifted.len() as isize {
        let windowed = |d: &[f32]| -> Vec<f32> {
            (0..win)
                .map(|k| at(d, start + k as isize) * hann[k])
                .collect()
        };
        let (from, to) = (windowed(shifted), windowed(plain));
        let (a, b) = (lpc(&from, order), lpc(&to, order));
        let mut y = vec![0.0f64; win];
        for k in 0..win {
            let flat: f64 = (0..=order.min(k)).map(|j| a[j] * from[k - j] as f64).sum();
            y[k] = flat - (1..=order.min(k)).map(|j| b[j] * y[k - j]).sum::<f64>();
        }
        // Keep the shifted audio's level; the filters only move energy around the spectrum.
        let power = |d: &mut dyn Iterator<Item = f64>| d.map(|x| x * x).sum::<f64>();
        let gain = (power(&mut from.iter().map(|&x| x as f64))
            / power(&mut y.iter().copied()).max(1e-12))
        .sqrt();
        for (k, &yk) in y.iter().enumerate() {
            if let Some(o) = usize::try_from(start + k as isize)
                .ok()
                .and_then(|i| out.get_mut(i))
            {
                *o += (yk * gain) as f32;
            }
        }
        start += hop as isize;
    }
    out.truncate(shifted.len());
    out
}

/// Reads `data` at the positions the time map gives, like tape changing speed.
fn resample(data: &[f32], anchors: &[(f64, f64)], tail: f64) -> Vec<f32> {
    if data.is_empty() {
        return vec![];
    }
    let tail = tail.max(1e-3);
    let (last_out, last_in) = anchors.last().copied().unwrap_or_default();
    let len =
        ((last_out + (data.len() as f64 - last_in) / tail).max(0.0) as usize).min(data.len() * 100);
    (0..len)
        .map(|o| {
            let x = warp_at(anchors, tail, o as f64).max(0.0);
            let (i, f) = (x as usize, x.fract() as f32);
            let a = data.get(i).copied().unwrap_or(0.0);
            a + (data.get(i + 1).copied().unwrap_or(0.0) - a) * f
        })
        .collect()
}

/// Time-stretches `data` without changing its pitch, by WSOLA: overlap-add windows taken from the
/// input where the time map puts them (`anchors` in (output, input) frames, then `tail` input frames
/// per output frame; 0.5 = twice as long), each nudged (within ±`search`) to where it best continues
/// the previous one, so waveforms line up.
/// `right` is the second channel (empty for mono); both are cut at the same places so the stereo
/// image holds.
pub fn stretch(
    data: &[f32],
    right: &[f32],
    anchors: &[(f64, f64)],
    tail: f64,
    rate: f32,
) -> (Vec<f32>, Vec<f32>) {
    let win = ((rate * 0.04) as usize).max(64) & !1; // 40 ms windows
    let hop = win / 2; // output hop: 50% overlap of Hann windows sums to 1
    let search = (rate * 0.012) as isize; // ±12 ms
    let tail = tail.max(1e-3);
    let (last_out, last_in) = anchors.last().copied().unwrap_or_default();
    let out_len =
        ((last_out + (data.len() as f64 - last_in).max(0.0) / tail) as usize).min(data.len() * 100);
    let mut out = vec![0.0f32; out_len + win];
    let mut out_r = vec![0.0f32; if right.is_empty() { 0 } else { out_len + win }];
    let hann: Vec<f32> = (0..win)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / win as f32).cos())
        .collect();
    let get = |d: &[f32], i: isize| {
        usize::try_from(i)
            .ok()
            .and_then(|i| d.get(i))
            .copied()
            .unwrap_or(0.0)
    };
    // What windows are matched on: both channels together.
    let at = |i: isize| get(data, i) + get(right, i);
    let mut prev = 0isize; // input position of the last window taken
    let mut o = 0;
    while o < out_len {
        let nominal = warp_at(anchors, tail, o as f64) as isize;
        // A window covering an anchor is read exactly in line with it, so that moment lands on the sample.
        let pinned = anchors
            .iter()
            .find(|a| a.0 >= o as f64 && a.0 < (o + win) as f64)
            .map(|a| (a.1 - (a.0 - o as f64)).round() as isize);
        // Otherwise the natural continuation of the previous window is `prev + hop`; find the offset
        // near `nominal` that looks most like it.
        let target = prev + hop as isize;
        let best = pinned.unwrap_or_else(|| {
            let near = if o == 0 {
                nominal
            } else {
                ((nominal - search).max(0)..=nominal + search)
                    .step_by(2)
                    .max_by(|&a, &b| {
                        let corr = |s: isize| {
                            (0..hop as isize)
                                .step_by(4)
                                .map(|k| at(s + k) * at(target + k))
                                .sum::<f32>()
                        };
                        corr(a).total_cmp(&corr(b))
                    })
                    .unwrap_or(nominal)
            };
            // Other windows stay on their own side of an anchor, so a marked hit isn't heard twice.
            let ceil = anchors
                .iter()
                .find(|a| a.0 >= (o + win) as f64)
                .map_or(isize::MAX, |a| a.1 as isize - win as isize);
            let floor = anchors
                .iter()
                .rfind(|a| a.0 < o as f64)
                .map_or(isize::MIN, |a| {
                    (a.1 + (o as f64 - a.0).min(hop as f64)) as isize
                });
            near.min(ceil).max(floor)
        });
        for k in 0..win {
            // Nothing overlaps the very first half window, so it isn't faded in (that would eat the attack).
            let w = if o == 0 && k < hop { 1.0 } else { hann[k] };
            out[o + k] += get(data, best + k as isize) * w;
            if let Some(x) = out_r.get_mut(o + k) {
                *x += get(right, best + k as isize) * w;
            }
        }
        prev = best;
        o += hop;
    }
    out.truncate(out_len);
    out_r.truncate(out_len);
    (out, out_r)
}

/// The sample files an SFZ instrument names, relative to its folder, as written.
fn sfz_files(path: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(path) else {
        return vec![];
    };
    let text = String::from_utf8_lossy(&bytes);
    let text: String = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let mut default = String::new();
    let mut out = vec![];
    // Opcode values may contain spaces: they run up to the next `name=` or header.
    for piece in text.split('<') {
        let body = piece.split_once('>').map_or(piece, |p| p.1);
        let mut found: Vec<(String, String)> = vec![];
        for word in body.split_whitespace() {
            match word.split_once('=') {
                Some((k, v)) => found.push((k.into(), v.into())),
                None => {
                    if let Some(last) = found.last_mut() {
                        last.1.push(' ');
                        last.1.push_str(word);
                    }
                }
            }
        }
        for (k, v) in found {
            match k.as_str() {
                "default_path" => default = v.replace('\\', "/"),
                "sample" => out.push(Path::new(&default).join(v.trim().replace('\\', "/"))),
                _ => {}
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Copies `from` into `dir` without ever replacing a different file: a taken name gets a number.
fn copy_into(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    let data = std::fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem = from
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ext = from
        .extension()
        .map_or(String::new(), |e| format!(".{}", e.to_string_lossy()));
    for n in 1.. {
        let name = if n == 1 {
            format!("{stem}{ext}")
        } else {
            format!("{stem} {n}{ext}")
        };
        let to = dir.join(name);
        match std::fs::read(&to) {
            Ok(there) if there == data => return Ok(to),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::write(&to, &data).map_err(|e| format!("{}: {e}", to.display()))?;
                return Ok(to);
            }
            Err(e) => return Err(format!("{}: {e}", to.display())),
        }
    }
    unreachable!()
}

/// Every file path a project plays.
fn sources(p: &mut Project) -> impl Iterator<Item = &mut String> {
    let channels = p.channels.iter_mut().filter_map(|c| match &mut c.inst {
        Instrument::Sampler(s) => Some(&mut s.source),
        Instrument::Slicer(s) => Some(&mut s.source),
        _ => None,
    });
    let clips = p
        .playlist
        .iter_mut()
        .filter_map(|c| c.audio.as_mut().map(|a| &mut a.source));
    channels
        .chain(clips)
        .filter(|s| !s.is_empty() && !s.starts_with("builtin:"))
}

/// Where a project saved at `project` keeps its collected samples.
pub fn samples_dir(project: &Path) -> PathBuf {
    let stem = project
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    project.with_file_name(format!("{stem} Samples"))
}

/// Copies every sample the project uses into `dir` and points the project at the copies.
/// Returns how many sources moved and what couldn't be copied.
pub fn collect_samples(p: &mut Project, dir: &Path) -> (usize, Vec<String>) {
    let (mut moved, mut problems) = (0, vec![]);
    for source in sources(p) {
        let from = PathBuf::from(source.as_str());
        if from.starts_with(dir) {
            continue;
        }
        let done = if from
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sfz"))
        {
            // An instrument gets its own folder, laid out as it was.
            let folder = dir.join(from.file_stem().unwrap_or_default());
            let base = from.parent().unwrap_or(Path::new(".")).to_path_buf();
            sfz_files(&from)
                .iter()
                .try_for_each(|file| {
                    // Only files inside the instrument's folder can keep their relative place.
                    if !file.components().all(|c| {
                        matches!(
                            c,
                            std::path::Component::Normal(_) | std::path::Component::CurDir
                        )
                    }) {
                        return Err(format!(
                            "{} lies outside the instrument's folder",
                            file.display()
                        ));
                    }
                    let parent = folder.join(file.parent().unwrap_or(Path::new("")));
                    let to = copy_into(&base.join(file), &parent)?;
                    if to.file_name() == file.file_name() {
                        Ok(())
                    } else {
                        Err(format!("a different {} is already there", file.display()))
                    }
                })
                .and_then(|_| copy_into(&from, &folder))
        } else {
            copy_into(&from, dir)
        };
        match done {
            Ok(to) => {
                *source = to.to_string_lossy().into_owned();
                moved += 1;
            }
            Err(e) => problems.push(e),
        }
    }
    (moved, problems)
}

/// Points missing samples at the copies beside the project, so a collected project can be moved.
pub fn relocate_samples(p: &mut Project, project: &Path) {
    let dir = samples_dir(project);
    for source in sources(p) {
        let old = Path::new(source.as_str());
        if old.exists() {
            continue;
        }
        let Some(name) = old.file_name() else {
            continue;
        };
        let candidates = [
            Some(dir.join(name)),
            old.file_stem().map(|s| dir.join(s).join(name)),
        ];
        if let Some(found) = candidates.into_iter().flatten().find(|c| c.is_file()) {
            *source = found.to_string_lossy().into_owned();
        }
    }
}

/// A tempo written in a file name: "loop 92bpm.wav", "Drums_120 BPM.wav" → 92, 120.
pub fn bpm_from_name(path: &str) -> Option<f32> {
    let name = Path::new(path)
        .file_stem()?
        .to_string_lossy()
        .to_lowercase();
    let i = name.find("bpm")?;
    let digits: String = name[..i]
        .trim_end_matches([' ', '_', '-'])
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits
        .parse::<f32>()
        .ok()
        .filter(|b| (40.0..=300.0).contains(b))
}

/// A built-in kit sound, "Kit/Sound" (see `kits`).
pub fn builtin(name: &str) -> Option<Arc<Sample>> {
    crate::kits::render(name)
}

pub fn load_wav(path: &Path) -> Result<Arc<Sample>, hound::Error> {
    decode_wav(hound::WavReader::open(path)?)
}

/// Reads any WAV as f32: two channels stay stereo, more are mixed down to mono.
pub fn decode_wav<R: std::io::Read>(
    mut r: hound::WavReader<R>,
) -> Result<Arc<Sample>, hound::Error> {
    let spec = r.spec();
    if spec.sample_rate == 0 {
        return Err(hound::Error::FormatError("sample rate of zero"));
    }
    let raw: Vec<f32> = match spec.sample_format {
        // A NaN or infinity in a float file would poison every effect it passed through.
        hound::SampleFormat::Float => r
            .samples::<f32>()
            .map(|s| s.map(|x| if x.is_finite() { x } else { 0.0 }))
            .collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>()
                .map(|s| s.map(|s| s as f32 / scale))
                .collect::<Result<_, _>>()?
        }
    };
    let n = spec.channels.max(1) as usize;
    let (data, right) = if n == 2 {
        let (l, r): (Vec<f32>, Vec<f32>) =
            raw.as_chunks::<2>().0.iter().map(|f| (f[0], f[1])).unzip();
        // Two identical channels are just a mono sound.
        if l == r { (l, vec![]) } else { (l, r) }
    } else {
        (
            raw.chunks(n)
                .map(|f| f.iter().sum::<f32>() / n as f32)
                .collect(),
            vec![],
        )
    };
    Ok(Arc::new(Sample {
        data,
        right,
        rate: spec.sample_rate as f32,
        zones: vec![],
    }))
}

/// What to render: the sample rate, and for songs a step range to cut out.
#[derive(Clone, Copy)]
pub struct Render {
    pub rate: u32,
    pub range: Option<(f64, f64)>,
}

impl Default for Render {
    fn default() -> Self {
        Render {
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
        done += n;
    }
    Ok(last.saturating_sub(first) as f32 / sr)
}

/// Renders the song and returns it from `from` steps up to `to` steps plus any tail that is still
/// sounding, as interleaved stereo at 44.1 kHz.
pub fn bounce(snap: Arc<Snapshot>, from: f64, to: f64) -> Result<Vec<f32>, String> {
    let frame = |step: f64| (snap.project.secs_between(0.0, step) * SR as f64).round() as usize;
    let (start, end) = (frame(from), frame(to));
    let mut all = vec![];
    render_offline(snap, true, 0, Render::default(), |chunk| {
        all.extend_from_slice(chunk);
        Ok(())
    })?;
    let mut out = all.split_off((start * 2).min(all.len()));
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
}

pub fn export_wav(
    path: &Path,
    snap: Arc<Snapshot>,
    song: bool,
    pattern: usize,
    bits: u16,
    options: Render,
) -> Result<f32, String> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: options.rate,
        bits_per_sample: bits,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    let scale = ((1i64 << (bits - 1)) - 1) as f32;
    let secs = render_offline(snap, song, pattern, options, |chunk| {
        for &s in chunk {
            w.write_sample((s.clamp(-1.0, 1.0) * scale) as i32)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    w.finalize().map_err(|e| e.to_string())?;
    Ok(secs)
}

/// 320 kbps stereo MP3 via LAME (LGPL-3.0).
pub fn export_mp3(
    path: &Path,
    snap: Arc<Snapshot>,
    song: bool,
    pattern: usize,
    options: Render,
) -> Result<f32, String> {
    use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, InterleavedPcm, Quality};
    let mut b = Builder::new().ok_or("could not start the MP3 encoder")?;
    b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(options.rate)
        .map_err(|e| format!("{e:?}"))?;
    b.set_brate(Bitrate::Kbps320)
        .map_err(|e| format!("{e:?}"))?;
    b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
    let mut mp3 = vec![];
    let secs = render_offline(snap, song, pattern, options, |chunk| {
        let clipped: Vec<f32> = chunk.iter().map(|s| s.clamp(-1.0, 1.0)).collect();
        // LAME writes into spare capacity and treats zero as "unbounded", so reserve the worst case first.
        mp3.reserve(mp3lame_encoder::max_required_buffer_size(clipped.len() / 2));
        enc.encode_to_vec(InterleavedPcm(&clipped), &mut mp3)
            .map(|_| ())
            .map_err(|e| format!("{e:?}"))
    })?;
    mp3.reserve(7200); // the most a final flush can write
    enc.flush_to_vec::<FlushNoGap>(&mut mp3)
        .map_err(|e| format!("{e:?}"))?;
    std::fs::write(path, mp3).map_err(|e| e.to_string())?;
    Ok(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bpm_comes_from_file_names() {
        let got: Vec<_> = [
            "/x/loop 92bpm.wav",
            "Drums_120 BPM.wav",
            "a-140-bpm.flac",
            "nothing.wav",
            "9bpm.wav",
        ]
        .iter()
        .map(|n| bpm_from_name(n))
        .collect();
        assert_eq!(got, [Some(92.0), Some(120.0), Some(140.0), None, None]);
    }

    #[test]
    fn float_wavs_lose_non_finite_samples() {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut bytes = std::io::Cursor::new(vec![]);
        let mut w = hound::WavWriter::new(&mut bytes, spec).unwrap();
        for x in [0.5, f32::NAN, f32::INFINITY, -0.25] {
            w.write_sample(x).unwrap();
        }
        w.finalize().unwrap();
        bytes.set_position(0);
        let s = decode_wav(hound::WavReader::new(bytes).unwrap()).unwrap();
        assert_eq!(s.data, [0.5, 0.0, 0.0, -0.25]);
    }

    #[test]
    fn pitch_shift_changes_pitch_not_length() {
        let rate = 44_100.0;
        let sine: Vec<f32> = (0..44_100)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate).sin() * 0.5)
            .collect();
        let src = Sample {
            data: sine,
            rate,
            zones: vec![],
            right: vec![],
        };
        for semis in [-12.0, 7.0, 12.0] {
            let clip = crate::project::AudioClip {
                source: "x".into(),
                pitch: semis,
                ..Default::default()
            };
            let key = clip.play_source(&crate::project::Tempo::steady(120.0));
            let out = fit(&src, key.split_once(crate::project::STRETCH_TAG).unwrap().1);
            let secs = out.data.len() as f32 / out.rate;
            assert!((secs - 1.0).abs() < 1e-3, "length kept at {semis}: {secs}");
            let mid = &out.data[4410..out.data.len() - 4410];
            let hz = mid.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32
                / (mid.len() as f32 / out.rate);
            let want = 440.0 * 2f32.powf(semis / 12.0);
            assert!(
                (hz / want - 1.0).abs() < 0.02,
                "pitch at {semis}: {hz} Hz, want {want}"
            );
        }
    }

    #[test]
    fn stretch_changes_length_not_pitch() {
        let rate = 44_100.0;
        let sine: Vec<f32> = (0..44_100)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate).sin() * 0.5)
            .collect();
        let crossings = |d: &[f32]| {
            d.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / d.len() as f32
        };
        for speed in [0.75, 1.25] {
            let (out, none) = stretch(&sine, &[], &[], speed, rate);
            assert!(none.is_empty());
            // Identical channels stay identical, and a silent one stays silent.
            let (l, r) = stretch(&sine, &sine, &[], speed, rate);
            assert_eq!(l, r);
            let (silent, heard) = stretch(&vec![0.0; sine.len()], &sine, &[], speed, rate);
            assert!(silent.iter().all(|&x| x == 0.0) && heard.iter().any(|&x| x.abs() > 0.4));
            assert!(
                ((out.len() as f64) - 44_100.0 / speed).abs() < 2.0,
                "length at {speed}"
            );
            let mid = &out[4410..out.len() - 4410];
            let ratio = crossings(mid) / crossings(&sine);
            assert!(
                (ratio - 1.0).abs() < 0.02,
                "pitch kept at speed {speed}: {ratio}"
            );
            let rms = (mid.iter().map(|x| x * x).sum::<f32>() / mid.len() as f32).sqrt();
            assert!((rms - 0.5 / 2f32.sqrt()).abs() < 0.05, "level kept: {rms}");
        }
    }

    #[test]
    fn formants_stay_put_when_asked() {
        // A buzz at 110 Hz through a resonance at 900 Hz, shifted up a fifth.
        let rate = 44_100.0f32;
        let (r, w) = (0.98f32, std::f32::consts::TAU * 900.0 / rate);
        let mut y = vec![0.0f32; 44_100];
        for i in 2..y.len() {
            let x = if i % 401 == 0 { 1.0 } else { 0.0 };
            y[i] = x + 2.0 * r * w.cos() * y[i - 1] - r * r * y[i - 2];
        }
        let peak = y.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        y.iter_mut().for_each(|x| *x *= 0.5 / peak);
        let src = Sample {
            data: y,
            right: vec![],
            rate,
            zones: vec![],
        };
        // Energy at `hz` in the middle of a fitted version.
        let level = |s: &Sample, hz: f32| {
            let n = s.data.len();
            let (re, im) = s.data[n / 4..n * 3 / 4].iter().enumerate().fold(
                (0.0f32, 0.0f32),
                |(a, b), (i, &x)| {
                    let t = std::f32::consts::TAU * hz * i as f32 / s.rate;
                    (a + x * t.cos(), b + x * t.sin())
                },
            );
            (re * re + im * im).sqrt()
        };
        // Strongest harmonic near each frequency.
        let near = |s: &Sample, hz: f32| {
            (-80..=80)
                .map(|d| level(s, hz + d as f32))
                .fold(0.0f32, f32::max)
        };
        let shift = |formant| {
            let clip = crate::project::AudioClip {
                source: "x".into(),
                pitch: 7.0,
                formant,
                ..Default::default()
            };
            fit(
                &src,
                clip.play_source(&crate::project::Tempo::steady(120.0))
                    .split_once(crate::project::STRETCH_TAG)
                    .unwrap()
                    .1,
            )
        };
        let (moved, kept) = (shift(false), shift(true));
        assert!((kept.data.len() as f32 / kept.rate - 1.0).abs() < 1e-3);
        // Plain shifting drags the resonance up to 1350 Hz; keeping formants leaves it at 900.
        assert!(near(&moved, 1350.0) > 2.0 * near(&moved, 900.0));
        assert!(
            near(&kept, 900.0) > 2.0 * near(&kept, 1350.0),
            "{} {}",
            near(&kept, 900.0),
            near(&kept, 1350.0)
        );
    }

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
        // The second bar only, at 96 kHz.
        render_offline(
            snap,
            true,
            0,
            Render {
                rate: 96_000,
                range: Some((16.0, 32.0)),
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

    #[test]
    fn collected_samples_survive_a_move() {
        use crate::project::SamplerParams;
        let root = std::env::temp_dir().join(format!("beat-rack-collect-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(root.join("a/inst/s")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("a/hit.wav"), b"one").unwrap();
        std::fs::write(root.join("b/hit.wav"), b"two").unwrap();
        std::fs::write(root.join("a/inst/s/low note.wav"), b"low").unwrap();
        std::fs::write(
            root.join("a/inst/piano.sfz"),
            "<control> default_path=s\\\n<region> sample=low note.wav key=40\n",
        )
        .unwrap();
        let mut p = Project::empty();
        for file in ["a/hit.wav", "b/hit.wav", "a/inst/piano.sfz", "missing.wav"] {
            p.add_channel(
                "x",
                Instrument::Sampler(SamplerParams::new(root.join(file).to_string_lossy())),
                0,
            );
        }
        let project = root.join("proj/Song.beatrack");
        let dir = samples_dir(&project);
        let (moved, problems) = collect_samples(&mut p, &dir);
        assert_eq!((moved, problems.len()), (3, 1), "{problems:?}");
        let path = |p: &Project, i: usize| match &p.channels[i].inst {
            Instrument::Sampler(s) => PathBuf::from(&s.source),
            _ => unreachable!(),
        };
        // Two files of one name both survive.
        assert_eq!(
            (
                std::fs::read(path(&p, 0)).unwrap(),
                std::fs::read(path(&p, 1)).unwrap()
            ),
            (b"one".to_vec(), b"two".to_vec())
        );
        assert!(dir.join("piano/s/low note.wav").is_file());
        // Move the project and its folder: loading finds the copies again.
        std::fs::rename(root.join("proj"), root.join("elsewhere")).unwrap();
        let moved_to = root.join("elsewhere/Song.beatrack");
        relocate_samples(&mut p, &moved_to);
        assert!(
            (0..3)
                .all(|i| path(&p, i).starts_with(samples_dir(&moved_to)) && path(&p, i).is_file()),
            "{p:?}"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn note_names_parse() {
        let got: Vec<_> = ["C4", "c4", "D#1", "eb3", "A0", "60", "128", "x4"]
            .iter()
            .map(|n| note_number(n))
            .collect();
        assert_eq!(
            got,
            [
                Some(60),
                Some(60),
                Some(27),
                Some(51),
                Some(21),
                Some(60),
                None,
                None
            ]
        );
    }

    #[test]
    fn sfz_regions_inherit_and_load() {
        let dir = std::env::temp_dir().join(format!("beat-rack-sfz-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("samps")).unwrap();
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        for (name, len, level) in [
            ("soft c4.wav", 100, 1000i16),
            ("loud c4.wav", 200, 8000),
            ("g4.wav", 300, 4000),
        ] {
            let mut w = hound::WavWriter::create(dir.join("samps").join(name), spec).unwrap();
            (0..len).for_each(|_| w.write_sample(level).unwrap());
            w.finalize().unwrap();
        }
        let sfz = "// comment\n<control> default_path=samps\\\n<group> hivel=64\n<region> sample=soft c4.wav pitch_keycenter=c4\n\
                   <group> lovel=65\n<region> sample=loud c4.wav key=60\n<region> sample=g4.wav lokey=f4 hikey=a4 pitch_keycenter=67\n\
                   <group> key=40 loop_mode=loop_continuous loop_start=10 loop_end=89 tune=25 transpose=-1 ampeg_release=0.5 seq_length=2\n\
                   <region> sample=soft c4.wav seq_position=1\n<region> sample=soft c4.wav seq_position=2 volume=-6\n";
        std::fs::write(dir.join("inst.sfz"), sfz).unwrap();
        let s = load(&dir.join("inst.sfz")).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(s.zones.len(), 5);
        assert_eq!(s.data.len(), 800);
        let (first, second) = (s.zone(40, 0.9, 0).unwrap(), s.zone(40, 0.9, 1).unwrap());
        assert_eq!(
            (first.looped, first.cents, first.release, first.turn),
            (Some((10, 90)), -75.0, Some(0.5), (1, 2))
        );
        assert_eq!(
            (second.turn, s.zone(40, 0.9, 2).unwrap().start),
            ((2, 2), first.start),
            "they take turns"
        );
        assert!(
            (s.data[second.start] / s.data[first.start] - 0.501).abs() < 0.001,
            "volume"
        );
        let soft = s.zone(60, 0.3, 0).unwrap();
        assert_eq!(
            (soft.key, soft.vel, soft.end - soft.start),
            (60, (0, 64), 100),
            "spaces in names, group hivel"
        );
        let loud = s.zone(61, 0.9, 0).unwrap();
        assert_eq!(
            (loud.key, loud.vel, loud.end - loud.start),
            (60, (65, 127), 200),
            "group lovel, key="
        );
        assert_eq!(s.zone(68, 0.9, 0).unwrap().key, 67);
        // Normalized as a whole: the loudest file peaks at 0.9, the soft one stays softer.
        assert!((s.data[soft.start] - 0.9 * 1000.0 / 8000.0).abs() < 1e-3);
    }
}

// ---- moved from app.rs ----

/// Slice points at the attacks of a loop: where short-window energy jumps well above the
/// previous window, at least 80 ms apart. Always starts with 0.
pub fn auto_slices(s: &Sample) -> Vec<u32> {
    const WIN: usize = 256;
    let levels: Vec<f32> = s.levels().collect();
    let energy: Vec<f32> = levels
        .chunks(WIN)
        .map(|c| c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32)
        .collect();
    let loudest = energy.iter().cloned().fold(0.0, f32::max);
    let min_gap = (0.08 * s.rate) as usize / WIN;
    let mut out = vec![0u32];
    let mut last = 0usize;
    for i in 1..energy.len() {
        let rising = energy[i] > energy[i - 1] * 4.0 && energy[i] > loudest * 0.02;
        if rising && i - last >= min_gap.max(1) && out.len() < crate::project::MAX_SLICES {
            out.push((i * WIN) as u32);
            last = i;
        }
    }
    out
}

/// "builtin:Trap Hard/Kick" → "Kick"; "/path/to/Snare 2.wav" → "Snare 2".
pub fn display_name(source: &str) -> String {
    match source.strip_prefix("builtin:") {
        Some(b) => b.rsplit('/').next().unwrap_or(b).to_string(),
        None => Path::new(source)
            .file_stem()
            .map_or("Sample".into(), |n| n.to_string_lossy().to_string()),
    }
}

#[cfg(test)]
mod slice_tests {
    use super::*;

    #[test]
    fn auto_slices_find_each_hit() {
        let mut data = vec![0.0f32; 48_000];
        for hit in [0usize, 12_000, 24_000, 36_000] {
            for i in 0..2000 {
                data[hit + i] = 0.8 * (-(i as f32) / 400.0).exp();
            }
        }
        let slices = auto_slices(&Sample {
            data,
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        assert_eq!(slices.len(), 4, "{slices:?}");
        for (s, want) in slices.iter().zip([0u32, 12_000, 24_000, 36_000]) {
            assert!((*s as i64 - want as i64).abs() <= 256, "{s} vs {want}");
        }
    }
}
