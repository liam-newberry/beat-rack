use super::{edit_keys, hue, theme};
use crate::app::App;
use crate::project::{
    AudioClip, Clip, MAX_PITCH, MIXER_TRACKS, PLAYLIST_ROWS, Project, Stretch, TIME_SIGS, Tempo,
    bar_steps, beat_steps, warp_at,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use std::collections::HashMap;
use std::sync::Arc;

const ROW_H: f32 = 46.0;
const HEAD: f32 = 112.0; // track name column
const RULER: f32 = 20.0;
const AUTO_COLOR: Color32 = theme::MINT;
const AUDIO_COLOR: Color32 = theme::TEAL;
const MAX_GAIN: f32 = 8.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Snap {
    Bar,
    Beat,
    Step,
}

/// `pos` (in bars) rounded down to the snap grid, and the grid's spacing there (in bars).
fn snapped(p: &Project, pos: f64, snap: Snap) -> (f64, f64) {
    let bar = pos.max(0.0).floor();
    let sig = p.sig_at(bar as u32);
    let steps = bar_steps(sig);
    let unit = match snap {
        Snap::Bar => steps,
        Snap::Beat => beat_steps(sig),
        Snap::Step => 1.0,
    };
    // The nudge keeps a position already on the grid from rounding down past it.
    let k = ((pos.max(0.0) - bar) * steps / unit + 1e-6).floor();
    (bar + k * unit / steps, unit / steps)
}

enum Drag {
    Move {
        anchor: usize,
        grab: f64,
        origin: Vec<(usize, Clip)>,
    },
    Resize {
        idx: usize,
    },
    Box {
        from: Pos2,
    },
    Erase,
    Loop {
        from: u32,
    },
}

pub struct PlaylistState {
    /// Cursor tool: clicking the grid sets the start marker instead of placing the brush pattern.
    pub cursor: bool,
    pub px_bar: f32,
    pub sel: Vec<usize>,
    /// (row, snapped bar position) under the mouse, for dropping files and pasting.
    pub hover: Option<(u32, f64)>,
    snap: Snap,
    /// The bar whose ruler menu is open.
    menu_bar: u32,
    drag: Option<Drag>,
    point_drag: Option<usize>,
    curve_drag: Option<(usize, f32, f32)>, // (segment, y where pressed, its bend then)
    /// Envelope point last clicked, whose exact value the editor shows.
    point_sel: Option<(usize, usize)>, // (clip, point)
    warp_drag: Option<(usize, f32)>,       // (marker, x where it was pressed)
}

impl Default for PlaylistState {
    fn default() -> Self {
        PlaylistState {
            cursor: false,
            px_bar: 48.0,
            sel: vec![],
            hover: None,
            snap: Snap::Bar,
            menu_bar: 0,
            drag: None,
            point_drag: None,
            curve_drag: None,
            point_sel: None,
            warp_drag: None,
        }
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
    // Undo may have taken away a pattern a copied clip plays.
    let patterns = app.project.patterns.len();
    app.clip_clip
        .retain(|c| !c.is_pattern() || c.pattern < patterns);
    if k.paste && !app.clip_clip.is_empty() {
        let min = app
            .clip_clip
            .iter()
            .map(|c| c.start)
            .fold(f64::INFINITY, f64::min);
        let at = st.hover.map_or(min, |h| h.1);
        let first = list.len();
        list.extend(app.clip_clip.iter().map(|c| Clip {
            start: c.start - min + at,
            ..c.clone()
        }));
        st.sel = (first..list.len()).collect();
    }
    if k.duplicate && !st.sel.is_empty() {
        let min = st
            .sel
            .iter()
            .map(|&i| list[i].start)
            .fold(f64::INFINITY, f64::min);
        let max = st
            .sel
            .iter()
            .map(|&i| list[i].start + list[i].len)
            .fold(0.0, f64::max);
        let first = list.len();
        let copies: Vec<Clip> = st
            .sel
            .iter()
            .map(|&i| Clip {
                start: list[i].start + (max - min),
                ..list[i].clone()
            })
            .collect();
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
    // S splits the selected clips at the grid line under the mouse; the right half keeps its place
    // in the pattern/audio via `offset`.
    let split = !app.typing_keys
        && !ui.ctx().egui_wants_keyboard_input()
        && ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::S));
    if let (true, Some((_, at))) = (split, st.hover) {
        let mut added = vec![];
        for &i in &st.sel {
            let c = &mut list[i];
            if at > c.start + 1e-9 && at < c.start + c.len - 1e-9 {
                let cut = at - c.start;
                let right = Clip {
                    start: at,
                    len: c.len - cut,
                    offset: c.offset + cut,
                    ..c.clone()
                };
                c.len = cut;
                added.push(right);
            }
        }
        let first = list.len();
        list.extend(added);
        st.sel.extend(first..list.len());
    }
    let d: f64 = if k.right {
        1.0
    } else if k.left {
        -1.0
    } else {
        0.0
    };
    if d != 0.0 && !st.sel.is_empty() {
        let first = st
            .sel
            .iter()
            .map(|&i| app.project.playlist[i].start)
            .fold(f64::INFINITY, f64::min);
        let step = d * snapped(&app.project, first, st.snap).1;
        if first + step >= -1e-9 {
            for &i in &st.sel {
                let c = &mut app.project.playlist[i];
                c.start = (c.start + step).max(0.0);
            }
        }
    }
}

/// The audio clip's waveform on the song's grid: click to pin a moment of the audio, then drag the
/// marker to move that moment onto a beat. `from` and `steps` are the clip's span in steps after the
/// audio's start.
fn warp_editor(
    ui: &mut Ui,
    a: &mut AudioClip,
    drag: &mut Option<(usize, f32)>,
    (pk, rate): (Arc<Vec<f32>>, f32),
    tempo: &Tempo,
    (from, steps): (f64, f64),
    lines: &[(f64, bool)],
) {
    ui.weak(
        "Warp: click the waveform to pin a moment · drag the marker onto a beat (⌘ = no snap) \
         · right-click to delete",
    );
    let (resp, painter) = ui.allocate_painter(
        vec2(ui.available_width(), ui.available_height().max(60.0)),
        Sense::click_and_drag(),
    );
    let r = resp.rect.shrink(6.0);
    painter.rect_filled(resp.rect, 8.0, theme::canvas());
    let x_of = |step: f64| r.min.x + ((step - from) / steps) as f32 * r.width();
    let step_of = |x: f32| from + ((x - r.min.x) / r.width()) as f64 * steps;
    for &(s, strong) in lines {
        let c = if strong {
            theme::GRID_STRONG
        } else {
            theme::GRID
        };
        painter.line_segment(
            [pos2(x_of(s), r.min.y), pos2(x_of(s), r.max.y)],
            Stroke::new(1.0, c),
        );
    }
    let (anchors, speed) = (a.anchors(tempo), a.speed(tempo.bpm));
    let src_at = |step: f64| warp_at(&anchors, speed, tempo.secs(step));
    let peak = |step: f64| (src_at(step) * rate as f64 / 256.0) as usize;
    let mut x = r.min.x;
    while x < r.max.x {
        let (i0, i1) = (peak(step_of(x)), peak(step_of(x + 1.0)));
        let v = pk
            .iter()
            .take(i1.max(i0) + 1)
            .skip(i0)
            .fold(0.0f32, |m, &v| m.max(v));
        let h = (v * a.gain).min(1.0) * r.height() / 2.0;
        painter.line_segment(
            [pos2(x, r.center().y - h), pos2(x, r.center().y + h)],
            Stroke::new(1.0, AUDIO_COLOR),
        );
        x += 1.0;
    }
    let color = if a.stretch == Stretch::KeepPitch {
        theme::ORANGE
    } else {
        theme::TEXT3
    };
    for x in a
        .warp
        .iter()
        .map(|m| x_of(m.1))
        .filter(|x| (r.min.x - 0.5..=r.max.x + 0.5).contains(x))
    {
        painter.line_segment(
            [pos2(x, r.min.y), pos2(x, r.max.y)],
            Stroke::new(1.5, color),
        );
        painter.circle_filled(pos2(x, r.min.y + 3.0), 4.0, color);
    }

    let (pointer, pressed, down, sec_pressed, free) = ui.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.secondary_pressed(),
            i.modifiers.command,
        )
    });
    let Some(pos) = pointer else { return };
    let dist = |k: usize| (x_of(a.warp[k].1) - pos.x).abs();
    let near = (0..a.warp.len())
        .filter(|&k| dist(k) < 6.0)
        .min_by(|&i, &j| dist(i).total_cmp(&dist(j)));
    if resp.hovered() && pressed {
        let k = match near {
            Some(k) => {
                a.stretch = Stretch::KeepPitch;
                Some(k)
            }
            None => {
                let step = step_of(pos.x);
                let on_audio = src_at(step) < pk.len() as f64 * 256.0 / rate as f64;
                if on_audio {
                    a.add_warp(step, tempo)
                } else {
                    None
                }
            }
        };
        *drag = k.map(|k| (k, pos.x));
    } else if resp.hovered()
        && sec_pressed
        && let Some(k) = near
    {
        a.warp.remove(k);
        *drag = None;
    }
    match *drag {
        // A click alone mustn't nudge the marker onto the grid; once it has moved, follow exactly.
        Some((k, at)) if down && k < a.warp.len() => {
            if (pos.x - at).abs() > 3.0 {
                let step = step_of(pos.x);
                a.move_warp(k, if free { step } else { step.round() }, tempo);
                *drag = Some((k, f32::NEG_INFINITY));
            }
        }
        _ => *drag = None,
    }
}

/// Beat lines inside a clip, as (steps after its content's start, whether a bar starts there).
fn clip_lines(p: &Project, c: &Clip) -> Vec<(f64, bool)> {
    let (origin, mut out) = (p.origin(c), vec![]);
    let (first, last) = (c.start.floor() as u32, (c.start + c.len).ceil() as u32);
    for bar in first..=last {
        let sig = p.sig_at(bar);
        for k in 0..sig.0 {
            let step = p.at(bar as f64) + k as f64 * beat_steps(sig);
            let (s, e) = p.span(c);
            if (s - 1e-6..=e + 1e-6).contains(&step) {
                out.push((step - origin, k == 0));
            }
        }
    }
    out
}

/// What the audio clip settings ask for once drawn.
#[derive(Default)]
struct AudioAsk {
    fit: bool,
    /// Put warp markers on the hits; true also quantizes them.
    hits: Option<bool>,
    pick: bool,
}

/// An audio clip's gain, fades, routing, takes, pitch and tempo-following. `peaks` is its
/// waveform, for Normalize.
fn audio_settings(
    ui: &mut Ui,
    a: &mut AudioClip,
    tracks: &[String],
    peaks: Option<&[f32]>,
) -> AudioAsk {
    let mut ask = AudioAsk::default();
    ui.horizontal(|ui| {
        ui.strong("Audio clip");
        let file = std::path::Path::new(&a.source).file_name();
        let file = file.map_or("?".into(), |n| n.to_string_lossy().to_string());
        ui.label(file).on_hover_text(&a.source);
        ui.label("Gain");
        let gain = egui::Slider::new(&mut a.gain, 0.0..=MAX_GAIN).logarithmic(true);
        ui.add(gain.smallest_positive(0.01));
        ui.label("Fade in");
        let fade_in = egui::DragValue::new(&mut a.fade_in)
            .range(0.0..=10.0)
            .speed(0.01);
        ui.add(fade_in.suffix(" s"));
        ui.label("Fade out");
        let fade_out = egui::DragValue::new(&mut a.fade_out)
            .range(0.0..=10.0)
            .speed(0.01);
        ui.add(fade_out.suffix(" s"));
        ui.label("Mixer");
        egui::ComboBox::from_id_salt("aud_track")
            .selected_text(&tracks[a.track.min(MIXER_TRACKS - 1)])
            .show_ui(ui, |ui| {
                for (t, name) in tracks.iter().enumerate() {
                    ui.selectable_value(&mut a.track, t, name);
                }
            });
        ui.checkbox(&mut a.muted, "Mute");
        ui.checkbox(&mut a.reverse, "Reverse");
        let normalize = "Set the gain so the loudest peak just reaches full scale";
        if ui.button("Normalize").on_hover_text(normalize).clicked()
            && let Some(pk) = peaks
        {
            let peak = pk.iter().copied().fold(0.0f32, f32::max);
            if peak > 1e-4 {
                a.gain = (0.98 / peak).min(MAX_GAIN);
            }
        }
        let use_take = "Play this take here and mute the other takes recorded over the same \
                        bars. Split takes to comp them section by section.";
        ask.pick = a.take != 0
            && ui
                .selectable_label(!a.muted, "Use this take")
                .on_hover_text(use_take)
                .clicked();
    });
    ui.horizontal(|ui| {
        ui.label("Pitch");
        let pitch = egui::DragValue::new(&mut a.pitch).range(-MAX_PITCH..=MAX_PITCH);
        ui.add(pitch.speed(0.05).max_decimals(2).suffix(" st"))
            .on_hover_text("Semitones (decimals are cents). The timing stays the same");
        ui.separator();
        ui.label("Tempo");
        for (mode, label, hint) in [
            (Stretch::Off, "Off", "Play at the speed it was recorded"),
            (
                Stretch::Tape,
                "Tape",
                "Follow the project tempo; pitch moves with speed",
            ),
            (
                Stretch::KeepPitch,
                "Stretch",
                "Follow the project tempo and keep the pitch",
            ),
        ] {
            ui.selectable_value(&mut a.stretch, mode, label)
                .on_hover_text(hint);
        }
        let formants = "Pitch-shift without moving the voice's character. \
                        Not used by Tape clips under tempo changes";
        ui.add_enabled(
            a.pitch != 0.0,
            egui::Checkbox::new(&mut a.formant, "Keep formants"),
        )
        .on_hover_text(formants);
        ui.label("Recorded at");
        let bpm = egui::DragValue::new(&mut a.source_bpm)
            .range(0.0..=300.0)
            .speed(0.1);
        ui.add(bpm.suffix(" BPM"))
            .on_hover_text("0 = unknown. Read from the file name when it says e.g. \"92bpm\".");
        if a.stretch != Stretch::Off && a.source_bpm <= 0.0 && a.warp.is_empty() {
            ui.colored_label(theme::ORANGE, "Set the tempo it was recorded at");
        }
        let fit = "Resize the clip to the audio's length at this tempo";
        ask.fit = ui.button("Fit length").on_hover_text(fit).clicked();
        for (label, quantize, hint) in [
            (
                "Mark hits",
                false,
                "Put a warp marker on every hit, without moving anything",
            ),
            (
                "Quantize hits",
                true,
                "Put a marker on every hit and move it to the nearest 1/16",
            ),
        ] {
            if ui.button(label).on_hover_text(hint).clicked() {
                ask.hits = Some(quantize);
            }
        }
        if !a.warp.is_empty()
            && ui
                .button("Clear warp")
                .on_hover_text("Remove every warp marker")
                .clicked()
        {
            a.warp.clear();
        }
    });
    ask
}

/// Envelope editor for the selected automation clip, or settings for an audio clip.
fn clip_editor(app: &mut App, ui: &mut Ui) {
    let [i] = app.playlist.sel[..] else {
        ui.weak(
            "Select one automation or audio clip to edit it here. Right-click any knob or fader \
             (mixer, rack, channel panel) → Create automation clip.",
        );
        return;
    };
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
    let name = app.project.playlist[i]
        .auto
        .as_ref()
        .map(|a| a.target.name(&app.project));
    let c = app.project.playlist[i].clone();
    let tempo = app.project.clip_tempo(&c);
    let (cs, ce) = app.project.span(&c);
    let lines = clip_lines(&app.project, &c);
    let from = cs - app.project.origin(&c);
    let source = app.project.playlist[i].audio.as_ref().map(|a| a.content());
    let wave = source.map(|s| app.peaks(&s));
    let clip = &mut app.project.playlist[i];
    let steps = ce - cs;

    if let Some(a) = &mut clip.audio {
        let peaks = wave.as_ref().map(|(pk, _)| pk.as_slice());
        let ask = audio_settings(ui, a, &tracks, peaks);
        if let Some(wave) = wave {
            warp_editor(
                ui,
                a,
                &mut app.playlist.warp_drag,
                wave,
                &tempo,
                (from, steps),
                &lines,
            );
        }
        if ask.fit {
            let src = a.play_source(&tempo);
            let s = app.sample(&src);
            let end = app
                .project
                .step_after(app.project.origin(&c), s.data.len() as f64 / s.rate as f64);
            let end = app.project.bar_at(end);
            app.project.playlist[i].len = (end - c.start - 1e-6).ceil().max(1.0);
        }
        if ask.pick {
            app.project.pick_take(i);
        }
        if let Some(quantize) = ask.hits {
            let content = c.audio.as_ref().map(|a| a.content()).unwrap_or_default();
            let s = app.sample(&content);
            let found: Vec<f64> = crate::sounds::auto_slices(&s)
                .iter()
                .map(|&f| f as f64 / s.rate as f64)
                .collect();
            if let Some(a) = &mut app.project.playlist[i].audio {
                let n = a.mark_hits(&found, &tempo, from + steps, quantize);
                app.status = format!("Placed {n} warp markers on hits");
            }
        }
        return;
    }
    let Some(a) = &mut clip.auto else {
        ui.weak(
            "Pattern clip — double-click it in the Channel Rack's pattern list or press F7 to \
             edit its notes.",
        );
        return;
    };
    ui.horizontal(|ui| {
        ui.strong("Automation:");
        ui.label(name.unwrap_or_default());
        let sel = app.playlist.point_sel.filter(|s| s.0 == i);
        if let Some(p) = sel.and_then(|(_, k)| a.points.get_mut(k)) {
            let mut v = a.target.denorm(p.1);
            let exact = egui::DragValue::new(&mut v)
                .max_decimals(2)
                .prefix("Point: ");
            if ui
                .add(exact.update_while_editing(false))
                .on_hover_text("Type an exact value for the point you clicked")
                .changed()
            {
                p.1 = a.target.norm(v);
            }
        }
        ui.weak(
            "Click to add a point · drag to move · right-click to delete \
             · ⌥-drag a line to curve it",
        );
    });
    let (resp, painter) = ui.allocate_painter(
        vec2(ui.available_width(), ui.available_height().max(60.0)),
        Sense::click_and_drag(),
    );
    let r = resp.rect.shrink(6.0);
    painter.rect_filled(resp.rect, 8.0, theme::canvas());
    for &(s, _) in lines.iter().filter(|l| l.1) {
        let x = r.min.x + ((s - from) / steps) as f32 * r.width();
        painter.line_segment(
            [pos2(x, r.min.y), pos2(x, r.max.y)],
            Stroke::new(1.0, theme::GRID),
        );
    }
    let to_screen = |(x, v): (f64, f32)| {
        pos2(
            r.min.x + ((x - from) / steps) as f32 * r.width(),
            r.max.y - v * r.height(),
        )
    };
    let pts: Vec<Pos2> = a.points.iter().map(|&p| to_screen(p)).collect();
    if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
        // Held level before the first point and after the last, where the clip shows any.
        let stroke = Stroke::new(1.5, AUTO_COLOR);
        if first.x > r.min.x {
            painter.line_segment([pos2(r.min.x, first.y), first], stroke);
        }
        if last.x < r.max.x {
            painter.line_segment([last, pos2(r.max.x, last.y)], stroke);
        }
    }
    for (k, w) in a.points.windows(2).enumerate() {
        let n = if a.curve(k) == 0.0 { 1 } else { 24 };
        let at = |j: usize| {
            let x = w[0].0 + (w[1].0 - w[0].0) * j as f64 / n as f64;
            // The ends are the points themselves, so a jump between two points on one step still draws.
            to_screen((
                x,
                if j == 0 {
                    w[0].1
                } else if j == n {
                    w[1].1
                } else {
                    a.value_at(x)
                },
            ))
        };
        for j in 0..n {
            painter.line_segment([at(j), at(j + 1)], Stroke::new(1.5, AUTO_COLOR));
        }
    }
    for p in &pts {
        painter.circle_filled(*p, 4.0, AUTO_COLOR);
    }

    let (pointer, pressed, down, sec_pressed, alt) = ui.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.secondary_pressed(),
            i.modifiers.alt,
        )
    });
    let Some(pos) = pointer else { return };
    if let Some((seg, from_y, bend)) = app.playlist.curve_drag {
        if down && seg + 1 < a.points.len() {
            // Dragging up pushes the line up, whichever way the segment runs.
            let rising = if a.points[seg + 1].1 >= a.points[seg].1 {
                1.0
            } else {
                -1.0
            };
            a.set_curve(seg, bend + (pos.y - from_y) / r.height() * rising);
        } else {
            app.playlist.curve_drag = None;
        }
        return;
    }
    let x = from + (((pos.x - r.min.x) / r.width()) as f64 * steps).clamp(0.0, steps);
    let v = ((r.max.y - pos.y) / r.height()).clamp(0.0, 1.0);
    let near = pts.iter().position(|p| p.distance(pos) < 8.0);
    if resp.hovered() {
        painter.text(
            resp.rect.right_top() + vec2(-6.0, 4.0),
            Align2::RIGHT_TOP,
            format!("{:.2}", a.target.denorm(v)),
            FontId::monospace(11.0),
            theme::TEXT2,
        );
    }
    if resp.hovered() && pressed && alt {
        let next = a.points.partition_point(|p| p.0 <= x);
        if next > 0 && next < a.points.len() {
            app.playlist.curve_drag = Some((next - 1, pos.y, a.curve(next - 1)));
        }
    } else if resp.hovered() && pressed {
        let k = match near {
            Some(k) => k,
            None => {
                let k = a
                    .points
                    .iter()
                    .position(|p| p.0 > x)
                    .unwrap_or(a.points.len());
                a.insert(k, (x, v));
                k
            }
        };
        app.playlist.point_drag = Some(k);
        app.playlist.point_sel = Some((i, k));
    } else if resp.hovered()
        && sec_pressed
        && let Some(k) = near
    {
        a.remove(k);
        app.playlist.point_sel = None;
    }
    match app.playlist.point_drag {
        Some(i) if down && i < a.points.len() => {
            // Keep points in order: a point can't pass its neighbours.
            let lo = if i > 0 { a.points[i - 1].0 } else { 0.0 };
            let hi = a.points.get(i + 1).map_or(from + steps, |p| p.0).max(lo);
            a.points[i] = (x.clamp(lo, hi), v);
        }
        Some(_) => app.playlist.point_drag = None,
        None => {}
    }
}

/// Right-click on the ruler at `bar`: section markers and time-signature changes.
fn ruler_menu(ui: &mut Ui, p: &mut Project, bar: u32) {
    ui.label(format!("Bar {}", bar + 1));
    ui.separator();
    let here = |m: &(f64, String)| m.0 >= bar as f64 && m.0 < bar as f64 + 1.0;
    if let Some(k) = p.markers.iter().position(here) {
        ui.label("Section name");
        ui.add(egui::TextEdit::singleline(&mut p.markers[k].1).margin(egui::vec2(6.0, 4.0)));
        ui.add_space(4.0);
        if ui.button("Delete marker").clicked() {
            p.markers.remove(k);
            ui.close();
        }
    } else if ui.button("Add section marker").clicked() {
        let k = p.markers.partition_point(|m| m.0 < bar as f64);
        p.markers
            .insert(k, (bar as f64, format!("Section {}", p.markers.len() + 1)));
    }
    ui.separator();
    ui.menu_button("Time signature from here", |ui| {
        for t in TIME_SIGS {
            if ui
                .selectable_label(p.sig_at(bar) == t, format!("{}/{}", t.0, t.1))
                .clicked()
            {
                p.set_sig(bar, Some(t));
                ui.close();
            }
        }
    });
    if bar > 0
        && p.sigs.iter().any(|c| c.0 == bar)
        && ui.button("Remove this signature change").clicked()
    {
        p.set_sig(bar, None);
        ui.close();
    }
}

const TOOL_HINT: &str = "Brush: click places the brush pattern. \
                         Cursor: click anywhere to play the song from exactly that spot";

const SHORTCUTS: &str = "Click: place the brush pattern (Cursor tool: play from that spot)\n\
     Drag: move · drag the right edge: resize\n\
     ⇧-drag: box select · right-drag: delete\n\
     ⌘A ⌘C ⌘V ⌘D ⌫ · ←→ nudge\n\
     Click the ruler: set the start marker · right-click: section markers and time signature\n\
     ⇧-drag the ruler: loop region (double-click clears)\n\
     S: split selected clips at the mouse\n\
     Click M / S in a track header: mute / solo · right-click: rename\n\
     Drop a WAV: add an audio clip";

const LOOP_HINT: &str = "Loop 4 bars from the start marker (or ⇧-drag the ruler). \
                         Recording with a loop records one take per pass";

/// Brush pattern, zoom, clip actions, snap, start marker and loop region.
fn toolbar(app: &mut App, ui: &mut Ui) {
    ui.strong("Playlist");
    let tool = [(false, "Brush"), (true, "Cursor")];
    theme::segmented(ui, &mut app.playlist.cursor, &tool);
    ui.weak("ⓘ").on_hover_text(TOOL_HINT);
    ui.label("Brush:");
    let cur = app.cur_pattern;
    let mut pick = None;
    egui::ComboBox::from_id_salt("pl_pat")
        .selected_text(&app.project.patterns[cur].name)
        .show_ui(ui, |ui| {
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
    ui.add(egui::Slider::new(&mut app.playlist.px_bar, 12.0..=160.0).show_value(false))
        .on_hover_text("Zoom horizontally or hold Option and scroll over the grid");
    let clips = &app.project.playlist;
    let bounceable = app
        .playlist
        .sel
        .iter()
        .any(|&i| clips.get(i).is_some_and(|c| c.auto.is_none()));
    let bounce = "Render the selected clips to one audio clip in their place";
    if bounceable && ui.button("Bounce to audio").on_hover_text(bounce).clicked() {
        app.bounce_selection();
    }
    let crossfade = "Fade between two overlapping audio clips; press again to remove it";
    if let [a, b] = app.playlist.sel[..] {
        let label = if app.project.crossfaded(a, b) {
            "Remove crossfade"
        } else {
            "Crossfade"
        };
        if ui.button(label).on_hover_text(crossfade).clicked() {
            app.status = match app.project.crossfade(a, b) {
                Some(true) => "Crossfaded the two clips".into(),
                Some(false) => "Removed the crossfade".into(),
                None => "Crossfade needs two audio clips where one runs into the other".into(),
            };
        }
    }
    ui.label("Snap");
    for (snap, name) in [
        (Snap::Bar, "Bar"),
        (Snap::Beat, "Beat"),
        (Snap::Step, "1/16"),
    ] {
        ui.selectable_value(&mut app.playlist.snap, snap, name);
    }
    ui.label(format!("Start: bar {}", app.song_from + 1));
    if let Some((a, b)) = app.loop_bars {
        ui.label(egui::RichText::new(format!("Loop {}–{}", a + 1, b)).color(theme::YELLOW));
        if ui
            .small_button("×")
            .on_hover_text("Clear the loop region")
            .clicked()
        {
            app.loop_bars = None;
        }
    } else if ui.small_button("Loop").on_hover_text(LOOP_HINT).clicked() {
        app.loop_bars = Some((app.song_from, app.song_from + 4));
    }
    ui.weak("ⓘ Shortcuts").on_hover_text(SHORTCUTS);
}

pub fn show(app: &mut App, ui: &mut Ui) {
    keyboard(app, ui);
    ui.horizontal_wrapped(|ui| toolbar(app, ui));
    if app.project.playlist.is_empty() {
        ui.weak("Empty song. Click a row to place the brush pattern, or drop a sound file here.");
    }

    egui::Panel::bottom("clip_editor")
        .resizable(true)
        .min_size(150.0)
        .show(ui, |ui| clip_editor(app, ui));

    let px = super::editor_zoom(ui, "playlist", &mut app.playlist.px_bar, 12., 160.);
    let song_bars = app.project.bar_at(app.project.song_len()).ceil() as u32;
    let bars = song_bars.saturating_add(16).max(64);
    let content = vec2(
        HEAD + bars as f32 * px,
        RULER + PLAYLIST_ROWS as f32 * ROW_H,
    );
    // The white line follows playback, and stays where the song was paused.
    let head = if app.playing {
        Some(app.shared.pos())
    } else {
        app.paused_at
    };
    let playhead = head
        .filter(|_| app.song_mode)
        .map(|x| app.project.bar_at(x));
    let sources: std::collections::HashSet<String> = app
        .project
        .playlist
        .iter()
        .filter_map(|c| c.audio.as_ref().map(|a| a.content()))
        .collect();
    let peaks: HashMap<String, (Arc<Vec<f32>>, f32)> = sources
        .into_iter()
        .map(|s| (s.clone(), app.peaks(&s)))
        .collect();
    app.playlist.hover = None;

    egui::ScrollArea::both()
        .wheel_scroll_multiplier(egui::Vec2::splat(app.settings.scroll_speed.unwrap_or(1.)))
        .id_salt("pl")
        .auto_shrink(false)
        .show_viewport(ui, |ui, viewport| {
            let (resp, painter) = ui.allocate_painter(content, Sense::click_and_drag());
            let o = resp.rect.min;
            let visible =
                Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
            let x_of = |bar: f64| o.x + HEAD + bar as f32 * px;
            let y_of = |row: u32| o.y + RULER + row as f32 * ROW_H;
            let clip_rect = |c: &Clip| {
                Rect::from_min_size(
                    pos2(x_of(c.start), y_of(c.row) + 2.0),
                    vec2(c.len as f32 * px, ROW_H - 4.0),
                )
            };

            for row in 0..PLAYLIST_ROWS {
                let fill = if row % 2 == 0 {
                    Color32::from_rgb(27, 27, 30)
                } else {
                    theme::canvas_alt()
                };
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(visible.min.x, y_of(row)),
                        vec2(visible.width(), ROW_H),
                    ),
                    0.0,
                    fill,
                );
            }
            let first_bar = (viewport.min.x / px).floor() as u32;
            let last_bar = ((viewport.max.x / px).ceil() as u32).min(bars);
            for bar in first_bar..=last_bar {
                let x = x_of(bar as f64);
                if x < visible.min.x - 1.0 || x > visible.max.x + 1.0 {
                    continue;
                }
                let c = if bar % 4 == 0 {
                    theme::GRID_STRONG
                } else {
                    theme::GRID
                };
                painter.line_segment(
                    [pos2(x, visible.min.y), pos2(x, visible.max.y)],
                    Stroke::new(1.0, c),
                );
                // Beat lines once the grid is finer than bars and there is room for them.
                let beats = app.project.sig_at(bar).0;
                if app.playlist.snap != Snap::Bar && px / beats as f32 >= 10.0 {
                    for k in 1..beats {
                        let x = x_of(bar as f64 + k as f64 / beats as f64);
                        painter.line_segment(
                            [pos2(x, visible.min.y), pos2(x, visible.max.y)],
                            Stroke::new(0.5, theme::GRID.gamma_multiply(0.6)),
                        );
                    }
                }
            }
            if song_bars > 0 {
                let x = x_of(song_bars as f64);
                painter.line_segment(
                    [pos2(x, visible.min.y), pos2(x, visible.max.y)],
                    Stroke::new(1.0, theme::RED.gamma_multiply(0.7)),
                );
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
                let (cs, ce) = app.project.span(c);
                // Steps from the clip's content start to the clip itself.
                let skipped = cs - app.project.origin(c);
                let (color, title) = if let Some(a) = &c.auto {
                    let steps = ce - cs;
                    let mut prev: Option<Pos2> = None;
                    let shown = r.intersect(visible);
                    let n = (shown.width() / 3.).ceil().max(2.) as usize;
                    for k in 0..=n {
                        let pixel = shown.left() + shown.width() * (k as f32 / n as f32);
                        let x = ((pixel - r.left()) / r.width().max(f32::EPSILON)) as f64 * steps;
                        let p = pos2(pixel, body.max.y - a.value_at(x + skipped) * body.height());
                        if let Some(q) = prev {
                            cp.line_segment([q, p], Stroke::new(1.5, AUTO_COLOR));
                        }
                        prev = Some(p);
                    }
                    (AUTO_COLOR, a.target.name(&app.project))
                } else if let Some(a) = &c.audio {
                    if let Some((pk, rate)) = peaks.get(&a.content()) {
                        let p = &app.project;
                        let mid = body.center().y;
                        let x0 = r.min.x.max(visible.min.x);
                        let x1 = r.max.x.min(visible.max.x);
                        let step_of = |x: f32| p.at(c.start + ((x - r.min.x) / px) as f64);
                        // Seconds into the audio at x0; then each pixel adds its steps at the tempo there.
                        let mut at = step_of(x0);
                        let mut secs = p.secs_between(p.origin(c), at);
                        let tempo = p.clip_tempo(c);
                        let (anchors, speed) = (a.anchors(&tempo), a.speed(tempo.bpm));
                        let mut x = x0;
                        while x < x1 {
                            let idx =
                                (warp_at(&anchors, speed, secs) * *rate as f64 / 256.0) as usize;
                            if let Some(&v) = pk.get(idx) {
                                let h = (v * a.gain).min(1.0) * body.height() / 2.0;
                                cp.line_segment(
                                    [pos2(x, mid - h), pos2(x, mid + h)],
                                    Stroke::new(1.0, AUDIO_COLOR),
                                );
                            }
                            x += 1.0;
                            let next = step_of(x);
                            secs += (next - at) * 15.0 / p.bpm_at(at) as f64;
                            at = next;
                        }
                    }
                    let name = std::path::Path::new(&a.source)
                        .file_stem()
                        .map_or("audio".into(), |n| n.to_string_lossy().to_string());
                    if a.muted {
                        (theme::TEXT3, format!("{name} (muted)"))
                    } else {
                        (AUDIO_COLOR, name)
                    }
                } else if let Some(pat) = app.project.patterns.get(c.pattern) {
                    let color = hue(c.pattern);
                    let (lo, hi) = pat
                        .notes
                        .values()
                        .flatten()
                        .fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.key), hi.max(n.key)));
                    // Drum patterns sit on one pitch, so give each channel its own lane instead.
                    let lanes = pat.notes.len().max(1) as f32;
                    let reps = ((ce - cs + skipped) / pat.len.max(1) as f64).ceil() as usize;
                    if reps < 6000
                        && pat
                            .notes
                            .values()
                            .map(Vec::len)
                            .sum::<usize>()
                            .saturating_mul(reps)
                            < 6000
                    {
                        for (lane, notes) in pat.notes.values().enumerate() {
                            for k in 0..reps {
                                for n in notes {
                                    let s = k as f64 * pat.len as f64 + n.start - skipped;
                                    if s < 0.0 || s >= ce - cs {
                                        continue;
                                    }
                                    let x0 = x_of(app.project.bar_at(cs + s));
                                    let x1 = x_of(app.project.bar_at(cs + s + n.len));
                                    let t = if hi > lo {
                                        (n.key - lo) as f32 / (hi - lo) as f32
                                    } else {
                                        1.0 - (lane as f32 + 0.5) / lanes
                                    };
                                    let y = body.max.y - 1.0 - t * (body.height() - 2.0);
                                    cp.line_segment(
                                        [pos2(x0, y), pos2(x1.max(x0 + 1.0), y)],
                                        Stroke::new(2.0, color),
                                    );
                                }
                            }
                        }
                    }
                    (color, pat.name.clone())
                } else {
                    continue;
                };
                // Region look: tinted body, solid title strip, crisp outline.
                let stroke = if selected {
                    Stroke::new(1.5, Color32::WHITE)
                } else {
                    Stroke::new(1.0, color.gamma_multiply(0.8))
                };
                painter.rect_filled(
                    r,
                    6.0,
                    color.gamma_multiply(if selected { 0.34 } else { 0.2 }),
                );
                let strip = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + 15.0));
                painter.rect_filled(
                    strip,
                    CornerRadius {
                        nw: 6,
                        ne: 6,
                        sw: 0,
                        se: 0,
                    },
                    color.gamma_multiply(if selected { 0.85 } else { 0.6 }),
                );
                cp.text(
                    r.min + vec2(6.0, 1.5),
                    Align2::LEFT_TOP,
                    title,
                    FontId::proportional(11.0),
                    Color32::WHITE,
                );
                painter.rect_stroke(r, 6.0, stroke, StrokeKind::Inside);
            }

            // Sticky track headers: name and a mute button; right-click to rename.
            let hx = visible.min.x;
            let ry = visible.min.y;
            painter.rect_filled(
                Rect::from_min_size(pos2(hx, ry), vec2(HEAD, RULER)),
                0.0,
                theme::panel(),
            );
            for row in 0..PLAYLIST_ROWS {
                let rect = Rect::from_min_size(pos2(hx, y_of(row)), vec2(HEAD, ROW_H));
                if !rect.intersects(visible) {
                    continue;
                }
                let muted = app.project.row_silent(row);
                let (mute, solo) = app
                    .project
                    .rows
                    .get(row as usize)
                    .map_or((false, false), |r| (r.mute, r.solo));
                painter.rect_filled(rect, 0.0, theme::panel());
                if let Some(color) = app
                    .project
                    .rows
                    .get(row as usize)
                    .and_then(|r| theme::swatch(r.color))
                {
                    painter.rect_filled(
                        Rect::from_min_size(rect.min, vec2(4., ROW_H - 1.)),
                        1.,
                        color,
                    );
                }
                painter.line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(1.0, theme::SEPARATOR),
                );
                let name = app
                    .project
                    .rows
                    .get(row as usize)
                    .map(|r| r.name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| format!("Track {}", row + 1));
                painter
                    .with_clip_rect(Rect::from_min_max(
                        rect.min,
                        pos2(rect.max.x - 54., rect.max.y),
                    ))
                    .text(
                        rect.left_center() + vec2(10.0, 0.0),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(12.0),
                        if muted { theme::TEXT3 } else { theme::TEXT },
                    );
                let m =
                    Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(20.0, 18.0));
                let s = m.translate(vec2(-23.0, 0.0));
                for (rect, on, label, color) in
                    [(m, mute, "M", theme::ORANGE), (s, solo, "S", theme::YELLOW)]
                {
                    painter.rect_filled(rect, 4.0, if on { color } else { theme::raised() });
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(10.5),
                        if on { Color32::BLACK } else { theme::TEXT2 },
                    );
                }
                let hr = ui.interact(rect, ui.scope_id().with(("row_head", row)), Sense::click());
                if let (true, Some(p), Some(r)) = (
                    hr.clicked(),
                    hr.interact_pointer_pos(),
                    app.project.rows.get_mut(row as usize),
                ) {
                    r.mute ^= m.contains(p);
                    r.solo ^= s.contains(p);
                }
                hr.context_menu(|ui| {
                    if let Some(r) = app.project.rows.get_mut(row as usize) {
                        ui.label("Track name");
                        ui.text_edit_singleline(&mut r.name);
                        theme::color_picker(ui, &mut r.color);
                        if ui
                            .button(if r.frozen.is_empty() {
                                "Freeze track"
                            } else {
                                "Unfreeze track"
                            })
                            .on_hover_text(
                                "Render this track to audio or restore its original clips",
                            )
                            .clicked()
                        {
                            app.freeze_request = Some(row);
                            ui.close();
                        }
                    }
                });
            }
            painter.line_segment(
                [
                    pos2(hx + HEAD, visible.min.y),
                    pos2(hx + HEAD, visible.max.y),
                ],
                Stroke::new(1.0, theme::SEPARATOR),
            );

            // Sticky ruler.
            painter.rect_filled(
                Rect::from_min_max(pos2(hx + HEAD, ry), pos2(visible.max.x, ry + RULER)),
                0.0,
                theme::panel(),
            );
            for bar in first_bar..last_bar {
                let x = x_of(bar as f64);
                if x + 3.0 >= hx + HEAD && x <= visible.max.x && (px >= 24.0 || bar % 4 == 0) {
                    painter.text(
                        pos2(x + 3.0, ry + RULER / 2.0),
                        Align2::LEFT_CENTER,
                        (bar + 1).to_string(),
                        FontId::proportional(11.0),
                        theme::TEXT2,
                    );
                }
            }
            for &(bar, (n, d)) in &app.project.sigs {
                let x = x_of(bar as f64);
                painter.text(
                    pos2(x + 22.0, ry + RULER / 2.0),
                    Align2::LEFT_CENTER,
                    format!("{n}/{d}"),
                    FontId::proportional(10.0),
                    theme::ORANGE,
                );
            }
            for (bar, name) in &app.project.markers {
                let x = x_of(*bar);
                painter.line_segment(
                    [pos2(x, ry), pos2(x, visible.max.y)],
                    Stroke::new(1.0, theme::TEAL.gamma_multiply(0.7)),
                );
                let label = painter.layout_no_wrap(
                    name.clone(),
                    FontId::proportional(10.5),
                    Color32::BLACK,
                );
                let at = pos2(x, ry + RULER);
                painter.rect_filled(
                    Rect::from_min_size(at, label.size() + vec2(8.0, 2.0)),
                    3.0,
                    theme::TEAL,
                );
                painter.galley(at + vec2(4.0, 1.0), label, Color32::BLACK);
            }
            if let Some((a, b)) = app.loop_bars {
                let (xa, xb) = (x_of(a as f64), x_of(b as f64));
                painter.rect_filled(
                    Rect::from_min_max(pos2(xa, ry), pos2(xb, ry + RULER)),
                    0.0,
                    theme::YELLOW.gamma_multiply(0.35),
                );
                painter.rect_filled(
                    Rect::from_min_max(pos2(xa, ry + RULER), pos2(xb, visible.max.y)),
                    0.0,
                    theme::YELLOW.gamma_multiply(0.04),
                );
            }
            for row in 0..PLAYLIST_ROWS {
                if app.project.row_silent(row) {
                    painter.rect_filled(
                        Rect::from_min_size(
                            pos2(visible.min.x, y_of(row)),
                            vec2(visible.width(), ROW_H),
                        ),
                        0.0,
                        Color32::from_black_alpha(120),
                    );
                }
            }
            let sx = x_of(app.song_from as f64);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    pos2(sx, ry + RULER),
                    pos2(sx - 6.0, ry + 4.0),
                    pos2(sx + 6.0, ry + 4.0),
                ],
                theme::GREEN,
                Stroke::NONE,
            ));
            if let Some(b) = playhead {
                let x = x_of(b);
                painter.line_segment(
                    [pos2(x, visible.min.y), pos2(x, visible.max.y)],
                    Stroke::new(1.5, Color32::WHITE),
                );
            }

            // Interaction.
            let ruler = ui.interact(
                Rect::from_min_max(pos2(hx + HEAD, ry), pos2(visible.max.x, ry + RULER)),
                ui.scope_id().with("ruler"),
                Sense::click_and_drag(),
            );
            if ruler.secondary_clicked()
                && let Some(p) = ruler.interact_pointer_pos()
            {
                app.playlist.menu_bar = ((p.x - o.x - HEAD) / px).max(0.0) as u32;
            }
            ruler.context_menu(|ui| ruler_menu(ui, &mut app.project, app.playlist.menu_bar));
            let (pointer, pressed, down, sec_pressed, sec_down, shift) = ui.input(|i| {
                (
                    i.pointer.hover_pos(),
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.secondary_pressed(),
                    i.pointer.secondary_down(),
                    i.modifiers.shift,
                )
            });
            let Some(pos) = pointer else { return };
            let at = ((pos.x - o.x - HEAD) / px) as f64; // bar position under the mouse
            let bar = at.floor().max(0.0) as u32;
            let (cell, unit) = snapped(&app.project, at, app.playlist.snap);
            let row = ((pos.y - o.y - RULER) / ROW_H).floor() as i64;
            let in_ruler = pos.y < ry + RULER;
            // The sticky track header covers the grid's left edge; clicks there belong to its buttons.
            let in_rows = (0..PLAYLIST_ROWS as i64).contains(&row) && pos.x >= hx + HEAD;
            if resp.hovered() && in_rows && at >= 0.0 {
                app.playlist.hover = Some((row as u32, cell));
            }
            let hit = |c: &Clip| row == c.row as i64 && at >= c.start && at < c.start + c.len;
            let in_ruler = in_ruler && ruler.hovered();

            if ruler.double_clicked() {
                app.loop_bars = None;
            } else if pressed && in_ruler && shift {
                app.playlist.drag = Some(Drag::Loop { from: bar });
            } else if pressed && in_ruler {
                app.song_from = bar;
                app.paused_at = None;
            } else if pressed && app.playlist.cursor && resp.hovered() && in_rows {
                // Like clicking a video's timeline: jump there and play the song from that spot.
                app.song_from = bar;
                app.song_mode = true;
                app.play_at = Some(at);
                app.play();
            } else if resp.hovered() && pressed && in_rows {
                let opening_bar = app.project.bar();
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
                        } else if pos.x > x_of(c.start + c.len) - 8.0 {
                            Some(Drag::Resize { idx: i })
                        } else {
                            Some(Drag::Move {
                                anchor: i,
                                grab: cell - c.start,
                                origin: st.sel.iter().map(|&j| (j, list[j].clone())).collect(),
                            })
                        };
                        if c.is_pattern() {
                            app.set_pattern(c.pattern);
                        }
                    }
                    None if shift => st.drag = Some(Drag::Box { from: pos }),
                    None => {
                        let len = app.project.patterns[app.cur_pattern].bars(opening_bar);
                        let c = Clip::pattern(app.cur_pattern, row as u32, cell, len);
                        list.push(c.clone());
                        let i = list.len() - 1;
                        st.sel = vec![i];
                        st.drag = Some(Drag::Move {
                            anchor: i,
                            grab: 0.0,
                            origin: vec![(i, c)],
                        });
                    }
                }
            } else if resp.hovered() && sec_pressed && in_rows {
                app.playlist.sel.clear();
                app.playlist.drag = Some(Drag::Erase);
            }

            let st = &mut app.playlist;
            let list = &mut app.project.playlist;
            match &st.drag {
                Some(Drag::Move {
                    anchor,
                    grab,
                    origin,
                }) if down => {
                    let Some(a) = origin
                        .iter()
                        .find(|(i, _)| i == anchor)
                        .map(|o| o.1.clone())
                    else {
                        return;
                    };
                    let min_start = origin
                        .iter()
                        .map(|o| o.1.start)
                        .fold(f64::INFINITY, f64::min);
                    let (lo, hi) = origin.iter().fold((i64::MAX, 0i64), |(lo, hi), o| {
                        (lo.min(o.1.row as i64), hi.max(o.1.row as i64))
                    });
                    let dbar = (cell - grab - a.start).max(-min_start);
                    let drow = (row - a.row as i64).clamp(-lo, PLAYLIST_ROWS as i64 - 1 - hi);
                    for (i, c) in origin {
                        if let Some(m) = list.get_mut(*i) {
                            m.start = (c.start + dbar).max(0.0);
                            m.row = (c.row as i64 + drow) as u32;
                        }
                    }
                }
                Some(Drag::Resize { idx }) if down => {
                    if let Some(c) = list.get_mut(*idx) {
                        c.len = (cell + unit - c.start).max(unit);
                    }
                }
                Some(Drag::Box { from }) if down => {
                    painter.rect(
                        Rect::from_two_pos(*from, pos),
                        0.0,
                        Color32::from_white_alpha(20),
                        Stroke::new(1.0, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                }
                Some(Drag::Erase) if sec_down => list.retain(|c| !hit(c)),
                Some(Drag::Loop { from }) if down => {
                    app.loop_bars = Some(((*from).min(bar), (*from).max(bar) + 1));
                }
                Some(Drag::Box { from }) => {
                    let r = Rect::from_two_pos(*from, pos);
                    st.sel = (0..list.len())
                        .filter(|&i| clip_rect(&list[i]).intersects(r))
                        .collect();
                    st.drag = None;
                }
                Some(_) => st.drag = None,
                None => {}
            }
        });
}
