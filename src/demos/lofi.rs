//! Lo-fi hip hop, 78 BPM, swung: a recorded upright piano, dusty drums and vinyl crackle.
//! Shows: the piano multi-sample, a looping sampler, swing, humanized notes (timing, velocity,
//! per-note pan and detune), tremolo from the synth LFO, bitcrushing, filter automation and a
//! closing tempo slow-down.

use super::*;

impl Project {
    pub fn rainy_window() -> Self {
        let mut p = Project::empty();
        p.bpm = 78.0;
        p.swing = 0.45;
        p.tracks(&[
            ("Drums", 1.0),
            ("Keys", 1.0),
            ("Bass", 0.9),
            ("Vinyl", 0.5),
            ("Room", 1.0),
        ]);
        p.fx(1, FxKind::Bitcrusher, &[(0, 10.0), (1, 2.0), (2, 0.5)]);
        p.fx(1, FxKind::Compressor, &[(0, -16.0), (1, 3.0)]);
        p.fx(2, FxKind::Filter, &[(1, 9000.0), (2, 0.15)]);
        p.fx(2, FxKind::Chorus, &[(0, 0.5), (1, 4.0), (4, 0.35)]);
        p.fx(2, FxKind::ParamEq, &[(4, 6000.0), (5, -6.0)]);
        p.fx(3, FxKind::Eq, &[(0, 2.0), (1, -2.0)]);
        p.fx(4, FxKind::Filter, &[(0, 1.0), (1, 300.0), (2, 0.1)]);
        p.fx(5, FxKind::Reverb, &[(0, 0.8), (1, 0.7), (3, 1.0)]);
        p.fx(
            0,
            FxKind::Saturator,
            &[(0, 6.0), (1, 8000.0), (2, 0.6), (3, -2.0)],
        );
        p.bus(5, &[(2, 0.35)]);

        let k = |s| kit("Lo-Fi Dusty", s);
        let kick = p.ch("Kick", k("Kick"), 1, 0.9, 0.0);
        let snare = p.ch("Snare", k("Snare"), 1, 0.7, 0.0);
        let hat = p.ch("Hat", k("Closed Hat"), 1, 0.4, 0.2);
        let shaker = p.ch("Shaker", k("Shaker"), 1, 0.35, -0.25);
        let piano = Instrument::Sampler(SamplerParams::piano("builtin:Instruments/Upright Piano"));
        let piano = p.ch("Upright Piano", piano, 2, 0.9, 0.0);
        let rhodes = synth("Keys", |s| {
            s.lfo_target = LfoTarget::Volume;
            s.lfo_rate = 4.5;
            s.lfo_depth = 0.35;
            s.cutoff = 3000.0;
        });
        let rhodes = p.ch("Rhodes", rhodes, 2, 0.5, 0.15);
        let bass = synth("Bass", |s| {
            s.osc1 = Wave::Triangle;
            s.osc2 = Wave::Sine;
            s.cutoff = 500.0;
        });
        let bass = p.ch("Bass", bass, 3, 0.9, 0.0);
        let hiss = SamplerParams {
            one_shot: false,
            looping: true,
            loop_start: 0.2,
            loop_end: 0.9,
            release: 0.4,
            ..SamplerParams::new("builtin:Sonic Pi Electronic/Vinyl Hiss")
        };
        let vinyl = p.ch("Vinyl", Instrument::Sampler(hiss), 4, 0.8, 0.0);

        p.patterns = vec![
            Pattern::new("Beat", 32),
            Pattern::new("Chords", 64),
            Pattern::new("Bass", 64),
            Pattern::new("Melody", 64),
            Pattern::new("Vinyl", 64),
        ];
        p.hits(0, kick, "X...|....|..x.|....|..X.|....|x...|..o.", 60, 0.0);
        p.hits(0, snare, "....|X...|....|X...|....|X...|....|X...", 60, 0.0);
        p.hits(0, hat, "x.o.|x.x.|x.o.|x.xo|x.o.|x.x.|x.o.|xoxo", 60, 0.0);
        p.hits(
            0,
            shaker,
            "..x.|..x.|..x.|..x.|..x.|..x.|..x.|..x.",
            60,
            0.0,
        );
        p.loosen(0, hat, 0.1, 0.15, 0.0, 0.0);

        // Dm9, G7, Cmaj9, Am7: played with the root left to the bass.
        let voicing: [&[u8]; 4] = [
            &[53, 57, 60, 64],
            &[53, 59, 62, 67],
            &[52, 55, 59, 62],
            &[57, 60, 64, 67],
        ];
        let roots = [38u8, 43, 36, 33];
        for (i, notes) in voicing.iter().enumerate() {
            let b = i as f64 * 16.0;
            for (at, len, vel) in [(0.0, 5.5, 0.7), (6.0, 1.5, 0.5), (10.0, 5.0, 0.65)] {
                let chord: Vec<_> = notes.iter().map(|&k| (b + at, len, k)).collect();
                p.put(1, piano, &chord, vel);
            }
            let r = roots[i];
            p.put(
                2,
                bass,
                &[
                    (b, 5.0, r),
                    (b + 6.0, 1.5, r),
                    (b + 10.0, 3.0, r),
                    (b + 14.0, 1.0, r + 7),
                ],
                0.8,
            );
        }
        p.loosen(1, piano, 0.15, 0.12, 6.0, 0.25);
        let tune = [
            (2.0, 3.0, 76u8),
            (8.0, 2.0, 74),
            (11.0, 4.0, 72),
            (16.0, 2.0, 71),
            (20.0, 3.0, 67),
            (26.0, 5.0, 71),
            (34.0, 3.0, 72),
            (40.0, 2.0, 76),
            (43.0, 4.0, 79),
            (48.0, 3.0, 81),
            (53.0, 2.0, 79),
            (57.0, 4.0, 76),
            (62.0, 2.0, 74),
        ];
        p.put(3, rhodes, &tune, 0.7);
        p.loosen(3, rhodes, 0.12, 0.1, 5.0, 0.2);
        p.put(4, vinyl, &[(0.0, 64.0, 60)], 0.8);

        p.arrange(&[
            (1, 1, 0.0, 32.0),
            (4, 4, 0.0, 32.0),
            (0, 0, 4.0, 16.0),
            (2, 2, 4.0, 16.0),
            (3, 3, 12.0, 12.0),
            (0, 0, 24.0, 4.0),
            (2, 2, 24.0, 4.0),
        ]);
        for (start, name) in [
            (0.0, "Intro"),
            (4.0, "Groove"),
            (12.0, "Melody"),
            (20.0, "Breakdown"),
            (24.0, "Last time"),
            (28.0, "Outro"),
        ] {
            p.mark(start, name);
        }
        let open = AutoTarget::Fx {
            track: 2,
            slot: 0,
            param: 1,
            kind: FxKind::Filter,
        };
        p.auto(5, 0.0, 4.0, open, &[(0.0, 500.0), (4.0, 9000.0)], &[0.4]);
        p.auto(
            5,
            20.0,
            4.0,
            open,
            &[(0.0, 9000.0), (3.0, 1200.0), (4.0, 9000.0)],
            &[-0.3, 0.3],
        );
        p.auto(
            6,
            28.0,
            4.0,
            AutoTarget::Tempo,
            &[(0.0, 78.0), (4.0, 66.0)],
            &[],
        );
        p.auto(
            7,
            28.0,
            4.0,
            AutoTarget::ChannelVol(p.channels[vinyl].id),
            &[(0.0, 0.8), (4.0, 1.0)],
            &[],
        );
        p.midi_map = vec![(74, open), (7, AutoTarget::TrackVol(2))];
        p.finish(&[
            "Drums", "Keys", "Bass", "Melody", "Vinyl", "Filter", "Tempo", "Crackle",
        ]);
        p
    }
}
