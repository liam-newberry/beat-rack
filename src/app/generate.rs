//! Pattern generators create independent patterns. No existing notes are replaced.
use super::{App, View};
use crate::project::{Instrument, MAX_CHANNELS, Note, Pattern, Project, SamplerParams};
use eframe::egui::{self, Ui};

const PROGRESSIONS: [(&str, [usize; 4]); 4] = [
    ("I – V – vi – IV", [0, 4, 5, 3]),
    ("vi – IV – I – V", [5, 3, 0, 4]),
    ("ii – V – I – vi", [1, 4, 0, 5]),
    ("I – IV – V – I", [0, 3, 4, 0]),
];
const MINOR_NAMES: [&str; 4] = [
    "i – v – VI – iv",
    "VI – iv – i – v",
    "ii° – v – i – VI",
    "i – iv – v – i",
];
const BEATS: [&str; 3] = ["House", "Boom bap", "Half-time"];
#[derive(Default)]
pub(super) struct Generator {
    root: usize,
    minor: bool,
    seventh: bool,
    progression: usize,
    beat: usize,
    hats: bool,
}

impl Generator {
    fn chords(&self, id: u32, bar: u32) -> Pattern {
        let scale = if self.minor {
            [0, 2, 3, 5, 7, 8, 10]
        } else {
            [0, 2, 4, 5, 7, 9, 11]
        };
        let (name, degrees) = PROGRESSIONS[self.progression];
        let name = if self.minor {
            MINOR_NAMES[self.progression]
        } else {
            name
        };
        let mut p = Pattern::new(
            format!(
                "{} {} · {name}",
                crate::ui::key_name(60 + self.root as u8).trim_end_matches('4'),
                if self.minor { "minor" } else { "major" }
            ),
            4 * bar,
        );
        let notes = p.notes.entry(id).or_default();
        for (i, degree) in degrees.into_iter().enumerate() {
            for voice in 0..if self.seventh { 4 } else { 3 } {
                let d = degree + 2 * voice;
                let key = 48 + self.root + scale[d % 7] + 12 * (d / 7);
                notes.push(Note::new(
                    i as f64 * bar as f64,
                    bar as f64 * 0.94,
                    key as u8,
                    0.75,
                ));
            }
        }
        p
    }
    fn drums(&self, project: &mut Project) -> Option<Pattern> {
        let bar = project.bar() as u32;
        let selected = ["Kick", "Clap", "Closed Hat"];
        let mut ids = selected.map(|sound| {
            project
                .channels
                .iter()
                .find(|ch| {
                    ch.inst
                        .source()
                        .is_some_and(|s| s == format!("builtin:Trap Hard/{sound}"))
                })
                .map(|ch| ch.id)
        });
        if ids.iter().filter(|id| id.is_none()).count() + project.channels.len() > MAX_CHANNELS {
            return None;
        }
        for (i, id) in ids.iter_mut().enumerate() {
            if id.is_none() {
                let name = selected[i];
                let source = format!("builtin:Trap Hard/{name}");
                let index = project.add_channel(
                    name,
                    Instrument::Sampler(SamplerParams::for_source(&source)),
                    0,
                );
                *id = Some(project.channels[index].id);
            }
        }
        let mut p = Pattern::new(format!("{} drums", BEATS[self.beat]), 2 * bar);
        for b in 0..2 {
            let kick: &[u32] = match (self.beat, b) {
                (0, _) => &[0, 4, 8, 12],
                (1, 0) => &[0, 7, 10],
                (1, _) => &[0, 3, 7, 10, 14],
                (_, 0) => &[0, 6, 11],
                _ => &[0, 5, 10, 15],
            };
            let snare: &[u32] = if self.beat == 2 { &[8] } else { &[4, 12] };
            for (i, steps) in [kick, snare, &[0, 2, 4, 6, 8, 10, 12, 14]]
                .into_iter()
                .enumerate()
            {
                let notes = p.notes.entry(ids[i].unwrap()).or_default();
                for &step in steps
                    .iter()
                    .chain([13, 15].iter().filter(|_| i == 2 && b == 1 && self.hats))
                {
                    let start = (b * bar) as f64 + (step * bar) as f64 / 16.;
                    notes.push(Note::new(
                        start,
                        0.25,
                        60,
                        if i == 2 {
                            if step % 4 == 0 { 0.5 } else { 0.72 }
                        } else {
                            0.9
                        },
                    ));
                }
            }
        }
        Some(p)
    }
}

impl App {
    pub fn generator_menu(&mut self, ui: &mut Ui, chords: bool) {
        let label = if chords {
            "Progression"
        } else {
            "Drum pattern"
        };
        let mut create = false;
        ui.menu_button(label, |ui| {
            let g = &mut self.generator;
            if chords {
                ui.label("Four bars on the selected channel");
                ui.horizontal(|ui| {
                    let names = [
                        "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
                    ];
                    egui::ComboBox::from_label("Key")
                        .selected_text(names[g.root])
                        .show_ui(ui, |ui| {
                            for (i, name) in names.iter().enumerate() {
                                ui.selectable_value(&mut g.root, i, *name);
                            }
                        });
                    ui.checkbox(&mut g.minor, "Minor");
                });
                for (i, (name, _)) in PROGRESSIONS.iter().enumerate() {
                    ui.selectable_value(
                        &mut g.progression,
                        i,
                        if g.minor { MINOR_NAMES[i] } else { *name },
                    );
                }
                ui.checkbox(&mut g.seventh, "Seventh chords");
            } else {
                ui.label("Two bars · Trap Hard kit");
                for (i, name) in BEATS.iter().enumerate() {
                    ui.selectable_value(&mut g.beat, i, *name);
                }
                ui.checkbox(&mut g.hats, "Hat fill");
            }
            if ui
                .add_enabled(!self.recording, egui::Button::new("Create new pattern"))
                .on_disabled_hover_text("Turn Record off to generate patterns")
                .clicked()
            {
                create = true;
                ui.close();
            }
        })
        .response
        .on_hover_text("Generate a new pattern and keep existing notes intact");
        if !create {
            return;
        }
        let pattern = if chords {
            let Some(c) = self.project.channels.get(self.sel_channel) else {
                return;
            };
            self.generator.chords(c.id, self.project.bar() as u32)
        } else {
            let Some(p) = self.generator.drums(&mut self.project) else {
                self.status = "No room for the drum channels.".into();
                return;
            };
            p
        };
        self.project.patterns.push(pattern);
        self.set_pattern(self.project.patterns.len() - 1);
        self.set_song_mode(false);
        self.view = if chords { View::PianoRoll } else { View::Rack };
        self.status = "Created a new pattern. Press Space to audition.".into();
    }
}

#[test]
fn generators_follow_meter_and_preserve_source() {
    let g = Generator {
        seventh: true,
        hats: true,
        ..Default::default()
    };
    let p = g.chords(1, 12);
    assert_eq!(p.len, 48);
    assert_eq!(
        p.notes[&1]
            .iter()
            .take(4)
            .map(|n| n.key)
            .collect::<Vec<_>>(),
        [48, 52, 55, 59]
    );
    let mut project = Project::empty();
    project.time_sig = (3, 4);
    let beat = g.drums(&mut project).unwrap();
    assert_eq!(beat.len, 24);
    assert_eq!(beat.notes.len(), 3);
    assert!(beat.notes.values().flatten().all(|n| n.start < 24.));
    g.drums(&mut project).unwrap();
    assert_eq!(project.channels.len(), 3);
    assert!(project.patterns[0].notes.is_empty());
}
