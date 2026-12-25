use super::{edit_keys, is_black, key_name, snap_floor, snap_round, theme};
use crate::app::App;
use crate::project::{ArpPattern, Note, arpeggiate, humanize, strum};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

const ROW: f32 = 14.0;
const KEYS_W: f32 = 52.0;
const RULER: f32 = 18.0;
const VEL_H: f32 = 70.0;

enum Drag {
    /// Moves every note in `origin` by the anchor note's offset.
    Move {
        anchor: usize,
        grab: f64,
        origin: Vec<(usize, Note)>,
    },
    Resize {
        anchor: usize,
        origin: Vec<(usize, Note)>,
    },
    Box {
        from: Pos2,
    },
    Erase,
    /// Sliding along the keyboard; holds the key last played.
    Keys(u8),
}

pub struct PianoState {
    /// The snap in steps: entry `snap_pick` of the menu in the song's time signature.
    pub snap: f64,
    snap_pick: usize,
    pub px_step: f32,
    last_len: f64,
    drag: Option<Drag>,
    scrolled: bool,
    sel: Vec<usize>,
    /// (channel id, pattern) the selection belongs to.
    sel_ctx: (u32, usize),
    hover_step: Option<f64>,
    ghosts: bool,
    scale_root: u8,
    scale: usize,
    chord: usize,
    slide_mode: bool,
    lane: Lane,
    strum_amt: f64,
    hum_time: f64,
    hum_vel: f32,
    groove_amount: f64,
    arp_rate: f64,
    arp_pattern: ArpPattern,
}

const SCALES: [(&str, &[u8]); 9] = [
    ("No scale", &[]),
    ("Major", &[0, 2, 4, 5, 7, 9, 11]),
    ("Minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Harmonic minor", &[0, 2, 3, 5, 7, 8, 11]),
    ("Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("Pentatonic minor", &[0, 3, 5, 7, 10]),
    ("Pentatonic major", &[0, 2, 4, 7, 9]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
];

const CHORDS: [(&str, &[u8]); 9] = [
    ("Single note", &[0]),
    ("Major", &[0, 4, 7]),
    ("Minor", &[0, 3, 7]),
    ("7th", &[0, 4, 7, 10]),
    ("Minor 7th", &[0, 3, 7, 10]),
    ("Major 7th", &[0, 4, 7, 11]),
    ("Sus 4", &[0, 5, 7]),
    ("Power", &[0, 7, 12]),
    ("Octave", &[0, 12]),
];

impl Default for PianoState {
    fn default() -> Self {
        PianoState {
            snap: 1.0,
            snap_pick: 4,
            px_step: 28.0,
            last_len: 1.0,
            drag: None,
            scrolled: false,
            sel: vec![],
            sel_ctx: (0, 0),
            hover_step: None,
            ghosts: true,
            scale_root: 0,
            scale: 0,
            chord: 0,
            slide_mode: false,
            lane: Lane::Velocity,
            strum_amt: 0.25,
            hum_time: 0.08,
            hum_vel: 0.15,
            groove_amount: 0.65,
            arp_rate: 1.0,
            arp_pattern: ArpPattern::Up,
        }
    }
}

/// The snap menu, for a song with `beat` and `bar` steps in a beat and a bar.
fn snaps(beat: f64, bar: f64) -> [(&'static str, f64); 9] {
    [
        ("Bar", bar),
        ("Beat", beat),
        ("1/4 triplet", 8.0 / 3.0),
        ("1/8 triplet", 4.0 / 3.0),
        ("1 step (1/16)", 1.0),
        ("1/16 triplet", 2.0 / 3.0),
        ("1/2 step", 0.5),
        ("1/4 step", 0.25),
        ("Off", 0.0),
    ]
}

/// What the lane under the grid edits, per note.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
    Velocity,
    Pan,
    Fine,
}

impl Lane {
    /// A note's value as a height 0..1 in the lane.
    fn get(self, n: &Note) -> f32 {
        match self {
            Lane::Velocity => n.vel,
            Lane::Pan => 0.5 + n.pan / 2.0,
            Lane::Fine => 0.5 + n.fine / 200.0,
        }
    }

    fn set(self, n: &mut Note, y: f32) {
        // The middle snaps so a note is easy to put back.
        let centered = |y: f32| {
            if (y - 0.5).abs() < 0.04 {
                0.0
            } else {
                y * 2.0 - 1.0
            }
        };
        match self {
            Lane::Velocity => n.vel = y.clamp(0.05, 1.0),
            Lane::Pan => n.pan = centered(y.clamp(0.0, 1.0)),
            Lane::Fine => n.fine = centered(y.clamp(0.0, 1.0)) * 100.0,
        }
    }
}

/// Strum, humanize and arpeggiate, applied to the selection (or every note when nothing is selected).
fn tools_menu(app: &mut App, ui: &mut Ui, cur: usize, ch_id: u32) {
    let st = &mut app.piano;
    let count = app.project.patterns[cur]
        .notes
        .get(&ch_id)
        .map_or(0, Vec::len);
    let target: Vec<usize> = if st.sel.is_empty() {
        (0..count).collect()
    } else {
        st.sel.clone()
    };
    let scope = if st.sel.is_empty() {
        "all notes"
    } else {
        "selection"
    };
    let mut action: Option<u8> = None;
    ui.menu_button("Tools ▾", |ui| {
        ui.weak(format!("Applies to the {scope}"));
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Strum");
            ui.add(
                egui::DragValue::new(&mut st.strum_amt)
                    .range(0.05..=2.0)
                    .speed(0.01)
                    .suffix(" steps"),
            );
        });
        ui.horizontal(|ui| {
            if ui.button("Strum up").clicked() {
                action = Some(0);
            }
            if ui.button("Strum down").clicked() {
                action = Some(1);
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Humanize");
            ui.add(
                egui::DragValue::new(&mut st.hum_time)
                    .range(0.0..=0.5)
                    .speed(0.005)
                    .prefix("timing ±")
                    .suffix(" st"),
            );
            ui.add(
                egui::DragValue::new(&mut st.hum_vel)
                    .range(0.0..=0.5)
                    .speed(0.005)
                    .prefix("vel ±"),
            );
        });
        if ui.button("Humanize").clicked() {
            action = Some(2);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Groove");
            ui.add(egui::Slider::new(&mut st.groove_amount, 0.0..=1.0).text("Strength"));
        });
        ui.horizontal(|ui| {
            for (i, name) in ["Straight", "Shuffle", "Laid back", "Push"]
                .iter()
                .enumerate()
            {
                if ui.button(*name).clicked() {
                    action = Some(4 + i as u8);
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Arpeggiate");
            egui::ComboBox::from_id_salt("arp_rate")
                .selected_text(match st.arp_rate {
                    r if r <= 0.5 => "1/32",
                    r if r <= 1.0 => "1/16",
                    r if r <= 2.0 => "1/8",
                    _ => "1/4",
                })
                .width(60.0)
                .show_ui(ui, |ui| {
                    for (name, r) in [("1/32", 0.5), ("1/16", 1.0), ("1/8", 2.0), ("1/4", 4.0)] {
                        ui.selectable_value(&mut st.arp_rate, r, name);
                    }
                });
            egui::ComboBox::from_id_salt("arp_pat")
                .selected_text(format!("{:?}", st.arp_pattern))
                .width(80.0)
                .show_ui(ui, |ui| {
                    for p in [
                        ArpPattern::Up,
                        ArpPattern::Down,
                        ArpPattern::UpDown,
                        ArpPattern::Random,
                    ] {
                        ui.selectable_value(&mut st.arp_pattern, p, format!("{p:?}"));
                    }
                });
        });
        if ui.button("Arpeggiate chords").clicked() {
            action = Some(3);
        }
    });
    let Some(a) = action else { return };
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos());
    let steps = app.project.patterns[cur].len;
    let Some(notes) = app.project.patterns[cur].notes.get_mut(&ch_id) else {
        return;
    };
    match a {
        0 | 1 => strum(notes, &target, st.strum_amt, a == 1),
        2 => humanize(notes, &target, st.hum_time, st.hum_vel, seed),
        4..=7 => groove(notes, &target, steps, a - 4, st.groove_amount),
        _ => {
            let (out, new) = arpeggiate(notes, &target, st.arp_rate, st.arp_pattern, seed);
            *notes = out;
            st.sel = new;
        }
    }
}

fn pitch_class(k: u8) -> String {
    key_name(k)
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '-')
        .to_string()
}

fn hit(n: &Note, step: f64, key: u8) -> bool {
    n.key == key && step >= n.start && step < n.start + n.len
}

/// Keyboard edits on the selection: select all, delete, copy/paste, duplicate, transpose, nudge.
fn keyboard(app: &mut App, ui: &Ui, ch_id: u32, cur: usize) {
    let k = edit_keys(ui);
    let st = &mut app.piano;
    let plen = app.project.patterns[cur].len as f64;
    let notes = app.project.patterns[cur].notes.entry(ch_id).or_default();
    let step = if st.snap > 0.0 { st.snap } else { 0.25 };
    if k.all {
        st.sel = (0..notes.len()).collect();
    }
    if k.copy && !st.sel.is_empty() {
        let min = st
            .sel
            .iter()
            .map(|&i| notes[i].start)
            .fold(f64::INFINITY, f64::min);
        app.note_clip = st
            .sel
            .iter()
            .map(|&i| Note {
                start: notes[i].start - min,
                ..notes[i]
            })
            .collect();
        app.note_clip.push(Note::new(min, 0.0, 0, 0.0)); // last entry remembers where it came from
    }
    if k.paste && app.note_clip.len() > 1 {
        let (origin, body) = app.note_clip.split_last().unwrap();
        let at = st
            .hover_step
            .map_or(origin.start, |s| snap_floor(s, st.snap).max(0.0));
        let first = notes.len();
        notes.extend(
            body.iter()
                .map(|n| Note {
                    start: n.start + at,
                    ..*n
                })
                .filter(|n| n.start < plen),
        );
        st.sel = (first..notes.len()).collect();
    }
    if k.duplicate && !st.sel.is_empty() {
        let min = st
            .sel
            .iter()
            .map(|&i| notes[i].start)
            .fold(f64::INFINITY, f64::min);
        let max = st
            .sel
            .iter()
            .map(|&i| notes[i].start + notes[i].len)
            .fold(0.0, f64::max);
        let shift = ((max - min) / step).ceil().max(1.0) * step;
        let first = notes.len();
        let copies: Vec<Note> = st
            .sel
            .iter()
            .map(|&i| Note {
                start: notes[i].start + shift,
                ..notes[i]
            })
            .filter(|n| n.start < plen)
            .collect();
        notes.extend(copies);
        st.sel = (first..notes.len()).collect();
    }
    if k.delete && !st.sel.is_empty() {
        let mut sel = std::mem::take(&mut st.sel);
        sel.sort_unstable_by(|a, b| b.cmp(a));
        for i in sel {
            notes.remove(i);
        }
    }
    let dkey = if k.up {
        1
    } else if k.down {
        -1
    } else {
        0
    } * if k.shift { 12 } else { 1 };
    let dstep = if k.right {
        step
    } else if k.left {
        -step
    } else {
        0.0
    };
    if (dkey != 0 || dstep != 0.0) && !st.sel.is_empty() {
        let ok = st.sel.iter().all(|&i| {
            let n = notes[i];
            (0..=127).contains(&(n.key as i32 + dkey))
                && n.start + dstep >= 0.0
                && n.start + dstep < plen
        });
        if ok {
            for &i in &st.sel {
                notes[i].key = (notes[i].key as i32 + dkey) as u8;
                notes[i].start += dstep;
            }
        }
    }
    if notes.is_empty() {
        app.project.patterns[cur].notes.remove(&ch_id);
    }
}

const SHORTCUTS: &str = "Click: draw · drag: move · drag the right edge: resize\n\
     ⇧-drag: box select · right-drag: erase\n\
     Click or slide on the keyboard: audition\n\
     ⌘A ⌘C ⌘V ⌘D ⌫\n\
     ↑↓ transpose (⇧ = octave) · ←→ nudge\n\
     Slide notes glide from the previous note (808 slides)";

pub fn show(app: &mut App, ui: &mut Ui) {
    let accent = super::accent(app);
    if app.project.channels.is_empty() {
        ui.label("Add a channel in the Channel Rack first.");
        return;
    }
    let snaps = snaps(app.project.beat(), app.project.bar());
    app.piano.snap = snaps[app.piano.snap_pick].1;
    let cur = app.cur_pattern;
    let ch = app.sel_channel;
    let ch_id = app.project.channels[ch].id;
    if app.piano.sel_ctx != (ch_id, cur) {
        app.piano.sel.clear();
        app.piano.sel_ctx = (ch_id, cur);
    }
    let n_notes = app.project.patterns[cur]
        .notes
        .get(&ch_id)
        .map_or(0, Vec::len);
    app.piano.sel.retain(|&i| i < n_notes);
    keyboard(app, ui, ch_id, cur);
    if n_notes == 0 {
        ui.weak("No notes yet. Click the grid to draw one.");
    }

    ui.horizontal_wrapped(|ui| {
        ui.strong("Piano Roll");
        let selected = &app.project.channels[ch];
        let channel = format!(
            "{} {}",
            theme::instrument_badge(&selected.inst).0,
            selected.name
        );
        egui::ComboBox::from_id_salt("pr_ch")
            .selected_text(channel)
            .show_ui(ui, |ui| {
                for (i, c) in app.project.channels.iter().enumerate() {
                    ui.selectable_value(&mut app.sel_channel, i, &c.name);
                }
            });
        ui.label(format!("in {}", app.project.patterns[cur].name));
        ui.separator();
        ui.label("Snap");
        egui::ComboBox::from_id_salt("pr_snap")
            .selected_text(snaps[app.piano.snap_pick].0)
            .show_ui(ui, |ui| {
                for (i, (name, _)) in snaps.into_iter().enumerate() {
                    ui.selectable_value(&mut app.piano.snap_pick, i, name);
                }
            });
        ui.label("Zoom");
        ui.add(egui::Slider::new(&mut app.piano.px_step, 8.0..=80.0).show_value(false))
            .on_hover_text("Zoom horizontally or hold Option and scroll over the grid");
        let snap = app.piano.snap;
        let quantize = "Snap note starts to the grid (selection, or all notes)";
        if ui.button("Quantize").on_hover_text(quantize).clicked() && snap > 0.0 {
            let sel = app.piano.sel.clone();
            let pat = &mut app.project.patterns[cur];
            let plen = pat.len as f64;
            if let Some(notes) = pat.notes.get_mut(&ch_id) {
                for (i, n) in notes.iter_mut().enumerate() {
                    if n.start < plen && (sel.is_empty() || sel.contains(&i)) {
                        // The pattern repeats, so what rounds up to its end is its first step.
                        n.start = snap_round(n.start, snap) % plen;
                    }
                }
            }
        }
        if ui.button("Clear").clicked() {
            app.project.patterns[cur].notes.remove(&ch_id);
            app.piano.sel.clear();
        }
        ui.weak("ⓘ Shortcuts").on_hover_text(SHORTCUTS);
    });
    ui.horizontal_wrapped(|ui| {
        let st = &mut app.piano;
        ui.toggle_value(&mut st.ghosts, "Ghosts")
            .on_hover_text("Show other channels' notes faintly");
        ui.separator();
        ui.label("Scale");
        egui::ComboBox::from_id_salt("pr_root")
            .selected_text(pitch_class(st.scale_root))
            .width(48.0)
            .show_ui(ui, |ui| {
                for r in 0..12u8 {
                    ui.selectable_value(&mut st.scale_root, r, pitch_class(r));
                }
            });
        egui::ComboBox::from_id_salt("pr_scale")
            .selected_text(SCALES[st.scale].0)
            .show_ui(ui, |ui| {
                for (i, (name, _)) in SCALES.iter().enumerate() {
                    ui.selectable_value(&mut st.scale, i, *name);
                }
            });
        ui.label("Draw");
        egui::ComboBox::from_id_salt("pr_chord")
            .selected_text(CHORDS[st.chord].0)
            .show_ui(ui, |ui| {
                for (i, (name, _)) in CHORDS.iter().enumerate() {
                    ui.selectable_value(&mut st.chord, i, *name);
                }
            });
        ui.toggle_value(&mut st.slide_mode, "Slide")
            .on_hover_text("New notes are slide notes");
        let sel = st.sel.clone();
        if ui
            .add_enabled(!sel.is_empty(), egui::Button::new("Toggle slide"))
            .on_hover_text("Flip slide on the selected notes")
            .clicked()
            && let Some(notes) = app.project.patterns[cur].notes.get_mut(&ch_id)
        {
            for i in sel {
                if let Some(n) = notes.get_mut(i) {
                    n.slide = !n.slide;
                }
            }
        }
        ui.separator();
        tools_menu(app, ui, cur, ch_id);
        app.generator_menu(ui, true);
    });

    let px = super::editor_zoom(ui, "piano_roll", &mut app.piano.px_step, 8., 80.);
    let snap = app.piano.snap;
    let plen = app.project.patterns[cur].len as f64;
    let (bl, beat) = (app.project.bar(), app.project.beat()); // steps per bar and per beat
    let playhead = app.pattern_playhead();
    let main_h = (ui.available_height() - VEL_H - 8.0).max(120.0);
    let content = vec2(KEYS_W + plen as f32 * px + 60.0, RULER + 128.0 * ROW);
    let mut scroll = egui::ScrollArea::both()
        .wheel_scroll_multiplier(egui::Vec2::splat(app.settings.scroll_speed.unwrap_or(1.)))
        .id_salt("pr")
        .max_height(main_h)
        .auto_shrink(false);
    if !app.piano.scrolled {
        scroll = scroll.vertical_scroll_offset((127.0 - 84.0) * ROW); // C6 at the top
        app.piano.scrolled = true;
    }
    let mut view_x = 0.0;
    let mut preview = None;

    scroll.show_viewport(ui, |ui, viewport| {
        let (resp, painter) = ui.allocate_painter(content, Sense::click_and_drag());
        let o = resp.rect.min;
        view_x = viewport.min.x;
        let x_of = |step: f64| o.x + KEYS_W + step as f32 * px;
        let y_of = |key: u8| o.y + RULER + (127 - key) as f32 * ROW;
        let note_rect = |n: &Note| {
            Rect::from_min_max(
                pos2(x_of(n.start), y_of(n.key) + 1.0),
                pos2(x_of(n.start + n.len), y_of(n.key) + ROW - 1.0),
            )
        };
        let visible = Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
        let first_row = ((viewport.min.y - RULER) / ROW).floor().max(0.0) as i32;
        let last_row = ((viewport.max.y - RULER) / ROW).ceil().min(128.0) as i32;

        // Grid.
        for row in first_row..last_row {
            let key = (127 - row) as u8;
            let y = y_of(key);
            let scale = SCALES[app.piano.scale].1;
            let degree = (key + 12 - app.piano.scale_root % 12) % 12;
            let fill = if !scale.is_empty() && !scale.contains(&degree) {
                Color32::from_rgb(17, 17, 19) // out of key
            } else if !scale.is_empty() && degree == 0 {
                Color32::from_rgb(34, 30, 24) // root note rows
            } else if is_black(key) {
                Color32::from_rgb(23, 23, 26)
            } else {
                Color32::from_rgb(30, 30, 33)
            };
            painter.rect_filled(
                Rect::from_min_max(pos2(x_of(0.0), y), pos2(x_of(plen), y + ROW)),
                0.0,
                fill,
            );
            if key.is_multiple_of(12) {
                painter.line_segment(
                    [pos2(x_of(0.0), y + ROW), pos2(x_of(plen), y + ROW)],
                    Stroke::new(1.0, theme::GRID_STRONG),
                );
            }
        }
        // Finer lines for a sub-step grid; a triplet grid draws its own.
        let triplet =
            snap > 0.0 && (snap * 3.0 - (snap * 3.0).round()).abs() < 1e-9 && snap.fract() != 0.0;
        let fine = if (triplet || (snap > 0.0 && snap < 1.0)) && px * snap as f32 >= 6.0 {
            snap
        } else {
            1.0
        };
        let on = |s: f64, grid: f64| (s / grid - (s / grid).round()).abs() < 1e-6;
        for k in 0..=(plen / fine + 1e-6) as usize {
            let s = k as f64 * fine;
            let x = x_of(s);
            if x >= visible.min.x - 1.0 && x <= visible.max.x + 1.0 {
                let c = if on(s, bl) {
                    Color32::from_rgb(86, 86, 92)
                } else if on(s, beat) {
                    theme::GRID_STRONG
                } else if triplet || on(s, 1.0) {
                    theme::GRID
                } else {
                    Color32::from_rgb(33, 33, 36)
                };
                painter.line_segment(
                    [pos2(x, visible.min.y), pos2(x, visible.max.y)],
                    Stroke::new(1.0, c),
                );
            }
        }

        // Other channels' notes, faintly, for writing parts that fit together.
        if app.piano.ghosts {
            for (id, list) in &app.project.patterns[cur].notes {
                if *id == ch_id {
                    continue;
                }
                for n in list {
                    let r = note_rect(n);
                    if r.intersects(visible) {
                        painter.rect(
                            r,
                            3.0,
                            Color32::from_white_alpha(14),
                            Stroke::new(1.0, Color32::from_white_alpha(36)),
                            StrokeKind::Inside,
                        );
                    }
                }
            }
        }

        // Notes.
        let notes = app.project.patterns[cur]
            .notes
            .get(&ch_id)
            .cloned()
            .unwrap_or_default();
        for (i, n) in notes.iter().enumerate() {
            let r = note_rect(n);
            if !r.intersects(visible) {
                continue;
            }
            let selected = app.piano.sel.contains(&i);
            let fill = if selected {
                Color32::from_rgb(255, 204, 128)
            } else {
                accent.gamma_multiply(0.5 + 0.5 * n.vel)
            };
            theme::block(
                &painter,
                r,
                4.0,
                fill,
                Stroke::new(
                    1.0,
                    if selected {
                        Color32::WHITE
                    } else {
                        Color32::from_black_alpha(110)
                    },
                ),
            );
            if n.slide {
                // A little ramp at the front marks a slide note.
                let p0 = pos2(r.min.x + 2.0, r.max.y - 2.0);
                painter.line_segment(
                    [p0, pos2(r.min.x + 9.0, r.min.y + 2.0)],
                    Stroke::new(1.5, theme::TEAL),
                );
            }
            if r.width() > 28.0 {
                painter.text(
                    r.left_center() + vec2(3.0, 0.0),
                    Align2::LEFT_CENTER,
                    key_name(n.key),
                    FontId::proportional(9.5),
                    Color32::BLACK,
                );
            }
        }
        if let Some(p) = playhead {
            let x = x_of(p);
            painter.line_segment(
                [pos2(x, visible.min.y), pos2(x, visible.max.y)],
                Stroke::new(1.5, Color32::WHITE),
            );
        }

        // Sticky keyboard and ruler.
        let kx = visible.min.x;
        for row in first_row..last_row {
            let key = (127 - row) as u8;
            let r = Rect::from_min_size(pos2(kx, y_of(key)), vec2(KEYS_W, ROW));
            let (fill, line) = if is_black(key) {
                (Color32::from_rgb(26, 26, 29), Color32::from_rgb(10, 10, 12))
            } else {
                (
                    Color32::from_rgb(232, 232, 236),
                    Color32::from_rgb(170, 170, 176),
                )
            };
            painter.rect(
                r,
                CornerRadius {
                    ne: 3,
                    se: 3,
                    ..Default::default()
                },
                fill,
                Stroke::new(0.5, line),
                StrokeKind::Inside,
            );
            if key.is_multiple_of(12) {
                painter.text(
                    r.right_center() - vec2(3.0, 0.0),
                    Align2::RIGHT_CENTER,
                    key_name(key),
                    FontId::proportional(9.0),
                    Color32::from_rgb(110, 110, 116),
                );
            }
        }
        let ry = visible.min.y;
        painter.rect_filled(
            Rect::from_min_size(pos2(kx, ry), vec2(visible.width(), RULER)),
            0.0,
            theme::panel(),
        );
        for bar in 0..(plen / bl).ceil() as u32 {
            let x = x_of(bar as f64 * bl);
            painter.text(
                pos2(x + 3.0, ry + RULER / 2.0),
                Align2::LEFT_CENTER,
                (bar + 1).to_string(),
                FontId::proportional(11.0),
                theme::TEXT2,
            );
        }

        // Interaction.
        let (pointer, pressed, down, sec_pressed, sec_down, shift) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.secondary_pressed(),
                i.pointer.secondary_down(),
                i.modifiers.shift,
            )
        });
        let Some(pos) = pointer else { return };
        let step = ((pos.x - o.x - KEYS_W) / px) as f64;
        let key = (127 - ((pos.y - o.y - RULER) / ROW).floor() as i32).clamp(0, 127) as u8;
        let in_keys = pos.x < kx + KEYS_W;
        let in_ruler = pos.y < ry + RULER;
        let st = &mut app.piano;
        st.hover_step = (resp.hovered() && !in_keys && step >= 0.0 && step < plen).then_some(step);
        let pat = &mut app.project.patterns[cur];
        let min_len = if snap > 0.0 { snap } else { 0.05 };

        if resp.hovered() && pressed && in_keys && !in_ruler {
            preview = Some(key);
            st.drag = Some(Drag::Keys(key));
        } else if resp.hovered() && pressed && !in_ruler && step < plen {
            let list = pat.notes.entry(ch_id).or_default();
            match list.iter().rposition(|n| hit(n, step, key)) {
                Some(i) => {
                    if shift && st.sel.contains(&i) {
                        st.sel.retain(|&j| j != i);
                    } else if shift {
                        st.sel.push(i);
                    } else if !st.sel.contains(&i) {
                        st.sel = vec![i];
                    }
                    let origin: Vec<(usize, Note)> = st.sel.iter().map(|&j| (j, list[j])).collect();
                    let n = list[i];
                    st.drag = if !st.sel.contains(&i) {
                        None
                    } else if pos.x > x_of(n.start + n.len) - 6.0 {
                        Some(Drag::Resize { anchor: i, origin })
                    } else {
                        Some(Drag::Move {
                            anchor: i,
                            grab: step - n.start,
                            origin,
                        })
                    };
                    preview = Some(n.key);
                }
                None if shift => st.drag = Some(Drag::Box { from: pos }),
                None => {
                    // Draws a single note or a whole chord stamp; the root is what the drag follows.
                    let start = snap_floor(step, snap).max(0.0);
                    let first = list.len();
                    for &iv in CHORDS[st.chord].1 {
                        if key as u16 + iv as u16 <= 127 {
                            list.push(Note {
                                slide: st.slide_mode,
                                ..Note::new(start, st.last_len, key + iv, 0.8)
                            });
                        }
                    }
                    st.sel = (first..list.len()).collect();
                    let origin = st.sel.iter().map(|&j| (j, list[j])).collect();
                    st.drag = Some(Drag::Move {
                        anchor: first,
                        grab: step - start,
                        origin,
                    });
                    preview = Some(key);
                }
            }
        } else if resp.hovered() && sec_pressed && !in_keys {
            st.sel.clear();
            st.drag = Some(Drag::Erase);
        }

        match &st.drag {
            Some(Drag::Keys(last)) if down => {
                if *last != key {
                    preview = Some(key);
                    st.drag = Some(Drag::Keys(key));
                }
            }
            Some(Drag::Move {
                anchor,
                grab,
                origin,
            }) if down => {
                let Some(a) = origin.iter().find(|(i, _)| i == anchor).map(|o| o.1) else {
                    return;
                };
                let min_start = origin
                    .iter()
                    .map(|o| o.1.start)
                    .fold(f64::INFINITY, f64::min);
                let max_start = origin.iter().map(|o| o.1.start).fold(0.0, f64::max);
                let (lo, hi) = origin.iter().fold((127i32, 0i32), |(lo, hi), o| {
                    (lo.min(o.1.key as i32), hi.max(o.1.key as i32))
                });
                let dstart = (snap_round(step - grab, snap) - a.start)
                    .clamp(-min_start, (plen - min_len - max_start).max(-min_start));
                let dkey = (key as i32 - a.key as i32).clamp(-lo, 127 - hi);
                if let Some(list) = pat.notes.get_mut(&ch_id) {
                    if list
                        .get(*anchor)
                        .is_some_and(|n| n.key as i32 != a.key as i32 + dkey)
                    {
                        preview = Some((a.key as i32 + dkey) as u8);
                    }
                    for (i, n) in origin {
                        if let Some(m) = list.get_mut(*i) {
                            m.start = n.start + dstart;
                            m.key = (n.key as i32 + dkey) as u8;
                        }
                    }
                }
            }
            Some(Drag::Resize { anchor, origin }) if down => {
                let Some(a) = origin.iter().find(|(i, _)| i == anchor).map(|o| o.1) else {
                    return;
                };
                let dlen = (snap_round(step, snap) - a.start).max(min_len) - a.len;
                if let Some(list) = pat.notes.get_mut(&ch_id) {
                    for (i, n) in origin {
                        if let Some(m) = list.get_mut(*i) {
                            m.len = (n.len + dlen).max(min_len);
                        }
                    }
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
            Some(Drag::Erase) if sec_down => {
                if let Some(l) = pat.notes.get_mut(&ch_id) {
                    l.retain(|n| !hit(n, step, key));
                }
            }
            Some(Drag::Move { anchor, .. } | Drag::Resize { anchor, .. }) => {
                if let Some(n) = pat.notes.get(&ch_id).and_then(|l| l.get(*anchor)) {
                    st.last_len = n.len;
                }
                st.drag = None;
            }
            Some(Drag::Box { from }) => {
                let r = Rect::from_two_pos(*from, pos);
                let list = pat.notes.get(&ch_id).map_or(&[][..], Vec::as_slice);
                st.sel = (0..list.len())
                    .filter(|&i| note_rect(&list[i]).intersects(r))
                    .collect();
                st.drag = None;
            }
            Some(Drag::Erase | Drag::Keys(_)) => st.drag = None,
            None => {}
        }
        if st.drag.is_none() && pat.notes.get(&ch_id).is_some_and(|l| l.is_empty()) {
            pat.notes.remove(&ch_id);
        }
    });

    // Velocity lane, aligned with the grid's horizontal scroll.
    let (resp, painter) =
        ui.allocate_painter(vec2(ui.available_width(), VEL_H), Sense::click_and_drag());
    let r = resp.rect;
    painter.rect_filled(r, 6.0, theme::canvas());
    for (k, (lane, name)) in [
        (Lane::Velocity, "VELOCITY"),
        (Lane::Pan, "PAN"),
        (Lane::Fine, "PITCH"),
    ]
    .into_iter()
    .enumerate()
    {
        let spot = Rect::from_min_size(
            r.left_top() + vec2(4.0, 5.0 + k as f32 * 17.0),
            vec2(KEYS_W - 8.0, 15.0),
        );
        if ui
            .interact(spot, ui.scope_id().with(("lane", k)), Sense::click())
            .clicked()
        {
            app.piano.lane = lane;
        }
        let color = if app.piano.lane == lane {
            theme::TEXT
        } else {
            theme::TEXT3
        };
        painter.text(
            spot.left_center() + vec2(2.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(9.5),
            color,
        );
    }
    let lane = app.piano.lane;
    let x_of = |step: f64| r.min.x + KEYS_W + step as f32 * px - view_x;
    let bar_h = |vel: f32| (VEL_H - 8.0) * vel;
    let sel = app.piano.sel.clone();
    let pat = &mut app.project.patterns[cur];
    if let Some(notes) = pat.notes.get_mut(&ch_id) {
        if resp.is_pointer_button_down_on()
            && let Some(p) = resp
                .interact_pointer_pos()
                .filter(|p| p.x > r.min.x + KEYS_W - 5.0)
        {
            let y = (r.max.y - 4.0 - p.y) / (VEL_H - 8.0);
            for (i, n) in notes.iter_mut().enumerate() {
                if (x_of(n.start) - p.x).abs() <= 5.0 && (sel.is_empty() || sel.contains(&i)) {
                    lane.set(n, y);
                }
            }
        }
        let clip =
            painter.with_clip_rect(Rect::from_min_max(pos2(r.min.x + KEYS_W, r.min.y), r.max));
        for (i, n) in notes.iter().enumerate() {
            let x = x_of(n.start);
            let top = r.max.y - 4.0 - bar_h(lane.get(n));
            // Pan and fine pitch grow from the middle.
            let base = r.max.y
                - 4.0
                - if lane == Lane::Velocity {
                    0.0
                } else {
                    bar_h(0.5)
                };
            let c = if sel.contains(&i) {
                Color32::WHITE
            } else {
                accent
            };
            clip.line_segment([pos2(x, base), pos2(x, top)], Stroke::new(2.0, c));
            clip.circle_filled(Pos2::new(x, top), 3.0, c);
        }
    }

    if let Some(k) = preview {
        app.preview(ch, k);
    }
}

fn groove(notes: &mut [Note], target: &[usize], steps: u32, preset: u8, strength: f64) {
    let offsets = match preset {
        1 => [0., 1. / 3., 0., 1. / 3.],
        2 => [0., 0.08, 0.14, 0.08],
        3 => [0., -0.08, 0., -0.14],
        _ => [0.; 4],
    };
    for &index in target {
        let Some(note) = notes.get_mut(index) else {
            continue;
        };
        let grid = note.start.round().clamp(0., steps.saturating_sub(1) as f64);
        let goal = grid + offsets[grid as usize % 4];
        note.start += (goal - note.start) * strength;
    }
}

#[test]
fn shuffle_moves_selected_chords_together_without_drift() {
    let mut notes = vec![
        Note::new(1., 1., 60, 0.8),
        Note::new(1., 1., 64, 0.7),
        Note::new(3., 1., 67, 0.5),
    ];
    for _ in 0..2 {
        groove(&mut notes, &[0, 1], 16, 1, 1.);
    }
    assert_eq!(notes[0].start, 4. / 3.);
    assert_eq!(notes[1].start, notes[0].start);
    assert_eq!(notes[2].start, 3.);
}
