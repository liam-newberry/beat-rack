use super::theme;
use crate::app::{App, View};
use crate::kits;
use crate::project::{
    AutoTarget, Channel, Instrument, MAX_CHANNELS, MIXER_TRACKS, Note, SYNTH_PRESETS,
    SamplerParams, SynthParams,
};
use eframe::egui::{self, Color32, Stroke, Ui};

enum Action {
    Select(usize),
    Open(usize),
    Duplicate(usize),
    Move(usize, isize),
    Delete(usize),
    /// Steps every n steps for a channel; 0 clears it.
    Fill(usize, u32),
}

const SHORTCUTS: &str = "Click steps to toggle\n\
     Double-click a name: open its piano roll\n\
     Right-click a name: duplicate, move, delete, fill every n steps, automate pitch bend\n\
     Right-click a slider: automate it";

pub fn show(app: &mut App, ui: &mut Ui) {
    let accent = super::accent(app);
    let cur = app.cur_pattern;
    if app.project.channels.is_empty() {
        ui.weak("No channels yet. Use “+ Add channel” to add a drum, a sample or a synth.");
    }
    ui.horizontal_wrapped(|ui| {
        app.generator_menu(ui, false);
        ui.strong(format!("Channel Rack — {}", app.project.patterns[cur].name));
        let full = app.project.channels.len() >= MAX_CHANNELS;
        ui.add_enabled_ui(!full, |ui| {
            ui.menu_button("+ Add channel", |ui| {
                let add = |app: &mut App, name: &str, inst| {
                    let track = app
                        .project
                        .channels
                        .get(app.sel_channel)
                        .map_or(0, |c| c.track);
                    app.sel_channel = app.project.add_channel(name, inst, track);
                };
                ui.label("Built-in kits");
                for kit in kits::kit_names() {
                    ui.menu_button(kit, |ui| {
                        if ui.button("Whole kit").clicked() {
                            app.load_kit(kit);
                        }
                        ui.separator();
                        for sound in kits::sounds_in(kit) {
                            if ui.button(sound).clicked() {
                                let source = format!("builtin:{kit}/{sound}");
                                let inst = SamplerParams::for_source(&source);
                                add(app, sound, Instrument::Sampler(inst));
                            }
                        }
                    });
                }
                ui.separator();
                if ui.button("Slicer (chop a loop)…").clicked() {
                    let inst = crate::project::SlicerParams {
                        source: String::new(),
                        slices: vec![0],
                        tune: 0.0,
                    };
                    add(app, "Slicer", Instrument::Slicer(inst));
                    app.load_sample_dialog(app.sel_channel);
                }
                if ui.button("From WAV file…").clicked() {
                    add(app, "Sample", Instrument::Sampler(SamplerParams::new("")));
                    app.load_sample_dialog(app.sel_channel);
                }
                ui.separator();
                ui.label("Synth");
                for p in SYNTH_PRESETS {
                    if ui.button(p).clicked() {
                        add(app, p, Instrument::Synth(SynthParams::preset(p)));
                    }
                }
            });
        });
        ui.weak("ⓘ Shortcuts").on_hover_text(SHORTCUTS);
    });
    ui.separator();

    let playhead = app.pattern_playhead().map(|p| p.floor() as u32);
    let len = app.project.patterns[cur].len;
    let mut action = None;

    egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().slider_width = 60.0;
        let (channels, patterns) = (&mut app.project.channels, &mut app.project.patterns);
        let pat = &mut patterns[cur];
        let can_duplicate = channels.len() < MAX_CHANNELS;
        egui::Grid::new("rack").spacing([6.0, 5.0]).show(ui, |ui| {
            for (i, ch) in channels.iter_mut().enumerate() {
                ui.toggle_value(&mut ch.mute, "M").on_hover_text("Mute");
                ui.toggle_value(&mut ch.solo, "S").on_hover_text("Solo");
                let vol = ui
                    .add(egui::Slider::new(&mut ch.vol, 0.0..=1.25).show_value(false))
                    .on_hover_text("Volume");
                super::automatable(vol, &mut app.auto_request, AutoTarget::ChannelVol(ch.id));
                let pan = ui
                    .add(
                        egui::Slider::new(&mut ch.pan, -1.0..=1.0)
                            .trailing_fill(false)
                            .show_value(false),
                    )
                    .on_hover_text("Pan");
                super::automatable(pan, &mut app.auto_request, AutoTarget::ChannelPan(ch.id));
                ui.add(
                    egui::DragValue::new(&mut ch.track)
                        .range(0..=MIXER_TRACKS - 1)
                        .prefix("→ "),
                )
                .on_hover_text("Mixer track (0 = master)");

                let (icon, kind) = theme::instrument_badge(&ch.inst);
                let name = ui.add_sized(
                    [130.0, 22.0],
                    egui::Button::selectable(app.sel_channel == i, format!("{icon} {}", ch.name)),
                );
                let name = name.on_hover_text(format!(
                    "{kind} · {}\nDouble-click to edit notes. Right-click for channel actions.",
                    ch.name
                ));
                if name.clicked() {
                    action = Some(Action::Select(i));
                }
                if name.double_clicked() {
                    action = Some(Action::Open(i));
                }
                name.context_menu(|ui| {
                    if ui.button("Open piano roll").clicked() {
                        action = Some(Action::Open(i));
                    }
                    if ui
                        .add_enabled(can_duplicate, egui::Button::new("Duplicate"))
                        .on_disabled_hover_text("Channel limit reached")
                        .clicked()
                    {
                        action = Some(Action::Duplicate(i));
                    }
                    if ui.button("Move up").clicked() {
                        action = Some(Action::Move(i, -1));
                    }
                    if ui.button("Move down").clicked() {
                        action = Some(Action::Move(i, 1));
                    }
                    if ui.button("Delete").clicked() {
                        action = Some(Action::Delete(i));
                    }
                    ui.separator();
                    for every in [1, 2, 4, 8] {
                        let label = match every {
                            1 => "Fill every step".to_string(),
                            n => format!("Fill every {n} steps"),
                        };
                        if ui.button(label).clicked() {
                            action = Some(Action::Fill(i, every));
                        }
                    }
                    if ui.button("Clear steps").clicked() {
                        action = Some(Action::Fill(i, 0));
                    }
                    ui.separator();
                    if ui.button("Automate pitch bend").clicked() {
                        let bend = AutoTarget::Bend(ch.id);
                        app.auto_request = Some(super::ControlAction::Automate(bend));
                    }
                });

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let notes = pat.notes.get(&ch.id);
                    let melodic = notes
                        .is_some_and(|n| n.iter().any(|n| n.key != 60 || n.start.fract() != 0.0));
                    let mut toggle = None;
                    // Reserve full grid width, creating widgets only for visible steps.
                    ui.spacing_mut().interact_size.x = 20.;
                    let origin = ui.cursor().min.x;
                    let first = (((ui.clip_rect().left() - origin) / 22.).floor() as u32).min(len);
                    let last =
                        (((ui.clip_rect().right() - origin) / 22.).ceil() as u32).clamp(first, len);
                    ui.add_space(first as f32 * 22.);
                    ui.skip_ahead_auto_ids(first as usize);
                    for s in first..last {
                        let on = notes.is_some_and(|n| n.iter().any(|n| n.start == s as f64));
                        let fill = if on {
                            if melodic { theme::TEAL } else { accent }
                        } else if (s / 4) % 2 == 0 {
                            Color32::from_rgb(54, 54, 58)
                        } else {
                            Color32::from_rgb(42, 42, 45)
                        };
                        let mut b = egui::Button::new("")
                            .fill(fill)
                            .corner_radius(5)
                            .min_size(egui::vec2(20.0, 24.0));
                        if playhead == Some(s) {
                            b = b.stroke(Stroke::new(2.0, Color32::WHITE));
                        }
                        let r = ui.add_sized([20., 24.], b);
                        if r.clicked() || (on && r.secondary_clicked()) {
                            toggle = Some((s as f64, on));
                        }
                    }
                    ui.add_space((len - last) as f32 * 22.);
                    if let Some((s, on)) = toggle {
                        let list = pat.notes.entry(ch.id).or_default();
                        if on {
                            list.retain(|n| n.start != s);
                        } else {
                            list.push(Note::step(s));
                        }
                        if list.is_empty() {
                            pat.notes.remove(&ch.id);
                        }
                    }
                });
                ui.end_row();
            }
        });
    });

    match action {
        Some(Action::Select(i)) => app.sel_channel = i,
        Some(Action::Open(i)) => {
            app.sel_channel = i;
            app.view = View::PianoRoll;
        }
        Some(Action::Duplicate(i)) => {
            app.capture_plugin_state();
            let c = app.project.channels[i].clone();
            let new = app
                .project
                .add_channel(format!("{} 2", c.name), c.inst.clone(), c.track);
            let Channel { id, name, .. } = app.project.channels.remove(new);
            app.project
                .channels
                .insert(i + 1, Channel { id, name, ..c });
            app.sel_channel = i + 1;
        }
        Some(Action::Move(i, d)) => {
            let j = i as isize + d;
            if j >= 0 && (j as usize) < app.project.channels.len() {
                app.project.channels.swap(i, j as usize);
                app.sel_channel = j as usize;
            }
        }
        Some(Action::Delete(i)) => {
            app.project.remove_channel(i);
            app.playlist.sel.clear(); // its automation clips may have gone
            app.sel_channel = (app.sel_channel - usize::from(i < app.sel_channel))
                .min(app.project.channels.len().saturating_sub(1));
        }
        Some(Action::Fill(i, every)) => {
            let id = app.project.channels[i].id;
            app.project.patterns[cur].fill_steps(id, every);
        }
        None => {}
    }
}
