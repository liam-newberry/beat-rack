use super::hue;
use crate::app::App;
use crate::project::{BAR, Clip, PLAYLIST_ROWS};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

const ROW_H: f32 = 46.0;
const RULER: f32 = 20.0;

enum Drag {
    Move { idx: usize, grab: i64 },
    Resize { idx: usize },
    Erase,
}

pub struct PlaylistState {
    pub px_bar: f32,
    drag: Option<Drag>,
}

impl Default for PlaylistState {
    fn default() -> Self {
        PlaylistState { px_bar: 48.0, drag: None }
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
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
        ui.weak("Click to place · drag to move · drag the right edge to resize · right-drag to delete · click the ruler to set the start");
    });

    let px = app.playlist.px_bar;
    let song_bars = (app.project.song_len() / BAR) as u32;
    let bars = (song_bars + 16).max(64);
    let content = vec2(bars as f32 * px, RULER + PLAYLIST_ROWS as f32 * ROW_H);
    let playhead = (app.playing && app.song_mode).then(|| app.shared.pos() / BAR);

    egui::ScrollArea::both().id_salt("pl").auto_shrink(false).show_viewport(ui, |ui, viewport| {
        let (resp, painter) = ui.allocate_painter(content, Sense::click_and_drag());
        let o = resp.rect.min;
        let visible = Rect::from_min_max(o + viewport.min.to_vec2(), o + viewport.max.to_vec2());
        let x_of = |bar: f64| o.x + bar as f32 * px;
        let y_of = |row: u32| o.y + RULER + row as f32 * ROW_H;

        for row in 0..PLAYLIST_ROWS {
            let fill = if row % 2 == 0 { Color32::from_gray(34) } else { Color32::from_gray(30) };
            painter.rect_filled(Rect::from_min_size(pos2(visible.min.x, y_of(row)), vec2(visible.width(), ROW_H)), 0.0, fill);
        }
        for bar in 0..=bars {
            let x = x_of(bar as f64);
            if x < visible.min.x - 1.0 || x > visible.max.x + 1.0 {
                continue;
            }
            let c = if bar % 4 == 0 { 70 } else { 48 };
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.0, Color32::from_gray(c)));
        }
        if song_bars > 0 {
            let x = x_of(song_bars as f64);
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.0, Color32::from_rgb(200, 80, 80)));
        }

        // Clips with a mini preview of their notes.
        for c in &app.project.playlist {
            let Some(pat) = app.project.patterns.get(c.pattern) else { continue };
            let r = Rect::from_min_size(pos2(x_of(c.start as f64), y_of(c.row) + 2.0), vec2(c.len as f32 * px, ROW_H - 4.0));
            if !r.intersects(visible) {
                continue;
            }
            let color = hue(c.pattern);
            painter.rect(r, 3.0, color.gamma_multiply(0.35), Stroke::new(1.0, color), StrokeKind::Inside);
            let all = pat.notes.values().flatten();
            let (lo, hi) = all.clone().fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.key), hi.max(n.key)));
            let span = (hi.saturating_sub(lo)).max(1) as f32;
            let reps = ((c.len as f64 * BAR) / pat.len.max(1) as f64).ceil() as usize;
            let body = Rect::from_min_max(r.min + vec2(0.0, 14.0), r.max - vec2(0.0, 3.0));
            let clip_painter = painter.with_clip_rect(r.intersect(visible));
            if pat.notes.values().map(Vec::len).sum::<usize>() * reps < 6000 {
                for k in 0..reps {
                    for n in all.clone() {
                        let s = k as f64 * pat.len as f64 + n.start;
                        let x0 = r.min.x + (s / BAR) as f32 * px;
                        let x1 = r.min.x + ((s + n.len) / BAR) as f32 * px;
                        let y = body.max.y - (n.key - lo) as f32 / span * (body.height() - 2.0);
                        clip_painter.line_segment([pos2(x0, y), pos2(x1.max(x0 + 1.0), y)], Stroke::new(2.0, color));
                    }
                }
            }
            clip_painter.text(r.min + vec2(4.0, 2.0), Align2::LEFT_TOP, &pat.name, FontId::proportional(11.0), Color32::WHITE);
        }

        // Sticky ruler.
        let ry = visible.min.y;
        painter.rect_filled(Rect::from_min_size(pos2(visible.min.x, ry), vec2(visible.width(), RULER)), 0.0, Color32::from_gray(24));
        for bar in 0..bars {
            let x = x_of(bar as f64);
            if x >= visible.min.x - 30.0 && x <= visible.max.x && (px >= 24.0 || bar % 4 == 0) {
                painter.text(pos2(x + 3.0, ry + RULER / 2.0), Align2::LEFT_CENTER, (bar + 1).to_string(), FontId::proportional(11.0), Color32::from_gray(190));
            }
        }
        let sx = x_of(app.song_from as f64);
        painter.add(egui::Shape::convex_polygon(vec![pos2(sx, ry + RULER), pos2(sx - 6.0, ry + 4.0), pos2(sx + 6.0, ry + 4.0)], Color32::from_rgb(90, 200, 120), Stroke::NONE));
        if let Some(b) = playhead {
            let x = x_of(b);
            painter.line_segment([pos2(x, visible.min.y), pos2(x, visible.max.y)], Stroke::new(1.5, Color32::WHITE));
        }

        // Interaction.
        let (pointer, pressed, down, sec_pressed, sec_down) =
            ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.secondary_pressed(), i.pointer.secondary_down()));
        let Some(pos) = pointer else { return };
        let bar = ((pos.x - o.x) / px).floor() as i64;
        let row = ((pos.y - o.y - RULER) / ROW_H).floor() as i64;
        let in_ruler = pos.y < ry + RULER;
        let hit = |c: &Clip| row == c.row as i64 && bar >= c.start as i64 && bar < (c.start + c.len) as i64;

        if resp.hovered() && pressed && in_ruler {
            app.song_from = bar.max(0) as u32;
        } else if resp.hovered() && pressed && (0..PLAYLIST_ROWS as i64).contains(&row) {
            if let Some(i) = app.project.playlist.iter().rposition(hit) {
                let c = app.project.playlist[i];
                let right = x_of((c.start + c.len) as f64);
                app.playlist.drag = Some(if pos.x > right - 8.0 { Drag::Resize { idx: i } } else { Drag::Move { idx: i, grab: bar - c.start as i64 } });
                app.set_pattern(c.pattern);
            } else {
                let len = app.project.patterns[app.cur_pattern].bars();
                app.project.playlist.push(Clip { pattern: app.cur_pattern, row: row as u32, start: bar.max(0) as u32, len });
                app.playlist.drag = Some(Drag::Move { idx: app.project.playlist.len() - 1, grab: 0 });
            }
        } else if resp.hovered() && sec_pressed {
            app.playlist.drag = Some(Drag::Erase);
        }

        match app.playlist.drag {
            Some(Drag::Move { idx, grab }) if down => {
                if let Some(c) = app.project.playlist.get_mut(idx) {
                    c.start = (bar - grab).max(0) as u32;
                    c.row = row.clamp(0, PLAYLIST_ROWS as i64 - 1) as u32;
                }
            }
            Some(Drag::Resize { idx }) if down => {
                if let Some(c) = app.project.playlist.get_mut(idx) {
                    c.len = (bar + 1 - c.start as i64).max(1) as u32;
                }
            }
            Some(Drag::Erase) if sec_down => app.project.playlist.retain(|c| !hit(c)),
            Some(_) => app.playlist.drag = None,
            None => {}
        }
    });
}
