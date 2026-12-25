use super::{ControlAction, automatable, theme};
use crate::app::App;
use crate::fx::FxKind;
use crate::project::{AutoTarget, Effect, MAX_FX, MIXER_TRACKS, PluginParams};
use eframe::egui::{self, Color32, Stroke, Ui};

fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}

fn strip(app: &mut App, ui: &mut Ui, t: usize) {
    let selected = app.sel_track == t;
    let (l, r) = (app.meters[t * 2], app.meters[t * 2 + 1]);
    let frame = egui::Frame::new()
        .fill(if selected {
            Color32::from_rgb(44, 44, 47)
        } else {
            theme::card_fill()
        })
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 10))
        .stroke(Stroke::new(
            1.0,
            if selected {
                theme::BLUE.gamma_multiply(0.8)
            } else {
                Color32::from_rgb(44, 44, 47)
            },
        ));
    frame.show(ui, |ui| {
        ui.set_width(78.0);
        ui.vertical_centered(|ui| {
            let tr = &mut app.project.mixer[t];
            let label = if t == 0 {
                "Master".to_string()
            } else {
                format!("{t} {}", tr.name)
            };
            if let Some(color) = theme::swatch(tr.color) {
                let pos = ui.cursor().min;
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(pos - egui::vec2(0., 6.), egui::vec2(78., 3.)),
                    1.,
                    color,
                );
            }
            let header = ui
                .add(
                    egui::Button::selectable(selected, egui::RichText::new(&label).small())
                        .truncate(),
                )
                .on_hover_text(format!("{label} · Right-click for track color"));
            header.context_menu(|ui| theme::color_picker(ui, &mut tr.color));
            if header.clicked() {
                app.sel_track = t;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 150.0;
                theme::meter(ui, l, r, 150.0);
                automatable(
                    ui.add(
                        egui::Slider::new(&mut tr.vol, 0.0..=1.25)
                            .vertical()
                            .show_value(false),
                    ),
                    &mut app.auto_request,
                    AutoTarget::TrackVol(t),
                );
            });
            ui.small(format!("{:.1} dB", to_db(tr.vol)));
            ui.spacing_mut().slider_width = 64.0;
            automatable(
                ui.add(
                    egui::Slider::new(&mut tr.pan, -1.0..=1.0)
                        .trailing_fill(false)
                        .show_value(false),
                )
                .on_hover_text("Pan"),
                &mut app.auto_request,
                AutoTarget::TrackPan(t),
            );
            ui.horizontal(|ui| {
                ui.toggle_value(&mut tr.mute, "M");
                if t != 0 {
                    ui.toggle_value(&mut tr.solo, "S");
                }
            });
            if t != 0 {
                let label = if tr.route == 0 {
                    "Master".to_string()
                } else {
                    format!("Ins {}", tr.route)
                };
                egui::ComboBox::from_id_salt(("route", t))
                    .selected_text(egui::RichText::new(label).small())
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut tr.route, 0, "Master");
                        for d in t + 1..MIXER_TRACKS {
                            ui.selectable_value(&mut tr.route, d, format!("Insert {d}"));
                        }
                    })
                    .response
                    .on_hover_text("Output: master, or a later insert (for groups / buses)");
            }
            ui.small(format!(
                "{} fx{}",
                tr.fx.len(),
                if tr.sends.is_empty() {
                    String::new()
                } else {
                    format!(" · {} send", tr.sends.len())
                }
            ));
        });
    });
}

/// Saving and loading your own settings for a built-in effect.
fn preset_menu(ui: &mut Ui, e: &mut Effect, name: &mut String, status: &mut String) {
    ui.menu_button("★", |ui| {
        let dir = crate::app::preset_dir(&format!("effects/{:?}", e.kind));
        for saved in crate::presets::names(&dir) {
            if ui.button(&saved).clicked() {
                match crate::presets::load::<[f32; 6]>(&dir, &saved) {
                    Ok(p) => e.p = p,
                    Err(err) => *status = format!("Couldn't load {saved} ({err})."),
                }
                ui.close();
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(name)
                .desired_width(130.0)
                .hint_text("Preset name"),
        );
        if ui.button("Save current settings").clicked() {
            *status = match crate::presets::save(&dir, name, &e.p) {
                Ok(()) => format!("Saved the preset {}", name.trim()),
                Err(err) => format!("Couldn't save the preset: {err}."),
            };
        }
    })
    .response
    .on_hover_text("Presets");
}

/// Loudness figures and the spectrum of the master output.
fn master_meters(ui: &mut Ui, loudness: &mut crate::meter::Loudness, scope: &[f32], sr: f32) {
    theme::card(ui, |ui| {
        ui.set_width(300.0);
        ui.horizontal(|ui| {
            ui.strong("Loudness");
            if ui.small_button("Reset").clicked() {
                loudness.reset();
            }
        });
        egui::Grid::new("lufs")
            .num_columns(3)
            .spacing([24.0, 2.0])
            .show(ui, |ui| {
                let values = [loudness.last(4), loudness.last(30), loudness.integrated()];
                for name in ["Momentary", "Short-term", "Integrated"] {
                    ui.small(name);
                }
                ui.end_row();
                for v in values {
                    ui.monospace(v.map_or("—".to_string(), |v| format!("{v:.1} LUFS")));
                }
                ui.end_row();
            });
        let (r, painter) = ui.allocate_painter(egui::vec2(300.0, 130.0), egui::Sense::hover());
        let r = r.rect;
        painter.rect_filled(r, 6.0, theme::canvas());
        // 30 Hz to 20 kHz on a log axis, -90 to 0 dB.
        let x_of = |hz: f32| r.min.x + (hz / 30.0).ln() / (20_000.0f32 / 30.0).ln() * r.width();
        for (hz, label) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
            painter.line_segment(
                [egui::pos2(x_of(hz), r.min.y), egui::pos2(x_of(hz), r.max.y)],
                Stroke::new(1.0, theme::GRID),
            );
            painter.text(
                egui::pos2(x_of(hz) + 3.0, r.max.y - 3.0),
                egui::Align2::LEFT_BOTTOM,
                label,
                egui::FontId::proportional(9.5),
                theme::TEXT3,
            );
        }
        if scope.len() == crate::app::SCOPE_LEN {
            let bins = crate::meter::spectrum(scope);
            let hz_per_bin = sr / scope.len() as f32;
            let points: Vec<egui::Pos2> = (0..=150)
                .map(|k| {
                    // The loudest bin under each point.
                    let hz = |k: f32| 30.0 * (20_000.0f32 / 30.0).powf(k / 150.0);
                    let a = ((hz(k as f32) / hz_per_bin) as usize).min(bins.len() - 1);
                    let b = ((hz(k as f32 + 1.0) / hz_per_bin) as usize).clamp(a + 1, bins.len());
                    let db = bins[a..b].iter().copied().fold(-90.0f32, f32::max);
                    egui::pos2(
                        x_of(hz(k as f32)).min(r.max.x),
                        r.max.y - ((db + 90.0) / 90.0).clamp(0.0, 1.0) * r.height(),
                    )
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(1.5, theme::TEAL)));
        }
    });
}

enum FxAction {
    Up(usize),
    Down(usize),
    Remove(usize),
    /// Open the plugin's own window.
    Window(usize),
}

pub fn show(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::horizontal()
        .id_salt("strips")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for t in 0..MIXER_TRACKS {
                    strip(app, ui, t);
                }
            });
        });
    ui.separator();

    let t = app.sel_track;
    ui.horizontal_wrapped(|ui| {
        app.compare_strip(ui, t);
        if t > 1 {
            ui.menu_button("Group into bus", |ui| {
                ui.label(format!(
                    "Route lower inserts to {}. Existing sends stay in place.",
                    app.project.mixer[t].name
                ));
                egui::ScrollArea::vertical()
                    .max_height(230.)
                    .show(ui, |ui| {
                        for i in 1..t {
                            ui.checkbox(
                                &mut app.bus_members[i],
                                format!("{i} {}", app.project.mixer[i].name),
                            );
                        }
                    });
                if ui.button("Route selected").clicked() {
                    for i in 1..t {
                        if app.bus_members[i] {
                            app.project.mixer[i].route = t;
                        }
                    }
                    app.bus_members.fill(false);
                    ui.close();
                }
            })
            .response
            .on_hover_text("Use this insert as a shared destination for earlier mixer tracks");
        }
        ui.menu_button("Bus presets", |ui| {
            let dir = crate::app::preset_dir("buses");
            ui.weak("Level, pan and effects. Routing stays unchanged.");
            for name in crate::presets::names(&dir) {
                if ui.button(&name).clicked() {
                    match crate::presets::load::<(f32, f32, Vec<Effect>)>(&dir, &name) {
                        Ok((vol, pan, fx)) => {
                            let mut chain = vec![];
                            if fx.is_empty() || append_chain(&mut chain, fx).is_ok() {
                                app.capture_plugin_state();
                                let was = app.project.clone();
                                let bus = &mut app.project.mixer[t];
                                bus.vol = vol.clamp(0., 1.25);
                                bus.pan = pan.clamp(-1., 1.);
                                bus.fx = chain;
                                app.restore_plugins(&was);
                                app.status = format!(
                                    "Loaded bus preset {name}. Undo to restore the previous strip."
                                );
                            } else {
                                app.status = "Invalid effect chain.".into();
                            }
                        }
                        Err(e) => app.status = e,
                    }
                    ui.close();
                }
            }
            ui.add(egui::TextEdit::singleline(&mut app.preset_name).hint_text("Bus name"));
            if ui.button("Save bus preset").clicked() {
                app.capture_plugin_state();
                let bus = &app.project.mixer[t];
                app.status = match crate::presets::save(
                    &dir,
                    &app.preset_name,
                    &(bus.vol, bus.pan, &bus.fx),
                ) {
                    Ok(()) => "Bus preset saved.".into(),
                    Err(e) => e,
                };
                ui.close();
            }
        });
    });
    ui.menu_button("Effect chains", |ui| {
        let dir = crate::app::preset_dir("chains");
        let mut load = None;
        for name in crate::presets::names(&dir) {
            if ui.button(format!("Append {name}")).clicked() {
                load = Some(name);
                ui.close();
            }
        }
        if let Some(name) = load {
            let rack = &mut app.project.mixer[t].fx;
            app.status = match crate::presets::load::<Vec<Effect>>(&dir, &name)
                .and_then(|chain| append_chain(rack, chain))
            {
                Ok(()) => format!("Added {name}."),
                Err(e) => format!("Couldn't add chain: {e}"),
            };
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut app.preset_name)
                .hint_text("Chain name")
                .desired_width(150.),
        );
        if ui
            .add_enabled(
                !app.project.mixer[t].fx.is_empty(),
                egui::Button::new("Save effect chain"),
            )
            .clicked()
        {
            app.capture_plugin_state();
            app.status =
                match crate::presets::save(&dir, &app.preset_name, &app.project.mixer[t].fx) {
                    Ok(()) => format!("Saved chain {}.", app.preset_name.trim()),
                    Err(e) => format!("Couldn't save chain: {e}"),
                };
            ui.close();
        }
    });
    let routed: Vec<&str> = app
        .project
        .channels
        .iter()
        .filter(|c| c.track == t)
        .map(|c| c.name.as_str())
        .collect();
    let routed = if routed.is_empty() {
        "none".to_string()
    } else {
        routed.join(", ")
    };
    let names: Vec<String> = app
        .project
        .mixer
        .iter()
        .enumerate()
        .map(|(i, m)| format!("{i} {}", m.name))
        .collect();
    let au_effects = app.plugin_list(crate::au::EFFECT);
    let ids: Vec<Option<crate::au::Plugin>> = app.project.mixer[t]
        .fx
        .iter()
        .map(|e| e.plugin.as_ref().map(|p| p.id()))
        .collect();
    let infos: Vec<_> = ids
        .into_iter()
        .map(|id| id.map(|id| app.plugin_params(id)))
        .collect();
    let tr = &mut app.project.mixer[t];
    let req = &mut app.auto_request;
    ui.horizontal(|ui| {
        if t == 0 {
            ui.strong("Master");
        } else {
            ui.add(egui::TextEdit::singleline(&mut tr.name).desired_width(140.0));
        }
        ui.add_enabled_ui(tr.fx.len() < MAX_FX, |ui| {
            ui.menu_button("+ Add effect", |ui| {
                for k in FxKind::ALL {
                    if ui.button(k.name()).clicked() {
                        tr.fx.push(Effect::new(k));
                    }
                }
                ui.menu_button(format!("Audio Units ({})", au_effects.len()), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(400.0)
                        .show(ui, |ui| {
                            for (p, name) in au_effects.iter() {
                                if ui.button(name).clicked() {
                                    tr.fx.push(Effect::plugin(PluginParams::new(name, *p)));
                                    ui.close();
                                }
                            }
                        });
                });
            });
        });
        ui.weak(format!("Channels routed here: {routed}"));
    });
    // Post-fader sends, e.g. several tracks feeding one reverb insert.
    if t != 0 && t + 1 < MIXER_TRACKS {
        ui.horizontal_wrapped(|ui| {
            ui.label("Sends");
            let mut remove = None;
            for (i, (dest, amt)) in tr.sends.iter_mut().enumerate() {
                egui::ComboBox::from_id_salt(("send", t, i))
                    .selected_text(&names[*dest])
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for (d, name) in names.iter().enumerate().skip(t + 1) {
                            ui.selectable_value(dest, d, name);
                        }
                    });
                ui.spacing_mut().slider_width = 80.0;
                ui.add(egui::Slider::new(amt, 0.0..=1.0).show_value(false));
                if ui.small_button("×").clicked() {
                    remove = Some(i);
                }
                ui.separator();
            }
            if let Some(i) = remove {
                tr.sends.remove(i);
            }
            if ui
                .small_button("+ Send")
                .on_hover_text("Send this track to a later insert (e.g. a shared reverb)")
                .clicked()
            {
                tr.sends.push((MIXER_TRACKS - 1, 0.3));
            }
        });
    }

    let mut action = None;
    let preset_name = &mut app.preset_name;
    let status = &mut app.status;
    let (loudness, scope, sr) = (&mut app.loudness, &app.scope, app.sr);
    egui::ScrollArea::both()
        .id_salt("fx")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if t == 0 {
                    master_meters(ui, loudness, scope, sr);
                }
                for (i, e) in tr.fx.iter_mut().enumerate() {
                    theme::card(ui, |ui| {
                        ui.set_width(250.0);
                        ui.horizontal(|ui| {
                            if let Some(a) = effect_header(ui, e, i, preset_name, status) {
                                action = Some(a);
                            }
                        });
                        if let (Some(p), Some(Some(info))) = (&mut e.plugin, infos.get(i)) {
                            plugin_sliders(ui, p, info, (t, i), req);
                        }
                        effect_sliders(ui, e, (t, i), req);
                    });
                }
                if tr.fx.is_empty() {
                    ui.weak("No effects on this track. Use “+ Add effect”.");
                }
            });
        });

    let last = tr.fx.len().saturating_sub(1);
    // Moving an effect takes what was set in its plugin's window along.
    let mut change = |edit: &dyn Fn(&mut crate::project::Project)| {
        app.capture_plugin_state();
        let was = app.project.clone();
        edit(&mut app.project);
        app.restore_plugins(&was);
    };
    match action {
        Some(FxAction::Up(i)) if i > 0 => change(&|p| p.swap_fx(t, i, i - 1)),
        Some(FxAction::Down(i)) if i < last => change(&|p| p.swap_fx(t, i, i + 1)),
        Some(FxAction::Remove(i)) => {
            change(&|p| p.remove_fx(t, i));
            app.playlist.sel.clear(); // its automation clips may have gone
        }
        Some(FxAction::Window(i)) => {
            if let Some(p) = &app.project.mixer[t].fx[i].plugin
                && let Err(e) = crate::au::show_window(crate::au::Slot::Fx(t, i), &p.name)
            {
                app.status = e;
            }
        }
        _ => {}
    }
}

/// An effect card's title row: on/off, name, reorder and remove, presets or the plugin window.
fn effect_header(
    ui: &mut Ui,
    e: &mut Effect,
    i: usize,
    preset_name: &mut String,
    status: &mut String,
) -> Option<FxAction> {
    let mut action = None;
    ui.checkbox(&mut e.on, "");
    let full = e.plugin.as_ref().map_or("", |p| p.name.as_str());
    let title = match &e.plugin {
        Some(p) => p.name.rsplit(": ").next().unwrap_or(&p.name),
        None => e.kind.name(),
    };
    ui.strong(title).on_hover_text(full);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.small_button("×").clicked() {
            action = Some(FxAction::Remove(i));
        }
        let later = ui.small_button("▶").on_hover_text("Move later in chain");
        if later.clicked() {
            action = Some(FxAction::Down(i));
        }
        let earlier = ui.small_button("◀").on_hover_text("Move earlier in chain");
        if earlier.clicked() {
            action = Some(FxAction::Up(i));
        }
        if e.plugin.is_none() {
            preset_menu(ui, e, preset_name, status);
        } else if ui
            .small_button("Window")
            .on_hover_text("Open the plugin's own window")
            .clicked()
        {
            action = Some(FxAction::Window(i));
        }
    });
    action
}

/// A slider per Audio Unit parameter, for the effect in mixer slot `(track, slot)`.
fn plugin_sliders(
    ui: &mut Ui,
    p: &mut PluginParams,
    info: &[crate::au::ParamInfo],
    (track, slot): (usize, usize),
    req: &mut Option<ControlAction>,
) {
    let key = ui.scope_id().with(("filter", track, slot, p.sub));
    let mut filter = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
    if info.len() > 12
        && ui
            .add(egui::TextEdit::singleline(&mut filter).hint_text("Filter effect parameters"))
            .changed()
    {
        ui.data_mut(|d| d.insert_temp(key, filter.clone()));
    }
    let shown = super::parameter_page(ui, key, info, &filter);
    egui::ScrollArea::vertical()
        .id_salt(("fxpp", track, slot))
        .max_height(220.0)
        .show(ui, |ui| {
            egui::Grid::new(("fxpg", slot))
                .num_columns(2)
                .show(ui, |ui| {
                    for info in shown {
                        let set = p.params.iter().find(|x| x.0 == info.id);
                        let mut v = set.map_or(info.default, |x| x.1);
                        ui.label(&info.name);
                        let (param, min, max, sub) = (info.id, info.min, info.max, p.sub);
                        let target = AutoTarget::PluginFx {
                            track,
                            slot,
                            sub,
                            param,
                            min,
                            max,
                        };
                        let slider = egui::Slider::new(&mut v, info.min..=info.max);
                        if automatable(ui.add(slider), req, target).changed() {
                            p.set(info.id, v);
                        }
                        ui.end_row();
                    }
                });
        });
    if info.is_empty() {
        ui.weak("No adjustable parameters.");
    }
}

/// A slider per built-in effect parameter, for the effect in mixer slot `(track, slot)`.
fn effect_sliders(
    ui: &mut Ui,
    e: &mut Effect,
    (track, slot): (usize, usize),
    req: &mut Option<ControlAction>,
) {
    let kind = e.kind;
    egui::Grid::new(("fxp", slot))
        .num_columns(2)
        .show(ui, |ui| {
            for (param, spec) in kind.params().iter().enumerate() {
                ui.label(spec.name);
                let mut s =
                    egui::Slider::new(&mut e.p[param], spec.min..=spec.max).logarithmic(spec.log);
                if spec.step > 0.0 {
                    s = s.step_by(spec.step as f64).fixed_decimals(0);
                }
                let target = AutoTarget::Fx {
                    track,
                    slot,
                    param,
                    kind,
                };
                let hint = if kind == FxKind::Compressor && param == 5 {
                    "0 = off; otherwise the mixer track whose signal drives the compressor"
                } else {
                    "Right-click to automate"
                };
                automatable(ui.add(s).on_hover_text(hint), req, target);
                ui.end_row();
            }
        });
}

/// Append rather than replacing slots that existing automation addresses.
fn append_chain(rack: &mut Vec<Effect>, mut chain: Vec<Effect>) -> Result<(), String> {
    if chain.is_empty() || rack.len() + chain.len() > MAX_FX {
        return Err(format!(
            "Need {} free slots. {} available.",
            chain.len(),
            MAX_FX.saturating_sub(rack.len())
        ));
    }
    for effect in &mut chain {
        if (effect.kind == FxKind::Plugin) != effect.plugin.is_some() {
            return Err("Invalid Audio Unit entry".into());
        }
        for (value, param) in effect.p.iter_mut().zip(effect.kind.params()) {
            *value = value.clamp(param.min, param.max);
        }
    }
    rack.extend(chain);
    Ok(())
}

#[test]
fn chains_preserve_existing_slots_and_never_partially_load() {
    let mut rack = vec![Effect::new(FxKind::Delay)];
    assert!(append_chain(&mut rack, vec![Effect::new(FxKind::Eq); MAX_FX]).is_err());
    assert_eq!(rack.len(), 1);
    append_chain(&mut rack, vec![Effect::new(FxKind::Filter)]).unwrap();
    assert_eq!(rack[0].kind, FxKind::Delay);
    assert_eq!(rack[1].kind, FxKind::Filter);
}
