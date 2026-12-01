//! The demo songs: the house loop a new session opens with, a trap beat, and Sherm.

use crate::fx::FxKind;
use crate::project::{
    Adsr, AutoTarget, Automation, BAR, Clip, Effect, Instrument, Note, Pattern, Project,
    SamplerParams, SynthParams, Wave, humanize,
};

impl Project {
    /// Adds (start, len, key, velocity) notes to channel index `ch` in pattern `pat`.
    fn put_v(
        &mut self,
        pat: usize,
        ch: usize,
        notes: impl IntoIterator<Item = (f64, f64, u8, f32)>,
    ) {
        let id = self.channels[ch].id;
        let list = self.patterns[pat].notes.entry(id).or_default();
        list.extend(notes.into_iter().map(|(s, l, k, v)| Note::new(s, l, k, v)));
    }

    /// `put_v` with one velocity for every note.
    fn put(&mut self, pat: usize, ch: usize, notes: &[(f64, f64, u8)], vel: f32) {
        self.put_v(pat, ch, notes.iter().map(|&(s, l, k)| (s, l, k, vel)));
    }

    /// The project a new session opens with: a short arranged house loop.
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
        p
    }

    /// A 140 BPM half-time trap beat in C minor: 808s, hat rolls, bells, an intro filter sweep.
    pub fn trap() -> Self {
        let mut p = Project::empty();
        p.bpm = 140.0;
        for (i, n) in ["Drums", "808", "Melody", "Kick"].iter().enumerate() {
            p.mixer[i + 1].name = n.to_string();
        }
        let fx = |kind, vals: &[f32]| {
            let mut e = Effect::new(kind);
            e.p[..vals.len()].copy_from_slice(vals);
            e
        };
        p.mixer[1]
            .fx
            .push(fx(FxKind::Compressor, &[-14.0, 3.0, 3.0, 80.0, 2.0, 0.0]));
        // 808: grit, a little low end, and a duck under the kick so they don't fight.
        p.mixer[2]
            .fx
            .push(fx(FxKind::Distortion, &[10.0, 0.35, -3.0]));
        p.mixer[2].fx.push(fx(FxKind::Eq, &[3.0, -2.0, 400.0, 0.0]));
        p.mixer[2]
            .fx
            .push(fx(FxKind::Compressor, &[-24.0, 4.0, 1.0, 90.0, 1.0, 4.0]));
        // Melody: filter (swept open in the intro), ping-pong delay, big reverb.
        p.mixer[3].fx.push(fx(FxKind::Filter, &[0.0, 20000.0, 0.1]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Delay, &[3.0, 0.35, 0.22, 1.0]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Reverb, &[0.85, 0.4, 1.0, 0.3]));
        p.mixer[0].fx.push(fx(FxKind::Limiter, &[-0.3, 60.0]));
        p.mixer[1].vol = 0.6;
        p.mixer[2].vol = 0.42;
        p.mixer[4].vol = 0.6;

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel("Kick", sampler("Sonic Pi Drums/Heavy Kick"), 4);
        // The built-in 808 settles at 55 Hz; +27 st tuning makes note numbers play their real pitch.
        let e808 = p.add_channel(
            "808",
            Instrument::Sampler(SamplerParams {
                tune: 27.0,
                one_shot: false,
                release: 0.08,
                ..SamplerParams::new("builtin:Trap Hard/808 Long")
            }),
            2,
        );
        let clap = p.add_channel("Clap", sampler("TR-808 (Fischer)/Clap"), 1);
        let snare = p.add_channel("Snare", sampler("Sonic Pi Drums/Snare Hard"), 1);
        let hat = p.add_channel("Closed Hat", sampler("TR-808 (Fischer)/Closed Hat"), 1);
        let ohat = p.add_channel(
            "Open Hat",
            sampler("TR-808 (Fischer)/Open Hat (decay 2.5)"),
            1,
        );
        let bell = p.add_channel("Bell", Instrument::Synth(SynthParams::preset("Bell")), 3);
        let pad = p.add_channel("Pad", Instrument::Synth(SynthParams::preset("Pad")), 3);
        p.channels[e808].vol = 0.9;
        p.channels[snare].vol = 0.55;
        p.channels[hat].vol = 0.45;
        p.channels[ohat].vol = 0.35;
        p.channels[pad].vol = 0.4;
        p.channels[bell].pan = 0.1;

        p.patterns = vec![
            Pattern::new("Drums", 32),
            Pattern::new("808", 64),
            Pattern::new("Bells", 64),
            Pattern::new("Pad", 64),
            Pattern::new("Intro Hats", 32),
        ];

        // Drums, 2 bars. Half-time: clap + snare on beat 3.
        p.put(
            0,
            kick,
            &[
                (0.0, 1.0, 60),
                (11.0, 1.0, 60),
                (16.0, 1.0, 60),
                (19.0, 1.0, 60),
                (27.0, 1.0, 60),
            ],
            0.95,
        );
        p.put(0, clap, &[(8.0, 1.0, 60), (24.0, 1.0, 60)], 0.9);
        p.put(0, snare, &[(8.0, 1.0, 60), (24.0, 1.0, 60)], 0.8);
        p.put(0, ohat, &[(10.0, 1.0, 60), (26.0, 1.0, 60)], 0.7);
        let mut hats: Vec<(f64, f64, u8, f32)> = vec![];
        for s in (0..32).step_by(2) {
            let s = s as f64;
            let rolled = (12.0..16.0).contains(&s) || (28.0..32.0).contains(&s);
            if !rolled && s != 10.0 && s != 26.0 {
                hats.push((s, 1.0, 60, if s % 4.0 == 0.0 { 0.85 } else { 0.6 }));
            }
        }
        hats.extend([(21.0, 1.0, 60, 0.5), (23.0, 1.0, 60, 0.55)]); // 16th pickups
        // A 16th-triplet roll, then a 32nd roll into the turnaround.
        hats.extend((0..6).map(|i| (12.0 + i as f64 * 2.0 / 3.0, 0.5, 60, 0.45 + i as f32 * 0.07)));
        hats.extend((0..8).map(|i| (28.0 + i as f64 * 0.5, 0.5, 60, 0.4 + i as f32 * 0.07)));
        p.put_v(0, hat, hats);

        // Cm - Ab - Eb - Bb, one bar each.
        let roots = [36u8, 32, 39, 34];
        let pads = [[48u8, 51, 55], [44, 48, 51], [51, 55, 58], [46, 50, 53]];
        let bells: [[u8; 9]; 4] = [
            [79, 75, 72, 79, 80, 79, 75, 74, 75],
            [84, 80, 75, 84, 82, 80, 75, 79, 80],
            [82, 79, 75, 82, 84, 82, 79, 77, 79],
            [86, 82, 77, 86, 87, 86, 82, 77, 74],
        ];
        let rhythm = [0.0, 2.0, 4.0, 6.0, 7.0, 8.0, 10.0, 12.0, 14.0];
        for bar in 0..4 {
            let b = bar as f64 * BAR;
            let r = roots[bar];
            p.put_v(
                1,
                e808,
                [
                    (0.0, 2.5, r, 1.0),
                    (3.0, 2.5, r, 0.9),
                    (6.0, 3.5, r, 0.95),
                    (10.0, 1.0, r, 0.85),
                    (11.0, 2.5, r, 0.9),
                    (14.0, 2.0, r + 12, 0.85),
                ]
                .map(|(s, l, k, v)| (b + s, l, k, v)),
            );
            p.put_v(
                2,
                bell,
                rhythm
                    .iter()
                    .zip(bells[bar])
                    .map(|(&s, k)| (b + s, 1.5, k, if s % 4.0 == 0.0 { 0.85 } else { 0.62 })),
            );
            p.put(3, pad, &pads[bar].map(|k| (b, 16.0, k)), 0.5);
        }
        p.put_v(
            4,
            hat,
            (0..16).map(|i| (i as f64 * 2.0, 1.0, 60, if i % 2 == 0 { 0.6 } else { 0.42 })),
        );

        // Intro 4 · drop 8 · break 4 · drop 8 · outro 2.
        let c = Clip::pattern;
        p.playlist = vec![
            c(2, 2, 0, 24),
            c(3, 3, 0, 24),
            c(2, 2, 24, 2),
            c(0, 0, 4, 8),
            c(1, 1, 4, 8),
            c(4, 0, 12, 4),
            c(0, 0, 16, 8),
            c(1, 1, 16, 8),
        ];
        let target = AutoTarget::Fx {
            track: 3,
            slot: 0,
            param: 1,
            kind: FxKind::Filter,
        };
        let sweep = Automation {
            target,
            points: vec![(0.0, target.norm(300.0)), (4.0 * BAR, target.norm(20000.0))],
            curves: vec![],
        };
        p.playlist.push(Clip {
            auto: Some(sweep),
            ..c(0, 4, 0, 4)
        });
        p
    }

    /// A Bay Area "mob music" slap in the Mike Sherm style: 96 BPM, F harmonic minor, menacing
    /// piano riff, swung slap drums, bouncing 808s ducked under the kick, whistle lead on the hook.
    pub fn sherm() -> Self {
        let mut p = Project::empty();
        p.bpm = 96.0;
        p.swing = 0.22; // pushes the off-beat 16ths for the Bay bounce
        for (i, n) in ["Drums", "808", "Piano", "Kick", "Whistle", "Pad"]
            .iter()
            .enumerate()
        {
            p.mixer[i + 1].name = n.to_string();
        }
        let fx = |kind, vals: &[f32]| {
            let mut e = Effect::new(kind);
            e.p[..vals.len()].copy_from_slice(vals);
            e
        };
        p.mixer[1]
            .fx
            .push(fx(FxKind::Compressor, &[-16.0, 4.0, 2.0, 70.0, 3.0, 0.0]));
        p.mixer[2]
            .fx
            .push(fx(FxKind::Distortion, &[8.0, 0.3, -2.0]));
        p.mixer[2].fx.push(fx(FxKind::Eq, &[2.5, -3.0, 350.0, 0.0]));
        p.mixer[2]
            .fx
            .push(fx(FxKind::Compressor, &[-26.0, 5.0, 1.0, 80.0, 1.0, 4.0]));
        // Piano: filter (swept open in the intro), a touch of presence, short room.
        p.mixer[3]
            .fx
            .push(fx(FxKind::Filter, &[0.0, 20000.0, 0.15]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Eq, &[-2.0, 0.0, 1000.0, 2.5]));
        p.mixer[3]
            .fx
            .push(fx(FxKind::Reverb, &[0.55, 0.5, 0.8, 0.16]));
        p.mixer[4].fx.push(fx(FxKind::Eq, &[2.0, -2.5, 300.0, 1.5]));
        p.mixer[5]
            .fx
            .push(fx(FxKind::Delay, &[3.0, 0.42, 0.3, 1.0]));
        p.mixer[5]
            .fx
            .push(fx(FxKind::Reverb, &[0.85, 0.35, 1.0, 0.35]));
        p.mixer[6].fx.push(fx(FxKind::Filter, &[0.0, 1800.0, 0.05]));
        p.mixer[6]
            .fx
            .push(fx(FxKind::Reverb, &[0.9, 0.5, 1.0, 0.4]));
        p.mixer[0].fx.push(fx(FxKind::Limiter, &[-0.3, 70.0]));
        p.mixer[1].vol = 0.55;
        p.mixer[2].vol = 0.6;
        p.mixer[3].vol = 1.0;
        p.mixer[4].vol = 0.6;
        p.mixer[5].vol = 0.7;
        p.mixer[6].vol = 0.7;

        let sampler = |s: &str| Instrument::Sampler(SamplerParams::new(format!("builtin:{s}")));
        let kick = p.add_channel("Kick", sampler("Sonic Pi Drums/Kick Klub"), 4);
        let e808 = p.add_channel(
            "808",
            Instrument::Sampler(SamplerParams {
                tune: 27.0,
                one_shot: false,
                release: 0.07,
                ..SamplerParams::new("builtin:Bay Slap/808")
            }),
            2,
        );
        let clap = p.add_channel("Clap", sampler("TR-808 (Fischer)/Clap"), 1);
        let snare = p.add_channel("Snare", sampler("Sonic Pi Drums/Snare Hard"), 1);
        let rim = p.add_channel("Snap", sampler("Sonic Pi Electronic/Perc Snap2"), 1);
        let hat = p.add_channel("Closed Hat", sampler("Sonic Pi Drums/Cymbal Closed"), 1);
        let ohat = p.add_channel(
            "Open Hat",
            sampler("TR-808 (Fischer)/Open Hat (decay 2.5)"),
            1,
        );
        let adsr = |a, d, s, r| Adsr { a, d, s, r };
        // Recorded upright: accents (velocity above 80/127) hit the loud layer, the rest the soft one.
        let piano = p.add_channel(
            "Piano",
            Instrument::Sampler(SamplerParams::piano("builtin:Instruments/Upright Piano")),
            3,
        );
        let whistle = p.add_channel(
            "Whistle",
            Instrument::Synth(SynthParams {
                osc1: Wave::Sine,
                osc2: Wave::Sine,
                osc2_semi: 12.0,
                osc2_detune: 3.0,
                osc_mix: 0.1,
                cutoff: 9000.0,
                res: 0.0,
                env_amt: 0.0,
                amp: adsr(0.03, 0.2, 0.85, 0.35),
                gain: 0.38,
                ..SynthParams::preset("Lead")
            }),
            5,
        );
        let pad = p.add_channel("Strings", Instrument::Synth(SynthParams::preset("Pad")), 6);
        p.channels[e808].vol = 0.95;
        p.channels[snare].vol = 0.45;
        p.channels[rim].vol = 0.55;
        p.channels[hat].vol = 0.42;
        p.channels[ohat].vol = 0.32;
        p.channels[hat].pan = 0.15;
        p.channels[rim].pan = -0.2;
        p.channels[piano].vol = 0.95;

        p.patterns = vec![
            Pattern::new("Slap", 32),
            Pattern::new("808", 64),
            Pattern::new("Piano", 64),
            Pattern::new("Whistle", 64),
            Pattern::new("Strings", 64),
            Pattern::new("Intro Hats", 16),
        ];

        // Drums, 2 bars at full time: claps on 2 and 4, a bouncing kick, snaps as pickups.
        let kicks: [(f64, f32); 9] = [
            (0.0, 1.0),
            (3.0, 0.85),
            (6.0, 0.9),
            (10.0, 0.95),
            (16.0, 1.0),
            (19.0, 0.85),
            (23.0, 0.9),
            (26.0, 0.95),
            (30.0, 0.8),
        ];
        p.put_v(0, kick, kicks.map(|(s, v)| (s, 1.0, 60, v)));
        p.put(
            0,
            clap,
            &[
                (4.0, 1.0, 60),
                (12.0, 1.0, 60),
                (20.0, 1.0, 60),
                (28.0, 1.0, 60),
            ],
            0.95,
        );
        p.put(
            0,
            snare,
            &[
                (4.0, 1.0, 60),
                (12.0, 1.0, 60),
                (20.0, 1.0, 60),
                (28.0, 1.0, 60),
            ],
            0.7,
        );
        p.put_v(
            0,
            rim,
            [
                (7.0, 1.0, 60, 0.5),
                (15.0, 1.0, 60, 0.7),
                (27.0, 1.0, 60, 0.45),
                (31.0, 1.0, 60, 0.75),
            ],
        );
        let mut hats: Vec<(f64, f64, u8, f32)> = (0..16)
            .map(|i| (i as f64 * 2.0, 1.0, 60, if i % 2 == 0 { 0.8 } else { 0.55 }))
            .filter(|h| h.0 != 14.0 && h.0 != 30.0)
            .collect();
        hats.extend([5.0, 13.0, 21.0, 25.0, 29.0].map(|s| (s, 1.0, 60, 0.38)));
        p.put_v(0, hat, hats);
        p.put(0, ohat, &[(14.0, 1.0, 60), (30.0, 1.0, 60)], 0.6);
        p.put_v(
            5,
            hat,
            (0..8).map(|i| (i as f64 * 2.0, 1.0, 60, if i % 2 == 0 { 0.6 } else { 0.4 })),
        );
        p.put(5, rim, &[(15.0, 1.0, 60)], 0.5);

        // F harmonic minor: Fm - Db - Bbm - C (the C major's E natural is where the menace lives).
        let roots = [29u8, 37, 34, 36];
        let lows = [53u8, 49, 46, 48];
        let riffs: [[(f64, u8); 10]; 4] = [
            [
                (0.0, 77),
                (2.0, 72),
                (3.0, 68),
                (4.0, 72),
                (6.0, 77),
                (8.0, 77),
                (10.0, 80),
                (11.0, 79),
                (12.0, 77),
                (14.0, 72),
            ],
            [
                (0.0, 77),
                (2.0, 73),
                (3.0, 68),
                (4.0, 73),
                (6.0, 77),
                (8.0, 80),
                (10.0, 77),
                (11.0, 76),
                (12.0, 73),
                (14.0, 72),
            ],
            [
                (0.0, 77),
                (2.0, 73),
                (3.0, 70),
                (4.0, 73),
                (6.0, 77),
                (8.0, 82),
                (10.0, 80),
                (11.0, 79),
                (12.0, 77),
                (14.0, 73),
            ],
            [
                (0.0, 76),
                (2.0, 72),
                (3.0, 67),
                (4.0, 72),
                (6.0, 76),
                (8.0, 79),
                (10.0, 76),
                (11.0, 77),
                (12.0, 76),
                (14.0, 72),
            ],
        ];
        // An octave under the piano riff so the two don't mask each other.
        let strings = [[53u8, 56, 60], [53, 56, 61], [53, 58, 61], [52, 55, 60]];
        let whistles: [&[(f64, f64, u8)]; 4] = [
            &[
                (8.0, 2.0, 84),
                (10.0, 1.0, 85),
                (11.0, 1.0, 84),
                (12.0, 4.0, 80),
            ],
            &[(8.0, 3.0, 89), (12.0, 2.0, 88), (14.0, 2.0, 84)],
            &[
                (8.0, 2.0, 85),
                (10.0, 1.0, 84),
                (11.0, 1.0, 82),
                (12.0, 4.0, 80),
            ],
            &[
                (8.0, 2.0, 79),
                (10.0, 1.0, 80),
                (11.0, 1.0, 82),
                (12.0, 4.0, 84),
            ],
        ];
        for bar in 0..4 {
            let b = bar as f64 * BAR;
            let r = roots[bar];
            p.put_v(
                1,
                e808,
                [
                    (0.0, 2.5, r, 1.0),
                    (3.0, 3.0, r, 0.9),
                    (6.0, 1.0, r, 0.85),
                    (7.0, 2.5, r, 0.9),
                    (10.0, 4.0, r, 0.95),
                    (14.0, 2.0, r + 12, 0.85),
                ]
                .map(|(s, l, k, v)| (b + s, l, k, v)),
            );
            p.put_v(
                2,
                piano,
                riffs[bar].iter().map(|&(s, k)| {
                    (
                        b + s,
                        0.9,
                        k,
                        if s == 0.0 || s == 8.0 {
                            0.9
                        } else if s == 6.0 {
                            0.8
                        } else {
                            0.62
                        },
                    )
                }),
            );
            p.put_v(
                2,
                piano,
                [(b, 8.0, lows[bar], 0.55), (b + 8.0, 8.0, lows[bar], 0.45)],
            );
            p.put_v(
                3,
                whistle,
                whistles[bar].iter().map(|&(s, l, k)| (b + s, l, k, 0.8)),
            );
            p.put(4, pad, &strings[bar].map(|k| (b, 16.0, k)), 0.45);
        }
        // Loosen the piano off the grid (~6 ms at 96 BPM) so it plays like hands, not a sequencer.
        if let Some(keys) = p.patterns[2].notes.get_mut(&p.channels[piano].id) {
            let all: Vec<usize> = (0..keys.len()).collect();
            humanize(keys, &all, 0.04, 0.06, 96);
        }

        // Intro 4 · hook 8 · verse 8 · hook 8 · outro 2.
        let c = Clip::pattern;
        p.playlist = vec![
            c(2, 2, 0, 30),
            c(4, 4, 0, 30),
            c(0, 0, 4, 24),
            c(1, 1, 4, 24),
            c(3, 3, 4, 8),
            c(3, 3, 20, 8),
            c(5, 0, 2, 2),
            c(5, 0, 28, 2),
        ];
        let target = AutoTarget::Fx {
            track: 3,
            slot: 0,
            param: 1,
            kind: FxKind::Filter,
        };
        let sweep = Automation {
            target,
            points: vec![
                (0.0, target.norm(900.0)),
                (3.0 * BAR, target.norm(4000.0)),
                (4.0 * BAR, target.norm(20000.0)),
            ],
            curves: vec![],
        };
        p.playlist.push(Clip {
            auto: Some(sweep),
            ..c(0, 5, 0, 4)
        });
        p
    }
}
