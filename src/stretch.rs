//! Time-stretch and pitch-shift for audio clips: WSOLA, tape-speed resampling and LPC formants.

use crate::project::warp_at;
use crate::sounds::Sample;
use std::sync::Arc;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
