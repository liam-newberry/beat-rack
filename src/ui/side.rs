use super::key_name;
use super::{ControlAction, automatable, theme};
use crate::app::App;
use crate::kits;
use crate::project::{
    Adsr, AutoTarget, Channel, FilterMode, Instrument, LfoShape, LfoTarget, Pattern, PluginParams,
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
            .add_enabled(
                app.project.patterns.len() > 1
                    && !app.project.rows.iter().any(|row| {
                        row.frozen
                            .iter()
                            .any(|c| c.is_pattern() && c.pattern == app.cur_pattern)
                    }),
                egui::Button::new("Delete"),
            )
            .on_disabled_hover_text(
                "Keep at least one pattern. Unfreeze tracks using this pattern before deleting it.",
            )
            .clicked()
        {
            let cur = app.cur_pattern;
            app.project.remove_pattern(cur);
            app.clip_clip.clear(); // copied clips hold pattern numbers, which just moved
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
                painter.rect_filled(rect, 6.0, theme::raised());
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
    painter.rect_filled(r, 6.0, theme::canvas());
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

/// What the channel inspector asks of the app once it has drawn.
#[derive(Default)]
struct Asked {
    load: bool,
    preview: bool,
    pick: Option<String>,
    slicer: Option<SlicerAction>,
}

pub fn inspector(app: &mut App, ui: &mut Ui) {
    if let Some(ch) = app.project.channels.get(app.sel_channel) {
        let (icon, kind) = theme::instrument_badge(&ch.inst);
        theme::section(ui, &format!("{icon} Channel · {kind}"));
    }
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
    // The slicer's waveform needs the sample, which lives in the app's cache.
    let waveform = match &app.project.channels[idx].inst {
        Instrument::Slicer(p) if !p.source.is_empty() => {
            let src = p.source.clone();
            let len = app.sample(&src).data.len();
            Some((app.peaks(&src).0, len))
        }
        _ => None,
    };
    let inst = &app.project.channels[idx].inst;
    let plugin_info = inst.plugin().map(|p| app.plugin_params(p.id()));
    let instruments = app.plugin_list(crate::au::INSTRUMENT);
    let mut asked = Asked::default();

    egui::ScrollArea::vertical().show(ui, |ui| {
        let c = &mut app.project.channels[idx];
        let id = c.id;
        let req = &mut app.auto_request;
        ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(f32::INFINITY));
        channel_settings(ui, c, &tracks, &instruments, req, &mut asked);
        ui.separator();
        match &mut c.inst {
            Instrument::Sampler(p) => sampler_controls(ui, p, &mut asked),
            Instrument::Synth(p) => {
                synth_presets(ui, p, id, &mut app.preset_name, &mut app.status);
                synth_controls(ui, p, id, req);
            }
            Instrument::Slicer(p) => {
                let wave = waveform
                    .as_ref()
                    .map(|(peaks, len)| (peaks.as_slice(), *len));
                slicer_controls(ui, p, wave, &mut asked);
            }
            Instrument::Plugin(p) => {
                let info = plugin_info.as_deref().map_or(&[][..], |v| v.as_slice());
                let filter = &mut app.plugin_filter;
                plugin_controls(ui, p, id, info, filter, req, &mut app.status);
            }
        }
        ui.add_space(8.0);
        let preview = egui::Button::new("▶  Preview C4").fill(theme::BLUE.gamma_multiply(0.85));
        asked.preview = ui
            .add_sized([ui.available_width(), 28.0], preview)
            .clicked();
    });

    if asked.load {
        app.load_sample_dialog(idx);
    }
    match asked.slicer {
        Some(SlicerAction::Auto) => app.slicer_auto(idx),
        Some(SlicerAction::Equal(n)) => app.slicer_equal(idx, n),
        Some(SlicerAction::Fill) => app.slicer_fill(idx),
        None => {}
    }
    if let Some(src) = asked.pick {
        app.set_source(idx, &src);
    }
    if asked.preview {
        app.preview(idx, 60);
    }
}

/// Volume, pan, mixer track, MIDI out and the instrument type.
fn channel_settings(
    ui: &mut Ui,
    c: &mut Channel,
    tracks: &[String],
    instruments: &[(crate::au::Plugin, String)],
    req: &mut Option<ControlAction>,
    asked: &mut Asked,
) {
    let id = c.id;
    egui::Grid::new("chan")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label("Volume");
            let vol = Slider::new(&mut c.vol, 0.0..=1.25);
            automatable(ui.add(vol), req, AutoTarget::ChannelVol(id));
            ui.end_row();
            ui.label("Pan");
            let pan = Slider::new(&mut c.pan, -1.0..=1.0).trailing_fill(false);
            automatable(ui.add(pan), req, AutoTarget::ChannelPan(id));
            ui.end_row();
            ui.label("Mixer");
            ComboBox::from_id_salt("route")
                .selected_text(&tracks[c.track])
                .show_ui(ui, |ui| {
                    for (i, name) in tracks.iter().enumerate() {
                        ui.selectable_value(&mut c.track, i, name);
                    }
                });
            ui.end_row();
            ui.label("MIDI out");
            let midi = |m: u8| match m {
                0 => "Off".to_string(),
                m => format!("Channel {m}"),
            };
            ComboBox::from_id_salt("midi_ch")
                .selected_text(midi(c.midi_out))
                .show_ui(ui, |ui| {
                    for m in 0..=16u8 {
                        ui.selectable_value(&mut c.midi_out, m, midi(m));
                    }
                });
            ui.end_row();
            ui.label("Type");
            ui.horizontal(|ui| instrument_type(ui, c, instruments, asked));
            ui.end_row();
        });
}

/// Switches the channel's instrument. A new slicer keeps the sampler's sound.
fn instrument_type(
    ui: &mut Ui,
    c: &mut Channel,
    instruments: &[(crate::au::Plugin, String)],
    asked: &mut Asked,
) {
    let sampler = matches!(c.inst, Instrument::Sampler(_));
    let synth = matches!(c.inst, Instrument::Synth(_));
    let slicer = matches!(c.inst, Instrument::Slicer(_));
    if ui.selectable_label(sampler, "Sampler").clicked() && !sampler {
        c.inst = Instrument::Sampler(SamplerParams::new("builtin:Kick"));
    }
    if ui.selectable_label(synth, "Synth").clicked() && !synth {
        c.inst = Instrument::Synth(SynthParams::preset("Lead"));
    }
    let chop = "Chop a loop into slices you play from the piano roll";
    if ui
        .selectable_label(slicer, "Slicer")
        .on_hover_text(chop)
        .clicked()
        && !slicer
    {
        let source = match &c.inst {
            Instrument::Sampler(p) => p.source.clone(),
            _ => String::new(),
        };
        let slices = vec![0];
        c.inst = Instrument::Slicer(SlicerParams {
            source,
            slices,
            tune: 0.0,
        });
        asked.slicer = Some(SlicerAction::Auto);
    }
    let label = if c.inst.plugin().is_some() {
        "Plugin ▾"
    } else {
        "Plugin…"
    };
    ui.menu_button(label, |ui| {
        if instruments.is_empty() {
            ui.label("No Audio Unit instruments installed");
        }
        for (p, name) in instruments {
            if ui.button(name).clicked() {
                c.inst = Instrument::Plugin(PluginParams::new(name, *p));
                c.name = name.rsplit(": ").next().unwrap_or(name).to_string();
                ui.close();
            }
        }
    });
}

fn sampler_controls(ui: &mut Ui, p: &mut SamplerParams, asked: &mut Asked) {
    let shown = match p.source.strip_prefix("builtin:") {
        Some(b) => format!("Built-in: {b}"),
        None => std::path::Path::new(&p.source)
            .file_name()
            .map_or("(empty)".into(), |n| n.to_string_lossy().to_string()),
    };
    ui.label(shown).on_hover_text(&p.source);
    ui.horizontal(|ui| {
        asked.load |= ui.button("Load WAV…").clicked();
        ui.menu_button("Built-in kits ▾", |ui| {
            for kit in kits::kit_names() {
                ui.menu_button(kit, |ui| {
                    for sound in kits::sounds_in(kit) {
                        if ui.button(sound).clicked() {
                            asked.pick = Some(format!("builtin:{kit}/{sound}"));
                        }
                    }
                });
            }
        });
    });
    ui.weak("Tip: drop a .wav anywhere on the window to load it here.");
    ui.collapsing("Trim sample", |ui| {
        ui.weak("Playback range for single samples. The original file stays intact.");
        let mut end = if p.trim_end > 0. {
            p.trim_end.min(1.)
        } else {
            1.
        };
        ui.add(Slider::new(&mut p.trim_start, 0.0..=(end - 0.001).max(0.)).text("Start"));
        if ui
            .add(Slider::new(&mut end, (p.trim_start + 0.001).min(1.)..=1.).text("End"))
            .changed()
        {
            p.trim_end = end;
        }
        if ui.small_button("Restore full sample").clicked() {
            p.trim_start = 0.;
            p.trim_end = 0.;
        }
    });
    egui::Grid::new("sampler")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label("Tune");
            let tune = DragValue::new(&mut p.tune).range(-48.0..=48.0).speed(0.05);
            ui.add(tune.suffix(" st"));
            ui.end_row();
            ui.label("Attack");
            ui.add(Slider::new(&mut p.attack, 0.0..=2.0).suffix(" s"));
            ui.end_row();
            ui.label("Release");
            ui.add(Slider::new(&mut p.release, 0.0..=3.0).suffix(" s"));
            ui.end_row();
            ui.label("Mode");
            ui.horizontal(|ui| {
                ui.checkbox(&mut p.one_shot, "One-shot")
                    .on_hover_text("Play the whole sample, ignoring note length");
                ui.checkbox(&mut p.reverse, "Reverse");
            });
            ui.end_row();
            ui.label("Loop");
            ui.horizontal(|ui| {
                let hint = "Repeat part of the sound while a note is held \
                            (needs One-shot and Reverse off)";
                let can_loop = !p.one_shot && !p.reverse;
                ui.add_enabled(can_loop, egui::Checkbox::new(&mut p.looping, "On"))
                    .on_hover_text(hint);
                let from = DragValue::new(&mut p.loop_start).range(0.0..=0.999);
                ui.add_enabled(p.looping, from.speed(0.002).prefix("from "));
                let mut end = if p.loop_end > 0.0 { p.loop_end } else { 1.0 };
                let to = DragValue::new(&mut end).range(0.001..=1.0).speed(0.002);
                if ui.add_enabled(p.looping, to.prefix("to ")).changed() {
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
                    let cutoff = DragValue::new(&mut p.cutoff).range(20.0..=20000.0);
                    ui.add(cutoff.speed(20.0).suffix(" Hz"));
                    let res = DragValue::new(&mut p.res).range(0.0..=1.0).speed(0.005);
                    ui.add(res.prefix("res "));
                }
            });
            ui.end_row();
            ui.label("Pitch env");
            ui.horizontal(|ui| {
                let amount = DragValue::new(&mut p.pitch_env)
                    .range(-48.0..=48.0)
                    .speed(0.1);
                ui.add(amount.suffix(" st"))
                    .on_hover_text("Each note starts this far off and slides to pitch");
                let decay = DragValue::new(&mut p.pitch_decay).range(0.001..=2.0);
                ui.add_enabled(p.pitch_env != 0.0, decay.speed(0.002).suffix(" s"));
            });
            ui.end_row();
        });
}

/// The synth's preset menu (built-in and your own) and saving your own.
fn synth_presets(
    ui: &mut Ui,
    p: &mut SynthParams,
    id: u32,
    name: &mut String,
    status: &mut String,
) {
    let dir = crate::app::preset_dir("synth");
    // The last preset loaded into this channel, kept only while the knobs still match it.
    let key = ui.scope_id().with(("synth preset", id));
    let loaded: Option<(String, SynthParams)> = ui.data(|d| d.get_temp(key));
    let shown = match loaded {
        Some((n, q)) if q == *p => n,
        _ => "Custom".to_string(),
    };
    ui.horizontal(|ui| {
        ui.label("Preset");
        ComboBox::from_id_salt("preset")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for preset in SYNTH_PRESETS {
                    if ui.selectable_label(false, preset).clicked() {
                        *p = SynthParams::preset(preset);
                        ui.data_mut(|d| d.insert_temp(key, (preset.to_string(), *p)));
                    }
                }
                for saved in crate::presets::names(&dir) {
                    if ui.selectable_label(false, format!("★ {saved}")).clicked() {
                        match crate::presets::load(&dir, &saved) {
                            Ok(s) => {
                                *p = s;
                                ui.data_mut(|d| d.insert_temp(key, (saved.clone(), s)));
                            }
                            Err(e) => *status = format!("Couldn't load {saved} ({e})."),
                        }
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(name).desired_width(110.0);
        ui.add(field.hint_text("Preset name"));
        if ui.button("Save preset").clicked() {
            *status = match crate::presets::save(&dir, name, p) {
                Ok(()) => format!("Saved the preset {}", name.trim()),
                Err(e) => format!("Couldn't save the preset: {e}."),
            };
        }
    });
}

fn synth_controls(ui: &mut Ui, p: &mut SynthParams, id: u32, req: &mut Option<ControlAction>) {
    egui::Grid::new("synth")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label("Osc 1");
            wave(ui, "osc1", &mut p.osc1);
            ui.end_row();
            ui.label("Osc 2");
            ui.horizontal(|ui| {
                wave(ui, "osc2", &mut p.osc2);
                let semi = DragValue::new(&mut p.osc2_semi)
                    .range(-24.0..=24.0)
                    .speed(0.05);
                ui.add(semi.fixed_decimals(0).suffix(" st"));
                let detune = DragValue::new(&mut p.osc2_detune).range(-100.0..=100.0);
                ui.add(detune.speed(0.2).fixed_decimals(0).suffix(" ct"));
            });
            ui.end_row();
            ui.label("Table pos");
            let table = p.osc1 == Wave::Wavetable || p.osc2 == Wave::Wavetable;
            ui.add_enabled(table, Slider::new(&mut p.wt_pos, 0.0..=1.0))
                .on_hover_text("Morphs the wavetable oscillators: sine, soft, organ, bright");
            ui.end_row();
            ui.label("FM");
            ui.add(Slider::new(&mut p.fm, 0.0..=2.0)).on_hover_text(
                "Oscillator 2's pitch (as a sine) modulates oscillator 1's phase. \
                 Turn Osc mix to 0 to hear only oscillator 1",
            );
            ui.end_row();
            let levels = [
                ("Osc mix", &mut p.osc_mix),
                ("Sub", &mut p.sub),
                ("Noise", &mut p.noise),
            ];
            for (name, v) in levels {
                ui.label(name);
                ui.add(Slider::new(v, 0.0..=1.0));
                ui.end_row();
            }
            ui.label("Filter");
            ComboBox::from_id_salt("fmode")
                .selected_text(format!("{:?}", p.filter))
                .show_ui(ui, |ui| {
                    for m in [
                        FilterMode::LowPass,
                        FilterMode::HighPass,
                        FilterMode::BandPass,
                    ] {
                        ui.selectable_value(&mut p.filter, m, format!("{m:?}"));
                    }
                });
            ui.end_row();
            ui.label("Cutoff");
            let cutoff = Slider::new(&mut p.cutoff, 20.0..=20000.0).logarithmic(true);
            automatable(ui.add(cutoff.suffix(" Hz")), req, AutoTarget::Cutoff(id));
            ui.end_row();
            ui.label("Resonance");
            let res = Slider::new(&mut p.res, 0.0..=1.0);
            automatable(ui.add(res), req, AutoTarget::Resonance(id));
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
            ui.add(Slider::new(&mut p.glide, 0.0..=1.0).suffix(" s"))
                .on_hover_text("Each note slides from the previous one");
            ui.end_row();
            ui.label("Unison");
            ui.horizontal(|ui| {
                let mut n = p.unison.max(1);
                if ui
                    .add(DragValue::new(&mut n).range(1..=7).suffix(" voices"))
                    .changed()
                {
                    p.unison = n;
                }
                let detune = DragValue::new(&mut p.unison_detune).range(0.0..=100.0);
                ui.add_enabled(n > 1, detune.speed(0.5).suffix(" ct"));
            });
            ui.end_row();
            lfo_rows(ui, p);
        });
}

/// The synth grid's LFO rows: target and shape, plus rate and depth while it is on.
fn lfo_rows(ui: &mut Ui, p: &mut SynthParams) {
    ui.label("LFO");
    ui.horizontal(|ui| {
        let targets = [
            LfoTarget::Off,
            LfoTarget::Pitch,
            LfoTarget::Cutoff,
            LfoTarget::Volume,
        ];
        ComboBox::from_id_salt("lfo_target")
            .selected_text(format!("{:?}", p.lfo_target))
            .width(80.0)
            .show_ui(ui, |ui| {
                for t in targets {
                    ui.selectable_value(&mut p.lfo_target, t, format!("{t:?}"));
                }
            });
        let shapes = [
            LfoShape::Sine,
            LfoShape::Triangle,
            LfoShape::Square,
            LfoShape::Saw,
        ];
        ComboBox::from_id_salt("lfo_shape")
            .selected_text(format!("{:?}", p.lfo_shape))
            .width(80.0)
            .show_ui(ui, |ui| {
                for s in shapes {
                    ui.selectable_value(&mut p.lfo_shape, s, format!("{s:?}"));
                }
            });
    });
    ui.end_row();
    if p.lfo_target != LfoTarget::Off {
        ui.label("LFO rate");
        let rate = Slider::new(&mut p.lfo_rate, 0.05..=20.0).logarithmic(true);
        ui.add(rate.suffix(" Hz"));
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
}

/// `waveform` is the sample's peaks and its length in frames.
fn slicer_controls(
    ui: &mut Ui,
    p: &mut SlicerParams,
    waveform: Option<(&[f32], usize)>,
    asked: &mut Asked,
) {
    let shown = if p.source.is_empty() {
        "No sample loaded".to_string()
    } else {
        crate::sounds::display_name(&p.source)
    };
    ui.label(shown).on_hover_text(&p.source);
    ui.horizontal_wrapped(|ui| {
        asked.load |= ui.button("Load WAV…").clicked();
        if ui
            .button("Auto")
            .on_hover_text("Slice at each hit")
            .clicked()
        {
            asked.slicer = Some(SlicerAction::Auto);
        }
        for n in [4, 8, 16] {
            let equal = ui.button(format!("÷{n}"));
            if equal.on_hover_text(format!("{n} equal slices")).clicked() {
                asked.slicer = Some(SlicerAction::Equal(n));
            }
        }
        let fill = "Write one note per slice into the current pattern";
        if ui.button("Fill pattern").on_hover_text(fill).clicked() {
            asked.slicer = Some(SlicerAction::Fill);
        }
    });
    if let Some((peaks, len)) = waveform {
        slice_editor(ui, peaks, len, &mut p.slices);
    }
    ui.weak(format!(
        "{} slices · {} plays slice 1, {} slice 2, … · click the wave to add a slice, \
         right-click a marker to remove it",
        p.slices.len(),
        key_name(SLICE_ROOT),
        key_name(SLICE_ROOT + 1)
    ));
    ui.horizontal(|ui| {
        ui.label("Tune");
        let tune = DragValue::new(&mut p.tune).range(-24.0..=24.0).speed(0.05);
        ui.add(tune.suffix(" st"));
    });
}

/// The plugin's window button and a slider per parameter (filterable, automatable).
fn plugin_controls(
    ui: &mut Ui,
    p: &mut PluginParams,
    id: u32,
    info: &[crate::au::ParamInfo],
    filter: &mut String,
    req: &mut Option<ControlAction>,
    status: &mut String,
) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&p.name).strong());
        let open = ui.button("Open window");
        if open
            .on_hover_text("The plugin's own controls and presets")
            .clicked()
            && let Err(e) = crate::au::show_window(crate::au::Slot::Chan(id), &p.name)
        {
            *status = e;
        }
    });
    if info.is_empty() {
        ui.weak("This plugin has no adjustable parameters (or couldn't be opened).");
        return;
    }
    let hint = format!("Filter {} parameters", info.len());
    ui.add(
        egui::TextEdit::singleline(filter)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
    let shown = super::parameter_page(ui, ui.scope_id().with((id, p.sub)), info, filter);
    egui::Grid::new("plugin_params")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for info in shown {
                let set = p.params.iter().find(|x| x.0 == info.id);
                let mut v = set.map_or(info.default, |x| x.1);
                ui.label(&info.name);
                let (param, min, max) = (info.id, info.min, info.max);
                let target = AutoTarget::Plugin {
                    ch: id,
                    sub: p.sub,
                    param,
                    min,
                    max,
                };
                let slider = Slider::new(&mut v, info.min..=info.max);
                if automatable(ui.add(slider), req, target).changed() {
                    p.set(info.id, v);
                }
                ui.end_row();
            }
        });
    if !p.params.is_empty() && ui.small_button("Reset all").clicked() {
        p.params.clear();
    }
}
