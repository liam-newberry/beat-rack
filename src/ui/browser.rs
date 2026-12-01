use super::theme;
use crate::app::App;
use crate::kits;
use crate::project::{Instrument, MAX_CHANNELS, PluginParams, SamplerParams};
use crate::sounds::display_name;
use eframe::egui::{self, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 8;

#[derive(Default)]
pub struct BrowserState {
    listing: HashMap<PathBuf, Vec<(PathBuf, bool)>>,
    /// A file path or "builtin:Kit/Sound".
    selected: Option<String>,
}

/// File types the browser lists and the sampler loads (non-WAV audio is decoded with afconvert).
pub const SOUND_EXTS: &[&str] = &[
    "wav", "wave", "sfz", "flac", "aif", "aiff", "caf", "mp3", "m4a",
];

fn is_sound(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| SOUND_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Folders first, then sound files; hidden entries skipped. Cached until refresh.
fn entries(st: &mut BrowserState, dir: &Path) -> Vec<(PathBuf, bool)> {
    st.listing
        .entry(dir.to_path_buf())
        .or_insert_with(|| {
            let mut v: Vec<(PathBuf, bool)> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    !p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                })
                .filter_map(|p| {
                    if p.is_dir() {
                        Some((p, true))
                    } else if is_sound(&p) {
                        Some((p, false))
                    } else {
                        None
                    }
                })
                .collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            v
        })
        .clone()
}

/// One selectable row: click to audition, double-click to load into the selected channel.
fn sound_row(app: &mut App, ui: &mut Ui, source: String, label: String) {
    let selected = app.browser.selected.as_deref() == Some(source.as_str());
    let r = ui.selectable_label(selected, label);
    if r.clicked() {
        app.audition(&source);
        app.browser.selected = Some(source.clone());
    }
    if r.double_clicked() {
        load_into_channel(app, &source);
    }
}

fn tree(app: &mut App, ui: &mut Ui, dir: &Path, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let list = entries(&mut app.browser, dir);
    if list.is_empty() && depth == 0 {
        ui.weak("No folders or sound files here.");
    }
    for (path, is_dir) in list {
        let name = path
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().to_string());
        if is_dir {
            egui::CollapsingHeader::new(format!("📁 {name}"))
                .id_salt(&path)
                .show(ui, |ui| tree(app, ui, &path, depth + 1));
        } else {
            sound_row(
                app,
                ui,
                path.to_string_lossy().to_string(),
                format!("♪ {name}"),
            );
        }
    }
}

fn load_into_channel(app: &mut App, source: &str) {
    if app.project.channels.is_empty() {
        app.project
            .add_channel("Sample", Instrument::Sampler(SamplerParams::new("")), 0);
    }
    let ch = app.sel_channel;
    if source.starts_with("builtin:") {
        app.set_source(ch, source);
    } else {
        app.set_sample(ch, Path::new(source));
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let root = app
        .settings
        .browser_root
        .clone()
        .map_or_else(|| home.join("Music"), PathBuf::from);

    if let Some(sel) = app.browser.selected.clone() {
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button("→ Channel")
                .on_hover_text("Load into the selected channel (or double-click)")
                .clicked()
            {
                load_into_channel(app, &sel);
            }
            if ui
                .add_enabled(
                    app.project.channels.len() < MAX_CHANNELS,
                    egui::Button::new("+ Channel").small(),
                )
                .clicked()
            {
                app.sel_channel = app.project.add_channel(
                    display_name(&sel),
                    Instrument::Sampler(SamplerParams::for_source(&sel)),
                    0,
                );
                load_into_channel(app, &sel);
            }
            // An instrument is many notes laid end to end; it only makes sense played from a channel.
            let clip_ok = !sel.starts_with(&format!("builtin:{}/", kits::INSTRUMENTS))
                && !sel.to_ascii_lowercase().ends_with(".sfz");
            if ui
                .add_enabled(clip_ok, egui::Button::new("+ Playlist").small())
                .on_hover_text("Add as an audio clip at the song start marker")
                .clicked()
            {
                let start = app.song_from;
                app.add_audio_clip(&sel, None, start as f64);
            }
        });
        ui.add_space(4.0);
    }

    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            theme::section(ui, "Built-in kits");
            for kit in kits::kit_names() {
                egui::CollapsingHeader::new(kit)
                    .id_salt(("kit", kit))
                    .show(ui, |ui| {
                        let hint = "Adds kick, 808, snare, clap, hats, rim and a percussion sound \
                            as channels";
                        if kit != kits::INSTRUMENTS
                            && ui
                                .small_button("Load kit into rack")
                                .on_hover_text(hint)
                                .clicked()
                        {
                            app.load_kit(kit);
                        }
                        for sound in kits::sounds_in(kit) {
                            sound_row(app, ui, format!("builtin:{kit}/{sound}"), sound.to_string());
                        }
                    });
            }

            ui.add_space(6.0);
            theme::section(ui, "Plugins");
            let instruments = app.plugin_list(crate::au::INSTRUMENT);
            let heading = format!("Audio Unit instruments ({})", instruments.len());
            egui::CollapsingHeader::new(heading).id_salt("au_inst").show(ui, |ui| {
            for (p, name) in instruments.iter() {
                let full = app.project.channels.len() >= MAX_CHANNELS;
                let button = egui::Button::new(name).frame(false);
                if ui.add_enabled(!full, button).on_hover_text("Add as a new channel").clicked() {
                    let short = name.rsplit(": ").next().unwrap_or(name).to_string();
                    let inst = Instrument::Plugin(PluginParams::new(name, *p));
                    app.sel_channel = app.project.add_channel(&short, inst, 0);
                    app.status = format!(
                        "Added {name}. Its parameters are in the channel panel on the right."
                    );
                }
            }
            ui.weak(
                "Install more (Vital, Surge XT, Serum…) and restart Beat Rack to see them here.",
            );
        });

            ui.add_space(6.0);
            theme::section(ui, "Your files");
            ui.horizontal(|ui| {
                if ui.button("Folder…").clicked()
                    && let Some(dir) = rfd::FileDialog::new().set_directory(&root).pick_folder()
                {
                    app.settings.browser_root = Some(dir.to_string_lossy().to_string());
                    app.settings.save();
                    app.browser.listing.clear();
                }
                if ui.button("↻").on_hover_text("Refresh").clicked() {
                    app.browser.listing.clear();
                }
                let name = root
                    .file_name()
                    .map_or("/".into(), |n| n.to_string_lossy().to_string());
                ui.label(name).on_hover_text(root.display().to_string());
            });
            tree(app, ui, &root, 0);
        });
}
