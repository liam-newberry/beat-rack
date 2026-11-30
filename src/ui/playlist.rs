use super::{edit_keys, hue, theme};
use crate::app::App;
use crate::project::{AudioClip, Clip, MAX_PITCH, MIXER_TRACKS, PLAYLIST_ROWS, Stretch, warp_at};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::collections::HashMap;
use std::sync::Arc;

const ROW_H: f32 = 46.0;
const HEAD: f32 = 112.0; // track name column
const RULER: f32 = 20.0;
const AUTO_COLOR: Color32 = theme::MINT;
const AUDIO_COLOR: Color32 = theme::TEAL;

enum Drag {
    Move { anchor: usize, grab: i64, origin: Vec<(usize, Clip)> },
    Resize { idx: usize },
    Box { from: Pos2 },
    Erase,
    Loop { from: i64 },
}

pub struct PlaylistState {
    pub px_bar: f32,
    pub sel: Vec<usize>,
    /// (row, bar) under the mouse, for dropping files and pasting.
    pub hover: Option<(u32, u32)>,
    drag: Option<Drag>,
    point_drag: Option<usize>,
    /// Envelope point last clicked, whose exact value the editor shows.
    point_sel: Option<(usize, usize)>, // (clip, point)
    warp_drag: Option<(usize, f32)>,   // (marker, x where it was pressed)
}

impl Default for PlaylistState {
    fn default() -> Self {
        PlaylistState { px_bar: 48.0, sel: vec![], hover: None, drag: None, point_drag: None, point_sel: None, warp_drag: None }
    }
}

fn keyboard(app: &mut App, ui: &Ui) {
    let k = edit_keys(ui);
    let st = &mut app.playlist;
    let list = &mut app.project.playlist;
    st.sel.retain(|&i| i < list.len());
    if k.all {
        st.sel = (0..list.len()).collect();
    }
    if k.copy && !st.sel.is_empty() {
        app.clip_clip = st.sel.iter().map(|&i| list[i].clone()).collect();
    }
    if k.paste && !app.clip_clip.is_empty() {
        let min = app.clip_clip.iter().map(|c| c.start).min().unwrap_or(0);
        let at = st.hover.map_or(min, |h| h.1);
        let first = list.len();
        list.extend(app.clip_clip.iter().map(|c| Clip { start: c.start - min + at, ..c.clone() }));
        st.sel = (first..list.len()).collect();
    }
    if k.duplicate && !st.sel.is_empty() {
        let min = st.sel.iter().map(|&i| list[i].start).min().unwrap_or(0);
        let max = st.sel.iter().map(|&i| list[i].start + list[i].len).max().unwrap_or(0);
        let first = list.len();
        let copies: Vec<Clip> = st.sel.iter().map(|&i| Clip { start: list[i].start + (max - min), ..list[i].clone() }).collect();
        list.extend(copies);
        st.sel = (first..list.len()).collect();
    }
    if k.delete && !st.sel.is_empty() {
        let mut sel = std::mem::take(&mut st.sel);
        sel.sort_unstable_by(|a, b| b.cmp(a));
        for i in sel {
            list.remove(i);
        }
    }
    // S splits the selected clips at the bar under the mouse; the right half keeps its place
    // in the pattern/audio via `offset`.
    let split = !app.typing_keys && !ui.ctx().egui_wants_keyboard_input() && ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::S));
    if let (true, Some((_, at))) = (split, st.hover) {
        let mut added = vec![];
        for &i in &st.sel {
            let c = &mut list[i];
            if at > c.start && at < c.start + c.len {
                let cut = at - c.start;
                let right = Clip { start: at, len: c.len - cut, offset: c.offset + cut, ..c.clone() };
                c.len = cut;
                added.push(right);
            }
        }
        let first = list.len();
        list.extend(added);
        st.sel.extend(first..list.len());
    }
    let d: i64 = if k.right { 1 } else if k.left { -1 } else { 0 };
    if d != 0 && st.sel.iter().all(|&i| list[i].start as i64 + d >= 0) {
        for &i in &st.sel {
            list[i].start = (list[i].start as i64 + d) as u32;
        }
    }
}

/// The audio clip's waveform on the song's grid: click to pin a moment of the audio, then drag the
/// marker to move that moment onto a beat. `from` and `steps` are the clip's span in steps after the
/// audio's start.
fn warp_editor(ui: &mut Ui, a: &mut AudioClip, drag: &mut Option<(usize, f32)>, (pk, rate): (Arc<Vec<f32>>, f32), bpm: f32, (from, steps): (f64, f64), (bar, beat): (f64, f64)) {
    ui.weak("Warp: click the waveform to pin a moment · drag the marker onto a beat (⌘ = no snap) · right-click to delete");
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), ui.available_height().max(60.0)), Sense::click_and_drag());
    let r = resp.rect.shrink(6.0);
    painter.rect_filled(resp.rect, 8.0, theme::CANVAS);
    let x_of = |step: f64| r.min.x + ((step - from) / steps) as f32 * r.width();
    let step_of = |x: f32| from + ((x - r.min.x) / r.width()) as f64 * steps;
    // `from` is a whole number of bars, so beats fall on multiples of `beat`.
    for k in (from / beat).ceil() as i64..=((from + steps) / beat) as i64 {
        let s = k as f64 * beat;
        let c = if s % bar == 0.0 { theme::GRID_STRONG } else { theme::GRID };
        painter.line_segment([pos2(x_of(s), r.min.y), pos2(x_of(s), r.max.y)], Stroke::new(1.0, c));
    }
    let (anchors, speed) = (a.anchors(bpm), a.speed(bpm));
    let src_at = |step: f64| warp_at(&anchors, speed, step * 15.0 / bpm as f64);
    let peak = |step: f64| (src_at(step) * rate as f64 / 256.0) as usize;
    let mut x = r.min.x;
    while x < r.max.x {
        let (i0, i1) = (peak(step_of(x)), peak(step_of(x + 1.0)));
        let v = pk.iter().take(i1.max(i0) + 1).skip(i0).fold(0.0f32, |m, &v| m.max(v));
        let h = (v * a.gain).min(1.0) * r.height() / 2.0;
        painter.line_segment([pos2(x, r.center().y - h), pos2(x, r.center().y + h)], Stroke::new(1.0, AUDIO_COLOR));
        x += 1.0;
    }
    let color = if a.stretch == Stretch::KeepPitch { theme::ORANGE } else { theme::TEXT3 };
    for x in a.warp.iter().map(|m| x_of(m.1)).filter(|x| (r.min.x - 0.5..=r.max.x + 0.5).contains(x)) {
        painter.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(1.5, color));
        painter.circle_filled(pos2(x, r.min.y + 3.0), 4.0, color);
    }

    let (pointer, pressed, down, sec_pressed, free) =
        ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed(), i.modifiers.command));
    let Some(pos) = pointer else { return };
    let dist = |k: usize| (x_of(a.warp[k].1) - pos.x).abs();
    let near = (0..a.warp.len()).filter(|&k| dist(k) < 6.0).min_by(|&i, &j| dist(i).total_cmp(&dist(j)));
    if resp.hovered() && pressed {
        let k = match near {
            Some(k) => {
                a.stretch = Stretch::KeepPitch;
                Some(k)
            }
            None => {
                let step = step_of(pos.x);
                let on_audio = src_at(step) < pk.len() as f64 * 256.0 / rate as f64;
                if on_audio { a.add_warp(step, bpm) } else { None }
            }
        };
        *drag = k.map(|k| (k, pos.x));
    } else if resp.hovered() && sec_pressed {
        if let Some(k) = near {
            a.warp.remove(k);
            *drag = None;
        }
    }
    match *drag {
        // A click alone mustn't nudge the marker onto the grid; once it has moved, follow exactly.
        Some((k, at)) if down && k < a.warp.len() => {
            if (pos.x - at).abs() > 3.0 {
                let step = step_of(pos.x);
                a.move_warp(k, if free { step } else { step.round() }, bpm);
                *drag = Some((k, f32::NEG_INFINITY));
            }
        }
        _ => *drag = None,
    }
}

/// Envelope editor for the selected automation clip, or settings for an audio clip.
fn clip_editor(app: &mut App, ui: &mut Ui) {
    let [i] = app.playlist.sel[..] else {
        ui.weak("Select one automation or audio clip to edit it here. Right-click any knob or fader (mixer, rack, channel panel) → Create automation clip.");
        return;
    };
    let tracks: Vec<String> = app.project.mixer.iter().enumerate().map(|(i, t)| if i == 0 { "Master".into() } else { format!("{i}: {}", t.name) }).collect();
    let name = app.project.playlist[i].auto.as_ref().map(|a| a.target.name(&app.project));
    let bpm = app.project.bpm;
    let bl = app.project.bar(); // steps per bar
    let beat = app.project.beat();
    let source = app.project.playlist[i].audio.as_ref().map(|a| a.source.clone());
    let wave = source.map(|s| app.peaks(&s));
    let mut fit = false;
    let mut pick = false;
    let clip = &mut app.project.playlist[i];
    let steps = clip.len as f64 * bl;
    let from = clip.offset as f64 * bl;

    if let Some(a) = &mut clip.audio {
        ui.horizontal(|ui| {
            ui.strong("Audio clip");
            ui.label(std::path::Path::new(&a.source).file_name().map_or("?".into(), |n| n.to_string_lossy().to_string())).on_hover_text(&a.source);
            ui.label("Gain");
            ui.add(egui::Slider::new(&mut a.gain, 0.0..=2.0));
            ui.label("Fade in");
            ui.add(egui::DragValue::new(&mut a.fade_in).range(0.0..=10.0).speed(0.01).suffix(" s"));
            ui.label("Fade out");
            ui.add(egui::DragValue::new(&mut a.fade_out).range(0.0..=10.0).speed(0.01).suffix(" s"));
            ui.label("Mixer");
            egui::ComboBox::from_id_salt("aud_track").selected_text(&tracks[a.track.min(MIXER_TRACKS - 1)]).show_ui(ui, |ui| {
                for (t, name) in tracks.iter().enumerate() {
                    ui.selectable_value(&mut a.track, t, name);
                }
            });
            ui.checkbox(&mut a.muted, "Mute");
            if a.take != 0 && ui.selectable_label(!a.muted, "Use this take").on_hover_text("Play this take here and mute the other takes recorded over the same bars. Split takes to comp them section by section.").clicked() {
                pick = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Pitch");
            ui.add(egui::DragValue::new(&mut a.pitch).range(-MAX_PITCH..=MAX_PITCH).speed(0.05).max_decimals(2).suffix(" st")).on_hover_text("Semitones (decimals are cents). The timing stays the same");
            ui.separator();
            ui.label("Tempo");
            for (mode, label, hint) in [
                (Stretch::Off, "Off", "Play at the speed it was recorded"),
                (Stretch::Tape, "Tape", "Follow the project tempo; pitch moves with speed"),
                (Stretch::KeepPitch, "Stretch", "Follow the project tempo and keep the pitch"),
            ] {
                ui.selectable_value(&mut a.stretch, mode, label).on_hover_text(hint);
            }
            ui.label("Recorded at");
            ui.add(egui::DragValue::new(&mut a.source_bpm).range(0.0..=300.0).speed(0.1).suffix(" BPM")).on_hover_text("0 = unknown. Read from the file name when it says e.g. \"92bpm\".");
            if a.stretch != Stretch::Off && a.source_bpm <= 0.0 && a.warp.is_empty() {
                ui.colored_label(theme::ORANGE, "Set the tempo it was recorded at");
            }
            if ui.button("Fit length").on_hover_text("Resize the clip to the audio's length at this tempo").clicked() {
                fit = true;
            }
            if !a.warp.is_empty() && ui.button("Clear warp").on_hover_text("Remove every warp marker").clicked() {
                a.warp.clear();
            }
        });
        if let Some(wave) = wave {
            warp_editor(ui, a, &mut app.playlist.warp_drag, wave, bpm, (from, steps), (bl, beat));
        }
        if fit {
            let src = a.play_source(bpm);
            let s = app.sample(&src);
            let c = &app.project.playlist[i];
            let from = (c.start as f64 - c.offset as f64) * bl; // where the audio's first sample would sit
            let end = app.project.step_after(from, s.data.len() as f64 / s.rate as f64);
            let clip = &mut app.project.playlist[i];
            clip.len = ((end / bl).ceil() as u32).saturating_sub(clip.start).max(1);
        }
        if pick {
            app.project.pick_take(i);
        }
        return;
    }
    let Some(a) = &mut clip.auto else {
        ui.weak("Pattern clip — double-click it in the Channel Rack's pattern list or press F7 to edit its notes.");
        return;
    };
    ui.horizontal(|ui| {
        ui.strong("Automation:");
        ui.label(name.unwrap_or_default());
        if let Some(p) = app.playlist.point_sel.filter(|s| s.0 == i).and_then(|(_, k)| a.points.get_mut(k)) {
            let mut v = a.target.denorm(p.1);
            if ui.add(egui::DragValue::new(&mut v).max_decimals(2).prefix("Point: ").update_while_editing(false)).on_hover_text("Type an exact value for the point you clicked").changed() {
                p.1 = a.target.norm(v);
            }
        }
        ui.weak("Click to add a point · drag to move · right-click to delete");
    });
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), ui.available_height().max(60.0)), Sense::click_and_drag());
    let r = resp.rect.shrink(6.0);
    painter.rect_filled(resp.rect, 8.0, theme::CANVAS);
    for b in 0..=clip.len {
        let x = r.min.x + b as f32 / clip.len as f32 * r.width();
        painter.line_segment([pos2(x, r.min.y), pos2(x, r.max.y)], Stroke::new(1.0, theme::GRID));
    }
    let to_screen = |(x, v): (f64, f32)| pos2(r.min.x + (x / steps) as f32 * r.width(), r.max.y - v * r.height());
    let pts: Vec<Pos2> = a.points.iter().map(|&p| to_screen(p)).collect();
    if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
        painter.line_segment([pos2(r.min.x, first.y), first], Stroke::new(1.5, AUTO_COLOR));
        painter.line_segment([last, pos2(r.max.x, last.y)], Stroke::new(1.5, AUTO_COLOR));
    }
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], Stroke::new(1.5, AUTO_COLOR));
    }
    for p in &pts {
        painter.circle_filled(*p, 4.0, AUTO_COLOR);
    }

    let (pointer, pressed, down, sec_pressed) =
        ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed()));
    let Some(pos) = pointer else { return };
    let x = (((pos.x - r.min.x) / r.width()) as f64 * steps).clamp(0.0, steps);
    let v = ((r.max.y - pos.y) / r.height()).clamp(0.0, 1.0);
    let near = pts.iter().position(|p| p.distance(pos) < 8.0);
    if resp.hovered() {
        painter.text(resp.rect.right_top() + vec2(-6.0, 4.0), Align2::RIGHT_TOP, format!("{:.2}", a.target.denorm(v)), FontId::monospace(11.0), theme::TEXT2);
    }
    if resp.hovered() && pressed {
        let k = match near {
            Some(k) => k,
            None => {
                let k = a.points.iter().position(|p| p.0 > x).unwrap_or(a.points.len());
                a.points.insert(k, (x, v));
                k
            }
        };
        app.playlist.point_drag = Some(k);
        app.playlist.point_sel = Some((i, k));
    } else if resp.hovered() && sec_pressed {
        if let Some(k) = near {
            a.points.remove(k);
            app.playlist.point_sel = None;
        }
    }
    match app.playlist.point_drag {
        Some(i) if down && i < a.points.len() => {
            // Keep points in order: a point can't pass its neighbours.
            let lo = if i > 0 { a.points[i - 1].0 } else { 0.0 };
            let hi = a.points.get(i + 1).map_or(steps, |p| p.0);
            a.points[i] = (x.clamp(lo, hi), v);
        }
        Some(_) => app.playlist.point_drag = None,
        None => {}
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    keyboard(app, ui);
    ui.horizontal(|ui| {
        ui.strong("Playlist");
        ui.label("Brush:");
        let cur = app.cur_pattern;
        let mut pick = None;
        egui::ComboBox::from_id_salt("pl_pat").selected_text(&app.project.patterns[cur].name).show_ui(ui, |ui| {
            for (i, p) in app.project.patterns.iter().enumerate() {
                if ui.selectable_label(i == cur, &p.name).clicked() {
                    pick = Some(i);
                }
            }
        });
        if let Some(i) = pick {
            app.set_pattern(i);
        }
        ui.label("Zoom");
        ui.add(egui::Slider::new(&mut app.playlist.px_bar, 12.0..=160.0).show_value(false));
        ui.label(format!("Start: bar {}", app.song_from + 1));
        if let Some((a, b)) = app.loop_bars {
            ui.label(egui::RichText::new(format!("Loop {}–{}", a + 1, b)).color(theme::YELLOW));
            if ui.small_button("×").on_hover_text("Clear the loop region").clicked() {
                app.loop_bars = None;
            }
        } else if ui.small_button("Loop").on_hover_text("Loop 4 bars from the start marker (or ⇧-drag the ruler). Recording with a loop records one take per pass").clicked() {
            app.loop_bars = Some((app.song_from, app.song_from + 4));
        }
        ui.weak("ⓘ Shortcuts").on_hover_text("Click: place the brush pattern\nDrag: move · drag the right edge: resize\n⇧-drag: box select · right-drag: delete\n⌘A ⌘C ⌘V ⌘D ⌫ · ←→ nudge\nClick the ruler: set the start marker\n⇧-drag the ruler: loop region (double-click clears)\nS: split selected clips at the mouse\nClick M in a track header: mute · right-click: rename\nDrop a WAV: add an audio clip");
    });

    egui::Panel::bottom("clip_editor").resizable(true).min_size(150.0).show(ui, |ui| clip_editor(app, ui));

    let px = app.playlist.px_bar;
    let bl = app.project.bar(); // steps per bar
    let song_bars = (app.project.song_len() / bl) as u32;
    let bars = (song_bars + 16).max(64);
    let content = vec2(HEAD + bars as f32 * px, RULER + PLAYLIST_ROWS as f32 * ROW_H);
    let playhead = (app.playing && app.song_mode).then(|| app.shared.pos() / bl);
    let sources: Vec<String> = app.project.playlist.iter().filter_map(|c| c.audio.as_ref().map(|a| a.source.clone())).collect();
    let peaks: HashMap<String, (Arc<Vec<f32>>, f32)> = sources.into_iter().map(|s| (s.clone(), app.peaks(&s))).collect();
    app.playlist.hover = None;

    egui::ScrollArea::both().id_salt("pl").auto_shrink(false).show_viewport(ui, |ui, viewport| {
        let (resp, painter) = ui.allocate_painter(content, Sense::click_and_drag());
        let o = resp.rect.min;
        let visible = Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
        let x_of = |bar: f64| o.x + HEAD + bar as f32 * px;
        let y_of = |row: u32| o.y + RULER + row as f32 * ROW_H;
        let clip_rect = |c: &Clip| Rect::from_min_size(pos2(x_of(c.start as f64), y_of(c.row) + 2.0), vec2(c.len as f32 * px, ROW_H - 4.0));

        for row in 0..PLAYLIST_ROWS {
            let fill = if row % 2 == 0 { Color32::from_rgb(27, 27, 30) } else { theme::CANVAS_ALT };
            painter.rect_filled(Rect::from_min_size(pos2(visible.min.x, y_of(row)), vec2(visible.width(), ROW_H)), 0.0, fill);
        }
        for bar in 0..=bars {
            let x = x_of(bar as f64);
            if x < visible.min.x - 1.0 || x > visible.max.x + 1.0 {
                continue;
            }
            let c = if bar % 4 == 0 { theme::GRID_STRONG } else { theme::GRID };
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.0, c));
        }
        if song_bars > 0 {
            let x = x_of(song_bars as f64);
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.0, theme::RED.gamma_multiply(0.7)));
        }

        // Clips: pattern note preview, automation curve, or audio waveform.
        for (ci, c) in app.project.playlist.iter().enumerate() {
            let r = clip_rect(c);
            if !r.intersects(visible) {
                continue;
            }
            let selected = app.playlist.sel.contains(&ci);
            let body = Rect::from_min_max(r.min + vec2(0.0, 14.0), r.max - vec2(0.0, 3.0));
            let cp = painter.with_clip_rect(r.intersect(visible));
            let (color, title) = if let Some(a) = &c.auto {
                let steps = c.len as f64 * bl;
                let mut prev: Option<Pos2> = None;
                let n = (r.width() / 3.0).max(2.0) as usize;
                for k in 0..=n {
                    let x = k as f64 / n as f64 * steps;
                    let p = pos2(r.min.x + (x / steps) as f32 * r.width(), body.max.y - a.value_at(x) * body.height());
                    if let Some(q) = prev {
                        cp.line_segment([q, p], Stroke::new(1.5, AUTO_COLOR));
                    }
                    prev = Some(p);
                }
                (AUTO_COLOR, a.target.name(&app.project))
            } else if let Some(a) = &c.audio {
                if let Some((pk, rate)) = peaks.get(&a.source) {
                    let p = &app.project;
                    let mid = body.center().y;
                    let x0 = r.min.x.max(visible.min.x);
                    let x1 = r.max.x.min(visible.max.x);
                    let (cs, step_px) = (c.start as f64 * bl, bl / px as f64);
                    // Seconds into the audio at x0; then each pixel adds its steps at the tempo there.
                    let mut secs = c.offset as f64 * bl * 15.0 / p.bpm_at(cs) as f64 + p.secs_between(cs, cs + (x0 - r.min.x) as f64 * step_px);
                    let (anchors, speed) = (a.anchors(p.bpm), a.speed(p.bpm));
                    let mut x = x0;
                    while x < x1 {
                        let idx = (warp_at(&anchors, speed, secs) * *rate as f64 / 256.0) as usize;
                        if let Some(&v) = pk.get(idx) {
                            let h = (v * a.gain).min(1.0) * body.height() / 2.0;
                            cp.line_segment([pos2(x, mid - h), pos2(x, mid + h)], Stroke::new(1.0, AUDIO_COLOR));
                        }
                        secs += step_px * 15.0 / p.bpm_at(cs + (x - r.min.x) as f64 * step_px) as f64;
                        x += 1.0;
                    }
                }
                let name = std::path::Path::new(&a.source).file_stem().map_or("audio".into(), |n| n.to_string_lossy().to_string());
                if a.muted { (theme::TEXT3, format!("{name} (muted)")) } else { (AUDIO_COLOR, name) }
            } else if let Some(pat) = app.project.patterns.get(c.pattern) {
                let color = hue(c.pattern);
                let (lo, hi) = pat.notes.values().flatten().fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.key), hi.max(n.key)));
                // Drum patterns sit on one pitch, so give each channel its own lane instead.
                let lanes = pat.notes.len().max(1) as f32;
                let reps = ((c.len as f64 * bl) / pat.len.max(1) as f64).ceil() as usize;
                if pat.notes.values().map(Vec::len).sum::<usize>() * reps < 6000 {
                    for (lane, notes) in pat.notes.values().enumerate() {
                        for k in 0..reps {
                            for n in notes {
                                let s = k as f64 * pat.len as f64 + n.start - c.offset as f64 * bl;
                                if s < 0.0 {
                                    continue;
                                }
                                let x0 = r.min.x + (s / bl) as f32 * px;
                                let x1 = r.min.x + ((s + n.len) / bl) as f32 * px;
                                let t = if hi > lo { (n.key - lo) as f32 / (hi - lo) as f32 } else { 1.0 - (lane as f32 + 0.5) / lanes };
                                let y = body.max.y - 1.0 - t * (body.height() - 2.0);
                                cp.line_segment([pos2(x0, y), pos2(x1.max(x0 + 1.0), y)], Stroke::new(2.0, color));
                            }
                        }
                    }
                }
                (color, pat.name.clone())
            } else {
                continue;
            };
            // Region look: tinted body, solid title strip, crisp outline.
            let stroke = if selected { Stroke::new(1.5, Color32::WHITE) } else { Stroke::new(1.0, color.gamma_multiply(0.8)) };
            painter.rect_filled(r, 6.0, color.gamma_multiply(if selected { 0.34 } else { 0.2 }));
            let strip = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + 15.0));
            painter.rect_filled(strip, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, color.gamma_multiply(if selected { 0.85 } else { 0.6 }));
            cp.text(r.min + vec2(6.0, 1.5), Align2::LEFT_TOP, title, FontId::proportional(11.0), Color32::WHITE);
            painter.rect_stroke(r, 6.0, stroke, StrokeKind::Inside);
        }

        // Sticky track headers: name and a mute button; right-click to rename.
        let hx = visible.min.x;
        let ry = visible.min.y;
        painter.rect_filled(Rect::from_min_size(pos2(hx, ry), vec2(HEAD, RULER)), 0.0, theme::PANEL);
        for row in 0..PLAYLIST_ROWS {
            let rect = Rect::from_min_size(pos2(hx, y_of(row)), vec2(HEAD, ROW_H));
            if !rect.intersects(visible) {
                continue;
            }
            let muted = app.project.rows.get(row as usize).is_some_and(|r| r.mute);
            painter.rect_filled(rect, 0.0, theme::PANEL);
            painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, theme::SEPARATOR));
            let name = app.project.rows.get(row as usize).map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Track {}", row + 1));
            painter.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(12.0), if muted { theme::TEXT3 } else { theme::TEXT });
            let m = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(20.0, 18.0));
            painter.rect_filled(m, 4.0, if muted { theme::ORANGE } else { theme::RAISED });
            painter.text(m.center(), Align2::CENTER_CENTER, "M", FontId::proportional(10.5), if muted { Color32::BLACK } else { theme::TEXT2 });
            let hr = ui.interact(rect, ui.scope_id().with(("row_head", row)), Sense::click());
            if hr.clicked() && hr.interact_pointer_pos().is_some_and(|p| m.contains(p)) {
                if let Some(r) = app.project.rows.get_mut(row as usize) {
                    r.mute ^= true;
                }
            }
            hr.context_menu(|ui| {
                if let Some(r) = app.project.rows.get_mut(row as usize) {
                    ui.label("Track name");
                    ui.text_edit_singleline(&mut r.name);
                }
            });
        }
        painter.line_segment([pos2(hx + HEAD, visible.min.y), pos2(hx + HEAD, visible.max.y)], Stroke::new(1.0, theme::SEPARATOR));

        // Sticky ruler.
        painter.rect_filled(Rect::from_min_max(pos2(hx + HEAD, ry), pos2(visible.max.x, ry + RULER)), 0.0, theme::PANEL);
        for bar in 0..bars {
            let x = x_of(bar as f64);
            if x + 3.0 >= hx + HEAD && x <= visible.max.x && (px >= 24.0 || bar % 4 == 0) {
                painter.text(pos2(x + 3.0, ry + RULER / 2.0), Align2::LEFT_CENTER, (bar + 1).to_string(), FontId::proportional(11.0), theme::TEXT2);
            }
        }
        if let Some((a, b)) = app.loop_bars {
            let (xa, xb) = (x_of(a as f64), x_of(b as f64));
            painter.rect_filled(Rect::from_min_max(pos2(xa, ry), pos2(xb, ry + RULER)), 0.0, theme::YELLOW.gamma_multiply(0.35));
            painter.rect_filled(Rect::from_min_max(pos2(xa, ry + RULER), pos2(xb, visible.max.y)), 0.0, theme::YELLOW.gamma_multiply(0.04));
        }
        for row in 0..PLAYLIST_ROWS {
            if app.project.rows.get(row as usize).is_some_and(|r| r.mute) {
                painter.rect_filled(Rect::from_min_size(pos2(visible.min.x, y_of(row)), vec2(visible.width(), ROW_H)), 0.0, Color32::from_black_alpha(120));
            }
        }
        let sx = x_of(app.song_from as f64);
        painter.add(egui::Shape::convex_polygon(vec![pos2(sx, ry + RULER), pos2(sx - 6.0, ry + 4.0), pos2(sx + 6.0, ry + 4.0)], theme::GREEN, Stroke::NONE));
        if let Some(b) = playhead {
            let x = x_of(b);
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.5, Color32::WHITE));
        }

        // Interaction.
        let (pointer, pressed, down, sec_pressed, sec_down, shift) = ui.input(|i| {
            (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed(), i.pointer.secondary_down(), i.modifiers.shift)
        });
        let Some(pos) = pointer else { return };
        let bar = ((pos.x - o.x - HEAD) / px).floor() as i64;
        let row = ((pos.y - o.y - RULER) / ROW_H).floor() as i64;
        let in_ruler = pos.y < ry + RULER;
        let in_rows = (0..PLAYLIST_ROWS as i64).contains(&row);
        if resp.hovered() && in_rows && bar >= 0 {
            app.playlist.hover = Some((row as u32, bar as u32));
        }
        let hit = |c: &Clip| row == c.row as i64 && bar >= c.start as i64 && bar < (c.start + c.len) as i64;

        if resp.double_clicked() && in_ruler {
            app.loop_bars = None;
        } else if resp.hovered() && pressed && in_ruler && shift {
            app.playlist.drag = Some(Drag::Loop { from: bar.max(0) });
        } else if resp.hovered() && pressed && in_ruler {
            app.song_from = bar.max(0) as u32;
        } else if resp.hovered() && pressed && in_rows {
            let st = &mut app.playlist;
            let list = &mut app.project.playlist;
            match list.iter().rposition(hit) {
                Some(i) => {
                    if shift && st.sel.contains(&i) {
                        st.sel.retain(|&j| j != i);
                    } else if shift {
                        st.sel.push(i);
                    } else if !st.sel.contains(&i) {
                        st.sel = vec![i];
                    }
                    let c = list[i].clone();
                    st.drag = if !st.sel.contains(&i) {
                        None
                    } else if pos.x > x_of((c.start + c.len) as f64) - 8.0 {
                        Some(Drag::Resize { idx: i })
                    } else {
                        Some(Drag::Move { anchor: i, grab: bar - c.start as i64, origin: st.sel.iter().map(|&j| (j, list[j].clone())).collect() })
                    };
                    if c.is_pattern() {
                        app.set_pattern(c.pattern);
                    }
                }
                None if shift => st.drag = Some(Drag::Box { from: pos }),
                None => {
                    let len = app.project.patterns[app.cur_pattern].bars(bl);
                    let c = Clip::pattern(app.cur_pattern, row as u32, bar.max(0) as u32, len);
                    list.push(c.clone());
                    let i = list.len() - 1;
                    st.sel = vec![i];
                    st.drag = Some(Drag::Move { anchor: i, grab: 0, origin: vec![(i, c)] });
                }
            }
        } else if resp.hovered() && sec_pressed {
            app.playlist.sel.clear();
            app.playlist.drag = Some(Drag::Erase);
        }

        let st = &mut app.playlist;
        let list = &mut app.project.playlist;
        match &st.drag {
            Some(Drag::Move { anchor, grab, origin }) if down => {
                let Some(a) = origin.iter().find(|(i, _)| i == anchor).map(|o| o.1.clone()) else { return };
                let min_start = origin.iter().map(|o| o.1.start as i64).min().unwrap_or(0);
                let (lo, hi) = origin.iter().fold((i64::MAX, 0i64), |(lo, hi), o| (lo.min(o.1.row as i64), hi.max(o.1.row as i64)));
                let dbar = (bar - grab - a.start as i64).max(-min_start);
                let drow = (row - a.row as i64).clamp(-lo, PLAYLIST_ROWS as i64 - 1 - hi);
                for (i, c) in origin {
                    if let Some(m) = list.get_mut(*i) {
                        m.start = (c.start as i64 + dbar) as u32;
                        m.row = (c.row as i64 + drow) as u32;
                    }
                }
            }
            Some(Drag::Resize { idx }) if down => {
                if let Some(c) = list.get_mut(*idx) {
                    c.len = (bar + 1 - c.start as i64).max(1) as u32;
                }
            }
            Some(Drag::Box { from }) if down => {
                painter.rect(Rect::from_two_pos(*from, pos), 0.0, Color32::from_white_alpha(20), Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
            }
            Some(Drag::Erase) if sec_down => list.retain(|c| !hit(c)),
            Some(Drag::Loop { from }) if down => {
                let (a, b) = (*from.min(&bar.max(0)), *from.max(&bar.max(0)) + 1);
                app.loop_bars = Some((a as u32, b as u32));
            }
            Some(Drag::Box { from }) => {
                let r = Rect::from_two_pos(*from, pos);
                st.sel = (0..list.len()).filter(|&i| clip_rect(&list[i]).intersects(r)).collect();
                st.drag = None;
            }
            Some(_) => st.drag = None,
            None => {}
        }
    });
}
