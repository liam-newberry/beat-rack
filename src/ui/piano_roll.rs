use super::{ACCENT, is_black, key_name, snap_floor, snap_round};
use crate::app::App;
use crate::project::{BAR, Note};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

const ROW: f32 = 14.0;
const KEYS_W: f32 = 52.0;
const RULER: f32 = 18.0;
const VEL_H: f32 = 70.0;

enum Drag {
    Move { idx: usize, grab: f64 },
    Resize { idx: usize },
    Erase,
}

pub struct PianoState {
    pub snap: f64,
    pub px_step: f32,
    last_len: f64,
    drag: Option<Drag>,
    scrolled: bool,
}

impl Default for PianoState {
    fn default() -> Self {
        PianoState { snap: 1.0, px_step: 28.0, last_len: 1.0, drag: None, scrolled: false }
    }
}

const SNAPS: [(&str, f64); 6] = [("Bar", 16.0), ("Beat", 4.0), ("1 step (1/16)", 1.0), ("1/2 step", 0.5), ("1/4 step", 0.25), ("Off", 0.0)];

fn hit(n: &Note, step: f64, key: u8) -> bool {
    n.key == key && step >= n.start && step < n.start + n.len
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.project.channels.is_empty() {
        ui.label("Add a channel in the Channel Rack first.");
        return;
    }
    let cur = app.cur_pattern;
    let ch = app.sel_channel;
    let ch_id = app.project.channels[ch].id;

    ui.horizontal(|ui| {
        ui.strong("Piano Roll");
        egui::ComboBox::from_id_salt("pr_ch").selected_text(&app.project.channels[ch].name).show_ui(ui, |ui| {
            for (i, c) in app.project.channels.iter().enumerate() {
                ui.selectable_value(&mut app.sel_channel, i, &c.name);
            }
        });
        ui.label(format!("in {}", app.project.patterns[cur].name));
        ui.separator();
        ui.label("Snap");
        let snap_name = SNAPS.iter().find(|s| s.1 == app.piano.snap).map_or("?", |s| s.0);
        egui::ComboBox::from_id_salt("pr_snap").selected_text(snap_name).show_ui(ui, |ui| {
            for (name, v) in SNAPS {
                ui.selectable_value(&mut app.piano.snap, v, name);
            }
        });
        ui.label("Zoom");
        ui.add(egui::Slider::new(&mut app.piano.px_step, 8.0..=80.0).show_value(false));
        let snap = app.piano.snap;
        if ui.button("Quantize").on_hover_text("Snap note starts to the grid").clicked() && snap > 0.0 {
            if let Some(notes) = app.project.patterns[cur].notes.get_mut(&ch_id) {
                for n in notes {
                    n.start = snap_round(n.start, snap);
                }
            }
        }
        if ui.button("Clear").clicked() {
            app.project.patterns[cur].notes.remove(&ch_id);
        }
        ui.weak("Click to draw · drag to move · drag the right edge to resize · right-drag to erase · click keys to audition");
    });

    let px = app.piano.px_step;
    let snap = app.piano.snap;
    let plen = app.project.patterns[cur].len as f64;
    let playhead = app.pattern_playhead();
    let main_h = (ui.available_height() - VEL_H - 8.0).max(120.0);
    let content = vec2(KEYS_W + plen as f32 * px + 60.0, RULER + 128.0 * ROW);
    let mut scroll = egui::ScrollArea::both().id_salt("pr").max_height(main_h).auto_shrink(false);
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
        let visible = Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
        let first_row = ((viewport.min.y - RULER) / ROW).floor().max(0.0) as i32;
        let last_row = ((viewport.max.y - RULER) / ROW).ceil().min(128.0) as i32;

        // Grid.
        for row in first_row..last_row {
            let key = (127 - row) as u8;
            let y = y_of(key);
            let fill = if is_black(key) { Color32::from_gray(30) } else { Color32::from_gray(38) };
            painter.rect_filled(Rect::from_min_max(pos2(x_of(0.0), y), pos2(x_of(plen), y + ROW)), 0.0, fill);
            if key % 12 == 0 {
                painter.line_segment([pos2(x_of(0.0), y + ROW), pos2(x_of(plen), y + ROW)], Stroke::new(1.0, Color32::from_gray(70)));
            }
        }
        let fine = if snap > 0.0 && snap < 1.0 && px * snap as f32 >= 6.0 { snap } else { 1.0 };
        let mut s = 0.0;
        while s <= plen {
            let x = x_of(s);
            if x >= visible.min.x - 1.0 && x <= visible.max.x + 1.0 {
                let c = if s % BAR == 0.0 { 110 } else if s % 4.0 == 0.0 { 75 } else if s.fract() == 0.0 { 52 } else { 44 };
                painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.0, Color32::from_gray(c)));
            }
            s += fine;
        }

        // Notes.
        let notes = app.project.patterns[cur].notes.get(&ch_id).cloned().unwrap_or_default();
        for (i, n) in notes.iter().enumerate() {
            let r = Rect::from_min_max(pos2(x_of(n.start), y_of(n.key) + 1.0), pos2(x_of(n.start + n.len), y_of(n.key) + ROW - 1.0));
            if !r.intersects(visible) {
                continue;
            }
            let active = matches!(app.piano.drag, Some(Drag::Move { idx, .. } | Drag::Resize { idx }) if idx == i);
            let fill = ACCENT.gamma_multiply(0.45 + 0.55 * n.vel);
            painter.rect(r, 2.0, fill, Stroke::new(1.0, if active { Color32::WHITE } else { Color32::from_black_alpha(160) }), StrokeKind::Inside);
            if r.width() > 28.0 {
                painter.text(r.left_center() + vec2(3.0, 0.0), Align2::LEFT_CENTER, key_name(n.key), FontId::proportional(9.5), Color32::BLACK);
            }
        }
        if let Some(p) = playhead {
            let x = x_of(p);
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.5, Color32::WHITE));
        }

        // Sticky keyboard and ruler.
        let kx = visible.min.x;
        for row in first_row..last_row {
            let key = (127 - row) as u8;
            let r = Rect::from_min_size(pos2(kx, y_of(key)), vec2(KEYS_W, ROW));
            painter.rect(r, 0.0, if is_black(key) { Color32::from_gray(20) } else { Color32::from_gray(225) }, Stroke::new(0.5, Color32::from_gray(90)), StrokeKind::Inside);
            if key % 12 == 0 {
                painter.text(r.right_center() - vec2(3.0, 0.0), Align2::RIGHT_CENTER, key_name(key), FontId::proportional(9.0), Color32::from_gray(40));
            }
        }
        let ry = visible.min.y;
        painter.rect_filled(Rect::from_min_size(pos2(kx, ry), vec2(visible.width(), RULER)), 0.0, Color32::from_gray(25));
        for bar in 0..(plen / BAR).ceil() as u32 {
            let x = x_of(bar as f64 * BAR);
            painter.text(pos2(x + 3.0, ry + RULER / 2.0), Align2::LEFT_CENTER, (bar + 1).to_string(), FontId::proportional(11.0), Color32::from_gray(200));
        }

        // Interaction.
        let (pointer, pressed, down, sec_pressed, sec_down) =
            ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed(), i.pointer.secondary_down()));
        let Some(pos) = pointer else { return };
        let step = ((pos.x - o.x - KEYS_W) / px) as f64;
        let key = (127 - ((pos.y - o.y - RULER) / ROW).floor() as i32).clamp(0, 127) as u8;
        let in_keys = pos.x < kx + KEYS_W;
        let in_ruler = pos.y < ry + RULER;
        let st = &mut app.piano;
        let pat = &mut app.project.patterns[cur];

        if resp.hovered() && pressed && in_keys && !in_ruler {
            preview = Some(key);
        } else if resp.hovered() && pressed && !in_ruler && step < plen {
            let list = pat.notes.entry(ch_id).or_default();
            if let Some(i) = list.iter().rposition(|n| hit(n, step, key)) {
                let n = list[i];
                st.drag = Some(if pos.x > x_of(n.start + n.len) - 6.0 { Drag::Resize { idx: i } } else { Drag::Move { idx: i, grab: step - n.start } });
                preview = Some(n.key);
            } else {
                let start = snap_floor(step, snap).max(0.0);
                list.push(Note { start, len: st.last_len, key, vel: 0.8 });
                st.drag = Some(Drag::Move { idx: list.len() - 1, grab: step - start });
                preview = Some(key);
            }
        } else if resp.hovered() && sec_pressed && !in_keys {
            st.drag = Some(Drag::Erase);
        }

        let min_len = if snap > 0.0 { snap } else { 0.05 };
        match st.drag {
            Some(Drag::Move { idx, grab }) if down => {
                if let Some(n) = pat.notes.get_mut(&ch_id).and_then(|l| l.get_mut(idx)) {
                    let start = snap_round(step - grab, snap).clamp(0.0, (plen - min_len).max(0.0));
                    if n.key != key {
                        preview = Some(key);
                    }
                    n.start = start;
                    n.key = key;
                }
            }
            Some(Drag::Resize { idx }) if down => {
                if let Some(n) = pat.notes.get_mut(&ch_id).and_then(|l| l.get_mut(idx)) {
                    n.len = (snap_round(step, snap) - n.start).max(min_len);
                }
            }
            Some(Drag::Erase) if sec_down => {
                if let Some(l) = pat.notes.get_mut(&ch_id) {
                    l.retain(|n| !hit(n, step, key));
                }
            }
            Some(Drag::Move { idx, .. } | Drag::Resize { idx }) => {
                if let Some(n) = pat.notes.get(&ch_id).and_then(|l| l.get(idx)) {
                    st.last_len = n.len;
                }
                st.drag = None;
            }
            Some(Drag::Erase) => st.drag = None,
            None => {}
        }
        if st.drag.is_none() && pat.notes.get(&ch_id).is_some_and(|l| l.is_empty()) {
            pat.notes.remove(&ch_id);
        }
    });

    // Velocity lane, aligned with the grid's horizontal scroll.
    let (resp, painter) = ui.allocate_painter(vec2(ui.available_width(), VEL_H), Sense::click_and_drag());
    let r = resp.rect;
    painter.rect_filled(r, 0.0, Color32::from_gray(22));
    painter.text(r.left_top() + vec2(4.0, 4.0), Align2::LEFT_TOP, "Velocity", FontId::proportional(10.0), Color32::from_gray(150));
    let x_of = |step: f64| r.min.x + KEYS_W + step as f32 * px - view_x;
    let bar_h = |vel: f32| (VEL_H - 8.0) * vel;
    let pat = &mut app.project.patterns[cur];
    if let Some(notes) = pat.notes.get_mut(&ch_id) {
        if resp.is_pointer_button_down_on() {
            if let Some(p) = resp.interact_pointer_pos() {
                let vel = ((r.max.y - 4.0 - p.y) / (VEL_H - 8.0)).clamp(0.05, 1.0);
                for n in notes.iter_mut().filter(|n| (x_of(n.start) - p.x).abs() <= 5.0) {
                    n.vel = vel;
                }
            }
        }
        let clip = painter.with_clip_rect(Rect::from_min_max(pos2(r.min.x + KEYS_W, r.min.y), r.max));
        for n in notes.iter() {
            let x = x_of(n.start);
            let top = r.max.y - 4.0 - bar_h(n.vel);
            clip.line_segment([pos2(x, r.max.y - 4.0), pos2(x, top)], Stroke::new(2.0, ACCENT));
            clip.circle_filled(Pos2::new(x, top), 3.0, ACCENT);
        }
    }

    if let Some(k) = preview {
        app.preview(ch, k);
    }
}
