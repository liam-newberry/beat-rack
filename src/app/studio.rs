//! Performance and project tools. Session snapshots stay outside the project and undo history.
use super::{App, View};
use crate::project::{MixerTrack, Note, Pattern};
use crate::ui::theme;
use eframe::egui::{self, Key, Ui};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

pub const TABS: [&str; 6] = [
    "Pads",
    "Variations",
    "Routing",
    "Statistics",
    "Quick start",
    "Diagnostics",
];
const KEYS: [Key; 16] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Q,
    Key::W,
    Key::E,
    Key::R,
    Key::A,
    Key::S,
    Key::D,
    Key::F,
    Key::Z,
    Key::X,
    Key::C,
    Key::V,
];

#[derive(Default)]
pub(super) struct Studio {
    pub open: bool,
    pub tab: usize,
    bank: usize,
    seed: u32,
    elapsed: Duration,
    last: Option<Instant>,
    pub ab: std::collections::HashMap<usize, MixerTrack>,
    check: Option<Receiver<Result<String, String>>>,
    update: String,
    lesson: usize,
}

fn variation(pattern: &Pattern, seed: u32) -> Pattern {
    let mut result = pattern.clone();
    result.name = format!("{} · take {seed}", pattern.name);
    let mut state = seed.wrapping_mul(7919) | 1;
    for notes in result.notes.values_mut() {
        let mut fills = vec![];
        for n in notes.iter_mut() {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            n.vel = (n.vel * (0.78 + (state >> 24) as f32 / 640.)).clamp(0.05, 1.);
            if state.is_multiple_of(5) && n.len <= 1. && n.start + 1.5 <= pattern.len as f64 {
                let mut echo = *n;
                echo.start += 1.;
                echo.len = echo.len.min(0.5);
                echo.vel *= 0.65;
                fills.push(echo);
            }
        }
        for fill in fills {
            if !notes.iter().any(|n| {
                n.key == fill.key && n.start < fill.start + fill.len && n.start + n.len > fill.start
            }) {
                notes.push(fill);
            }
        }
        notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    result
}

impl App {
    pub fn compare_strip(&mut self, ui: &mut Ui, t: usize) {
        ui.horizontal(|ui| {
            if ui
                .small_button("Store A")
                .on_hover_text("Remember this track’s level, pan and effects for this session")
                .clicked()
            {
                self.capture_plugin_state();
                self.studio.ab.insert(t, self.project.mixer[t].clone());
                self.status = "A stored. Edit the mix, then swap A/B to compare.".into();
            }
            if ui
                .add_enabled(
                    self.studio.ab.contains_key(&t),
                    egui::Button::new("Swap A/B").small(),
                )
                .clicked()
            {
                self.swap_strip(t);
            }
        });
    }
    pub(super) fn swap_strip(&mut self, t: usize) {
        self.capture_plugin_state();
        let was = self.project.clone();
        let Some(memory) = self.studio.ab.get_mut(&t) else {
            return;
        };
        let track = &mut self.project.mixer[t];
        std::mem::swap(&mut track.vol, &mut memory.vol);
        std::mem::swap(&mut track.pan, &mut memory.pan);
        std::mem::swap(&mut track.fx, &mut memory.fx);
        self.restore_plugins(&was);
        self.status = "Swapped mixer settings. Swap again to return.".into();
    }
    pub(super) fn studio_open(&mut self, tab: usize) {
        self.studio.tab = tab;
        self.studio.open = true;
    }
    pub(super) fn pad_keys(&mut self, ctx: &egui::Context) -> bool {
        if !self.studio.open || self.studio.tab != 0 {
            return false;
        }
        for (i, key) in KEYS.iter().enumerate() {
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, *key)) {
                self.hit_pad(i);
            }
        }
        true
    }
    fn hit_pad(&mut self, i: usize) {
        let ch = self.studio.bank * 16 + i;
        let Some(channel) = self.project.channels.get(ch) else {
            return;
        };
        let id = channel.id;
        self.preview(ch, 60);
        if self.recording && self.playing && !self.song_mode {
            let len = self.project.patterns[self.cur_pattern].len.max(1) as f64;
            let step = self.shared.pos().round().rem_euclid(len);
            let notes = self.pattern().notes.entry(id).or_default();
            if !notes.iter().any(|n| n.start == step && n.key == 60) {
                notes.push(Note::new(step, 1., 60, 0.8));
            }
        }
    }

    fn pads(&mut self, ui: &mut Ui) {
        ui.label(
            "Play with the keys shown. Record in Pattern mode to capture hits on the nearest step.",
        );
        let banks = self.project.channels.len().div_ceil(16).max(1);
        self.studio.bank = self.studio.bank.min(banks - 1);
        ui.horizontal_wrapped(|ui| {
            for i in 0..banks {
                ui.selectable_value(&mut self.studio.bank, i, format!("Bank {}", i + 1));
            }
        });
        egui::Grid::new("pads").spacing([6., 6.]).show(ui, |ui| {
            for (i, key) in KEYS.iter().enumerate() {
                let index = self.studio.bank * 16 + i;
                let channel = self.project.channels.get(index);
                let label = format!(
                    "{}\n{}",
                    key.name(),
                    channel.map_or("—", |ch| ch.name.as_str())
                );
                let held = ui.input(|input| input.key_down(*key));
                let color = theme::color_for(index);
                let button = egui::Button::new(label)
                    .truncate()
                    .min_size(egui::vec2(115., 58.))
                    .fill(if held {
                        color.gamma_multiply(0.6)
                    } else {
                        theme::card_fill()
                    })
                    .stroke(egui::Stroke::new(1.5, color));
                let response = ui.add_enabled(channel.is_some(), button);
                if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed())
                {
                    self.hit_pad(i);
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
    }

    fn variations(&mut self, ui: &mut Ui) {
        let p = &self.project.patterns[self.cur_pattern];
        ui.label(format!("Source: {}", p.name));
        ui.label(
            "Vary accents and add occasional quiet repeats on short hits. The \
             original pattern stays intact.",
        );
        let ready = !self.recording && p.notes.values().any(|n| !n.is_empty());
        if ui
            .add_enabled(ready, egui::Button::new("Create variation"))
            .on_disabled_hover_text("Select a pattern with notes and turn Record off.")
            .clicked()
        {
            self.studio.seed = self.studio.seed.wrapping_add(1);
            let next = variation(p, self.studio.seed);
            self.project.patterns.push(next);
            self.set_pattern(self.project.patterns.len() - 1);
            self.view = View::Rack;
            self.set_song_mode(false);
        }
    }

    fn routing(&mut self, ui: &mut Ui) {
        ui.label("Select an insert to edit it in the mixer. Arrows show outputs and sends.");
        let p = &self.project;
        egui::Grid::new("route-map").striped(true).show(ui, |ui| {
            for (i, track) in p.mixer.iter().enumerate() {
                let channels = p
                    .channels
                    .iter()
                    .filter(|c| c.track == i)
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let clips = p
                    .playlist
                    .iter()
                    .filter(|c| c.audio.as_ref().is_some_and(|a| a.track == i))
                    .count();
                ui.vertical(|ui| {
                    ui.set_max_width(175.);
                    if !channels.is_empty() {
                        ui.label(channels);
                    }
                    if clips > 0 {
                        ui.small(format!("{clips} audio clips"));
                    }
                });
                if ui
                    .selectable_label(i == self.sel_track, format!("{} {}", i, track.name))
                    .clicked()
                {
                    self.sel_track = i;
                    if !self.detached_mixer {
                        self.view = View::Mixer;
                    }
                }
                ui.vertical(|ui| {
                    if i == 0 {
                        ui.strong("→ Output");
                    } else if let Some(dest) = p.mixer.get(track.route) {
                        ui.label(format!("→ {}", dest.name));
                    }
                    for &(dest, amount) in &track.sends {
                        if let Some(target) = p.mixer.get(dest) {
                            ui.colored_label(
                                theme::TEAL,
                                format!("↗ {} {:.0}%", target.name, amount * 100.),
                            );
                        }
                    }
                });
                ui.end_row();
            }
        });
    }

    fn report(&self) -> String {
        let p = &self.project;
        format!(
            "Beat Rack {} · {} {}\nSample rate: {:.0} Hz · buffer: {:?} · output \
             active: {}\nAudio load: {:.1}% · safe mode: {}\nChannels: {} · \
             clips: {} · effects: {} · pending sample loads: {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.sr,
            self.settings.buffer_size,
            self.audio_ok,
            self.shared.load() * 100.,
            crate::au::safe_mode(),
            p.channels.len(),
            p.playlist.len(),
            p.mixer.iter().map(|t| t.fx.len()).sum::<usize>(),
            self.loading.len()
        )
    }

    pub(super) fn check_updates(&mut self) {
        self.studio_open(5);
        if self.studio.check.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.studio.check = Some(rx);
        self.studio.update = "Checking GitHub releases…".into();
        std::thread::spawn(move || {
            let result = std::process::Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--fail",
                    "--silent",
                    "--max-time",
                    "12",
                    "--max-filesize",
                    "4194304",
                    "-A",
                    "Beat-Rack-update-check",
                    "https://api.github.com/repos/liam-newberry/beat-rack/releases?per_page=30",
                ])
                .output()
                .map_err(|e| e.to_string())
                .and_then(|out| {
                    if out.status.success() {
                        release_status(&out.stdout)
                    } else {
                        Err(
                            "GitHub releases unavailable. Check the connection or repository \
                             access."
                                .into(),
                        )
                    }
                });
            _ = tx.send(result);
        });
    }
    fn diagnostics(&mut self, ui: &mut Ui) {
        use std::sync::atomic::Ordering;
        let report = format!(
            "{}\nDevice xruns: {} · late output buffers: {} · lost input blocks: \
             {} · monitor underruns: {}",
            self.report(),
            self.shared.xruns.load(Ordering::Relaxed),
            self.shared.late_buffers.load(Ordering::Relaxed),
            self.shared.dropped_input.load(Ordering::Relaxed),
            self.shared.monitor_underruns.load(Ordering::Relaxed)
        );
        if ui.button("Reset audio counters").clicked() {
            for count in [
                &self.shared.xruns,
                &self.shared.late_buffers,
                &self.shared.dropped_input,
                &self.shared.monitor_underruns,
            ] {
                count.store(0, Ordering::Relaxed);
            }
        }
        ui.label(&report);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy diagnostics").clicked() {
                ui.ctx().copy_text(report);
                self.status = "Diagnostics copied. Review before sharing.".into();
            }
            ui.hyperlink_to(
                "Open beta report on GitHub",
                "https://github.com/liam-newberry/beat-rack/issues/new?template=beta.yml",
            )
            .on_hover_text(
                "Opens a public issue form in your browser. Nothing is submitted automatically.",
            );
        });
        ui.weak(
            "No file names or project contents are included. Help → Show Log in \
             Finder opens the full local log.",
        );
        ui.separator();
        if ui.button("Check GitHub releases").clicked() {
            self.check_updates();
        }
        if let Some(rx) = &self.studio.check {
            match rx.try_recv() {
                Ok(r) => {
                    self.studio.update = r.unwrap_or_else(|e| e);
                    self.studio.check = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(200))
                }
                Err(_) => {
                    self.studio.check = None;
                    self.studio.update = "Update check stopped.".into();
                }
            }
        }
        ui.label(&self.studio.update);
        ui.hyperlink_to(
            "View releases",
            "https://github.com/liam-newberry/beat-rack/releases",
        );
    }
    fn stats(&self, ui: &mut Ui) {
        let p = &self.project;
        let secs = self.studio.elapsed.as_secs();
        let length = p.secs_between(0., p.song_len()).max(0.) as u64;
        let notes: usize = p
            .patterns
            .iter()
            .flat_map(|p| p.notes.values())
            .map(Vec::len)
            .sum();
        let sources: std::collections::HashSet<_> = p
            .channels
            .iter()
            .filter_map(|c| c.inst.source())
            .chain(
                p.playlist
                    .iter()
                    .filter_map(|c| c.audio.as_ref().map(|a| a.source.as_str())),
            )
            .filter(|s| !s.is_empty())
            .collect();
        let bytes = self
            .cache
            .values()
            .map(|s| (s.data.len() + s.right.len()) * 4)
            .sum::<usize>();
        egui::Grid::new("stats").spacing([32., 10.]).show(ui, |ui| {
            for (name, value) in [
                (
                    "Active session",
                    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
                ),
                ("Arrangement", format!("{}:{:02}", length / 60, length % 60)),
                ("Channels", p.channels.len().to_string()),
                ("Patterns", p.patterns.len().to_string()),
                ("Notes in patterns", notes.to_string()),
                ("Playlist clips", p.playlist.len().to_string()),
                ("Unique sounds", sources.len().to_string()),
                (
                    "Sample cache",
                    format!("{:.1} MiB", bytes as f64 / 1048576.),
                ),
            ] {
                ui.label(name);
                ui.strong(value);
                ui.end_row();
            }
        });
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
    fn walkthrough(&mut self, ui: &mut Ui) {
        const STEPS: [(&str, &str, View); 4] = [
            (
                "Make a beat",
                "Click steps in the rack. If it is empty, add a channel first.",
                View::Rack,
            ),
            (
                "Write notes",
                "Choose a channel and draw a note. Drag its right edge to change its length.",
                View::PianoRoll,
            ),
            (
                "Arrange",
                "Select your pattern on the left and click in a track to place it.",
                View::Playlist,
            ),
            (
                "Mix and export",
                "Set levels, then use File → Export Song to render your arrangement.",
                View::Mixer,
            ),
        ];
        let i = self.studio.lesson;
        let (title, hint, view) = STEPS[i];
        ui.heading(format!("{} / 4   {title}", i + 1));
        ui.label(hint);
        ui.horizontal(|ui| {
            if ui.button("Show me").clicked() {
                self.view = view;
            }
            if ui.add_enabled(i > 0, egui::Button::new("Back")).clicked() {
                self.studio.lesson = i.saturating_sub(1);
                self.view = STEPS[self.studio.lesson].2;
            }
            if i < 3 {
                if ui.button("Next").clicked() {
                    self.studio.lesson += 1;
                    self.view = STEPS[i + 1].2;
                }
            } else if ui.button("Finish").clicked() {
                self.studio.lesson = 0;
                self.studio.open = false;
            }
        });
    }
    pub(super) fn studio_window(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(last) = self.studio.last.replace(now)
            && (self.playing || ctx.input(|i| i.focused))
        {
            self.studio.elapsed += now.duration_since(last).min(Duration::from_secs(3));
        }
        if !self.studio.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Studio tools")
            .open(&mut open)
            .default_size([570., 460.])
            .resizable(true)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (i, title) in TABS.iter().enumerate() {
                        ui.selectable_value(&mut self.studio.tab, i, *title);
                    }
                });
                ui.separator();
                match self.studio.tab {
                    0 => self.pads(ui),
                    1 => self.variations(ui),
                    2 => self.routing(ui),
                    3 => self.stats(ui),
                    4 => self.walkthrough(ui),
                    _ => self.diagnostics(ui),
                }
            });
        self.studio.open &= open;
    }
}

fn release_status(bytes: &[u8]) -> Result<String, String> {
    let releases: Vec<serde_json::Value> =
        serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let latest = releases
        .iter()
        .filter(|r| r["draft"] != true)
        .filter_map(|r| {
            semver::Version::parse(r["tag_name"].as_str()?.trim_start_matches('v')).ok()
        })
        .max();
    Ok(match latest {
        Some(v) if v > current => format!("Version {v} is available."),
        Some(_) => "No newer release found.".into(),
        None => "No published versions found.".into(),
    })
}

#[test]
fn update_order_ignores_drafts_and_compares_versions_numerically() {
    let releases = br#"[{"tag_name":"v2.0.0-beta.9"},{"tag_name":"v2.0.0-beta.10"},
        {"tag_name":"v3.0.0","draft":true}]"#;
    let result = release_status(releases).unwrap();
    assert!(result.contains("beta.10"));
}

#[test]
fn variations_preserve_source_and_stay_in_time() {
    let mut p = Pattern::new("test", 16);
    p.notes.insert(
        1,
        (0..16).map(|i| Note::new(i as f64, 0.5, 60, 0.8)).collect(),
    );
    let v = variation(&p, 1);
    assert_ne!(p.name, v.name);
    assert_eq!(p.notes[&1].len(), 16);
    assert!(
        v.notes[&1]
            .iter()
            .all(|n| n.start + n.len <= 16. && n.vel > 0. && n.vel <= 1.)
    );
}
