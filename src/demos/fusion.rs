//! Jazz-funk fusion, 112 BPM in E dorian: a 7/8 groove (2+2+3) that opens into 4/4 and comes back.
//! Shows: odd time signatures and mid-song changes, the recorded upright piano and tabla, a
//! slap-style synth bass with glide, a flute-like lead with vibrato, an electric piano with
//! tremolo, a tempo push and MIDI-learn mappings.

use super::*;

/// Em7, A7, Dmaj7, Bm7: bass note and the chord above it.
const CHANGES: [(u8, &str, u8); 4] = [
    (40, "min7", 52),
    (45, "dom7", 57),
    (38, "maj7", 50),
    (35, "min7", 59),
];

impl Project {
    pub fn seven_steps() -> Self {
        let mut p = Project::empty();
        p.bpm = 112.0;
        p.time_sig = (7, 8);
        p.set_sig(16, Some((4, 4)));
        p.set_sig(24, Some((7, 8)));
        p.tracks(&[
            ("Drums", 1.0),
            ("Tabla", 0.85),
            ("Bass", 0.95),
            ("Piano", 0.9),
            ("Keys", 0.6),
            ("Flute", 0.8),
            ("Room", 1.0),
        ]);
        p.fx(1, FxKind::Compressor, &[(0, -14.0), (1, 3.0)]);
        p.fx(2, FxKind::Eq, &[(0, -1.0), (1, 1.0), (2, 3000.0), (3, 2.0)]);
        p.fx(3, FxKind::Compressor, &[(0, -18.0), (1, 4.0), (2, 10.0)]);
        p.fx(3, FxKind::Saturator, &[(0, 6.0), (2, 0.4), (4, 2.0)]);
        p.fx(4, FxKind::ParamEq, &[(2, 2500.0), (3, 2.0)]);
        p.fx(5, FxKind::Phaser, &[(0, 0.25), (4, 0.3)]);
        p.fx(6, FxKind::Delay, &[(0, 3.0), (1, 0.35), (2, 0.25)]);
        p.fx(7, FxKind::Reverb, &[(0, 0.6), (1, 0.5), (3, 1.0)]);
        p.bus(7, &[(2, 0.2), (4, 0.3), (5, 0.3), (6, 0.35)]);

        let g = |s| kit("G-Funk", s);
        let kick = p.ch("Kick", g("Kick"), 1, 0.95, 0.0);
        let snare = p.ch("Snare", g("Snare"), 1, 0.8, 0.0);
        let hat = p.ch("Hat", g("Closed Hat"), 1, 0.4, 0.2);
        let open = p.ch("Open Hat", g("Open Hat"), 1, 0.35, -0.2);
        let na = p.ch("Tabla Na", kit("Sonic Pi Tabla", "Tabla Na"), 2, 0.8, -0.3);
        let ghe = p.ch(
            "Tabla Ghe",
            kit("Sonic Pi Tabla", "Tabla Ghe3"),
            2,
            0.8,
            0.3,
        );
        let bass = synth("Pluck", |s| {
            s.osc1 = Wave::Square;
            s.osc2 = Wave::Saw;
            s.osc_mix = 0.3;
            s.sub = 0.4;
            s.cutoff = 500.0;
            s.env_amt = 3.0;
            s.amp = adsr(0.002, 0.18, 0.25, 0.08);
            s.glide = 0.02;
            s.gain = 0.5;
        });
        let bass = p.ch("Slap Bass", bass, 3, 0.9, 0.0);
        let piano = Instrument::Sampler(SamplerParams::piano("builtin:Instruments/Upright Piano"));
        let piano = p.ch("Upright Piano", piano, 4, 0.9, -0.1);
        let ep = synth("Keys", |s| {
            s.lfo_target = LfoTarget::Volume;
            s.lfo_rate = 5.0;
            s.lfo_depth = 0.4;
        });
        let ep = p.ch("Electric Piano", ep, 5, 0.6, 0.25);
        let flute = synth("Lead", |s| {
            s.osc1 = Wave::Triangle;
            s.osc2 = Wave::Sine;
            s.osc2_semi = 12.0;
            s.osc_mix = 0.3;
            s.glide = 0.06;
            s.lfo_target = LfoTarget::Pitch;
            s.lfo_rate = 5.0;
            s.lfo_depth = 0.3;
            s.cutoff = 4000.0;
            s.amp = adsr(0.04, 0.2, 0.8, 0.2);
        });
        let flute = p.ch("Flute", flute, 6, 0.8, 0.0);

        // Patterns 0..5 are in 7/8 (14 steps a bar), 5..10 in 4/4 (16); four bars each but the groove.
        p.patterns = vec![
            Pattern::new("Groove 7/8", 14),
            Pattern::new("Bass 7/8", 56),
            Pattern::new("Piano 7/8", 56),
            Pattern::new("Keys 7/8", 56),
            Pattern::new("Flute 7/8", 56),
            Pattern::new("Groove 4/4", 16),
            Pattern::new("Bass 4/4", 64),
            Pattern::new("Piano 4/4", 64),
            Pattern::new("Flute 4/4", 64),
        ];
        // 7/8 as 2+2+3 eighths: beats at steps 0, 4 and 8.
        p.hits(0, kick, "X..o|..x.|X..x|..x.", 60, 0.0);
        p.hits(0, snare, "....|X...|....|X...", 60, 0.0);
        p.hits(0, hat, "x.x.|x.x.|x.x.|x.x.", 60, 0.0);
        p.hits(0, open, "....|....|....|..X.", 60, 0.0);
        p.hits(0, na, "x...|..o.|x...|..x.", 60, 0.0);
        p.hits(0, ghe, "..o.|x...|..x.|....", 60, 0.0);
        p.hits(5, kick, "X..o|..x.|..x.|x...", 60, 0.0);
        p.hits(5, snare, "....|X...|....|X..o", 60, 0.0);
        p.hits(5, hat, "x.xx|x.xx|x.xx|x.xx", 60, 0.0);
        p.hits(5, na, "x...|..o.|x...|..x.", 60, 0.0);
        p.hits(5, ghe, "..o.|x...|..x.|x...", 60, 0.0);
        p.loosen(0, hat, 0.06, 0.15, 0.0, 0.0);

        for (i, &(root, kind, top)) in CHANGES.iter().enumerate() {
            let notes = chord(top, kind);
            let b7 = i as f64 * 14.0;
            let slap = [
                (0.0, 1.5, 0),
                (2.0, 1.0, 12),
                (4.0, 1.5, 0),
                (6.0, 1.0, 7),
                (8.0, 1.5, 0),
                (10.0, 1.0, 12),
                (12.0, 1.5, 7),
            ];
            let line: Vec<_> = slap
                .iter()
                .map(|&(s, l, o)| (b7 + s, l, root + o))
                .collect();
            p.put(1, bass, &line, 0.85);
            for (at, len) in [(0.0, 3.0), (4.0, 3.0), (8.0, 4.0)] {
                let hit: Vec<_> = notes.iter().map(|&k| (b7 + at, len, k)).collect();
                p.put(2, piano, &hit, 0.65);
            }
            let ep_hit: Vec<_> = notes.iter().map(|&k| (b7 + 6.0, 2.0, k + 12)).collect();
            p.put(3, ep, &ep_hit, 0.5);
            let b4 = i as f64 * 16.0;
            let funk = [0.0, 3.0, 6.0, 8.0, 11.0, 14.0];
            let line: Vec<_> = funk
                .iter()
                .enumerate()
                .map(|(j, &s)| (b4 + s, 1.5, root + if j % 3 == 2 { 12 } else { 0 }))
                .collect();
            p.put(6, bass, &line, 0.85);
            for at in [3.0, 6.0, 10.0, 14.0] {
                let hit: Vec<_> = notes.iter().map(|&k| (b4 + at, 1.5, k)).collect();
                p.put(7, piano, &hit, 0.65);
            }
        }
        p.loosen(2, piano, 0.1, 0.12, 4.0, 0.2);
        p.loosen(7, piano, 0.1, 0.12, 4.0, 0.2);
        let tune7 = [
            (0.0, 3.0, 71u8),
            (4.0, 2.0, 74),
            (8.0, 5.0, 76),
            (14.0, 3.0, 73),
            (18.0, 2.0, 76),
            (22.0, 4.0, 79),
            (28.0, 3.0, 74),
            (32.0, 2.0, 78),
            (36.0, 5.0, 81),
            (42.0, 3.0, 71),
            (46.0, 2.0, 74),
            (50.0, 6.0, 78),
        ];
        p.put(4, flute, &tune7, 0.75);
        let tune4 = [
            (0.0, 3.0, 76u8),
            (4.0, 2.0, 79),
            (7.0, 3.0, 83),
            (12.0, 4.0, 81),
            (16.0, 2.0, 73),
            (19.0, 3.0, 76),
            (24.0, 2.0, 79),
            (28.0, 4.0, 76),
            (32.0, 3.0, 78),
            (36.0, 2.0, 81),
            (40.0, 5.0, 86),
            (48.0, 3.0, 74),
            (52.0, 2.0, 78),
            (56.0, 6.0, 83),
        ];
        p.put(8, flute, &tune4, 0.8);

        p.arrange(&[
            (2, 3, 0.0, 16.0),
            (0, 0, 2.0, 14.0),
            (1, 2, 4.0, 12.0),
            (3, 4, 4.0, 12.0),
            (4, 5, 8.0, 8.0),
            (7, 3, 16.0, 8.0),
            (5, 0, 16.0, 8.0),
            (6, 2, 16.0, 8.0),
            (8, 5, 16.0, 8.0),
            (2, 3, 24.0, 16.0),
            (0, 0, 24.0, 16.0),
            (1, 2, 24.0, 16.0),
            (3, 4, 24.0, 16.0),
            (4, 5, 24.0, 16.0),
        ]);
        for (start, name) in [
            (0.0, "Head in 7/8"),
            (8.0, "Flute"),
            (16.0, "Solo in 4/4"),
            (24.0, "Back in 7/8"),
        ] {
            p.mark(start, name);
        }
        p.auto(
            6,
            24.0,
            8.0,
            AutoTarget::Tempo,
            &[(0.0, 112.0), (8.0, 124.0)],
            &[0.3],
        );
        p.auto(
            7,
            36.0,
            4.0,
            AutoTarget::TrackVol(0),
            &[(0.0, 1.0), (4.0, 0.0)],
            &[0.4],
        );
        p.midi_map = vec![
            (1, AutoTarget::Cutoff(p.channels[flute].id)),
            (11, AutoTarget::TrackVol(4)),
        ];
        p.finish(&[
            "Drums", "Tabla", "Bass", "Piano", "Keys", "Flute", "Tempo", "Fade",
        ]);
        p
    }
}
