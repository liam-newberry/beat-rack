//! Afrobeats, 104 BPM in D minor, lightly swung: congas, tabla, shakers and a rolling bassline.
//! Shows: recorded tabla as hand percussion with per-note pan, swing, glide on the bass, a ping-pong
//! delay on the guitar-style riff, pan automation and an arrangement that builds layer by layer.

use super::*;

impl Project {
    pub fn island_heat() -> Self {
        let mut p = Project::empty();
        p.bpm = 104.0;
        p.swing = 0.25;
        p.tracks(&[
            ("Drums", 1.0),
            ("Percussion", 0.9),
            ("Bass", 0.95),
            ("Guitar", 0.8),
            ("Keys", 0.7),
            ("Space", 1.0),
        ]);
        p.fx(1, FxKind::Compressor, &[(0, -14.0), (1, 3.0)]);
        p.fx(2, FxKind::Eq, &[(0, -2.0), (1, 1.0), (2, 2000.0), (3, 2.0)]);
        p.fx(3, FxKind::Saturator, &[(0, 6.0), (2, 0.5), (4, 2.0)]);
        p.fx(4, FxKind::Delay, &[(0, 3.0), (1, 0.4), (2, 0.3), (3, 1.0)]);
        p.fx(5, FxKind::Chorus, &[(4, 0.45)]);
        p.fx(6, FxKind::Reverb, &[(0, 0.6), (1, 0.4), (3, 1.0)]);
        p.bus(6, &[(2, 0.25), (4, 0.3), (5, 0.4)]);

        let a = |s| kit("Afrobeats", s);
        let t = |s| kit("Sonic Pi Tabla", s);
        let kick = p.ch("Kick", a("Kick"), 1, 0.95, 0.0);
        let rim = p.ch("Rim", a("Rim"), 1, 0.6, 0.1);
        let snare = p.ch("Snare", a("Snare"), 1, 0.8, 0.0);
        let hat = p.ch("Hat", a("Closed Hat"), 1, 0.4, 0.2);
        let shaker = p.ch("Shaker", a("Shaker"), 2, 0.5, -0.2);
        let conga = p.ch("Conga", a("Conga"), 2, 0.7, 0.3);
        let tabla = p.ch("Tabla", t("Tabla Na"), 2, 0.8, 0.0);
        let bass = synth("Bass", |s| {
            s.osc1 = Wave::Triangle;
            s.osc2 = Wave::Square;
            s.osc_mix = 0.2;
            s.glide = 0.04;
            s.cutoff = 600.0;
        });
        let bass = p.ch("Bass", bass, 3, 0.95, 0.0);
        let gtr = synth("Pluck", |s| {
            s.osc1 = Wave::Saw;
            s.osc2_semi = 0.0;
            s.cutoff = 1500.0;
            s.amp = adsr(0.001, 0.22, 0.0, 0.12);
        });
        let gtr = p.ch("Guitar", gtr, 4, 0.8, -0.2);
        let keys = p.ch(
            "Keys",
            Instrument::Synth(SynthParams::preset("Keys")),
            5,
            0.6,
            0.2,
        );

        p.patterns = vec![
            Pattern::new("Drums", 32),
            Pattern::new("Percussion", 32),
            Pattern::new("Bass", 64),
            Pattern::new("Riff", 64),
            Pattern::new("Chords", 64),
        ];
        p.hits(0, kick, "X..x|..x.|X..x|..x.|X..x|..x.|X.x.|..x.", 60, 0.0);
        p.hits(0, snare, "....|X...|....|X...|....|X...|....|X.xo", 60, 0.0);
        p.hits(0, rim, "..x.|..o.|x...|..x.|..x.|..o.|x...|..x.", 60, 0.0);
        p.hits(0, hat, "x.xx|x.xx|x.xx|x.xx|x.xx|x.xx|x.xx|x.xo", 60, 0.0);
        p.loosen(0, hat, 0.08, 0.2, 0.0, 0.0);
        let shake = "x.oo|x.ox|x.oo|x.ox|x.oo|x.ox|x.oo|xxox";
        p.hits(1, shaker, shake, 60, 0.0);
        p.hits(1, conga, "..x.|x...|..xx|....|..x.|x...|..xx|.x..", 57, 0.0);
        p.hits(1, conga, "....|..x.|....|x...|....|..x.|....|x.x.", 64, 0.0);
        p.hits(1, tabla, "....|....|x...|..o.|....|....|x...|.x.o", 60, 0.0);
        p.loosen(1, tabla, 0.0, 0.1, 15.0, 0.6);

        let roots = [38u8, 34, 41, 36]; // Dm Bb F C
        for (i, &r) in roots.iter().enumerate() {
            let b = i as f64 * 16.0;
            p.put(
                2,
                bass,
                &[
                    (b, 3.0, r),
                    (b + 3.0, 2.0, r),
                    (b + 6.0, 1.5, r + 12),
                    (b + 8.0, 3.0, r),
                    (b + 11.0, 2.0, r + 7),
                    (b + 14.0, 2.0, r + 5),
                ],
                0.85,
            );
        }
        let riffs: [[u8; 5]; 4] = [
            [62, 65, 69, 65, 74],
            [58, 62, 65, 62, 70],
            [65, 69, 72, 69, 77],
            [60, 64, 67, 64, 72],
        ];
        for (i, riff) in riffs.iter().enumerate() {
            let b = i as f64 * 16.0;
            let at = [0.0, 3.0, 6.0, 9.0, 12.0];
            let line: Vec<_> = at
                .iter()
                .zip(riff)
                .map(|(&s, &k)| (b + s, 1.5, k))
                .collect();
            p.put(3, gtr, &line, 0.8);
            let echo: Vec<_> = line.iter().map(|&(s, l, k)| (s + 1.0, l, k + 12)).collect();
            p.put(3, gtr, &echo, 0.3);
        }
        let kinds = ["min7", "maj7", "maj7", "dom7"];
        for (i, &r) in roots.iter().enumerate() {
            let hold: Vec<_> = chord(r + 24, kinds[i])
                .iter()
                .map(|&k| (i as f64 * 16.0 + 6.0, 4.0, k))
                .collect();
            p.put(4, keys, &hold, 0.6);
        }

        p.arrange(&[
            (1, 1, 0.0, 32.0),
            (2, 2, 4.0, 28.0),
            (0, 0, 8.0, 24.0),
            (3, 3, 12.0, 20.0),
            (4, 4, 16.0, 16.0),
        ]);
        for (start, name) in [
            (0.0, "Percussion"),
            (4.0, "Bass in"),
            (8.0, "Full groove"),
            (16.0, "Keys"),
            (28.0, "Strip back"),
        ] {
            p.mark(start, name);
        }
        let shake_pan = AutoTarget::ChannelPan(p.channels[shaker].id);
        p.auto(
            5,
            0.0,
            8.0,
            shake_pan,
            &[(0.0, -0.6), (2.0, 0.6), (4.0, -0.6), (6.0, 0.6), (8.0, 0.0)],
            &[],
        );
        p.auto(
            6,
            28.0,
            4.0,
            AutoTarget::TrackVol(0),
            &[(0.0, 1.0), (4.0, 0.0)],
            &[0.4],
        );
        p.finish(&[
            "Drums",
            "Percussion",
            "Bass",
            "Guitar",
            "Keys",
            "Pan",
            "Fade",
        ]);
        p
    }
}
