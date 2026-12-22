//! Built-in drum kits, recorded and synthesized at load time.
//!
//! Each kit is a handful of numbers describing its character; every sound in it is built from
//! classic drum-machine recipes: pitch-swept sines for kicks and 808s, tone + filtered noise for
//! snares, multi-burst noise for claps, six detuned square waves for metallic hats and cymbals.

use crate::fx::Svf;
use crate::sounds::Sample;
use std::f32::consts::TAU;
use std::sync::Arc;

const SR: f32 = 44_100.0;
/// Every 808 settles at A1 (55 Hz); a sampler tune of +27 st makes note numbers play their real pitch.
pub const BASS_HZ: f32 = 55.0;
pub const BASS_TUNE: f32 = 27.0;

#[derive(Clone, Copy)]
enum Extra {
    Cowbell,
    Tom,
    Shaker,
    Conga,
    Perc,
}

impl Extra {
    fn name(self) -> &'static str {
        match self {
            Extra::Cowbell => "Cowbell",
            Extra::Tom => "Tom",
            Extra::Shaker => "Shaker",
            Extra::Conga => "Conga",
            Extra::Perc => "Perc",
        }
    }
}

#[derive(Clone)]
struct Kit {
    name: &'static str,
    kick: [f32; 4],  // start Hz, end Hz, decay s, click amount
    bass: [f32; 3],  // decay s, drive, punch (pitch-drop depth)
    snare: [f32; 3], // body Hz, decay s, noise share 0..1
    clap: [f32; 2],  // band Hz, tail s
    hat: [f32; 3],   // brightness multiplier, closed decay s, open decay s
    drive: f32,
    lofi: (u32, usize), // bit depth (0 = off), sample-and-hold factor (1 = off)
    extras: [Extra; 2],
}

use Extra::*;

#[rustfmt::skip]
const KITS: [Kit; 16] = [
    Kit { name: "Classic 808", kick: [160.0, 45.0, 0.12, 0.15], bass: [0.55, 0.10, 1.0], snare: [185.0, 0.12, 0.60], clap: [1200.0, 0.12], hat: [1.00, 0.045, 0.35], drive: 0.00, lofi: (0, 1), extras: [Cowbell, Tom] },
    Kit { name: "Trap Hard",   kick: [230.0, 48.0, 0.09, 0.40], bass: [0.70, 0.50, 1.6], snare: [210.0, 0.10, 0.75], clap: [1500.0, 0.10], hat: [1.20, 0.035, 0.30], drive: 0.30, lofi: (0, 1), extras: [Perc, Tom] },
    Kit { name: "Trap Dark",   kick: [150.0, 40.0, 0.14, 0.20], bass: [0.90, 0.30, 1.2], snare: [170.0, 0.16, 0.65], clap: [1000.0, 0.16], hat: [0.85, 0.050, 0.45], drive: 0.15, lofi: (0, 1), extras: [Tom, Shaker] },
    Kit { name: "Bay Slap",    kick: [190.0, 50.0, 0.10, 0.35], bass: [0.50, 0.60, 1.4], snare: [230.0, 0.09, 0.70], clap: [1700.0, 0.09], hat: [1.10, 0.030, 0.25], drive: 0.35, lofi: (0, 1), extras: [Perc, Tom] },
    Kit { name: "Hyphy",       kick: [210.0, 55.0, 0.08, 0.50], bass: [0.45, 0.70, 1.8], snare: [260.0, 0.08, 0.80], clap: [1900.0, 0.08], hat: [1.25, 0.028, 0.22], drive: 0.45, lofi: (0, 1), extras: [Cowbell, Shaker] },
    Kit { name: "Drill",       kick: [170.0, 42.0, 0.11, 0.30], bass: [1.00, 0.45, 2.0], snare: [240.0, 0.11, 0.70], clap: [1600.0, 0.11], hat: [1.15, 0.030, 0.28], drive: 0.25, lofi: (0, 1), extras: [Perc, Tom] },
    Kit { name: "Boom Bap",    kick: [120.0, 52.0, 0.16, 0.25], bass: [0.40, 0.20, 0.8], snare: [200.0, 0.14, 0.55], clap: [1100.0, 0.14], hat: [0.90, 0.060, 0.40], drive: 0.50, lofi: (12, 1), extras: [Shaker, Tom] },
    Kit { name: "Lo-Fi Dusty", kick: [110.0, 48.0, 0.15, 0.10], bass: [0.45, 0.15, 0.8], snare: [180.0, 0.13, 0.50], clap: [900.0, 0.13], hat: [0.70, 0.060, 0.35], drive: 0.40, lofi: (8, 3), extras: [Shaker, Perc] },
    Kit { name: "Memphis",     kick: [140.0, 46.0, 0.12, 0.20], bass: [0.60, 0.40, 1.2], snare: [220.0, 0.10, 0.70], clap: [1300.0, 0.12], hat: [1.00, 0.040, 0.30], drive: 0.35, lofi: (10, 2), extras: [Cowbell, Perc] },
    Kit { name: "G-Funk",      kick: [130.0, 50.0, 0.13, 0.15], bass: [0.50, 0.20, 1.0], snare: [190.0, 0.12, 0.60], clap: [1200.0, 0.13], hat: [0.95, 0.050, 0.40], drive: 0.20, lofi: (0, 1), extras: [Shaker, Tom] },
    Kit { name: "House",       kick: [140.0, 48.0, 0.18, 0.30], bass: [0.40, 0.20, 1.0], snare: [200.0, 0.12, 0.60], clap: [1300.0, 0.15], hat: [1.05, 0.040, 0.35], drive: 0.15, lofi: (0, 1), extras: [Shaker, Perc] },
    Kit { name: "Techno",      kick: [120.0, 42.0, 0.22, 0.45], bass: [0.50, 0.40, 1.0], snare: [220.0, 0.11, 0.75], clap: [1500.0, 0.13], hat: [1.30, 0.035, 0.30], drive: 0.50, lofi: (0, 1), extras: [Perc, Tom] },
    Kit { name: "Afrobeats",   kick: [150.0, 52.0, 0.10, 0.20], bass: [0.45, 0.20, 1.0], snare: [240.0, 0.10, 0.60], clap: [1400.0, 0.10], hat: [1.10, 0.030, 0.25], drive: 0.15, lofi: (0, 1), extras: [Shaker, Conga] },
    Kit { name: "Jersey Club", kick: [200.0, 55.0, 0.09, 0.40], bass: [0.50, 0.40, 1.4], snare: [250.0, 0.09, 0.80], clap: [1800.0, 0.10], hat: [1.20, 0.030, 0.25], drive: 0.30, lofi: (0, 1), extras: [Perc, Tom] },
    Kit { name: "Phonk",       kick: [170.0, 45.0, 0.13, 0.35], bass: [0.80, 0.80, 1.6], snare: [210.0, 0.11, 0.70], clap: [1500.0, 0.12], hat: [1.00, 0.040, 0.30], drive: 0.60, lofi: (10, 2), extras: [Cowbell, Perc] },
    Kit { name: "Rage",        kick: [250.0, 50.0, 0.08, 0.50], bass: [0.80, 0.90, 2.2], snare: [280.0, 0.08, 0.85], clap: [2000.0, 0.09], hat: [1.40, 0.025, 0.22], drive: 0.70, lofi: (0, 1), extras: [Perc, Tom] },
];

// Recorded kits embedded from assets/kits by build.rs.
include!(concat!(env!("OUT_DIR"), "/sample_kits.rs"));

const CORE: [&str; 11] = [
    "Kick",
    "Kick 2",
    "808",
    "808 Long",
    "Snare",
    "Clap",
    "Rim",
    "Snap",
    "Closed Hat",
    "Open Hat",
    "Crash",
];

/// The browser "kit" holding the multi-sample instruments.
pub const INSTRUMENTS: &str = "Instruments";

/// Instruments, then recorded kits (they sound most like real records), then the synthesized ones.
pub fn kit_names() -> impl Iterator<Item = &'static str> {
    let mut recorded: Vec<&'static str> = SAMPLE_FILES.iter().map(|f| f.0).collect();
    recorded.dedup();
    std::iter::once(INSTRUMENTS)
        .chain([CIRCUIT])
        .chain(recorded)
        .chain(KITS.iter().map(|k| k.name))
}

pub fn is_recorded(kit: &str) -> bool {
    kit == INSTRUMENTS || SAMPLE_FILES.iter().any(|f| f.0 == kit)
}

pub fn sounds_in(kit: &str) -> Vec<&'static str> {
    if kit == CIRCUIT {
        return CIRCUIT_SOUNDS.to_vec();
    }
    if kit == INSTRUMENTS {
        let mut names: Vec<&'static str> = INSTRUMENT_FILES.iter().map(|f| f.0).collect();
        names.dedup();
        return names;
    }
    if is_recorded(kit) {
        return SAMPLE_FILES
            .iter()
            .filter(|f| f.0 == kit)
            .map(|f| f.1)
            .collect();
    }
    KITS.iter().find(|k| k.name == kit).map_or(vec![], |k| {
        CORE.iter()
            .copied()
            .chain(k.extras.iter().map(|e| e.name()))
            .collect()
    })
}

/// The handful of sounds "Load kit" puts in the rack.
pub fn starter_set(kit: &str) -> Vec<&'static str> {
    if kit != CIRCUIT && !is_recorded(kit) {
        let mut v = vec![
            "Kick",
            "808",
            "Snare",
            "Clap",
            "Closed Hat",
            "Open Hat",
            "Rim",
        ];
        v.extend(
            KITS.iter()
                .find(|k| k.name == kit)
                .map(|k| k.extras[0].name()),
        );
        return v;
    }
    // One of each instrument, preferring the middle knob setting where there are variants.
    let all = sounds_in(kit);
    let mut picked: Vec<&'static str> = vec![];
    for word in [
        "Kick",
        "Snare",
        "Clap",
        "Closed Hat",
        "Hat",
        "Open Hat",
        "Rim",
        "Perc",
        "Elec",
        "Cowbell",
        "Tabla",
    ] {
        let matches: Vec<&'static str> = all
            .iter()
            .copied()
            .filter(|s| s.starts_with(word) && !picked.contains(s))
            .collect();
        let mid = |s: &&str| {
            [
                "(tone 5, decay 5)",
                "(tone 5, snappy 5)",
                "(decay 5)",
                "(tune 5)",
            ]
            .iter()
            .any(|m| s.ends_with(m))
        };
        let best = matches
            .iter()
            .copied()
            .find(|s| mid(s))
            .or(matches.first().copied());
        if let Some(s) = best {
            picked.push(s);
        }
        if picked.len() == 8 {
            break;
        }
    }
    picked
}

pub fn is_bass(sound: &str) -> bool {
    sound.starts_with("808")
}

const CIRCUIT: &str = "Circuit Drums";
pub const LEGACY_KIT: &str = "TR-808 (Fischer)";

/// Synthesized substitutes for the retired bank. Never rewrite a saved sample ID.
fn circuit(sound: &str) -> Option<(Kit, &'static str)> {
    let name = *CIRCUIT_SOUNDS.iter().find(|&&n| n == sound)?;
    let (base, params) = name.split_once(" (").unwrap_or((name, ""));
    let mut k = KITS[0].clone();
    for pair in params
        .trim_end_matches(')')
        .split(", ")
        .filter(|p| !p.is_empty())
    {
        let (key, v) = pair.split_once(' ')?;
        let value = v.parse::<f32>().ok()? / 10.;
        match (base, key) {
            ("Kick", "tone") => {
                k.kick[0] = 105. + 160. * value;
                k.kick[3] = 0.04 + 0.32 * value;
            }
            ("Kick", "decay") => k.kick[2] = 0.055 + 0.22 * value,
            ("Snare", "tone") => k.snare[0] = 135. + 110. * value,
            ("Snare", "snappy") => k.snare[2] = 0.16 + 0.8 * value,
            ("Open Hat", "decay") => k.hat[2] = 0.08 + 0.43 * value,
            ("Cymbal", "tone") => k.hat[0] = 0.65 + 0.75 * value,
            ("Cymbal", "decay") => k.hat[2] = 0.14 + 0.63 * value,
            (_, "tune") => {
                k.snare[0] = match base.split_whitespace().next()? {
                    "Low" => 88.,
                    "Mid" => 122.,
                    "Hi" => 166.,
                    _ => return None,
                } * (0.87 + 0.32 * value)
            }
            _ => return None,
        }
    }
    Some((k, base))
}

/// Renders "Kit/Sound". Names from before kits existed ("Kick", "808", …) map to Classic 808.
pub fn render(name: &str) -> Option<Arc<Sample>> {
    let (kit, sound) = name.split_once('/').unwrap_or(("Classic 808", name));
    if kit == INSTRUMENTS {
        return multisample(sound);
    }
    if let Some(f) = SAMPLE_FILES.iter().find(|f| f.0 == kit && f.1 == sound) {
        let s = crate::sounds::decode_wav(hound::WavReader::new(std::io::Cursor::new(f.2)).ok()?)
            .ok()?;
        // Recordings arrive at whatever level they were captured; even them out like the synth kits.
        let soft = ["Hat", "Cymbal", "Ride", "Maracas", "Shaker", "Splash"]
            .iter()
            .any(|w| sound.contains(w));
        let target = if soft { 0.6 } else { 0.9 };
        let peak = s.levels().fold(0.0f32, f32::max).max(1e-6);
        let scale = |d: &[f32]| d.iter().map(|x| x * target / peak).collect();
        return Some(Arc::new(Sample {
            data: scale(&s.data),
            right: scale(&s.right),
            rate: s.rate,
            zones: vec![],
        }));
    }
    let custom;
    let (k, sound) = if kit == CIRCUIT || kit == LEGACY_KIT {
        let (settings, base) = circuit(sound)?;
        custom = settings;
        (&custom, base)
    } else {
        (KITS.iter().find(|k| k.name == kit)?, sound)
    };
    let (data, peak) = synth(k, sound)?;
    Some(Arc::new(Sample {
        data: finish(data, k, peak),
        rate: SR,
        zones: vec![],
        right: vec![],
    }))
}

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

fn frames(secs: f32) -> usize {
    (secs * SR) as usize
}

fn t_of(i: usize) -> f32 {
    i as f32 / SR
}

/// Sine whose frequency follows `f(t)`.
fn swept(len: f32, f: impl Fn(f32) -> f32, amp: impl Fn(f32) -> f32) -> Vec<f32> {
    let mut ph = 0.0f32;
    (0..frames(len))
        .map(|i| {
            let t = t_of(i);
            ph = (ph + f(t) / SR).fract();
            (ph * TAU).sin() * amp(t)
        })
        .collect()
}

/// Noise through a state-variable filter. `pick` chooses (low, band, high).
fn filtered_noise(
    len: f32,
    seed: u32,
    cutoff: f32,
    res: f32,
    pick: fn((f32, f32, f32)) -> f32,
    amp: impl Fn(f32) -> f32,
) -> Vec<f32> {
    let mut n = Noise(seed);
    let mut f = Svf::default();
    f.set(cutoff, res, SR);
    (0..frames(len))
        .map(|i| pick(f.process(n.next())) * amp(t_of(i)))
        .collect()
}

fn band(o: (f32, f32, f32)) -> f32 {
    o.1
}
fn high(o: (f32, f32, f32)) -> f32 {
    o.2
}

fn mix(a: Vec<f32>, b: Vec<f32>, gb: f32) -> Vec<f32> {
    let n = a.len().max(b.len());
    (0..n)
        .map(|i| a.get(i).copied().unwrap_or(0.0) + b.get(i).copied().unwrap_or(0.0) * gb)
        .collect()
}

/// TR-808 style metal: six square waves at inharmonic ratios, band-passed high.
fn metal(len: f32, bright: f32, decay: f32, seed: u32, noise: f32) -> Vec<f32> {
    const RATIOS: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
    let mut phases = [0.0f32; 6];
    let mut bp = Svf::default();
    bp.set(9000.0 * bright.min(1.6), 0.25, SR);
    let mut hp = Svf::default();
    hp.set(6500.0 * bright.min(1.4), 0.1, SR);
    let mut n = Noise(seed);
    (0..frames(len))
        .map(|i| {
            let t = t_of(i);
            let mut s = 0.0;
            for (ph, r) in phases.iter_mut().zip(RATIOS) {
                *ph = (*ph + r * bright * 1.7 / SR).fract();
                s += if *ph < 0.5 { 1.0 } else { -1.0 };
            }
            s = s / 6.0 + n.next() * noise;
            let x = hp.process(bp.process(s).1).2;
            x * (-t / decay).exp()
        })
        .collect()
}

/// The raw sound and the peak it should be normalized to.
fn synth(k: &Kit, sound: &str) -> Option<(Vec<f32>, f32)> {
    let [k_hi, k_lo, k_dec, k_click] = k.kick;
    let [b_dec, b_drive, b_punch] = k.bass;
    let [s_hz, s_dec, s_noise] = k.snare;
    let [c_hz, c_dec] = k.clap;
    let [h_bright, h_dec, oh_dec] = k.hat;
    let kick = |hi: f32, dec: f32, click: f32| {
        let body = swept(
            (dec * 6.0).min(1.0),
            |t| k_lo + (hi - k_lo) * (-t / 0.03).exp(),
            |t| (-t / dec).exp(),
        );
        let tick = filtered_noise(0.02, 7, 3000.0, 0.2, high, |t| (-t / 0.0025).exp());
        mix(body, tick, click)
    };
    let bass = |dec: f32| {
        let drive = 1.0 + b_drive * 6.0;
        swept(
            (dec * 5.0).min(2.5),
            |t| BASS_HZ * (1.0 + b_punch * (-t / 0.04).exp()),
            |t| (t / 0.002).min(1.0) * (-t / dec).exp(),
        )
        .into_iter()
        .map(|s| (s * drive).tanh() / drive.tanh())
        .collect::<Vec<_>>()
    };
    Some(match sound {
        "Kick" => (kick(k_hi, k_dec, k_click), 0.95),
        "Kick 2" => (kick(k_hi * 1.25, k_dec * 0.75, k_click * 1.3), 0.95),
        "808" => (bass(b_dec), 0.95),
        "808 Long" => (bass(b_dec * 1.8), 0.95),
        "Snare" => {
            let body = swept(
                0.3,
                |t| s_hz * (1.0 + 0.5 * (-t / 0.01).exp()),
                |t| (-t / 0.05).exp(),
            );
            let over = swept(0.3, |_| s_hz * 1.62, |t| (-t / 0.03).exp());
            let noise = filtered_noise(s_dec * 5.0, 11, 1800.0, 0.15, high, |t| (-t / s_dec).exp());
            (mix(mix(body, over, 0.5), noise, s_noise * 2.2), 0.9)
        }
        "Clap" => {
            // Several hands slightly out of sync, then the room.
            let env = |t: f32| {
                let bursts: f32 = [0.0, 0.011, 0.022, 0.031]
                    .iter()
                    .filter(|&&s| t >= s)
                    .map(|&s| (-(t - s) / 0.004).exp())
                    .sum();
                bursts
                    + if t > 0.031 {
                        (-(t - 0.031) / c_dec).exp() * 0.6
                    } else {
                        0.0
                    }
            };
            (
                filtered_noise(0.031 + c_dec * 5.0, 19, c_hz, 0.35, band, env),
                0.85,
            )
        }
        "Rim" => {
            let tone = swept(0.06, |_| 1700.0, |t| (-t / 0.008).exp());
            let click = filtered_noise(0.06, 23, 2500.0, 0.5, band, |t| (-t / 0.006).exp());
            (mix(tone, click, 1.5), 0.6)
        }
        "Snap" => {
            let air = filtered_noise(0.12, 29, 2600.0, 0.1, high, |t| (-t / 0.018).exp());
            let pop = filtered_noise(0.12, 31, 1800.0, 0.7, band, |t| (-t / 0.008).exp());
            (mix(air, pop, 1.4), 0.7)
        }
        "Closed Hat" => (metal(h_dec * 6.0, h_bright, h_dec, 37, 0.2), 0.55),
        "Open Hat" => (metal(oh_dec * 5.0, h_bright, oh_dec, 41, 0.2), 0.5),
        "Crash" => (metal(2.4, h_bright * 1.1, 0.75, 43, 0.6), 0.5),
        "Cymbal" => (metal(oh_dec * 5., h_bright, oh_dec, 63, 0.54), 0.54),
        "Low Tom" | "Mid Tom" | "Hi Tom" => (
            swept(
                0.85,
                |t| s_hz * (1. + 0.48 * (-t / 0.036).exp()),
                |t| (-t / 0.155).exp(),
            ),
            0.82,
        ),
        "Low Conga" | "Mid Conga" | "Hi Conga" => {
            let body = swept(
                0.48,
                |t| s_hz * (1.85 + 0.35 * (-t / 0.012).exp()),
                |t| (-t / 0.082).exp(),
            );
            let transient = filtered_noise(0.032, 51, 3400., 0.3, band, |t| (-t / 0.005).exp());
            (mix(body, transient, 0.43), 0.76)
        }
        "Claves" => (swept(0.16, |_| 2130., |t| (-t / 0.021).exp()), 0.65),
        "Tom" => (
            swept(
                0.6,
                |t| 110.0 + 70.0 * (-t / 0.05).exp(),
                |t| (-t / 0.18).exp(),
            ),
            0.8,
        ),
        "Conga" => {
            let tone = swept(
                0.35,
                |t| 260.0 * (1.0 + 0.2 * (-t / 0.01).exp()),
                |t| (-t / 0.09).exp(),
            );
            let slap = filtered_noise(0.05, 47, 3500.0, 0.3, band, |t| (-t / 0.004).exp());
            (mix(tone, slap, 0.6), 0.75)
        }
        "Cowbell" => {
            let mut bp = Svf::default();
            bp.set(2600.0, 0.4, SR);
            let (mut a, mut b) = (0.0f32, 0.0f32);
            let data = (0..frames(0.7))
                .map(|i| {
                    let t = t_of(i);
                    a = (a + 540.0 / SR).fract();
                    b = (b + 800.0 / SR).fract();
                    let sq = if a < 0.5 { 1.0 } else { -1.0 } + if b < 0.5 { 1.0 } else { -1.0 };
                    bp.process(sq).1 * ((-t / 0.02).exp() * 0.6 + (-t / 0.18).exp() * 0.4)
                })
                .collect();
            (data, 0.6)
        }
        "Maracas" | "Shaker" => (
            filtered_noise(0.2, 53, 6500.0, 0.1, high, |t| {
                (t / 0.012).min(1.0) * (-t / 0.05).exp()
            }),
            0.45,
        ),
        "Perc" => (
            swept(
                0.12,
                |t| 2400.0 * (1.0 + 0.1 * (-t / 0.004).exp()),
                |t| (-t / 0.025).exp(),
            ),
            0.6,
        ),
        _ => return None,
    })
}

/// Kit character (saturation, lo-fi grit), a de-click fade, then a consistent level.
fn finish(mut data: Vec<f32>, k: &Kit, target: f32) -> Vec<f32> {
    if k.drive > 0.0 {
        let d = 1.0 + k.drive * 3.0;
        for s in &mut data {
            *s = (*s * d).tanh();
        }
    }
    if k.lofi.1 > 1 {
        let hold = k.lofi.1;
        for i in 0..data.len() {
            data[i] = data[i - i % hold];
        }
    }
    if k.lofi.0 > 0 {
        let levels = (1u32 << (k.lofi.0 - 1)) as f32;
        for s in &mut data {
            *s = (*s * levels).round() / levels;
        }
    }
    let fade = 256.min(data.len());
    let n = data.len();
    for i in 0..fade {
        data[n - 1 - i] *= i as f32 / fade as f32;
    }
    let peak = data.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 0.0 {
        for s in &mut data {
            *s *= target / peak;
        }
    }
    data
}

/// Builds a built-in multi-sample instrument from its note files (`C4vL` soft, `C4vH` loud).
fn multisample(name: &str) -> Option<Arc<Sample>> {
    let mut notes = vec![];
    for (_, stem, bytes) in INSTRUMENT_FILES.iter().filter(|f| f.0 == name) {
        let (note, layer) = stem.split_at(stem.len().checked_sub(2)?);
        let s =
            crate::sounds::decode_wav(hound::WavReader::new(std::io::Cursor::new(*bytes)).ok()?)
                .ok()?;
        // Velocity split at 80, as in the pack's own SFZ.
        let vel = if layer == "vH" { (81, 127) } else { (0, 80) };
        notes.push((
            s,
            crate::sounds::Zone {
                key: crate::sounds::note_number(note)?,
                vel,
                ..Default::default()
            },
            1.0,
        ));
    }
    crate::sounds::assemble(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piano_picks_nearest_note_and_layer() {
        let p = render("Instruments/Upright Piano").unwrap();
        assert!(p.zones.len() > 60, "{} zones", p.zones.len());
        let soft = p.zone(61, 0.4, 0).unwrap();
        assert!(soft.vel == (0, 80) && soft.key == 60, "{soft:?}");
        let loud = p.zone(61, 0.9, 0).unwrap();
        assert!(
            loud.vel == (81, 127) && loud.key.abs_diff(61) <= 2,
            "{loud:?}"
        );
        // Middle C preview is one note, not the whole instrument.
        assert!(p.preview().data.len() < p.data.len() / 20);
    }

    #[test]
    fn old_kit_references_use_synthesis() {
        assert_eq!(CIRCUIT_SOUNDS.len(), 116);
        assert_eq!(SAMPLE_FILES.len(), 127);
        assert_eq!(INSTRUMENT_FILES.len(), 66);
        assert!(!kit_names().any(|n| n == LEGACY_KIT));
        for name in starter_set(CIRCUIT) {
            assert!(render(&format!("{LEGACY_KIT}/{name}")).is_some());
        }
        assert!(render("Circuit Drums/Kick (tone NaN, decay 5)").is_none());
    }
    #[test]
    fn every_kit_sound_renders_cleanly() {
        let mut count = 0;
        for kit in kit_names() {
            for sound in sounds_in(kit) {
                let s = render(&format!("{kit}/{sound}"))
                    .unwrap_or_else(|| panic!("{kit}/{sound} missing"));
                let peak = s.data.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                assert!(
                    s.data.len() > 100 && s.data.iter().all(|x| x.is_finite()),
                    "{kit}/{sound}"
                );
                let floor = if is_recorded(kit) { 0.01 } else { 0.3 }; // recordings keep their own levels
                assert!(peak > floor && peak <= 1.0, "{kit}/{sound} peak {peak}");
                count += 1;
            }
        }
        assert!(count >= 400, "only {count} sounds");
        // Old project files keep working.
        for legacy in [
            "Kick",
            "Snare",
            "Clap",
            "Closed Hat",
            "Open Hat",
            "Tom",
            "Rim",
            "808",
        ] {
            assert!(render(legacy).is_some(), "{legacy}");
        }
    }

    #[test]
    fn bass_settles_at_a1() {
        // Count zero crossings over the last part of the 808 to estimate its pitch.
        let s = render("Classic 808/808 Long").unwrap();
        let tail = &s.data[frames(0.4)..frames(0.9)];
        let crossings = tail
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count() as f32;
        let hz = crossings / 0.5;
        assert!((hz - BASS_HZ).abs() < 3.0, "808 at {hz} Hz");
    }
}
