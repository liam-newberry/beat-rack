use crate::app::App;
use crate::fx::FxKind;
use super::{automatable, theme};
use crate::project::{AutoTarget, Effect, MAX_FX, MIXER_TRACKS, PluginParams};
use eframe::egui::{self, Color32, Stroke, Ui};

fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}

fn strip(app: &mut App, ui: &mut Ui, t: usize) {
    let selected = app.sel_track == t;
    let (l, r) = (app.meters[t * 2], app.meters[t * 2 + 1]);
    let frame = egui::Frame::new()
        .fill(if selected { Color32::from_rgb(44, 44, 47) } else { theme::CARD })
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 10))
        .stroke(Stroke::new(1.0, if selected { theme::BLUE.gamma_multiply(0.8) } else { Color32::from_rgb(44, 44, 47) }));
    frame.show(ui, |ui| {
        ui.set_width(78.0);
        ui.vertical_centered(|ui| {
            let tr = &mut app.project.mixer[t];
            let label = if t == 0 { "Master".to_string() } else { format!("{t} {}", tr.name) };
            if ui.add(egui::Button::selectable(selected, egui::RichText::new(label).small()).truncate()).clicked() {
                app.sel_track = t;
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 150.0;
                theme::meter(ui, l, r, 150.0);
                automatable(ui.add(egui::Slider::new(&mut tr.vol, 0.0..=1.25).vertical().show_value(false)), &mut app.auto_request, AutoTarget::TrackVol(t));
            });
            ui.small(format!("{:.1} dB", to_db(tr.vol)));
            ui.spacing_mut().slider_width = 64.0;
            automatable(ui.add(egui::Slider::new(&mut tr.pan, -1.0..=1.0).trailing_fill(false).show_value(false)).on_hover_text("Pan"), &mut app.auto_request, AutoTarget::TrackPan(t));
            ui.horizontal(|ui| {
                ui.toggle_value(&mut tr.mute, "M");
                if t != 0 {
                    ui.toggle_value(&mut tr.solo, "S");
                }
            });
            if t != 0 {
                let label = if tr.route == 0 { "Master".to_string() } else { format!("Ins {}", tr.route) };
                egui::ComboBox::from_id_salt(("route", t)).selected_text(egui::RichText::new(label).small()).width(70.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut tr.route, 0, "Master");
                    for d in t + 1..MIXER_TRACKS {
                        ui.selectable_value(&mut tr.route, d, format!("Insert {d}"));
                    }
                })
                .response
                .on_hover_text("Output: master, or a later insert (for groups / buses)");
            }
            ui.small(format!("{} fx{}", tr.fx.len(), if tr.sends.is_empty() { String::new() } else { format!(" · {} send", tr.sends.len()) }));
        });
    });
}

enum FxAction {
    Up(usize),
    Down(usize),
    Remove(usize),
}

pub fn show(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::horizontal().id_salt("strips").show(ui, |ui| {
        ui.horizontal(|ui| {
            for t in 0..MIXER_TRACKS {
                strip(app, ui, t);
            }
        });
    });
    ui.separator();

    let t = app.sel_track;
    let routed: Vec<&str> = app.project.channels.iter().filter(|c| c.track == t).map(|c| c.name.as_str()).collect();
    let routed = if routed.is_empty() { "none".to_string() } else { routed.join(", ") };
    let names: Vec<String> = app.project.mixer.iter().enumerate().map(|(i, m)| format!("{i} {}", m.name)).collect();
    let au_effects = app.plugin_list(crate::au::EFFECT);
    let ids: Vec<Option<crate::au::Plugin>> = app.project.mixer[t].fx.iter().map(|e| e.plugin.as_ref().map(|p| p.id())).collect();
    let infos: Vec<_> = ids.into_iter().map(|id| id.map(|id| app.plugin_params(id))).collect();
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
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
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
                egui::ComboBox::from_id_salt(("send", t, i)).selected_text(&names[*dest]).width(110.0).show_ui(ui, |ui| {
                    for d in t + 1..MIXER_TRACKS {
                        ui.selectable_value(dest, d, &names[d]);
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
            if ui.small_button("+ Send").on_hover_text("Send this track to a later insert (e.g. a shared reverb)").clicked() {
                tr.sends.push((MIXER_TRACKS - 1, 0.3));
            }
        });
    }

    let mut action = None;
    let mut open_window = None;
    egui::ScrollArea::both().id_salt("fx").auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            for (i, e) in tr.fx.iter_mut().enumerate() {
                theme::card(ui, |ui| {
                    ui.set_width(230.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut e.on, "");
                        let title = e.plugin.as_ref().map_or(e.kind.name(), |p| p.name.rsplit(": ").next().unwrap_or(&p.name));
                        ui.strong(title).on_hover_text(e.plugin.as_ref().map_or("", |p| p.name.as_str()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                action = Some(FxAction::Remove(i));
                            }
                            if ui.small_button("▶").on_hover_text("Move later in chain").clicked() {
                                action = Some(FxAction::Down(i));
                            }
                            if ui.small_button("◀").on_hover_text("Move earlier in chain").clicked() {
                                action = Some(FxAction::Up(i));
                            }
                            if let Some(p) = &e.plugin {
                                if ui.small_button("Window").on_hover_text("Open the plugin's own window").clicked() {
                                    open_window = Some((crate::au::Slot::Fx(t, i), p.name.clone()));
                                }
                            }
                        });
                    });
                    if let (Some(p), Some(Some(info))) = (&mut e.plugin, infos.get(i)) {
                        egui::ScrollArea::vertical().id_salt(("fxpp", t, i)).max_height(220.0).show(ui, |ui| {
                            egui::Grid::new(("fxpg", i)).num_columns(2).show(ui, |ui| {
                                for info in info.iter() {
                                    let mut v = p.params.iter().find(|x| x.0 == info.id).map_or(info.default, |x| x.1);
                                    ui.label(&info.name);
                                    let target = AutoTarget::PluginFx { track: t, slot: i, sub: p.sub, param: info.id, min: info.min, max: info.max };
                                    if automatable(ui.add(egui::Slider::new(&mut v, info.min..=info.max)), req, target).changed() {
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
                    egui::Grid::new(("fxp", i)).num_columns(2).show(ui, |ui| {
                        for (j, spec) in e.kind.params().iter().enumerate() {
                            ui.label(spec.name);
                            let mut s = egui::Slider::new(&mut e.p[j], spec.min..=spec.max).logarithmic(spec.log);
                            if spec.step > 0.0 {
                                s = s.step_by(spec.step as f64).fixed_decimals(0);
                            }
                            let target = AutoTarget::Fx { track: t, slot: i, param: j, kind: e.kind };
                            let hint = if e.kind == FxKind::Compressor && j == 5 { "0 = off; otherwise the mixer track whose signal drives the compressor" } else { "Right-click to automate" };
                            automatable(ui.add(s).on_hover_text(hint), req, target);
                            ui.end_row();
                        }
                    });
                });
            }
            if tr.fx.is_empty() {
                ui.weak("No effects on this track. Use “+ Add effect”.");
            }
        });
    });

    if let Some((slot, name)) = open_window {
        if let Err(e) = crate::au::show_window(slot, &name) {
            app.status = e;
        }
    }
    match action {
        Some(FxAction::Up(i)) if i > 0 => tr.fx.swap(i, i - 1),
        Some(FxAction::Down(i)) if i + 1 < tr.fx.len() => tr.fx.swap(i, i + 1),
        Some(FxAction::Remove(i)) => {
            tr.fx.remove(i);
        }
        _ => {}
    }
}
