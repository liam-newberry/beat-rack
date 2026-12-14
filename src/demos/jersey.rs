//! Jersey club, 140 BPM in G minor: the stuttering kick pattern, chopped chimes, a pumping chord
//! stab and a bed-squeak lead.
//! Shows: the slicer, heavy sidechain pumping, bitcrusher automation, a transient shaper, 808
//! slides, pitch-bend automation, rolls and stutters, risers and light swing.

use super::*;

impl Project {
    pub fn bounce() -> Self {
        let mut p = Project::empty();
        p.bpm = 140.0;
        p.swing = 0.1;
        p.tracks(&[
            ("Drums", 1.0),
            ("808", 1.05),
            ("Chops", 0.8),
            ("Chords", 0.7),
            ("Squeak", 0.6),
            ("Space", 1.0),
        ]);
        p.fx(1, FxKind::Transient, &[(0, 0.8), (1, -0.3)]);
        p.fx(1, FxKind::Compressor, &[(0, -12.0), (1, 3.0)]);
        p.fx(2, FxKind::Saturator, &[(0, 12.0), (2, 0.6), (4, 1.0)]);
        p.fx(3, FxKind::Bitcrusher, &[(0, 12.0), (1, 3.0), (2, 0.4)]);
        p.fx(4, FxKind::Width, &[(0, 1.6)]);
        p.duck(4, 1, 14.0);
        p.fx(5, FxKind::Chorus, &[(4, 0.4)]);
        p.fx(6, FxKind::Reverb, &[(0, 0.7), (1, 0.5), (3, 1.0)]);
        p.bus(6, &[(3, 0.3), (4, 0.3), (5, 0.35)]);

        let j = |s| kit("Jersey Club", s);
        let kick = p.ch("Kick", j("Kick"), 1, 0.95, 0.0);
        let snare = p.ch("Snare", j("Snare"), 1, 0.8, 0.0);
        let clap = p.ch("Clap", j("Clap"), 1, 0.7, 0.0);
        let hat = p.ch("Hat", j("Closed Hat"), 1, 0.45, 0.2);
        let sub = p.ch("808", j("808"), 2, 1.0, 0.0);
        let chop = p.ch(
            "Chime chops",
            slicer("Sonic Pi Electronic/Elec Chime", 8),
            3,
            0.8,
            0.0,
        );
        let keys = synth("Pluck", |s| {
            s.osc1 = Wave::Saw;
            s.osc2_semi = 12.0;
            s.cutoff = 2200.0;
        });
        let keys = p.ch("Stabs", keys, 4, 0.8, 0.0);
        let squeak = SamplerParams {
            one_shot: false,
            cutoff: 5000.0,
            ..SamplerParams::new("builtin:Sonic Pi Electronic/Elec Blip2")
        };
        let squeak = p.ch("Bed squeak", Instrument::Sampler(squeak), 5, 0.7, 0.0);

        p.patterns = vec![
            Pattern::new("Beat", 32),
            Pattern::new("Hats", 32),
            Pattern::new("808", 64),
            Pattern::new("Stabs", 64),
            Pattern::new("Chops", 32),
            Pattern::new("Roll", 16),
            Pattern::new("Squeak", 32),
        ];
        let hats = "x.xx|x.xx|x.xx|x.xx|x.xx|x.xx|x.xx|xxxo";
        p.hits(0, kick, "X..X|..X.|..X.|X.X.|X..X|..X.|..X.|X..o", 60, 0.0);
        p.hits(0, snare, "....|X...|....|X..o|....|X...|....|X.oX", 60, 0.0);
        p.hits(0, clap, "....|X...|....|X...|....|X...|....|X...", 60, 0.0);
        p.hits(0, hat, hats, 60, 0.0);
        p.hits(1, hat, hats, 60, 0.0);
        p.loosen(0, hat, 0.06, 0.2, 0.0, 0.0);
        // The roll: a snare stutter that doubles in speed, over triplet hats.
        let stutter = [8.0, 10.0, 12.0, 13.0, 14.0, 14.5, 15.0, 15.5];
        p.put_v(
            5,
            snare,
            stutter
                .iter()
                .enumerate()
                .map(|(i, &s)| (s, 0.5, 60, 0.4 + i as f32 * 0.08)),
        );
        p.put_v(
            5,
            hat,
            (0..6).map(|i| (12.0 + i as f64 * 2.0 / 3.0, 0.5, 60, 0.35 + i as f32 * 0.1)),
        );

        let roots = [31u8, 27, 34, 29]; // Gm Eb Bb F
        let stabs = [
            chord(55, "min7"),
            chord(51, "maj7"),
            chord(58, "maj7"),
            chord(53, "dom7"),
        ];
        for i in 0..4 {
            let b = i as f64 * 16.0;
            let r = roots[i];
            p.put(
                2,
                sub,
                &[(b, 3.0, r), (b + 3.0, 3.0, r), (b + 10.0, 2.0, r)],
                0.9,
            );
            p.slid(
                2,
                sub,
                &[(b + 6.0, 3.0, r + 12), (b + 13.0, 3.0, r + 7)],
                0.9,
            );
            for at in [0.0, 3.0, 6.0, 10.0] {
                let hit: Vec<_> = stabs[i].iter().map(|&k| (b + at, 1.0, k + 12)).collect();
                p.put(3, keys, &hit, 0.7);
            }
        }
        let order = [0u8, 0, 2, 0, 3, 0, 5, 0, 1, 1, 4, 1, 6, 1, 7, 1];
        let seq: Vec<_> = order
            .iter()
            .enumerate()
            .map(|(i, &s)| (i as f64 * 2.0, 2.0, 60 + s))
            .collect();
        p.put(4, chop, &seq, 0.8);
        let sq = [
            (0.0, 2.0, 67u8),
            (6.0, 1.0, 70),
            (10.0, 2.0, 74),
            (16.0, 2.0, 72),
            (22.0, 1.0, 70),
            (26.0, 4.0, 67),
        ];
        p.put(6, squeak, &sq, 0.7);
        p.loosen(6, squeak, 0.0, 0.0, 0.0, 0.5);

        p.arrange(&[
            (3, 3, 0.0, 32.0),
            (4, 2, 0.0, 32.0),
            (1, 0, 4.0, 4.0),
            (0, 0, 8.0, 8.0),
            (2, 1, 8.0, 8.0),
            (1, 0, 16.0, 4.0),
            (6, 4, 16.0, 16.0),
            (0, 0, 20.0, 12.0),
            (2, 1, 20.0, 12.0),
            (5, 5, 7.0, 1.0),
            (5, 5, 15.0, 1.0),
            (5, 5, 19.0, 1.0),
            (5, 5, 27.0, 1.0),
        ]);
        for (start, name) in [
            (0.0, "Intro"),
            (4.0, "Build"),
            (8.0, "Drop"),
            (16.0, "Break"),
            (20.0, "Drop 2"),
        ] {
            p.mark(start, name);
        }
        p.auto(
            6,
            16.0,
            4.0,
            AutoTarget::Bend(p.channels[squeak].id),
            &[(0.0, -1.0), (3.0, 1.0), (4.0, 1.0)],
            &[0.4],
        );
        let crush = AutoTarget::Fx {
            track: 3,
            slot: 0,
            param: 0,
            kind: FxKind::Bitcrusher,
        };
        p.auto(7, 16.0, 4.0, crush, &[(0.0, 14.0), (4.0, 4.0)], &[]);
        for drop in [8.0, 20.0] {
            p.riser(8, drop, "Jersey Club/Crash", 6, 2.0);
        }
        p.finish(&[
            "Beat / hats",
            "808",
            "Chops",
            "Stabs",
            "Squeak",
            "Rolls",
            "Bend",
            "Bitcrush",
            "Risers",
        ]);
        p
    }
}
