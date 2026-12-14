//! House: the original demo, kept small. Sidechain pumping, EQ, delay, reverb and a filter sweep.

use super::*;

impl Project {
    /// A short arranged house loop at 124 BPM.
    pub fn demo() -> Self {
        let mut p = Project::empty();
        let names = ["Drums", "Bass", "Synths", "Kick"];
        for (i, n) in names.iter().enumerate() {
            p.mixer[i + 1].name = n.to_string();
        }
        // Kick gets its own track so bass and synths can duck to it (sidechain from track 4).
        let mut pump = Effect::new(FxKind::Compressor);
        pump.p = [-30.0, 8.0, 1.0, 160.0, 2.0, 4.0];
        p.mixer[1].fx.push(Effect::new(FxKind::Compressor));
        p.mixer[2].fx.push(Effect::new(FxKind::Eq));
        p.mixer[2].fx.push(pump.clone());
        p.mixer[3].fx.push(pump);
        p.mixer[3].fx.push(Effect::new(FxKind::Delay));
        p.mixer[3].fx.push(Effect::new(FxKind::Reverb));
        p.mixer[0].fx.push(Effect::new(FxKind::Limiter));
        p.mixer[1].vol = 1.1;
        p.mixer[2].vol = 1.0;
        p.mixer[3].vol = 1.0;
        p.mixer[4].vol = 1.2;

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel(
            "Kick",
            sampler("TR-808 (Fischer)/Kick (tone 7.5, decay 5)"),
            4,
        );
        let clap = p.add_channel("Clap", sampler("TR-808 (Fischer)/Clap"), 1);
        let hat = p.add_channel("Closed Hat", sampler("TR-808 (Fischer)/Closed Hat"), 1);
        let ohat = p.add_channel(
            "Open Hat",
            sampler("TR-808 (Fischer)/Open Hat (decay 5)"),
            1,
        );
        let bass = p.add_channel("Bass", Instrument::Synth(SynthParams::preset("Bass")), 2);
        let pad = p.add_channel("Pad", Instrument::Synth(SynthParams::preset("Pad")), 3);
        let pluck = p.add_channel("Pluck", Instrument::Synth(SynthParams::preset("Pluck")), 3);
        p.channels[hat].vol = 0.5;
        p.channels[ohat].vol = 0.45;
        p.channels[pad].vol = 1.0;
        p.channels[pluck].vol = 0.55;

        p.patterns = vec![
            Pattern::new("Beat", 16),
            Pattern::new("Bassline", 64),
            Pattern::new("Chords", 64),
            Pattern::new("Arp", 64),
        ];
        p.put(
            0,
            kick,
            &[
                (0.0, 1.0, 60),
                (4.0, 1.0, 60),
                (8.0, 1.0, 60),
                (12.0, 1.0, 60),
            ],
            0.9,
        );
        p.put(0, clap, &[(4.0, 1.0, 60), (12.0, 1.0, 60)], 0.8);
        p.put(
            0,
            hat,
            &[(2.0, 1.0, 60), (6.0, 1.0, 60), (10.0, 1.0, 60)],
            0.8,
        );
        p.put(
            0,
            hat,
            &[
                (1.0, 1.0, 60),
                (3.0, 1.0, 60),
                (5.0, 1.0, 60),
                (7.0, 1.0, 60),
                (9.0, 1.0, 60),
                (11.0, 1.0, 60),
                (13.0, 1.0, 60),
                (15.0, 1.0, 60),
            ],
            0.4,
        );
        p.put(0, ohat, &[(14.0, 1.0, 60)], 0.7);

        // Am - F - C - G, one bar each.
        let roots = [45u8, 41, 48, 43];
        let chords = [[57u8, 60, 64], [53, 57, 60], [55, 60, 64], [55, 59, 62]];
        for (bar, (&root, chord)) in roots.iter().zip(&chords).enumerate() {
            let b = bar as f64 * BAR;
            let bassline: Vec<_> = [2.0, 6.0, 10.0, 14.0]
                .iter()
                .map(|&s| (b + s, 1.5, root))
                .collect();
            p.put(1, bass, &bassline, 0.85);
            p.put(2, pad, &chord.map(|k| (b, 16.0, k)), 0.7);
            let arp: Vec<_> = (0..8)
                .map(|i| (b + i as f64 * 2.0, 1.0, chord[[0, 1, 2, 1][i % 4]] + 12))
                .collect();
            p.put(3, pluck, &arp, 0.75);
        }

        p.playlist = vec![
            Clip::pattern(2, 2, 0, 16),
            Clip::pattern(0, 0, 4, 12),
            Clip::pattern(1, 1, 4, 12),
            Clip::pattern(3, 3, 8, 8),
        ];
        // Open the pad's filter over the 4-bar intro.
        let target = AutoTarget::Cutoff(p.channels[pad].id);
        let sweep = Automation {
            target,
            points: vec![(0.0, target.norm(600.0)), (4.0 * BAR, target.norm(2500.0))],
            curves: vec![],
        };
        p.playlist.push(Clip {
            auto: Some(sweep),
            ..Clip::pattern(0, 4, 0, 4)
        });
        for (bar, name) in [(0.0, "Pad"), (4.0, "Beat and bass"), (8.0, "Arp")] {
            p.mark(bar, name);
        }
        p
    }
}
