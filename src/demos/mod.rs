//! The demo songs: ten short arrangements, each built from the app's own tools, that show what
//! it can do. Each song lives in its own file; this one holds the list and the shared helpers.

use crate::fx::FxKind;
use crate::project::{
    Adsr, AudioClip, AutoTarget, Automation, BAR, Clip, Effect, Instrument, LfoShape, LfoTarget,
    Note, Pattern, Project, SamplerParams, SlicerParams, Stretch, SynthParams, Wave, bar_steps,
    humanize,
};

mod afro;
mod ambient;
mod dnb;
mod fusion;
mod house;
mod jersey;
mod lofi;
mod synthwave;
mod techno;
mod trap;

/// The File → Demo Songs menu: a title, and the function that builds the project.
type Demo = (&'static str, fn() -> Project);
pub const SONGS: [Demo; 10] = [
    ("House: Sunday Pump (124 BPM)", Project::demo),
    ("Trap: Night Drive (140 BPM)", Project::night_drive),
    ("Lo-Fi: Rainy Window (78 BPM)", Project::rainy_window),
    ("Drum and Bass: Neon Run (174 BPM)", Project::neon_run),
    (
        "Synthwave: Midnight Highway (100 BPM)",
        Project::midnight_highway,
    ),
    ("Afrobeats: Island Heat (104 BPM)", Project::island_heat),
    ("Techno: Concrete (132 BPM)", Project::concrete),
    (
        "Ambient: Glass Garden (3/4, 4/4, 6/8)",
        Project::glass_garden,
    ),
    ("Jersey Club: Bounce (140 BPM)", Project::bounce),
    ("Fusion: Seven Steps (7/8)", Project::seven_steps),
];

/// A built-in sound ("Kit", "Sound") as a sampler instrument. 808s come tuned to play real pitches.
fn kit(kit: &str, sound: &str) -> Instrument {
    Instrument::Sampler(SamplerParams::for_source(&format!("builtin:{kit}/{sound}")))
}

/// A synth preset with a few knobs turned.
fn synth(preset: &str, tweak: impl FnOnce(&mut SynthParams)) -> Instrument {
    let mut s = SynthParams::preset(preset);
    tweak(&mut s);
    Instrument::Synth(s)
}

fn adsr(a: f32, d: f32, s: f32, r: f32) -> Adsr {
    Adsr { a, d, s, r }
}

/// A sampler that chops `source` into `n` equal slices, played from middle C up.
fn slicer(source: &str, n: u32) -> Instrument {
    let len = crate::sounds::builtin(source).map_or(0, |s| s.data.len() as u32);
    Instrument::Slicer(SlicerParams {
        source: format!("builtin:{source}"),
        slices: (0..n).map(|i| i * (len / n)).collect(),
        tune: 0.0,
    })
}

/// Keys of a chord on `root`.
fn chord(root: u8, kind: &str) -> Vec<u8> {
    let steps: &[u8] = match kind {
        "min" => &[0, 3, 7],
        "maj7" => &[0, 4, 7, 11],
        "min7" => &[0, 3, 7, 10],
        "dom7" => &[0, 4, 7, 10],
        "sus4" => &[0, 5, 7],
        "min9" => &[0, 3, 7, 10, 14],
        "maj9" => &[0, 4, 7, 11, 14],
        _ => &[0, 4, 7],
    };
    steps.iter().map(|s| root + s).collect()
}

impl Project {
    /// Adds (start, len, key, velocity) notes to channel index `ch` in pattern `pat`.
    fn put_v(
        &mut self,
        pat: usize,
        ch: usize,
        notes: impl IntoIterator<Item = (f64, f64, u8, f32)>,
    ) {
        let id = self.channels[ch].id;
        let list = self.patterns[pat].notes.entry(id).or_default();
        list.extend(notes.into_iter().map(|(s, l, k, v)| Note::new(s, l, k, v)));
    }

    /// `put_v` with one velocity for every note.
    fn put(&mut self, pat: usize, ch: usize, notes: &[(f64, f64, u8)], vel: f32) {
        self.put_v(pat, ch, notes.iter().map(|&(s, l, k)| (s, l, k, vel)));
    }

    /// Notes that glide from the one before (an 808 slide).
    fn slid(&mut self, pat: usize, ch: usize, notes: &[(f64, f64, u8)], vel: f32) {
        let id = self.channels[ch].id;
        let list = self.patterns[pat].notes.entry(id).or_default();
        for &(s, l, k) in notes {
            list.push(Note {
                slide: true,
                ..Note::new(s, l, k, vel)
            });
        }
    }

    /// A step grid from step `at`: `.` rest, `o` ghost, `x` hit, `X` accent. `|` is ignored.
    fn hits(&mut self, pat: usize, ch: usize, grid: &str, key: u8, at: f64) {
        let cells = grid.chars().filter(|c| !"| ".contains(*c));
        let notes = cells.enumerate().filter_map(|(i, c)| {
            let v = match c {
                'o' => 0.4,
                'x' => 0.8,
                'X' => 1.0,
                _ => return None,
            };
            Some((at + i as f64, 1.0, key, v))
        });
        self.put_v(pat, ch, notes);
    }

    /// Loosens a channel's notes in a pattern: timing in steps, velocity, and a little detune and
    /// pan per note (`fine` cents, `spread` pan) so repeats don't sound copied.
    fn loosen(&mut self, pat: usize, ch: usize, timing: f64, vel: f32, fine: f32, spread: f32) {
        let id = self.channels[ch].id;
        let Some(notes) = self.patterns[pat].notes.get_mut(&id) else {
            return;
        };
        let all: Vec<usize> = (0..notes.len()).collect();
        humanize(notes, &all, timing, vel, 7 + pat as u32 * 13 + ch as u32);
        for (i, n) in notes.iter_mut().enumerate() {
            let w = ((i * 5 + 2) % 7) as f32 / 3.0 - 1.0; // -1..1, repeating
            n.fine = w * fine;
            n.pan = w * spread;
        }
    }

    /// A channel on mixer track `track`.
    fn ch(&mut self, name: &str, inst: Instrument, track: usize, vol: f32, pan: f32) -> usize {
        let i = self.add_channel(name, inst, track);
        self.channels[i].vol = vol;
        self.channels[i].pan = pan;
        i
    }

    /// Names mixer inserts 1, 2, 3 … and gives each the volume in the same position.
    fn tracks(&mut self, tracks: &[(&str, f32)]) {
        for (i, (name, vol)) in tracks.iter().enumerate() {
            self.mixer[i + 1].name = name.to_string();
            self.mixer[i + 1].vol = *vol;
        }
    }

    /// Adds an effect to a track with the listed (parameter, value) settings; returns its slot.
    fn fx(&mut self, track: usize, kind: FxKind, set: &[(usize, f32)]) -> usize {
        let mut e = Effect::new(kind);
        for &(i, v) in set {
            e.p[i] = v;
        }
        self.mixer[track].fx.push(e);
        self.mixer[track].fx.len() - 1
    }

    /// Ducks `track` to the kick on track `from`: a compressor listening to that track.
    fn duck(&mut self, track: usize, from: usize, deep: f32) {
        let set = [
            (0, -34.0 + deep),
            (1, 8.0),
            (2, 1.0),
            (3, 150.0),
            (4, 2.0),
            (5, from as f32),
        ];
        self.fx(track, FxKind::Compressor, &set);
    }

    /// Makes `track` a send bus: its output stays on master, and `from` tracks send to it.
    fn bus(&mut self, track: usize, from: &[(usize, f32)]) {
        for &(t, amount) in from {
            self.mixer[t].sends.push((track, amount));
        }
    }

    /// An automation clip on playlist row `row` from bar `start` for `len` bars. Points are
    /// (bars into the clip, real value); `curves` bend the segments after each point.
    fn auto(
        &mut self,
        row: u32,
        start: f64,
        len: f64,
        target: AutoTarget,
        points: &[(f64, f32)],
        curves: &[f32],
    ) {
        let bar = bar_steps(self.sig_at(start as u32));
        let auto = Automation {
            target,
            points: points
                .iter()
                .map(|&(b, v)| (b * bar, target.norm(v)))
                .collect(),
            curves: curves.to_vec(),
        };
        self.playlist.push(Clip {
            auto: Some(auto),
            ..Clip::pattern(0, row, start, len)
        });
    }

    /// Pattern clips: (pattern, row, start bar, bars).
    fn arrange(&mut self, clips: &[(usize, u32, f64, f64)]) {
        for &(pat, row, start, len) in clips {
            self.playlist.push(Clip::pattern(pat, row, start, len));
        }
    }

    /// Names a song section starting at `bar`.
    fn mark(&mut self, bar: f64, name: &str) {
        self.markers.push((bar, name.to_string()));
    }

    /// An audio clip of a built-in sound (`bar` is where it starts).
    fn sound_clip(&mut self, row: u32, bar: f64, len: f64, audio: AudioClip) {
        self.playlist.push(Clip {
            audio: Some(audio),
            ..Clip::pattern(0, row, bar, len)
        });
    }

    /// A reversed built-in sound that swells into bar `drop`: the sound's length sets where it
    /// starts. Returns the clip's index.
    fn riser(&mut self, row: u32, drop: f64, sound: &str, track: usize, pitch: f32) -> usize {
        let secs =
            crate::sounds::builtin(sound).map_or(1.0, |s| (s.data.len() as f32 / s.rate) as f64);
        let bar = bar_steps(self.sig_at(drop as u32 - 1));
        let len = secs / (bar * 15.0 / self.bpm as f64);
        self.sound_clip(
            row,
            drop - len,
            len,
            AudioClip {
                source: format!("builtin:{sound}"),
                gain: 0.9,
                track,
                reverse: true,
                pitch,
                fade_in: 0.05,
                ..Default::default()
            },
        );
        self.playlist.len() - 1
    }

    /// Finishes a song: a limiter on the master, and the row names.
    fn finish(&mut self, rows: &[&str]) {
        self.fx(0, FxKind::Limiter, &[]);
        for (i, name) in rows.iter().enumerate() {
            self.rows[i].name = name.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_demo_is_valid_and_has_a_shape() {
        for (title, make) in SONGS {
            let p = make();
            let mut clean = p.clone();
            clean.sanitize();
            assert!(p == clean, "{title}: sanitize changes it");
            assert!(!p.channels.is_empty() && !p.playlist.is_empty(), "{title}");
            assert!(
                p.markers.len() >= 3 || title.starts_with("House"),
                "{title}: no sections"
            );
            assert!(p.song_len() >= 16.0 * 16.0, "{title}: too short");
            if let Some(c) = p.channels.iter().find(|c| c.track >= p.mixer.len()) {
                panic!("{title}: {} is on a missing track", c.name);
            }
        }
    }
}
