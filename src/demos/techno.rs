//! Techno, 132 BPM in A minor: a recorded 808 kick, a resonant acid line, a ducked rumble bus and
//! a breakdown.
//! Shows: the synthesized Circuit Drums kit, acid slides with glide, a sampler pitch envelope and filter,
//! curved filter / resonance / effect automation, sidechain ducking, hard saturation,
//! bitcrushing, a flanger sweep and a reversed riser.

use super::*;

impl Project {
    pub fn concrete() -> Self {
        let mut p = Project::empty();
        p.bpm = 132.0;
        p.tracks(&[
            ("Kick", 1.1),
            ("Drums", 0.85),
            ("Acid", 0.8),
            ("Stabs", 0.7),
            ("Pad", 0.6),
            ("Zap", 0.6),
            ("Rumble", 0.8),
            ("Space", 1.0),
        ]);
        p.fx(1, FxKind::Saturator, &[(0, 8.0), (2, 0.5), (4, 1.0)]);
        p.fx(2, FxKind::Flanger, &[(0, 0.1), (4, 0.4)]);
        p.fx(2, FxKind::Bitcrusher, &[(0, 10.0), (1, 2.0), (2, 0.25)]);
        p.fx(3, FxKind::Distortion, &[(0, 16.0), (1, 0.6), (2, -8.0)]);
        p.duck(3, 1, 0.0);
        p.fx(4, FxKind::Phaser, &[(0, 0.2), (4, 0.35)]);
        p.duck(4, 1, 2.0);
        p.fx(
            7,
            FxKind::ParamEq,
            &[(0, 100.0), (1, 3.0), (4, 2000.0), (5, -18.0)],
        );
        p.fx(7, FxKind::Reverb, &[(0, 0.95), (1, 0.8), (3, 0.8)]);
        p.duck(7, 1, 6.0);
        p.fx(8, FxKind::Reverb, &[(0, 0.9), (1, 0.5), (3, 1.0)]);
        p.bus(8, &[(4, 0.3), (5, 0.3), (6, 0.45)]);

        let r = |s| kit("Circuit Drums", s);
        let kick = p.ch("Kick", r("Kick (tone 2.5, decay 5)"), 1, 1.0, 0.0);
        let clap = p.ch("Clap", r("Clap"), 2, 0.7, 0.05);
        let hat = p.ch("Hat", kit("Techno", "Closed Hat"), 2, 0.4, 0.2);
        let open = p.ch("Open Hat", kit("Techno", "Open Hat"), 2, 0.4, -0.2);
        let perc = p.ch("Perc", kit("Techno", "Perc"), 2, 0.5, 0.35);
        let acid = synth("Bass", |s| {
            s.osc_mix = 0.0;
            s.sub = 0.0;
            s.cutoff = 350.0;
            s.res = 0.75;
            s.env_amt = 3.5;
            s.fenv = adsr(0.001, 0.18, 0.0, 0.1);
            s.amp = adsr(0.001, 0.15, 0.5, 0.05);
            s.glide = 0.06;
            s.gain = 0.5;
        });
        let acid = p.ch("Acid", acid, 3, 0.9, 0.0);
        let stab = synth("Pluck", |s| {
            s.osc1 = Wave::Saw;
            s.osc2_semi = 7.0;
            s.cutoff = 1800.0;
            s.res = 0.3;
            s.amp = adsr(0.001, 0.2, 0.0, 0.15);
        });
        let stab = p.ch("Stab", stab, 4, 0.8, 0.0);
        let dark = synth("Pad", |s| s.cutoff = 700.0);
        let pad = p.ch("Pad", dark, 5, 0.9, 0.0);
        let ping = SamplerParams {
            pitch_env: 24.0,
            pitch_decay: 0.12,
            cutoff: 4000.0,
            res: 0.3,
            ..SamplerParams::new("builtin:Sonic Pi Electronic/Elec Ping")
        };
        let zap = p.ch("Zap", Instrument::Sampler(ping), 6, 0.8, 0.0);
        let low = SamplerParams {
            tune: -12.0,
            ..SamplerParams::new("builtin:Circuit Drums/Kick (tone 0, decay 10)")
        };
        let rumble = p.ch("Rumble", Instrument::Sampler(low), 7, 0.9, 0.0);

        p.patterns = vec![
            Pattern::new("Kick", 16),
            Pattern::new("Drums", 16),
            Pattern::new("Acid", 16),
            Pattern::new("Stabs", 32),
            Pattern::new("Pad", 64),
            Pattern::new("Zap", 32),
            Pattern::new("Rumble", 16),
        ];
        p.hits(0, kick, "X...|X...|X...|X...", 60, 0.0);
        p.hits(1, clap, "....|X...|....|X...", 60, 0.0);
        p.hits(1, hat, "x.x.|x.x.|x.x.|x.xx", 60, 0.0);
        p.hits(1, open, "..X.|..X.|..X.|..X.", 60, 0.0);
        p.hits(1, perc, "...x|..o.|.x..|...o", 60, 0.0);
        p.hits(6, rumble, "..X.|..X.|..X.|..X.", 60, 0.0);
        let line: [(f64, u8, bool); 13] = [
            (0.0, 33, false),
            (1.0, 33, false),
            (2.0, 45, true),
            (3.0, 33, false),
            (4.0, 36, false),
            (6.0, 33, false),
            (7.0, 45, true),
            (8.0, 33, false),
            (10.0, 40, true),
            (11.0, 38, false),
            (12.0, 33, false),
            (14.0, 36, true),
            (15.0, 33, false),
        ];
        let id = p.channels[acid].id;
        let notes = line.iter().map(|&(s, k, slide)| Note {
            slide,
            ..Note::new(s, 1.0, k, 0.85)
        });
        p.patterns[2].notes.insert(id, notes.collect());
        for (b, root) in [(0.0, 57u8), (16.0, 55)] {
            let am = chord(root, "min7");
            for at in [3.0, 6.0, 11.0, 14.0] {
                let hit: Vec<_> = am.iter().map(|&k| (b + at, 1.0, k + 12)).collect();
                p.put(3, stab, &hit, 0.7);
            }
        }
        for (i, (root, kind)) in [(57u8, "min"), (57, "min"), (53, "maj"), (55, "maj")]
            .into_iter()
            .enumerate()
        {
            let hold: Vec<_> = chord(root, kind)
                .iter()
                .map(|&k| (i as f64 * 16.0, 16.0, k))
                .collect();
            p.put(4, pad, &hold, 0.5);
        }
        p.put(
            5,
            zap,
            &[
                (7.0, 1.0, 60),
                (15.0, 1.0, 72),
                (23.0, 1.0, 60),
                (31.0, 1.0, 67),
            ],
            0.8,
        );

        p.arrange(&[
            (0, 0, 0.0, 32.0),
            (0, 0, 36.0, 12.0),
            (6, 2, 4.0, 28.0),
            (6, 2, 36.0, 12.0),
            (1, 1, 8.0, 24.0),
            (1, 1, 36.0, 12.0),
            (2, 3, 16.0, 16.0),
            (2, 3, 36.0, 12.0),
            (3, 4, 24.0, 8.0),
            (3, 4, 32.0, 4.0),
            (3, 4, 36.0, 12.0),
            (5, 5, 24.0, 8.0),
            (5, 5, 36.0, 12.0),
            (4, 6, 32.0, 4.0),
            (4, 6, 40.0, 8.0),
        ]);
        for (start, name) in [
            (0.0, "Intro"),
            (8.0, "Groove"),
            (16.0, "Acid"),
            (32.0, "Breakdown"),
            (36.0, "Peak"),
        ] {
            p.mark(start, name);
        }
        let cutoff = AutoTarget::Cutoff(p.channels[acid].id);
        p.auto(
            7,
            16.0,
            16.0,
            cutoff,
            &[(0.0, 300.0), (16.0, 2800.0)],
            &[0.5],
        );
        p.auto(
            7,
            36.0,
            12.0,
            cutoff,
            &[(0.0, 800.0), (12.0, 4000.0)],
            &[0.5],
        );
        p.auto(
            8,
            16.0,
            8.0,
            AutoTarget::Resonance(p.channels[acid].id),
            &[(0.0, 0.55), (8.0, 0.85)],
            &[],
        );
        let sweep = AutoTarget::Fx {
            track: 2,
            slot: 0,
            param: 3,
            kind: FxKind::Flanger,
        };
        p.auto(9, 8.0, 8.0, sweep, &[(0.0, -0.2), (8.0, 0.85)], &[0.4]);
        p.riser(10, 36.0, "Techno/Crash", 8, 0.0);
        p.finish(&[
            "Kick",
            "Drums",
            "Rumble",
            "Acid",
            "Stabs",
            "Zap",
            "Pad",
            "Acid filter",
            "Resonance",
            "Flanger",
            "Riser",
        ]);
        p
    }
}
