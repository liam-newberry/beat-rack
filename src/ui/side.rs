use super::key_name;
use super::{automatable, theme};
use crate::app::App;
use crate::kits;
use crate::project::{
    Adsr, AutoTarget, FilterMode, Instrument, LfoShape, LfoTarget, Pattern, PluginParams,
    SLICE_ROOT, SYNTH_PRESETS, SamplerParams, SlicerParams, SynthParams, Wave,
};
use eframe::egui::{self, ComboBox, DragValue, Slider, Ui};

pub fn patterns(app: &mut App, ui: &mut Ui) {
    theme::section(ui, "Patterns");
    ui.horizontal(|ui| {
        if ui.button("New").clicked() {
            let n = app.project.patterns.len() + 1;
            app.project.patterns.push(Pattern::new(
                format!("Pattern {n}"),
                app.project.bar() as u32,
            ));
            app.set_pattern(n - 1);
        }
        if ui.button("Clone").clicked() {
            let mut p = app.project.patterns[app.cur_pattern].clone();
            p.name += " copy";
            app.project.patterns.push(p);
            app.set_pattern(app.project.patterns.len() - 1);
        }
        if ui
            .add_enabled(app.project.patterns.len() > 1, egui::Button::new("Delete"))
            .clicked()
        {
            let cur = app.cur_pattern;
            app.project.remove_pattern(cur);
            app.set_pattern(cur.saturating_sub(1));
        }
    });

    let cur = app.cur_pattern;
    let bar = app.project.bar();
    let pat = &mut app.project.patterns[cur];
    ui.add(egui::TextEdit::singleline(&mut pat.name).desired_width(f32::INFINITY));
    ComboBox::from_id_salt("pat_len")
        .selected_text(format!("{} steps ({} bars)", pat.len, pat.bars(bar)))
        .show_ui(ui, |ui| {
            // Common lengths plus 1, 2 and 4 bars of the song's time signature (e.g. 20 for 5/4).
            let mut lens = vec![
                4,
                8,
                16,
                32,
                64,
                128,
                bar as u32,
                bar as u32 * 2,
                bar as u32 * 4,
            ];
            lens.sort_unstable();
            lens.dedup();
            for len in lens {
                ui.selectable_value(&mut pat.len, len, format!("{len} steps"));
            }
        });
    ui.separator();

    let mut pick = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        // Finder-style rows: color dot, name, rounded highlight.
        for (i, p) in app.project.patterns.iter().enumerate() {
            let (rect, resp) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
            let painter = ui.painter();
            if i == cur {
                painter.rect_filled(rect, 6.0, theme::BLUE.gamma_multiply(0.85));
            } else if resp.hovered() {
                painter.rect_filled(rect, 6.0, theme::RAISED);
            }
            painter.circle_filled(
                rect.left_center() + egui::vec2(12.0, 0.0),
                4.5,
                super::hue(i),
            );
            let meta = format!("{}", p.bars(bar));
            painter.text(
                rect.left_center() + egui::vec2(24.0, 0.0),
                egui::Align2::LEFT_CENTER,
                &p.name,
                egui::FontId::proportional(13.0),
                theme::TEXT,
            );
            painter.text(
                rect.right_center() - egui::vec2(8.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                meta,
                egui::FontId::proportional(11.0),
                if i == cur { theme::TEXT } else { theme::TEXT3 },
            );
            if resp.on_hover_text(format!("{} steps", p.len)).clicked() {
                pick = Some(i);
            }
        }
    });
    if let Some(i) = pick {
        app.set_pattern(i);
    }
}

enum SlicerAction {
    Auto,
    Equal(u32),
    Fill,
}

/// Waveform with numbered slice markers. Click to add a marker, right-click near one to remove it.
fn slice_editor(ui: &mut Ui, peaks: &[f32], len: usize, slices: &mut Vec<u32>) {
    let (resp, painter) =
        ui.allocate_painter(egui::vec2(ui.available_width(), 90.0), egui::Sense::click());
    let r = resp.rect;
    painter.rect_filled(r, 6.0, theme::CANVAS);
    let mid = r.center().y;
    let n = peaks.len().max(1);
    for x in 0..r.width() as usize {
        let v = peaks[(x * n / r.width().max(1.0) as usize).min(n - 1)];
        let h = v.min(1.0) * (r.height() / 2.0 - 4.0);
        let px = r.min.x + x as f32;
        painter.line_segment(
            [egui::pos2(px, mid - h), egui::pos2(px, mid + h)],
            egui::Stroke::new(1.0, theme::TEAL.gamma_multiply(0.8)),
        );
    }
    let x_of = |f: u32| r.min.x + f as f32 / len.max(1) as f32 * r.width();
    for (i, &f) in slices.iter().enumerate() {
        let x = x_of(f);
        painter.line_segment(
            [egui::pos2(x, r.min.y), egui::pos2(x, r.max.y)],
            egui::Stroke::new(1.5, theme::ORANGE),
        );
        painter.text(
            egui::pos2(x + 3.0, r.min.y + 2.0),
            egui::Align2::LEFT_TOP,
            (i + 1).to_string(),
            egui::FontId::proportional(10.0),
            theme::ORANGE,
        );
    }
    let Some(pos) = resp.interact_pointer_pos() else {
        return;
    };
    let frame = (((pos.x - r.min.x) / r.width()).clamp(0.0, 1.0) * len as f32) as u32;
    let near = slices.iter().position(|&f| (x_of(f) - pos.x).abs() < 6.0);
    if resp.secondary_clicked() {
        if let Some(i) = near.filter(|&i| i > 0) {
            slices.remove(i);
        }
    } else if resp.clicked() && near.is_none() && slices.len() < crate::project::MAX_SLICES {
        slices.push(frame);
        slices.sort_unstable();
    }
}

fn wave(ui: &mut Ui, id: &str, w: &mut Wave) {
    ComboBox::from_id_salt(id)
        .selected_text(format!("{w:?}"))
        .show_ui(ui, |ui| {
            for v in [
                Wave::Saw,
                Wave::Square,
                Wave::Triangle,
                Wave::Sine,
                Wave::Wavetable,
            ] {
                ui.selectable_value(w, v, format!("{v:?}"));
            }
        });
}

fn adsr(ui: &mut Ui, label: &str, a: &mut Adsr) {
    ui.label(label);
    ui.horizontal(|ui| {
        ui.add(
            DragValue::new(&mut a.a)
                .range(0.0..=5.0)
                .speed(0.005)
                .prefix("A ")
                .suffix("s"),
        );
        ui.add(
            DragValue::new(&mut a.d)
                .range(0.0..=5.0)
                .speed(0.005)
                .prefix("D ")
                .suffix("s"),
        );
        ui.add(
            DragValue::new(&mut a.s)
                .range(0.0..=1.0)
                .speed(0.005)
                .prefix("S "),
        );
        ui.add(
            DragValue::new(&mut a.r)
                .range(0.0..=5.0)
                .speed(0.005)
                .prefix("R ")
                .suffix("s"),
        );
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
    let tracks: Vec<String> = app
        .project
        .mixer
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if i == 0 {
                "Master".into()
            } else {
                format!("{i}: {}", t.name)
            }
        })
        .collect();
    let mut load = false;
    let mut preview = false;
    let mut pick: Option<String> = None;
    let mut slicer_action: Option<SlicerAction> = None;
    // The slicer's waveform needs the sample, which lives in the app's cache.
    let waveform = match &app.project.channels[idx].inst {
        Instrument::Slicer(p) if !p.source.is_empty() => {
            let src = p.source.clone();
            let len = app.sample(&src).data.len();
            Some((app.peaks(&src).0, len))
        }
        _ => None,
    };
    let plugin_info = match &app.project.channels[idx].inst {
        Instrument::Plugin(p) => Some(app.plugin_params(p.id())),
        _ => None,
    };
    let instruments = app.plugin_list(crate::au::INSTRUMENT);

    egui::ScrollArea::vertical().show(ui, |ui| {
        let c = &mut app.project.channels[idx];
        let id = c.id;
        let req = &mut app.auto_request;
        let filter = &mut app.plugin_filter;
        let status = &mut app.status;
        let preset_name = &mut app.preset_name;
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
            ui.label("MIDI out");
            ComboBox::from_id_salt("midi_ch").selected_text(if c.midi_out == 0 { "Off".to_string() } else { format!("Channel {}", c.midi_out) }).show_ui(ui, |ui| {
                ui.selectable_value(&mut c.midi_out, 0, "Off");
                for m in 1..=16u8 {
                    ui.selectable_value(&mut c.midi_out, m, format!("Channel {m}"));
                }
            });
            ui.end_row();
            ui.label("Type");
            ui.horizontal(|ui| {
                let (sampler, synth, slicer) = (matches!(c.inst, Instrument::Sampler(_)), matches!(c.inst, Instrument::Synth(_)), matches!(c.inst, Instrument::Slicer(_)));
                if ui.selectable_label(sampler, "Sampler").clicked() && !sampler {
                    c.inst = Instrument::Sampler(SamplerParams::new("builtin:Kick"));
                }
                if ui.selectable_label(synth, "Synth").clicked() && !synth {
                    c.inst = Instrument::Synth(SynthParams::preset("Lead"));
                }
                if ui.selectable_label(slicer, "Slicer").on_hover_text("Chop a loop into slices you play from the piano roll").clicked() && !slicer {
                    let source = match &c.inst {
                        Instrument::Sampler(p) => p.source.clone(),
                        _ => String::new(),
                    };
                    c.inst = Instrument::Slicer(SlicerParams { source, slices: vec![0], tune: 0.0 });
                    slicer_action = Some(SlicerAction::Auto);
                }
                let is_plugin = matches!(c.inst, Instrument::Plugin(_));
                ui.menu_button(if is_plugin { "Plugin ▾" } else { "Plugin…" }, |ui| {
                    if instruments.is_empty() {
                        ui.label("No Audio Unit instruments installed");
                    }
                    for (p, name) in instruments.iter() {
                        if ui.button(name).clicked() {
                            c.inst = Instrument::Plugin(PluginParams::new(name, *p));
                            c.name = name.rsplit(": ").next().unwrap_or(name).to_string();
                            ui.close();
                        }
                    }
                });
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
                    ui.label("Loop");
                    ui.horizontal(|ui| {
                        ui.add_enabled(!p.one_shot && !p.reverse, egui::Checkbox::new(&mut p.looping, "On")).on_hover_text("Repeat part of the sound while a note is held (needs One-shot and Reverse off)");
                        ui.add_enabled(p.looping, DragValue::new(&mut p.loop_start).range(0.0..=0.999).speed(0.002).prefix("from "));
                        let mut end = if p.loop_end > 0.0 { p.loop_end } else { 1.0 };
                        if ui.add_enabled(p.looping, DragValue::new(&mut end).range(0.001..=1.0).speed(0.002).prefix("to ")).changed() {
                            p.loop_end = end;
                        }
                    });
                    ui.end_row();
                    ui.label("Filter");
                    ui.horizontal(|ui| {
                        let mut on = p.cutoff > 0.0;
                        if ui.checkbox(&mut on, "Low-pass").changed() {
                            p.cutoff = if on { 4000.0 } else { 0.0 };
                        }
                        if on {
                            ui.add(DragValue::new(&mut p.cutoff).range(20.0..=20000.0).speed(20.0).suffix(" Hz"));
                            ui.add(DragValue::new(&mut p.res).range(0.0..=1.0).speed(0.005).prefix("res "));
                        }
                    });
                    ui.end_row();
                    ui.label("Pitch env");
                    ui.horizontal(|ui| {
                        ui.add(DragValue::new(&mut p.pitch_env).range(-48.0..=48.0).speed(0.1).suffix(" st")).on_hover_text("Each note starts this far off and slides to pitch");
                        ui.add_enabled(p.pitch_env != 0.0, DragValue::new(&mut p.pitch_decay).range(0.001..=2.0).speed(0.002).suffix(" s"));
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
                        let dir = crate::app::preset_dir("synth");
                        for name in crate::presets::names(&dir) {
                            if ui.selectable_label(false, format!("★ {name}")).clicked() {
                                match crate::presets::load(&dir, &name) {
                                    Ok(saved) => *p = saved,
                                    Err(e) => *status = format!("Couldn't load {name} ({e})."),
                                }
                            }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(preset_name).desired_width(110.0).hint_text("Preset name"));
                    if ui.button("Save preset").clicked() {
                        *status = match crate::presets::save(&crate::app::preset_dir("synth"), preset_name, p) {
                            Ok(()) => format!("Saved the preset {}", preset_name.trim()),
                            Err(e) => format!("Couldn't save the preset: {e}."),
                        };
                    }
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
                    ui.label("Table pos");
                    ui.add_enabled(p.osc1 == Wave::Wavetable || p.osc2 == Wave::Wavetable, Slider::new(&mut p.wt_pos, 0.0..=1.0)).on_hover_text("Morphs the wavetable oscillators: sine, soft, organ, bright");
                    ui.end_row();
                    ui.label("FM");
                    ui.add(Slider::new(&mut p.fm, 0.0..=2.0)).on_hover_text("Oscillator 2's pitch (as a sine) modulates oscillator 1's phase. Turn Osc mix to 0 to hear only oscillator 1");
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
                    ui.label("Glide");
                    ui.add(Slider::new(&mut p.glide, 0.0..=1.0).suffix(" s")).on_hover_text("Each note slides from the previous one");
                    ui.end_row();
                    ui.label("Unison");
                    ui.horizontal(|ui| {
                        let mut n = p.unison.max(1);
                        if ui.add(DragValue::new(&mut n).range(1..=7).suffix(" voices")).changed() {
                            p.unison = n;
                        }
                        ui.add_enabled(n > 1, DragValue::new(&mut p.unison_detune).range(0.0..=100.0).speed(0.5).suffix(" ct"));
                    });
                    ui.end_row();
                    ui.label("LFO");
                    ui.horizontal(|ui| {
                        ComboBox::from_id_salt("lfo_target").selected_text(format!("{:?}", p.lfo_target)).width(80.0).show_ui(ui, |ui| {
                            for t in [LfoTarget::Off, LfoTarget::Pitch, LfoTarget::Cutoff, LfoTarget::Volume] {
                                ui.selectable_value(&mut p.lfo_target, t, format!("{t:?}"));
                            }
                        });
                        ComboBox::from_id_salt("lfo_shape").selected_text(format!("{:?}", p.lfo_shape)).width(80.0).show_ui(ui, |ui| {
                            for sh in [LfoShape::Sine, LfoShape::Triangle, LfoShape::Square, LfoShape::Saw] {
                                ui.selectable_value(&mut p.lfo_shape, sh, format!("{sh:?}"));
                            }
                        });
                    });
                    ui.end_row();
                    if p.lfo_target != LfoTarget::Off {
                        ui.label("LFO rate");
                        ui.add(Slider::new(&mut p.lfo_rate, 0.05..=20.0).logarithmic(true).suffix(" Hz"));
                        ui.end_row();
                        let (max, unit) = match p.lfo_target {
                            LfoTarget::Pitch => (12.0, " st"),
                            LfoTarget::Cutoff => (4.0, " oct"),
                            _ => (1.0, ""),
                        };
                        ui.label("LFO depth");
                        ui.add(Slider::new(&mut p.lfo_depth, 0.0..=max).suffix(unit));
                        ui.end_row();
                    }
                });
            }
            Instrument::Slicer(p) => {
                ui.label(if p.source.is_empty() { "No sample loaded".to_string() } else { crate::app::display_name(&p.source) }).on_hover_text(&p.source);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Load WAV…").clicked() {
                        load = true;
                    }
                    if ui.button("Auto").on_hover_text("Slice at each hit").clicked() {
                        slicer_action = Some(SlicerAction::Auto);
                    }
                    for n in [4, 8, 16] {
                        if ui.button(format!("÷{n}")).on_hover_text(format!("{n} equal slices")).clicked() {
                            slicer_action = Some(SlicerAction::Equal(n));
                        }
                    }
                    if ui.button("Fill pattern").on_hover_text("Write one note per slice into the current pattern").clicked() {
                        slicer_action = Some(SlicerAction::Fill);
                    }
                });
                if let Some((peaks, len)) = &waveform {
                    slice_editor(ui, peaks, *len, &mut p.slices);
                }
                ui.weak(format!("{} slices · {} plays slice 1, {} slice 2, … · click the wave to add a slice, right-click a marker to remove it", p.slices.len(), key_name(SLICE_ROOT), key_name(SLICE_ROOT + 1)));
                ui.horizontal(|ui| {
                    ui.label("Tune");
                    ui.add(DragValue::new(&mut p.tune).range(-24.0..=24.0).speed(0.05).suffix(" st"));
                });
            }
            Instrument::Plugin(p) => {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&p.name).strong());
                    if ui.button("Open window").on_hover_text("The plugin's own controls and presets").clicked() {
                        if let Err(e) = crate::au::show_window(crate::au::Slot::Chan(id), &p.name) {
                            *status = e;
                        }
                    }
                });
                let info = plugin_info.as_deref().map_or(&[][..], |v| v.as_slice());
                if info.is_empty() {
                    ui.weak("This plugin has no adjustable parameters (or couldn't be opened).");
                } else {
                    ui.add(egui::TextEdit::singleline(filter).hint_text(format!("Filter {} parameters", info.len())).desired_width(f32::INFINITY));
                    let needle = filter.to_lowercase();
                    egui::Grid::new("plugin_params").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        // shortcut: generic sliders capped at 300 shown; the full controls are in the plugin's window.
                        for info in info.iter().filter(|i| needle.is_empty() || i.name.to_lowercase().contains(&needle)).take(300) {
                            let mut v = p.params.iter().find(|x| x.0 == info.id).map_or(info.default, |x| x.1);
                            ui.label(&info.name);
                            let target = AutoTarget::Plugin { ch: id, sub: p.sub, param: info.id, min: info.min, max: info.max };
                            if automatable(ui.add(Slider::new(&mut v, info.min..=info.max)), req, target).changed() {
                                p.set(info.id, v);
                            }
                            ui.end_row();
                        }
                    });
                    if !p.params.is_empty() && ui.small_button("Reset all").clicked() {
                        p.params.clear();
                    }
                }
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
    match slicer_action {
        Some(SlicerAction::Auto) => app.slicer_auto(idx),
        Some(SlicerAction::Equal(n)) => app.slicer_equal(idx, n),
        Some(SlicerAction::Fill) => app.slicer_fill(idx),
        None => {}
    }
    if let Some(src) = pick {
        app.set_source(idx, &src);
    }
    if preview {
        app.preview(idx, 60);
    }
}
