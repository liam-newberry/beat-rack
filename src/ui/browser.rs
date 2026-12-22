use super::theme;
use crate::app::App;
use crate::kits;
use crate::project::{Instrument, MAX_CHANNELS, PluginParams, SamplerParams};
use crate::sounds::display_name;
use eframe::egui::{self, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
type Listing = Arc<[(PathBuf, bool)]>;

const MAX_DEPTH: usize = 8;

#[derive(Default)]
pub struct BrowserState {
    listing: HashMap<PathBuf, Listing>,
    matches: Option<(String, Arc<[String]>)>,
    /// A file path or "builtin:Kit/Sound".
    selected: Option<String>,
    cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    analyzing: Option<std::sync::mpsc::Receiver<crate::analysis::Estimate>>,
    estimate: Option<crate::analysis::Estimate>,
    query: String,
    favorites_only: bool,
    index: Vec<String>,
    indexed: Option<PathBuf>,
    scan: Option<std::sync::mpsc::Receiver<String>>,
}

/// File types the browser lists and the sampler loads (non-WAV audio is decoded with afconvert).
pub const SOUND_EXTS: &[&str] = &[
    "wav", "wave", "sfz", "flac", "aif", "aiff", "caf", "mp3", "m4a",
];

pub(crate) fn is_sound(p: &Path) -> bool {
    p.extension()
        .is_some_and(|e| SOUND_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Folders first, then sound files; hidden entries skipped. Cached until refresh.
fn entries(st: &mut BrowserState, dir: &Path) -> Listing {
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
            v.into()
        })
        .clone()
}

/// One selectable row: click to audition, double-click to load into the selected channel.
fn sound_row(app: &mut App, ui: &mut Ui, source: String, label: String) {
    let selected = app.browser.selected.as_deref() == Some(source.as_str());
    let r = ui.selectable_label(selected, label).on_hover_text(&source);
    r.context_menu(|ui| {
        if let Some(i) = app.settings.favorites.iter().position(|s| s == &source) {
            if ui.button("Remove from favorites").clicked() {
                app.settings.favorites.remove(i);
                app.settings.save();
                ui.close();
            }
        } else if ui.button("Add to favorites").clicked() {
            app.settings.favorites.push(source.clone());
            app.settings.save();
            ui.close();
        }
    });
    if r.clicked() {
        app.audition(&source);
        app.browser.selected = Some(source.clone());
        app.browser.estimate = None;
        app.browser.analyzing = None;
        if let Some(cancel) = app.browser.cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let sample = app.sample(&source);
        if sample.zones.is_empty() && sample.data.len() > 2 {
            let (tx, rx) = std::sync::mpsc::channel();
            app.browser.analyzing = Some(rx);
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            app.browser.cancel = Some(cancel.clone());
            std::thread::spawn(move || {
                _ = tx.send(crate::analysis::analyze(&sample, &cancel));
            });
        }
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
    for (path, is_dir) in list.iter() {
        let name = path
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().to_string());
        if *is_dir {
            egui::CollapsingHeader::new(format!("📁 {name}"))
                .id_salt(path)
                .show(ui, |ui| tree(app, ui, path, depth + 1));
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

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.browser.query)
                .hint_text("Search sounds")
                .desired_width((ui.available_width() - 57.).max(40.)),
        );
        if ui.small_button("×").on_hover_text("Clear search").clicked() {
            app.browser.query.clear();
        }
        ui.toggle_value(&mut app.browser.favorites_only, "★")
            .on_hover_text("Favorites only. Right-click a sound to add it.");
    });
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
        if let Some(rx) = &app.browser.analyzing {
            match rx.try_recv() {
                Ok(e) => {
                    app.browser.estimate = Some(e);
                    app.browser.analyzing = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.weak("Analyzing…");
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(_) => {
                    app.browser.analyzing = None;
                }
            }
        }
        if let Some(e) = &app.browser.estimate {
            ui.small(format!(
                "≈ {} · {}",
                e.bpm.map_or("BPM unknown".into(), |v| format!("{v} BPM")),
                e.key
            ))
            .on_hover_text(
                "Estimate from the first minute. Best with a steady loop or isolated melody.",
            );
            if let Some(bpm) = e.bpm
                && ui
                    .small_button("Set project BPM")
                    .on_hover_text("Set project tempo to the detected BPM")
                    .clicked()
            {
                app.project.bpm = bpm as f32;
            }
            if !e.melody.is_empty()
                && let Some(ch) = app.project.channels.get(app.sel_channel)
                && ui
                    .small_button("Melody → pattern")
                    .on_hover_text("Approximate single-note transcription on the selected channel")
                    .clicked()
            {
                let notes = e.notes(app.project.bpm);
                let len = notes
                    .last()
                    .map(|n| (n.start + n.len).ceil() as u32)
                    .unwrap_or(16);
                let mut pattern = crate::project::Pattern::new(
                    format!("{} melody", display_name(&sel)),
                    len.max(4),
                );
                pattern.notes.insert(ch.id, notes);
                app.project.patterns.push(pattern);
                app.set_pattern(app.project.patterns.len() - 1);
                app.view = crate::app::View::PianoRoll;
                app.status = "Created a melody pattern. Export Pattern as MIDI from File.".into();
            }
        }
        ui.add_space(4.0);
    }

    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            if app.browser.favorites_only || !app.browser.query.trim().is_empty() {
                results(app, ui, &root);
                return;
            }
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
                    app.browser.indexed = None;
                    app.browser.scan = None;
                }
                if ui.button("↻").on_hover_text("Refresh").clicked() {
                    app.browser.listing.clear();
                    app.browser.indexed = None;
                    app.browser.scan = None;
                }
                let name = root
                    .file_name()
                    .map_or("/".into(), |n| n.to_string_lossy().to_string());
                ui.label(name).on_hover_text(root.display().to_string());
            });
            tree(app, ui, &root, 0);
        });
}

/// Scan off the UI thread. A refresh drops the receiver, stopping the previous scan.
fn scan(root: &Path, depth: usize, tx: &std::sync::mpsc::SyncSender<String>) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return true;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth < MAX_DEPTH && !scan(&path, depth + 1, tx) {
            return false;
        }
        if kind.is_file()
            && is_sound(&path)
            && tx.send(path.to_string_lossy().into_owned()).is_err()
        {
            return false;
        }
    }
    true
}

fn results(app: &mut App, ui: &mut Ui, root: &Path) {
    let st = &mut app.browser;
    if !st.favorites_only && st.indexed.as_deref() != Some(root) {
        st.matches = None;
        st.index = kits::kit_names()
            .flat_map(|kit| {
                kits::sounds_in(kit)
                    .into_iter()
                    .map(move |sound| format!("builtin:{kit}/{sound}"))
            })
            .collect();
        let (tx, rx) = std::sync::mpsc::sync_channel(512);
        st.scan = Some(rx);
        st.indexed = Some(root.to_owned());
        let dir = root.to_owned();
        std::thread::spawn(move || scan(&dir, 0, &tx));
    }
    if !st.favorites_only
        && let Some(rx) = &st.scan
    {
        for _ in 0..512 {
            match rx.try_recv() {
                Ok(source) => st.index.push(source),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    st.scan = None;
                    st.index.sort();
                    st.matches = None;
                    break;
                }
            }
        }
        ui.weak("Scanning sounds…");
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(60));
    }
    let query = st.query.to_lowercase();
    let found = if st.favorites_only {
        matching(&app.settings.favorites, root, &query)
    } else {
        if st.scan.is_some() || st.matches.as_ref().is_none_or(|(old, _)| old != &query) {
            st.matches = Some((query.clone(), matching(&st.index, root, &query)));
        }
        st.matches.as_ref().unwrap().1.clone()
    };
    if found.is_empty() {
        ui.weak(if st.favorites_only {
            "No favorites here. Right-click a sound to add it."
        } else {
            "No matches yet."
        });
    }
    if found.len() > 200 {
        ui.weak("First 200 matches. Type more to narrow the list.");
    }
    for source in found.iter().take(200) {
        let label = source
            .strip_prefix("builtin:")
            .unwrap_or_else(|| {
                Path::new(source)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(source)
            })
            .to_string();
        ui.push_id(source, |ui| sound_row(app, ui, source.clone(), label));
    }
}

#[test]
fn search_skips_hidden_files_and_directory_cycles() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("Drums");
    std::fs::create_dir(&sub).unwrap();
    for name in ["Kick.WAV", "notes.txt", ".hidden.wav"] {
        std::fs::write(sub.join(name), []).unwrap();
    }
    std::os::unix::fs::symlink(dir.path(), sub.join("loop")).unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(32);
    assert!(scan(dir.path(), 0, &tx));
    assert_eq!(
        rx.try_iter().collect::<Vec<_>>(),
        [sub.join("Kick.WAV").to_string_lossy()]
    );
}

fn matching(choices: &[String], root: &Path, query: &str) -> Arc<[String]> {
    let words = query.split_whitespace().collect::<Vec<_>>();
    choices
        .iter()
        .filter(|s| {
            let name = s
                .strip_prefix("builtin:")
                .or_else(|| Path::new(s).strip_prefix(root).ok()?.to_str())
                .unwrap_or(s)
                .to_lowercase();
            words.iter().all(|word| name.contains(word))
        })
        .take(201)
        .cloned()
        .collect()
}

#[test]
fn search_combines_kit_or_folder_and_sound_names() {
    let sounds = vec![
        "builtin:Trap Hard/Kick".into(),
        "/Music/Soft/Kick.wav".into(),
        "/Music/Soft/Clap.wav".into(),
    ];
    let root = Path::new("/Music");
    assert_eq!(&*matching(&sounds, root, "kick soft"), &sounds[1..2]);
    assert_eq!(&*matching(&sounds, root, "trap kick"), &sounds[..1]);
}
