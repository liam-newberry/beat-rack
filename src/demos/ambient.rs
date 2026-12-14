//! Ambient, 66 BPM in D major: the same four chords played in 3/4, then 4/4, then 6/8, then 4/4.
//! Shows: time-signature changes along the song, the recorded upright piano with loosened
//! notes, an FM bell, a wavetable pad, huge reverb and delay buses, audio clips (reversed,
//! pitch-shifted, tempo-fitted, crossfaded) and a tempo ramp for a rubato middle section.

use super::*;

/// The four chords: bass note and the notes above it.
const CHORDS: [(u8, [u8; 4]); 4] = [
    (38, [54, 57, 61, 64]), // Dmaj9
    (35, [59, 62, 66, 69]), // Bm11
    (31, [55, 59, 62, 66]), // Gmaj7
    (33, [57, 61, 64, 66]), // A6
];

impl Project {
    pub fn glass_garden() -> Self {
        let mut p = Project::empty();
        p.bpm = 66.0;
        p.time_sig = (3, 4);
        p.set_sig(8, Some((4, 4)));
        p.set_sig(16, Some((6, 8)));
        p.set_sig(24, Some((4, 4)));
        p.tracks(&[
            ("Piano", 0.9),
            ("Bells", 0.6),
            ("Pad", 0.6),
            ("Drone", 0.6),
            ("Air", 0.5),
            ("Hall", 1.0),
            ("Echo", 1.0),
        ]);
        p.fx(
            1,
            FxKind::ParamEq,
            &[(2, 3000.0), (3, 2.0), (4, 8000.0), (5, -4.0)],
        );
        p.fx(2, FxKind::Chorus, &[(0, 0.3), (1, 4.0), (4, 0.4)]);
        p.fx(3, FxKind::Chorus, &[(0, 0.2), (1, 6.0), (4, 0.5)]);
        p.fx(3, FxKind::Phaser, &[(0, 0.1), (1, 0.5), (4, 0.25)]);
        p.fx(3, FxKind::Width, &[(0, 1.8)]);
        p.fx(4, FxKind::Filter, &[(1, 250.0), (2, 0.1)]);
        p.fx(5, FxKind::Filter, &[(0, 1.0), (1, 400.0)]);
        p.fx(6, FxKind::Reverb, &[(0, 1.0), (1, 0.3), (3, 1.0)]);
        p.fx(7, FxKind::Delay, &[(0, 6.0), (1, 0.55), (2, 1.0)]);
        p.bus(6, &[(1, 0.5), (2, 0.6), (3, 0.4), (5, 0.5)]);
        p.bus(7, &[(1, 0.25), (2, 0.4)]);

        let piano = Instrument::Sampler(SamplerParams::piano("builtin:Instruments/Upright Piano"));
        let piano = p.ch("Upright Piano", piano, 1, 0.9, 0.0);
        let bell = synth("Bell", |s| {
            s.fm = 0.8;
            s.osc2_semi = 12.0;
            s.amp = adsr(0.002, 2.5, 0.0, 1.5);
        });
        let bell = p.ch("FM Bell", bell, 2, 0.8, 0.2);
        let pad = synth("Pad", |s| {
            s.osc1 = Wave::Wavetable;
            s.wt_pos = 0.25;
            s.unison = 3;
            s.amp = adsr(2.5, 1.0, 0.9, 3.0);
        });
        let pad = p.ch("Wavetable Pad", pad, 3, 0.9, 0.0);
        let drone = synth("Pad", |s| {
            s.osc1 = Wave::Sine;
            s.osc2 = Wave::Sine;
            s.sub = 0.5;
            s.cutoff = 300.0;
            s.lfo_target = LfoTarget::Volume;
            s.lfo_rate = 0.15;
            s.lfo_depth = 0.3;
            s.amp = adsr(3.0, 1.0, 1.0, 3.0);
        });
        let drone = p.ch("Drone", drone, 4, 0.9, 0.0);

        // Three feels, four bars each: 3/4 (12 steps a bar), 4/4 (16) and 6/8 (12).
        for (feel, bar) in [("Waltz", 12.0), ("Four", 16.0), ("Six-eight", 12.0)] {
            let at = p.patterns.len();
            let len = (bar * 4.0) as u32;
            for part in ["Piano", "Bell", "Pad", "Drone"] {
                p.patterns.push(Pattern::new(format!("{feel} {part}"), len));
            }
            for (i, &(root, notes)) in CHORDS.iter().enumerate() {
                let b = i as f64 * bar;
                let arp: Vec<(f64, f64, u8)> = match feel {
                    "Waltz" => (0..3)
                        .map(|j| (b + j as f64 * 4.0, 5.0, notes[j] + 12))
                        .collect(),
                    "Four" => (0..8)
                        .map(|j| {
                            (
                                b + j as f64 * 2.0,
                                3.0,
                                notes[[0, 1, 2, 3, 2, 1, 2, 1][j]] + 12,
                            )
                        })
                        .collect(),
                    _ => (0..6)
                        .map(|j| (b + j as f64 * 2.0, 3.0, notes[[0, 1, 2, 3, 2, 1][j]] + 12))
                        .collect(),
                };
                p.put(at, piano, &arp, 0.6);
                p.put(at, piano, &[(b, bar, root + 12)], 0.5);
                p.put(at + 1, bell, &[(b, bar * 0.8, notes[3] + 24)], 0.5);
                let hold: Vec<_> = notes.iter().map(|&k| (b, bar, k)).collect();
                p.put(at + 2, pad, &hold, 0.5);
                p.put(at + 3, drone, &[(b, bar, root)], 0.7);
            }
            p.loosen(at, piano, 0.3, 0.15, 5.0, 0.2);
        }

        // Waltz 0..8, Four 8..16, Six-eight 16..24, Four again 24..28.
        for (pat, row, start, len) in [
            (0, 0, 0.0, 8.0),
            (4, 0, 8.0, 8.0),
            (8, 0, 16.0, 8.0),
            (4, 0, 24.0, 4.0),
        ] {
            p.arrange(&[
                (pat, row, start, len),
                (pat + 2, 2, start, len),
                (pat + 3, 3, start, len),
            ]);
        }
        for (pat, start, len) in [(1, 4.0, 4.0), (5, 8.0, 8.0), (9, 16.0, 8.0), (5, 24.0, 4.0)] {
            p.arrange(&[(pat, 1, start, len)]);
        }
        for (start, name) in [
            (0.0, "Waltz (3/4)"),
            (8.0, "Four (4/4)"),
            (16.0, "Six-eight (6/8)"),
            (24.0, "Coda (4/4)"),
        ] {
            p.mark(start, name);
        }

        let hiss = |pitch: f32| AudioClip {
            source: "builtin:Sonic Pi Electronic/Vinyl Hiss".into(),
            gain: 0.5,
            track: 5,
            pitch,
            fade_in: 1.0,
            fade_out: 1.0,
            ..Default::default()
        };
        p.sound_clip(4, 0.0, 2.9, hiss(-7.0));
        p.sound_clip(4, 2.2, 2.9, hiss(-7.0));
        let (a, b) = (p.playlist.len() - 2, p.playlist.len() - 1);
        p.crossfade(a, b);
        p.riser(4, 8.0, "Sonic Pi Electronic/Perc Bell", 5, -5.0);
        p.riser(4, 16.0, "Sonic Pi Electronic/Vinyl Rewind", 5, -12.0);
        let fitted = AudioClip {
            stretch: Stretch::KeepPitch,
            source_bpm: 120.0,
            ..hiss(-12.0)
        };
        p.sound_clip(4, 24.0, 4.0, fitted);

        let swell = AutoTarget::Cutoff(p.channels[pad].id);
        p.auto(5, 0.0, 8.0, swell, &[(0.0, 500.0), (8.0, 3000.0)], &[0.4]);
        p.auto(
            6,
            8.0,
            8.0,
            AutoTarget::Tempo,
            &[(0.0, 66.0), (4.0, 56.0), (8.0, 66.0)],
            &[0.3, -0.3],
        );
        p.auto(
            7,
            24.0,
            4.0,
            AutoTarget::TrackVol(0),
            &[(0.0, 1.0), (4.0, 0.0)],
            &[0.5],
        );
        p.finish(&[
            "Piano",
            "Bells",
            "Pad",
            "Drone",
            "Air",
            "Pad filter",
            "Rubato",
            "Fade",
        ]);
        p
    }
}
