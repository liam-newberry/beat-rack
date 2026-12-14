//! Synthwave, 100 BPM in A minor: a driving bass, a wavetable pad, a gliding lead, a gated-style
//! snare and a slow-down ending.
//! Shows: the wavetable oscillator, glide and vibrato, unison, chorus / flanger / phaser, two
//! send buses (reverb and a dotted-eighth delay), toms, a tempo ramp and a master fade.

use super::*;

impl Project {
    pub fn midnight_highway() -> Self {
        let mut p = Project::empty();
        p.bpm = 100.0;
        p.tracks(&[
            ("Kick + Hats", 1.0),
            ("Snare", 1.0),
            ("Bass", 0.9),
            ("Pad", 0.7),
            ("Lead", 0.8),
            ("Arp", 0.7),
            ("Hall", 1.0),
            ("Echo", 1.0),
        ]);
        p.fx(2, FxKind::Compressor, &[(0, -16.0), (1, 4.0)]);
        p.fx(3, FxKind::Saturator, &[(0, 8.0), (2, 0.5), (4, 2.0)]);
        p.duck(3, 1, 2.0);
        p.fx(4, FxKind::Chorus, &[(0, 0.4), (1, 5.0), (4, 0.5)]);
        p.fx(4, FxKind::Width, &[(0, 1.7)]);
        p.fx(5, FxKind::Phaser, &[(0, 0.3), (4, 0.3)]);
        p.fx(6, FxKind::Flanger, &[(0, 0.15), (4, 0.35)]);
        p.fx(7, FxKind::Reverb, &[(0, 0.95), (1, 0.4), (3, 1.0)]);
        p.fx(8, FxKind::Delay, &[(0, 3.0), (1, 0.5), (2, 1.0)]);
        p.bus(7, &[(2, 0.45), (4, 0.35), (5, 0.3)]);
        p.bus(8, &[(5, 0.4), (6, 0.5)]);
        p.fx(0, FxKind::Saturator, &[(0, 5.0), (2, 0.4), (3, -2.0)]);

        let k = |s| kit("Classic 808", s);
        let kick = p.ch("Kick", k("Kick"), 1, 0.95, 0.0);
        let hat = p.ch("Hat", k("Closed Hat"), 1, 0.4, 0.2);
        let snare = p.ch("Snare", k("Snare"), 2, 0.9, 0.0);
        let clap = p.ch("Clap", k("Clap"), 2, 0.6, 0.0);
        let tom = p.ch("Tom", k("Tom"), 2, 0.8, -0.3);
        let bass = synth("Bass", |s| {
            s.osc2 = Wave::Saw;
            s.osc2_detune = 6.0;
            s.osc_mix = 0.4;
            s.cutoff = 700.0;
            s.env_amt = 1.5;
            s.amp = adsr(0.002, 0.15, 0.7, 0.06);
        });
        let bass = p.ch("Bass", bass, 3, 0.9, 0.0);
        let pad = synth("Pad", |s| {
            s.osc1 = Wave::Wavetable;
            s.wt_pos = 0.4;
            s.unison = 5;
            s.unison_detune = 30.0;
            s.cutoff = 1400.0;
            s.amp = adsr(1.2, 0.5, 0.85, 1.6);
        });
        let pad = p.ch("Wavetable Pad", pad, 4, 0.9, 0.0);
        let lead = synth("Lead", |s| {
            s.osc1 = Wave::Square;
            s.osc2 = Wave::Saw;
            s.glide = 0.08;
            s.unison = 2;
            s.lfo_target = LfoTarget::Pitch;
            s.lfo_rate = 5.5;
            s.lfo_depth = 0.25;
            s.cutoff = 3500.0;
        });
        let lead = p.ch("Lead", lead, 5, 0.8, 0.0);
        let arp = p.ch(
            "Arp",
            Instrument::Synth(SynthParams::preset("Pluck")),
            6,
            0.7,
            0.0,
        );

        p.patterns = vec![
            Pattern::new("Beat", 16),
            Pattern::new("Bass", 64),
            Pattern::new("Pad", 64),
            Pattern::new("Lead", 64),
            Pattern::new("Arp", 64),
            Pattern::new("Fill", 16),
        ];
        p.hits(0, kick, "X...|..o.|X...|..x.", 60, 0.0);
        p.hits(0, hat, "x.x.|x.x.|x.x.|x.xx", 60, 0.0);
        p.hits(0, snare, "....|X...|....|X...", 60, 0.0);
        p.hits(0, clap, "....|X...|....|X...", 60, 0.0);
        let fill = [
            (0.0, 60u8),
            (2.0, 60),
            (4.0, 57),
            (6.0, 57),
            (8.0, 53),
            (10.0, 53),
            (12.0, 48),
            (14.0, 48),
        ];
        p.put_v(5, tom, fill.iter().map(|&(s, k)| (s, 1.5, k, 0.85)));
        p.hits(5, snare, "....|....|....|X.XX", 60, 0.0);

        let roots = [33u8, 29, 36, 31]; // Am F C G
        let triads = [
            chord(57, "min"),
            chord(53, "maj"),
            chord(60, "maj"),
            chord(55, "maj"),
        ];
        let top = [81u8, 84, 84, 83];
        for i in 0..4 {
            let b = i as f64 * 16.0;
            let r = roots[i];
            let eighths: Vec<_> = [0, 12, 0, 12, 0, 12, 0, 7]
                .iter()
                .enumerate()
                .map(|(j, &o)| (b + j as f64 * 2.0, 1.6, r + o))
                .collect();
            p.put(1, bass, &eighths, 0.85);
            let hold: Vec<_> = triads[i].iter().map(|&k| (b, 16.0, k)).collect();
            p.put(2, pad, &hold, 0.6);
            let up: Vec<_> = (0..16)
                .map(|j| {
                    (
                        b + j as f64,
                        1.0,
                        triads[i][[0, 1, 2, 1][j % 4]] + 12 + if j % 8 >= 4 { 12 } else { 0 },
                    )
                })
                .collect();
            p.put(4, arp, &up, 0.6);
            let l = top[i];
            p.put(
                3,
                lead,
                &[(b, 6.0, l), (b + 6.0, 2.0, l - 2), (b + 8.0, 6.0, l - 4)],
                0.8,
            );
        }
        p.loosen(3, lead, 0.0, 0.08, 0.0, 0.0);

        p.arrange(&[
            (2, 3, 0.0, 32.0),
            (4, 5, 4.0, 28.0),
            (0, 0, 8.0, 24.0),
            (1, 2, 8.0, 24.0),
            (3, 4, 16.0, 16.0),
            (5, 1, 7.0, 1.0),
            (5, 1, 15.0, 1.0),
            (5, 1, 23.0, 1.0),
        ]);
        for (start, name) in [
            (0.0, "Intro"),
            (4.0, "Arp in"),
            (8.0, "Drive"),
            (16.0, "Lead"),
            (28.0, "Slow down"),
        ] {
            p.mark(start, name);
        }
        let open = AutoTarget::Cutoff(p.channels[pad].id);
        p.auto(6, 0.0, 8.0, open, &[(0.0, 400.0), (8.0, 2200.0)], &[0.4]);
        p.auto(
            7,
            28.0,
            4.0,
            AutoTarget::Tempo,
            &[(0.0, 100.0), (4.0, 70.0)],
            &[0.3],
        );
        p.auto(
            8,
            28.0,
            4.0,
            AutoTarget::TrackVol(0),
            &[(0.0, 1.0), (4.0, 0.0)],
            &[0.5],
        );
        p.auto(
            9,
            4.0,
            4.0,
            AutoTarget::TrackPan(6),
            &[(0.0, -0.6), (2.0, 0.6), (4.0, -0.6)],
            &[],
        );
        p.finish(&[
            "Beat",
            "Fills",
            "Bass",
            "Pad",
            "Lead",
            "Arp",
            "Pad filter",
            "Tempo",
            "Fade",
            "Arp pan",
        ]);
        p
    }
}
