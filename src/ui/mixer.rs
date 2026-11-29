use crate::app::App;
use crate::fx::FxKind;
use super::automatable;
use crate::project::{AutoTarget, Effect, MAX_FX, MIXER_TRACKS};
use eframe::egui::{self, Color32, Rect, Sense, Ui, pos2, vec2};

fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}

fn meter(ui: &mut Ui, l: f32, r: f32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 1.0, Color32::from_gray(15));
    for (i, v) in [l, r].into_iter().enumerate() {
        let frac = ((to_db(v) + 60.0) / 66.0).clamp(0.0, 1.0);
        let x0 = rect.min.x + 1.0 + i as f32 * 6.5;
        let bar = Rect::from_min_max(pos2(x0, rect.max.y - frac * h), pos2(x0 + 5.5, rect.max.y));
        let c = if v >= 1.0 { Color32::from_rgb(230, 60, 50) } else if v > 0.5 { Color32::from_rgb(230, 200, 60) } else { Color32::from_rgb(80, 200, 110) };
        p.rect_filled(bar, 0.0, c);
    }
}

fn strip(app: &mut App, ui: &mut Ui, t: usize) {
    let selected = app.sel_track == t;
    let (l, r) = (app.meters[t * 2], app.meters[t * 2 + 1]);
    let frame = egui::Frame::group(ui.style()).fill(if selected { Color32::from_gray(48) } else { Color32::from_gray(32) });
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
                meter(ui, l, r, 150.0);
                automatable(ui.add(egui::Slider::new(&mut tr.vol, 0.0..=1.25).vertical().show_value(false)), &mut app.auto_request, AutoTarget::TrackVol(t));
            });
            ui.small(format!("{:.1} dB", to_db(tr.vol)));
            ui.spacing_mut().slider_width = 64.0;
            automatable(ui.add(egui::Slider::new(&mut tr.pan, -1.0..=1.0).show_value(false)).on_hover_text("Pan"), &mut app.auto_request, AutoTarget::TrackPan(t));
            ui.horizontal(|ui| {
                ui.toggle_value(&mut tr.mute, "M");
                if t != 0 {
                    ui.toggle_value(&mut tr.solo, "S");
                }
            });
            ui.small(format!("{} fx", tr.fx.len()));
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
            });
        });
        ui.weak(format!("Channels routed here: {routed}"));
    });

    let mut action = None;
    egui::ScrollArea::both().id_salt("fx").auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            for (i, e) in tr.fx.iter_mut().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(230.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut e.on, "");
                        ui.strong(e.kind.name());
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
                        });
                    });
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

    match action {
        Some(FxAction::Up(i)) if i > 0 => tr.fx.swap(i, i - 1),
        Some(FxAction::Down(i)) if i + 1 < tr.fx.len() => tr.fx.swap(i, i + 1),
        Some(FxAction::Remove(i)) => {
            tr.fx.remove(i);
        }
        _ => {}
    }
}
