use crate::app::App;
use super::{automatable, theme};
use crate::project::{Adsr, AutoTarget, FilterMode, Instrument, Pattern, SYNTH_PRESETS, SamplerParams, SynthParams, Wave};
use crate::kits;
use eframe::egui::{self, ComboBox, DragValue, Slider, Ui};

pub fn patterns(app: &mut App, ui: &mut Ui) {
    theme::section(ui, "Patterns");
    ui.horizontal(|ui| {
        if ui.button("New").clicked() {
            let n = app.project.patterns.len() + 1;
            app.project.patterns.push(Pattern::new(format!("Pattern {n}"), 16));
            app.set_pattern(n - 1);
        }
        if ui.button("Clone").clicked() {
            let mut p = app.project.patterns[app.cur_pattern].clone();
            p.name += " copy";
            app.project.patterns.push(p);
            app.set_pattern(app.project.patterns.len() - 1);
        }
        if ui.add_enabled(app.project.patterns.len() > 1, egui::Button::new("Delete")).clicked() {
            let cur = app.cur_pattern;
            app.project.remove_pattern(cur);
            app.set_pattern(cur.saturating_sub(1));
        }
    });

    let cur = app.cur_pattern;
    let pat = &mut app.project.patterns[cur];
    ui.add(egui::TextEdit::singleline(&mut pat.name).desired_width(f32::INFINITY));
    ComboBox::from_id_salt("pat_len").selected_text(format!("{} steps ({} bars)", pat.len, pat.bars())).show_ui(ui, |ui| {
        for len in [4, 8, 16, 32, 48, 64, 128] {
            ui.selectable_value(&mut pat.len, len, format!("{len} steps"));
        }
    });
    ui.separator();

    let mut pick = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        // Finder-style rows: color dot, name, rounded highlight.
        for (i, p) in app.project.patterns.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
            let painter = ui.painter();
            if i == cur {
                painter.rect_filled(rect, 6.0, theme::BLUE.gamma_multiply(0.85));
            } else if resp.hovered() {
                painter.rect_filled(rect, 6.0, theme::RAISED);
            }
            painter.circle_filled(rect.left_center() + egui::vec2(12.0, 0.0), 4.5, super::hue(i));
            let meta = format!("{}", p.bars());
            painter.text(rect.left_center() + egui::vec2(24.0, 0.0), egui::Align2::LEFT_CENTER, &p.name, egui::FontId::proportional(13.0), theme::TEXT);
            painter.text(rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, meta, egui::FontId::proportional(11.0), if i == cur { theme::TEXT } else { theme::TEXT3 });
            if resp.on_hover_text(format!("{} steps", p.len)).clicked() {
                pick = Some(i);
            }
        }
    });
    if let Some(i) = pick {
        app.set_pattern(i);
    }
}

fn wave(ui: &mut Ui, id: &str, w: &mut Wave) {
    ComboBox::from_id_salt(id).selected_text(format!("{w:?}")).show_ui(ui, |ui| {
        for v in [Wave::Saw, Wave::Square, Wave::Triangle, Wave::Sine] {
            ui.selectable_value(w, v, format!("{v:?}"));
        }
    });
}

fn adsr(ui: &mut Ui, label: &str, a: &mut Adsr) {
    ui.label(label);
    ui.horizontal(|ui| {
        ui.add(DragValue::new(&mut a.a).range(0.0..=5.0).speed(0.005).prefix("A ").suffix("s"));
        ui.add(DragValue::new(&mut a.d).range(0.0..=5.0).speed(0.005).prefix("D ").suffix("s"));
        ui.add(DragValue::new(&mut a.s).range(0.0..=1.0).speed(0.005).prefix("S "));
        ui.add(DragValue::new(&mut a.r).range(0.0..=5.0).speed(0.005).prefix("R ").suffix("s"));
    });
    ui.end_row();
}

pub fn inspector(app: &mut App, ui: &mut Ui) {
    theme::section(ui, "Channel");
    let idx = app.sel_channel;
    if idx >= app.project.channels.len() {
        ui.label("No channel selected. Add one in the Channel Rack.");
        return;
    }
    let tracks: Vec<String> = app.project.mixer.iter().enumerate().map(|(i, t)| if i == 0 { "Master".into() } else { format!("{i}: {}", t.name) }).collect();
    let mut load = false;
    let mut preview = false;
    let mut pick: Option<String> = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        let c = &mut app.project.channels[idx];
        let id = c.id;
        let req = &mut app.auto_request;
        ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(f32::INFINITY));
        egui::Grid::new("chan").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Volume");
            automatable(ui.add(Slider::new(&mut c.vol, 0.0..=1.25)), req, AutoTarget::ChannelVol(id));
            ui.end_row();
            ui.label("Pan");
            automatable(ui.add(Slider::new(&mut c.pan, -1.0..=1.0).trailing_fill(false)), req, AutoTarget::ChannelPan(id));
            ui.end_row();
            ui.label("Mixer");
            ComboBox::from_id_salt("route").selected_text(&tracks[c.track]).show_ui(ui, |ui| {
                for (i, name) in tracks.iter().enumerate() {
                    ui.selectable_value(&mut c.track, i, name);
                }
            });
            ui.end_row();
            ui.label("Type");
            ui.horizontal(|ui| {
                let is_synth = matches!(c.inst, Instrument::Synth(_));
                if ui.selectable_label(!is_synth, "Sampler").clicked() && is_synth {
                    c.inst = Instrument::Sampler(SamplerParams::new("builtin:Kick"));
                }
                if ui.selectable_label(is_synth, "Synth").clicked() && !is_synth {
                    c.inst = Instrument::Synth(SynthParams::preset("Lead"));
                }
            });
            ui.end_row();
        });
        ui.separator();

        match &mut c.inst {
            Instrument::Sampler(p) => {
                let shown = p.source.strip_prefix("builtin:").map_or_else(
                    || std::path::Path::new(&p.source).file_name().map_or("(empty)".into(), |n| n.to_string_lossy().to_string()),
                    |b| format!("Built-in: {b}"),
                );
                ui.label(shown).on_hover_text(&p.source);
                ui.horizontal(|ui| {
                    if ui.button("Load WAV…").clicked() {
                        load = true;
                    }
                    ui.menu_button("Built-in kits ▾", |ui| {
                        for kit in kits::kit_names() {
                            ui.menu_button(kit, |ui| {
                                for sound in kits::sounds_in(kit) {
                                    if ui.button(sound).clicked() {
                                        pick = Some(format!("builtin:{kit}/{sound}"));
                                    }
                                }
                            });
                        }
                    });
                });
                ui.weak("Tip: drop a .wav anywhere on the window to load it here.");
                egui::Grid::new("sampler").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Tune");
                    ui.add(DragValue::new(&mut p.tune).range(-48.0..=48.0).speed(0.05).suffix(" st"));
                    ui.end_row();
                    ui.label("Attack");
                    ui.add(Slider::new(&mut p.attack, 0.0..=2.0).suffix(" s"));
                    ui.end_row();
                    ui.label("Release");
                    ui.add(Slider::new(&mut p.release, 0.0..=3.0).suffix(" s"));
                    ui.end_row();
                    ui.label("Mode");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut p.one_shot, "One-shot").on_hover_text("Play the whole sample, ignoring note length");
                        ui.checkbox(&mut p.reverse, "Reverse");
                    });
                    ui.end_row();
                });
            }
            Instrument::Synth(p) => {
                ui.horizontal(|ui| {
                    ui.label("Preset");
                    ComboBox::from_id_salt("preset").selected_text("Load…").show_ui(ui, |ui| {
                        for name in SYNTH_PRESETS {
                            if ui.selectable_label(false, name).clicked() {
                                *p = SynthParams::preset(name);
                            }
                        }
                    });
                });
                egui::Grid::new("synth").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Osc 1");
                    wave(ui, "osc1", &mut p.osc1);
                    ui.end_row();
                    ui.label("Osc 2");
                    ui.horizontal(|ui| {
                        wave(ui, "osc2", &mut p.osc2);
                        ui.add(DragValue::new(&mut p.osc2_semi).range(-24.0..=24.0).speed(0.05).fixed_decimals(0).suffix(" st"));
                        ui.add(DragValue::new(&mut p.osc2_detune).range(-100.0..=100.0).speed(0.2).fixed_decimals(0).suffix(" ct"));
                    });
                    ui.end_row();
                    ui.label("Osc mix");
                    ui.add(Slider::new(&mut p.osc_mix, 0.0..=1.0));
                    ui.end_row();
                    ui.label("Sub");
                    ui.add(Slider::new(&mut p.sub, 0.0..=1.0));
                    ui.end_row();
                    ui.label("Noise");
                    ui.add(Slider::new(&mut p.noise, 0.0..=1.0));
                    ui.end_row();
                    ui.label("Filter");
                    ComboBox::from_id_salt("fmode").selected_text(format!("{:?}", p.filter)).show_ui(ui, |ui| {
                        for m in [FilterMode::LowPass, FilterMode::HighPass, FilterMode::BandPass] {
                            ui.selectable_value(&mut p.filter, m, format!("{m:?}"));
                        }
                    });
                    ui.end_row();
                    ui.label("Cutoff");
                    automatable(ui.add(Slider::new(&mut p.cutoff, 20.0..=20000.0).logarithmic(true).suffix(" Hz")), req, AutoTarget::Cutoff(id));
                    ui.end_row();
                    ui.label("Resonance");
                    automatable(ui.add(Slider::new(&mut p.res, 0.0..=1.0)), req, AutoTarget::Resonance(id));
                    ui.end_row();
                    ui.label("Env amount");
                    ui.add(Slider::new(&mut p.env_amt, -4.0..=8.0).suffix(" oct"));
                    ui.end_row();
                    adsr(ui, "Amp env", &mut p.amp);
                    adsr(ui, "Filter env", &mut p.fenv);
                    ui.label("Gain");
                    ui.add(Slider::new(&mut p.gain, 0.0..=1.0));
                    ui.end_row();
                });
            }
        }
        ui.add_space(8.0);
        if ui.add_sized([ui.available_width(), 28.0], egui::Button::new("▶  Preview C4").fill(theme::BLUE.gamma_multiply(0.85))).clicked() {
            preview = true;
        }
    });

    if load {
        app.load_sample_dialog(idx);
    }
    if let Some(src) = pick {
        app.set_source(idx, &src);
    }
    if preview {
        app.preview(idx, 60);
    }
}
