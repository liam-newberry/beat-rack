use crate::app::App;
use crate::project::{Instrument, MAX_CHANNELS, SamplerParams};
use eframe::egui::{self, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 8;

#[derive(Default)]
pub struct BrowserState {
    listing: HashMap<PathBuf, Vec<(PathBuf, bool)>>,
    selected: Option<PathBuf>,
}

fn is_wav(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("wave"))
}

/// Folders first, then WAV files; hidden entries skipped. Cached until refresh.
fn entries(st: &mut BrowserState, dir: &Path) -> Vec<(PathBuf, bool)> {
    st.listing
        .entry(dir.to_path_buf())
        .or_insert_with(|| {
            let mut v: Vec<(PathBuf, bool)> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
                .filter_map(|p| if p.is_dir() { Some((p, true)) } else if is_wav(&p) { Some((p, false)) } else { None })
                .collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            v
        })
        .clone()
}

fn tree(app: &mut App, ui: &mut Ui, dir: &Path, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let list = entries(&mut app.browser, dir);
    if list.is_empty() && depth == 0 {
        ui.weak("No folders or WAV files here.");
    }
    for (path, is_dir) in list {
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
        if is_dir {
            egui::CollapsingHeader::new(format!("📁 {name}")).id_salt(&path).show(ui, |ui| tree(app, ui, &path, depth + 1));
            continue;
        }
        let selected = app.browser.selected.as_deref() == Some(path.as_path());
        let r = ui.selectable_label(selected, format!("♪ {name}"));
        if r.clicked() {
            app.browser.selected = Some(path.clone());
            app.audition(&path);
        }
        if r.double_clicked() {
            load_into_channel(app, &path);
        }
    }
}

fn load_into_channel(app: &mut App, path: &Path) {
    if app.project.channels.is_empty() {
        app.project.add_channel("Sample", Instrument::Sampler(SamplerParams::new("")), 0);
    }
    app.set_sample(app.sel_channel, path);
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let root = app.settings.browser_root.clone().map_or_else(|| home.join("Music"), PathBuf::from);
    ui.horizontal(|ui| {
        if ui.button("Folder…").clicked() {
            if let Some(dir) = rfd::FileDialog::new().set_directory(&root).pick_folder() {
                app.settings.browser_root = Some(dir.to_string_lossy().to_string());
                app.save_settings();
                app.browser.listing.clear();
            }
        }
        if ui.button("↻").on_hover_text("Refresh").clicked() {
            app.browser.listing.clear();
        }
        ui.label(root.file_name().map_or("/".into(), |n| n.to_string_lossy().to_string())).on_hover_text(root.display().to_string());
    });

    if let Some(sel) = app.browser.selected.clone() {
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("→ Channel").on_hover_text("Load into the selected channel (or double-click)").clicked() {
                load_into_channel(app, &sel);
            }
            if ui.add_enabled(app.project.channels.len() < MAX_CHANNELS, egui::Button::new("+ Channel").small()).clicked() {
                let name = sel.file_stem().map_or("Sample".into(), |n| n.to_string_lossy().to_string());
                app.sel_channel = app.project.add_channel(name, Instrument::Sampler(SamplerParams::new("")), 0);
                app.set_sample(app.sel_channel, &sel);
            }
            if ui.small_button("+ Playlist").on_hover_text("Add as an audio clip at the song start marker").clicked() {
                let start = app.song_from;
                app.add_audio_clip(&sel, None, start);
            }
        });
    }
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| tree(app, ui, &root, 0));
}
