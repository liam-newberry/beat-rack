//! Trap, 140 BPM in C minor: sliding 808s, hat rolls, bells, a reversed-crash riser.
//! Shows: slide notes, triplet and 32nd rolls, bend / filter / effect / master automation, a
//! send bus, saturation, a delay on the bells and section markers.

use super::*;

impl Project {
    pub fn night_drive() -> Self {
        let mut p = Project::empty();
        p.bpm = 140.0;
        p.tracks(&[
            ("Drums", 1.0),
            ("808", 1.05),
            ("Bells", 0.8),
            ("Pad", 0.7),
            ("Space", 1.0),
        ]);
        p.fx(
            1,
            FxKind::Compressor,
            &[(0, -14.0), (1, 3.0), (2, 12.0), (4, 3.0)],
        );
        p.fx(
            2,
            FxKind::Saturator,
            &[(0, 10.0), (1, 6000.0), (2, 0.5), (4, 2.0)],
        );
        p.fx(2, FxKind::ParamEq, &[(0, 60.0), (1, 3.0)]);
        p.fx(3, FxKind::Delay, &[(0, 3.0), (1, 0.45), (2, 0.15)]);
        p.fx(4, FxKind::Chorus, &[]);
        p.fx(4, FxKind::Width, &[(0, 1.5)]);
        p.fx(5, FxKind::Reverb, &[(0, 0.9), (1, 0.6), (3, 1.0)]);
        p.bus(5, &[(3, 0.5), (4, 0.3)]);

        let k = |s| kit("Trap Dark", s);
        let kick = p.ch("Kick", k("Kick"), 1, 0.9, 0.0);
        let snare = p.ch("Snare", k("Snare"), 1, 0.8, 0.0);
        let clap = p.ch("Clap", k("Clap"), 1, 0.6, 0.0);
        let hat = p.ch("Hat", k("Closed Hat"), 1, 0.45, 0.15);
        let sub = p.ch("808", k("808"), 2, 1.0, 0.0);
        let bell = p.ch(
            "Bell",
            Instrument::Synth(SynthParams::preset("Bell")),
            3,
            0.9,
            -0.1,
        );
        let pad = p.ch(
            "Pad",
            Instrument::Synth(SynthParams::preset("Pad")),
            4,
            0.9,
            0.0,
        );

        p.patterns = vec![
            Pattern::new("Drums", 32),
            Pattern::new("Hat roll", 16),
            Pattern::new("808", 64),
            Pattern::new("Bells", 64),
            Pattern::new("Pad", 64),
            Pattern::new("Bells (hook)", 64),
            Pattern::new("Hats", 32),
        ];
        let hats = "x.o.|x.o.|x.ox|.xo.|x.o.|x.o.|x.ox|.xo.";
        p.hits(0, kick, "X..o|..o.|..x.|....|X...|..o.|x...|..o.", 60, 0.0);
        p.hits(0, snare, "....|....|X...|....|....|....|X...|....", 60, 0.0);
        p.hits(0, clap, "....|....|X...|....|....|....|X...|....", 60, 0.0);
        p.hits(0, hat, hats, 60, 0.0);
        p.hits(6, hat, hats, 60, 0.0);
        // A triplet roll (six to the beat) that turns into 32nds, getting louder.
        let roll = (0..6).map(|i| (12.0 + i as f64 * 2.0 / 3.0, 0.5, 60, 0.3 + i as f32 * 0.08));
        let fast = (0..4).map(|i| (14.0 + i as f64 * 0.5, 0.4, 60, 0.7 + i as f32 * 0.1));
        p.put_v(1, hat, roll.chain(fast));

        for (i, root) in [36u8, 32, 39, 34].into_iter().enumerate() {
            let b = i as f64 * 16.0;
            p.put(
                2,
                sub,
                &[(b, 6.0, root), (b + 7.0, 1.5, root), (b + 10.0, 1.0, root)],
                0.9,
            );
            p.slid(2, sub, &[(b + 12.0, 3.5, root + 7)], 0.9);
            if i == 3 {
                p.slid(2, sub, &[(b + 14.0, 2.0, root + 12)], 0.9);
            }
        }
        let verse = [
            (0.0, 1.5, 79u8),
            (3.0, 1.5, 75),
            (6.0, 2.0, 72),
            (10.0, 1.0, 75),
            (12.0, 3.0, 79),
            (16.0, 1.5, 77),
            (19.0, 1.5, 72),
            (22.0, 2.0, 68),
            (26.0, 1.0, 72),
            (28.0, 3.0, 77),
            (32.0, 1.5, 75),
            (35.0, 1.5, 79),
            (38.0, 2.0, 82),
            (42.0, 1.0, 79),
            (44.0, 3.0, 75),
            (48.0, 1.5, 74),
            (51.0, 1.5, 77),
            (54.0, 2.0, 74),
            (58.0, 1.0, 70),
            (60.0, 3.0, 74),
        ];
        p.put(3, bell, &verse, 0.8);
        p.put(5, bell, &verse, 0.9);
        let echo: Vec<_> = verse
            .iter()
            .map(|&(s, l, k)| (s + 1.0, l, k + 12))
            .collect();
        p.put(5, bell, &echo, 0.35);
        for (i, root) in [60u8, 56, 63, 58].into_iter().enumerate() {
            let notes = chord(root, if i == 0 { "min" } else { "maj" });
            let notes: Vec<_> = notes.iter().map(|&k| (i as f64 * 16.0, 16.0, k)).collect();
            p.put(4, pad, &notes, 0.6);
        }
        p.loosen(3, bell, 0.0, 0.1, 0.0, 0.0);

        p.arrange(&[
            (4, 4, 0.0, 32.0),
            (3, 3, 0.0, 16.0),
            (6, 1, 4.0, 4.0),
            (0, 0, 8.0, 8.0),
            (2, 2, 8.0, 8.0),
            (3, 3, 8.0, 8.0),
            (0, 0, 20.0, 8.0),
            (2, 2, 20.0, 8.0),
            (5, 3, 20.0, 8.0),
            (3, 3, 28.0, 4.0),
            (1, 1, 7.0, 1.0),
            (1, 1, 15.0, 1.0),
            (1, 1, 19.0, 1.0),
            (1, 1, 27.0, 1.0),
        ]);
        for (start, name) in [
            (0.0, "Intro"),
            (8.0, "Verse"),
            (16.0, "Break"),
            (20.0, "Hook"),
            (28.0, "Outro"),
        ] {
            p.mark(start, name);
        }
        p.auto(
            5,
            0.0,
            4.0,
            AutoTarget::Cutoff(p.channels[pad].id),
            &[(0.0, 500.0), (4.0, 3000.0)],
            &[0.3],
        );
        let dive = AutoTarget::Bend(p.channels[sub].id);
        p.auto(5, 20.0, 1.0, dive, &[(0.0, -1.0), (0.15, 0.0)], &[]);
        let wash = AutoTarget::Fx {
            track: 3,
            slot: 0,
            param: 2,
            kind: FxKind::Delay,
        };
        p.auto(
            6,
            16.0,
            4.0,
            wash,
            &[(0.0, 0.1), (3.5, 0.6), (4.0, 0.1)],
            &[],
        );
        p.auto(
            7,
            28.0,
            4.0,
            AutoTarget::TrackVol(0),
            &[(0.0, 1.0), (4.0, 0.0)],
            &[0.4],
        );
        p.riser(8, 8.0, "Trap Dark/Crash", 5, -3.0);
        p.riser(8, 20.0, "Trap Dark/Crash", 5, -3.0);
        p.midi_map = vec![
            (1, AutoTarget::Cutoff(p.channels[pad].id)),
            (11, AutoTarget::TrackVol(3)),
        ];
        p.finish(&[
            "Drums",
            "Hat rolls",
            "808",
            "Bells",
            "Pad",
            "Filter / bend",
            "Effects",
            "Fade",
            "Risers",
        ]);
        p
    }
}
