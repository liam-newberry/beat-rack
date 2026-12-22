//! Look and feel: Apple's dark system palette, San Francisco type, and a few custom controls.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Mesh, Rect,
    Response, Sense, Shadow, Stroke, StrokeKind, TextStyle, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

// Theme selection belongs to the UI thread, never the audio callback.
thread_local! {static STYLE:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}
pub const THEMES: [&str; 3] = ["Graphite", "Midnight", "Evergreen"];
const SURFACES: [[Color32; 5]; 3] = [
    [
        rgb(16, 16, 18),
        rgb(21, 21, 23),
        rgb(28, 28, 30),
        rgb(36, 36, 38),
        rgb(48, 48, 51),
    ],
    [
        rgb(10, 14, 25),
        rgb(15, 21, 34),
        rgb(21, 28, 45),
        rgb(28, 38, 58),
        rgb(39, 52, 78),
    ],
    [
        rgb(10, 19, 18),
        rgb(14, 25, 23),
        rgb(20, 34, 32),
        rgb(29, 45, 42),
        rgb(39, 59, 55),
    ],
];
pub fn canvas() -> Color32 {
    SURFACES[STYLE.get()][0]
}
pub fn canvas_alt() -> Color32 {
    SURFACES[STYLE.get()][1]
}
pub fn panel() -> Color32 {
    SURFACES[STYLE.get()][2]
}
pub fn card_fill() -> Color32 {
    SURFACES[STYLE.get()][3]
}
pub fn raised() -> Color32 {
    SURFACES[STYLE.get()][4]
}
pub const HOVER: Color32 = rgb(62, 62, 66);
pub const SEPARATOR: Color32 = rgb(54, 54, 58);
pub const GRID: Color32 = rgb(38, 38, 41);
pub const GRID_STRONG: Color32 = rgb(64, 64, 68);
pub const LCD: Color32 = rgb(10, 10, 11);

pub const TEXT: Color32 = rgb(245, 245, 247);
pub const TEXT2: Color32 = rgb(152, 152, 159);
pub const TEXT3: Color32 = rgb(133, 133, 141);

// Apple system colors (dark appearance).
pub const BLUE: Color32 = rgb(10, 132, 255);
pub const ORANGE: Color32 = rgb(255, 159, 10);
pub const GREEN: Color32 = rgb(48, 209, 88);
pub const RED: Color32 = rgb(255, 69, 58);
pub const YELLOW: Color32 = rgb(255, 214, 10);
pub const PURPLE: Color32 = rgb(191, 90, 242);
pub const PINK: Color32 = rgb(255, 55, 95);
pub const TEAL: Color32 = rgb(100, 210, 255);
pub const INDIGO: Color32 = rgb(94, 92, 230);
pub const MINT: Color32 = rgb(102, 212, 207);

pub const PALETTE: [Color32; 9] = [
    BLUE, ORANGE, GREEN, PURPLE, PINK, TEAL, YELLOW, INDIGO, MINT,
];

fn load_system_font(fonts: &mut FontDefinitions, name: &str, path: &str, family: FontFamily) {
    // San Francisco ships with macOS; fall back to egui's bundled fonts if it's missing.
    if let Ok(bytes) = std::fs::read(path) {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.into());
    }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    load_system_font(
        &mut fonts,
        "sf",
        "/System/Library/Fonts/SFNS.ttf",
        FontFamily::Proportional,
    );
    load_system_font(
        &mut fonts,
        "sf-mono",
        "/System/Library/Fonts/SFNSMono.ttf",
        FontFamily::Monospace,
    );
    ctx.set_fonts(fonts);

    apply(ctx, 0);
}

pub fn apply(ctx: &egui::Context, style: usize) {
    STYLE.set(if style < THEMES.len() { style } else { 0 });
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Heading, FontId::proportional(17.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(10.0, 4.0);
        s.spacing.interact_size = vec2(36.0, 24.0);
        s.spacing.window_margin = egui::Margin::same(12);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.slider_width = 120.0;
        s.spacing.combo_width = 120.0;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = panel();
        v.window_fill = panel();
        v.faint_bg_color = card_fill();
        v.extreme_bg_color = rgb(14, 14, 16);
        v.code_bg_color = card_fill();
        v.override_text_color = None;
        v.weak_text_color = Some(TEXT2);
        v.hyperlink_color = BLUE;
        v.selection.bg_fill = BLUE.gamma_multiply(0.8);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_stroke = Stroke::new(1.0, SEPARATOR);
        v.window_shadow = Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        v.slider_trailing_fill = true;
        v.striped = false;
        v.indent_has_left_vline = false;

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = panel();
        w.noninteractive.weak_bg_fill = panel();
        w.noninteractive.bg_stroke = Stroke::new(1.0, SEPARATOR);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
        w.noninteractive.corner_radius = CornerRadius::same(8);
        for (wv, fill, stroke) in [
            (&mut w.inactive, raised(), Stroke::NONE),
            (&mut w.hovered, HOVER, Stroke::new(1.0, rgb(84, 84, 90))),
            (
                &mut w.active,
                rgb(78, 78, 84),
                Stroke::new(1.0, rgb(100, 100, 106)),
            ),
            (&mut w.open, HOVER, Stroke::new(1.0, rgb(84, 84, 90))),
        ] {
            wv.bg_fill = fill;
            wv.weak_bg_fill = fill;
            wv.bg_stroke = stroke;
            wv.fg_stroke = Stroke::new(1.5, TEXT);
            wv.corner_radius = CornerRadius::same(7);
            wv.expansion = 0.0;
        }
    });
}

/// A stable, distinct color per pattern, from Apple's palette.
pub fn color_for(i: usize) -> Color32 {
    PALETTE[i % PALETTE.len()]
}

/// Small uppercase section header, like Finder's sidebar.
pub fn section(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .size(10.5)
            .color(TEXT3)
            .strong(),
    );
}

/// A rounded, slightly raised group, used for inspector sections and mixer strips.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(card_fill())
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .stroke(Stroke::new(1.0, rgb(44, 44, 47)))
        .show(ui, |ui| ui.vertical(add).inner)
        .inner
}

/// macOS-style segmented control. Returns true if the value changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let font = FontId::proportional(12.5);
    let pad = 12.0;
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            ui.ctx().fonts_mut(|f| {
                f.layout_no_wrap(label.to_string(), font.clone(), TEXT)
                    .size()
                    .x
            }) + pad * 2.0
        })
        .collect();
    let size = vec2(widths.iter().sum::<f32>() + 4.0, 26.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, rgb(38, 38, 41));
    let mut x = rect.min.x + 2.0;
    let mut changed = false;
    for ((v, label), w) in options.iter().zip(&widths) {
        let seg = Rect::from_min_size(pos2(x, rect.min.y + 2.0), vec2(*w, rect.height() - 4.0));
        let resp = ui.interact(seg, ui.scope_id().with(("seg", label)), Sense::click());
        let selected = *value == *v;
        if selected {
            p.rect_filled(
                seg.translate(vec2(0.0, 1.0)),
                6.0,
                Color32::from_black_alpha(60),
            );
            p.rect_filled(seg, 6.0, rgb(92, 92, 98));
        } else if resp.hovered() {
            p.rect_filled(seg, 6.0, rgb(52, 52, 56));
        }
        p.text(
            seg.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            if selected { TEXT } else { TEXT2 },
        );
        if resp.clicked() && !selected {
            *value = *v;
            changed = true;
        }
        x += w;
    }
    changed
}

#[derive(Clone, Copy)]
pub enum Glyph {
    Play,
    Stop,
    Record,
    ToStart,
}

/// Round transport button with a drawn icon (no font glyphs needed).
pub fn transport_button(ui: &mut Ui, glyph: Glyph, active: bool, tint: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let p = ui.painter();
    let c = rect.center();
    let fill = if active {
        tint.gamma_multiply(0.28)
    } else if resp.hovered() {
        HOVER
    } else {
        raised()
    };
    p.circle_filled(c, 15.5, fill);
    if active {
        p.circle_stroke(c, 15.5, Stroke::new(1.0, tint.gamma_multiply(0.7)));
    }
    let icon = if active { tint } else { TEXT };
    match glyph {
        Glyph::Play => {
            let pts = vec![
                c + vec2(-4.0, -6.5),
                c + vec2(7.0, 0.0),
                c + vec2(-4.0, 6.5),
            ];
            p.add(egui::Shape::convex_polygon(pts, icon, Stroke::NONE));
        }
        Glyph::Stop => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(10.5)), 2.0, icon);
        }
        Glyph::Record => {
            p.circle_filled(c, 6.0, if active { RED } else { rgb(230, 80, 72) });
        }
        Glyph::ToStart => {
            p.rect_filled(
                Rect::from_center_size(c + vec2(-5.5, 0.0), vec2(2.0, 11.0)),
                0.5,
                icon,
            );
            let pts = vec![c + vec2(6.0, -6.0), c + vec2(6.0, 6.0), c + vec2(-3.5, 0.0)];
            p.add(egui::Shape::convex_polygon(pts, icon, Stroke::NONE));
        }
    }
    resp
}

/// Pill-shaped toggle used for toolbar options.
pub fn pill_toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let font = FontId::proportional(12.0);
    let w = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(label.to_string(), font.clone(), TEXT)
            .size()
            .x
    }) + 22.0;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let p = ui.painter();
    let fill = if *on {
        BLUE.gamma_multiply(0.85)
    } else if resp.hovered() {
        HOVER
    } else {
        raised()
    };
    p.rect_filled(rect, 12.0, fill);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if *on { Color32::WHITE } else { TEXT2 },
    );
    resp
}

/// Vertical stereo level meter with a green → yellow → red gradient.
pub fn meter(ui: &mut Ui, l: f32, r: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, LCD);
    for (i, v) in [l, r].into_iter().enumerate() {
        let x0 = rect.min.x + 2.0 + i as f32 * 5.5;
        let bar = Rect::from_min_max(pos2(x0, rect.min.y + 2.0), pos2(x0 + 4.0, rect.max.y - 2.0));
        let db = 20.0 * v.max(1e-6).log10();
        let frac = ((db + 60.0) / 66.0).clamp(0.0, 1.0);
        if frac <= 0.0 {
            continue;
        }
        let top = bar.max.y - frac * bar.height();
        let mut mesh = Mesh::default();
        // Gradient stops at -60 dB (bottom), -12 dB (yellow) and 0 dB (red); clipped to the level.
        let stops = [
            (0.0, GREEN),
            (48.0 / 66.0, YELLOW),
            (60.0 / 66.0, RED),
            (1.0, RED),
        ];
        for w in stops.windows(2) {
            let (f0, c0) = w[0];
            let (f1, c1) = w[1];
            if f0 >= frac {
                break;
            }
            let f1c = f1.min(frac);
            let c1c = lerp_color(c0, c1, (f1c - f0) / (f1 - f0));
            let y0 = bar.max.y - f0 * bar.height();
            let y1 = bar.max.y - f1c * bar.height();
            let base = mesh.vertices.len() as u32;
            for (pos, col) in [
                (pos2(bar.min.x, y0), c0),
                (pos2(bar.max.x, y0), c0),
                (pos2(bar.max.x, y1), c1c),
                (pos2(bar.min.x, y1), c1c),
            ] {
                mesh.colored_vertex(pos, col);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        p.add(mesh);
        p.line_segment(
            [pos2(bar.min.x, top), pos2(bar.max.x, top)],
            Stroke::new(1.0, Color32::from_white_alpha(120)),
        );
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// A rounded note/clip body with a soft top highlight.
pub fn block(p: &egui::Painter, r: Rect, radius: f32, fill: Color32, outline: Stroke) {
    p.rect_filled(r, radius, fill);
    if r.height() > 6.0 {
        let hl = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + (r.height() * 0.45).min(8.0)));
        p.rect_filled(
            hl,
            CornerRadius {
                nw: radius as u8,
                ne: radius as u8,
                sw: 0,
                se: 0,
            },
            Color32::from_white_alpha(28),
        );
    }
    p.rect_stroke(r, radius, outline, StrokeKind::Inside);
}

/// Position readout for the transport display.
pub fn lcd_text(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.label(
        egui::RichText::new(text)
            .font(FontId::monospace(size))
            .color(color),
    );
}

pub fn swatch(choice: Option<u8>) -> Option<Color32> {
    PALETTE.get(choice? as usize).copied()
}

pub fn color_picker(ui: &mut Ui, choice: &mut Option<u8>) {
    ui.horizontal_wrapped(|ui| {
        for (i, color) in PALETTE.iter().enumerate() {
            let button =
                egui::Button::new(if *choice == Some(i as u8) { "•" } else { " " }).fill(*color);
            if ui.add_sized([22., 22.], button).clicked() {
                *choice = Some(i as u8);
            }
        }
        if ui.small_button("Default").clicked() {
            *choice = None;
        }
    });
}

/// Shared channel badges keep the rack, inspector and piano roll in sync.
pub fn instrument_badge(inst: &crate::project::Instrument) -> (&'static str, &'static str) {
    use crate::project::Instrument;
    match inst {
        Instrument::Synth(_) => ("≈", "Synth"),
        Instrument::Slicer(_) => ("÷", "Slicer"),
        Instrument::Sampler(_) => ("◉", "Sampler"),
        Instrument::Plugin(_) => ("▣", "Audio Unit"),
    }
}
