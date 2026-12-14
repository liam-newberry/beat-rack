//! Drum and bass, 174 BPM in F minor: a two-step break, a wobbling reese bass and chopped fills.
//! Shows: unison and an LFO on the synth filter, FM stabs, a slicer, sidechain ducking, send
//! buses, a transient shaper, stereo width, resonance automation and reversed-cymbal risers.

use super::*;

impl Project {
    pub fn neon_run() -> Self {
        let mut p = Project::empty();
        p.bpm = 174.0;
        p.tracks(&[
            ("Drums", 1.0),
            ("Kick", 1.1),
            ("Reese", 1.0),
            ("Stabs", 0.8),
            ("Pad", 0.7),
            ("Chops", 0.8),
            ("Space", 1.0),
            ("Echo", 1.0),
        ]);
        p.fx(1, FxKind::Transient, &[(0, 0.7), (1, -0.2)]);
        p.fx(1, FxKind::Saturator, &[(0, 6.0), (2, 0.4), (4, 1.0)]);
        p.fx(2, FxKind::ParamEq, &[(0, 60.0), (1, 2.0)]);
        p.fx(3, FxKind::Distortion, &[(0, 14.0), (1, 0.45), (2, -8.0)]);
        p.duck(3, 2, 0.0);
        p.fx(3, FxKind::Width, &[(0, 1.3), (1, 120.0)]);
        p.fx(4, FxKind::ParamEq, &[(2, 2500.0), (3, 3.0)]);
        p.fx(5, FxKind::Phaser, &[]);
        p.duck(5, 2, 4.0);
        p.fx(7, FxKind::Reverb, &[(0, 0.85), (1, 0.5), (3, 1.0)]);
        p.fx(8, FxKind::Delay, &[(0, 3.0), (1, 0.5), (2, 1.0)]);
        p.bus(7, &[(5, 0.4), (6, 0.2)]);
        p.bus(8, &[(4, 0.45), (6, 0.3)]);

        let d = |s| kit("Sonic Pi Drums", s);
        let kick = p.ch("Kick", d("Kick Hard"), 2, 1.0, 0.0);
        let snare = p.ch("Snare", d("Snare Hard"), 1, 0.9, 0.0);
        let hat = p.ch("Hat", d("Hat Gem"), 1, 0.45, 0.2);
        let open = p.ch("Open", d("Cymbal Open"), 1, 0.3, -0.2);
        let reese = synth("Bass", |s| {
            s.osc2 = Wave::Saw;
            s.osc2_detune = 28.0;
            s.osc_mix = 0.5;
            s.sub = 0.5;
            s.unison = 3;
            s.unison_detune = 35.0;
            s.cutoff = 450.0;
            s.res = 0.35;
            s.env_amt = 0.5;
            s.amp = adsr(0.005, 0.3, 0.9, 0.12);
            s.lfo_shape = LfoShape::Triangle;
            s.lfo_target = LfoTarget::Cutoff;
            s.lfo_rate = 1.45; // a half-note wobble at 174 BPM
            s.lfo_depth = 1.6;
            s.glide = 0.05;
            s.gain = 0.5;
        });
        let reese = p.ch("Reese", reese, 3, 0.9, 0.0);
        let stab = synth("Pluck", |s| {
            s.fm = 0.6;
            s.osc2_semi = 7.0;
            s.cutoff = 3500.0;
            s.env_amt = 1.5;
            s.unison = 2;
            s.amp = adsr(0.001, 0.25, 0.0, 0.2);
        });
        let stab = p.ch("Stab", stab, 4, 0.8, 0.0);
        let pad = p.ch(
            "Pad",
            Instrument::Synth(SynthParams::preset("Pad")),
            5,
            0.8,
            0.0,
        );
        let chop = p.ch("Chops", slicer("Sonic Pi Drums/Roll", 8), 6, 0.8, 0.0);

        p.patterns = vec![
            Pattern::new("Break", 32),
            Pattern::new("Reese", 64),
            Pattern::new("Stabs", 64),
            Pattern::new("Pad", 64),
            Pattern::new("Chops", 32),
            Pattern::new("Snare fill", 16),
            Pattern::new("Hats", 32),
        ];
        let hats = "o.x.|o.x.|o.x.|o.xo|o.x.|o.x.|o.x.|oxox";
        p.hits(0, kick, "X...|....|..x.|....|X...|....|..x.|..o.", 60, 0.0);
        p.hits(0, snare, "....|X...|....|X...|....|X...|....|X..o", 60, 0.0);
        p.hits(0, hat, hats, 60, 0.0);
        p.hits(6, hat, hats, 60, 0.0);
        p.hits(0, open, "....|....|....|..X.|....|....|....|....", 60, 0.0);
        let fill = [8.0, 10.0, 12.0, 13.0, 14.0, 14.5, 15.0, 15.5];
        p.put_v(
            5,
            snare,
            fill.iter()
                .enumerate()
                .map(|(i, &s)| (s, 0.5, 60, 0.4 + i as f32 * 0.08)),
        );

        let roots = [41u8, 37, 44, 39]; // Fm, Db, Ab, Eb
        let stabs = [
            chord(53, "min7"),
            chord(49, "maj7"),
            chord(56, "maj7"),
            chord(51, "dom7"),
        ];
        let pads = [
            chord(53, "min"),
            chord(49, "maj7"),
            chord(56, "maj7"),
            chord(51, "maj"),
        ];
        for i in 0..4 {
            let b = i as f64 * 16.0;
            let r = roots[i];
            p.put(
                1,
                reese,
                &[(b, 9.0, r), (b + 10.0, 1.5, r), (b + 12.0, 4.0, r + 7)],
                0.9,
            );
            for (at, len) in [(3.0, 1.0), (6.0, 1.0), (14.0, 1.5)] {
                let hit: Vec<_> = stabs[i].iter().map(|&k| (b + at, len, k + 12)).collect();
                p.put(2, stab, &hit, 0.7);
            }
            let hold: Vec<_> = pads[i].iter().map(|&k| (b, 16.0, k + 12)).collect();
            p.put(3, pad, &hold, 0.5);
        }
        let order = [
            0u8, 0, 1, 1, 2, 3, 2, 3, 4, 5, 6, 7, 4, 5, 6, 7, 0, 1, 0, 1, 2, 2, 3, 3, 6, 6, 7, 7,
            7, 7, 7, 7,
        ];
        let seq: Vec<_> = order
            .iter()
            .enumerate()
            .map(|(i, &s)| (i as f64, 1.0, 60 + s))
            .collect();
        p.put(4, chop, &seq, 0.8);

        p.arrange(&[
            (3, 4, 0.0, 40.0),
            (6, 0, 0.0, 4.0),
            (4, 5, 4.0, 4.0),
            (0, 0, 8.0, 16.0),
            (1, 2, 8.0, 16.0),
            (2, 3, 12.0, 12.0),
            (6, 0, 24.0, 4.0),
            (4, 5, 24.0, 4.0),
            (0, 0, 28.0, 12.0),
            (1, 2, 28.0, 12.0),
            (2, 3, 28.0, 12.0),
            (4, 5, 36.0, 4.0),
            (5, 1, 7.0, 1.0),
            (5, 1, 23.0, 1.0),
            (5, 1, 27.0, 1.0),
            (5, 1, 35.0, 1.0),
        ]);
        for (start, name) in [
            (0.0, "Intro"),
            (4.0, "Build"),
            (8.0, "Drop"),
            (24.0, "Break"),
            (28.0, "Drop 2"),
        ] {
            p.mark(start, name);
        }
        let res = AutoTarget::Resonance(p.channels[reese].id);
        p.auto(6, 8.0, 16.0, res, &[(0.0, 0.2), (16.0, 0.6)], &[0.3]);
        let echo = AutoTarget::Fx {
            track: 8,
            slot: 0,
            param: 1,
            kind: FxKind::Delay,
        };
        p.auto(7, 24.0, 4.0, echo, &[(0.0, 0.4), (4.0, 0.85)], &[]);
        for drop in [8.0, 28.0] {
            p.riser(8, drop, "Sonic Pi Electronic/Elec Cymbal", 7, 0.0);
        }
        p.finish(&[
            "Break",
            "Fills",
            "Reese",
            "Stabs",
            "Pad",
            "Chops",
            "Resonance",
            "Echo",
            "Risers",
        ]);
        p
    }
}
