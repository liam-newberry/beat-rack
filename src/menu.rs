//! The native macOS menu bar. Clicks (and their shortcuts) arrive as string ids on a channel.

use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{
    AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
    Submenu,
};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};

pub struct NativeMenu {
    _menu: Menu,
    recent: Submenu,
    recent_items: Vec<MenuItem>,
    pub rec: CheckMenuItem,
    pub song: CheckMenuItem,
    pub metro: CheckMenuItem,
    pub count_in: CheckMenuItem,
    pub keys: CheckMenuItem,
    pub browser: CheckMenuItem,
    pub events: Receiver<String>,
}

const CMD: Modifiers = Modifiers::META;
const CMD_SHIFT: Modifiers = Modifiers::META.union(Modifiers::SHIFT);

fn item(id: &str, text: &str, accel: Option<(Modifiers, Code)>) -> MenuItem {
    MenuItem::with_id(id, text, true, accel.map(|(m, k)| Accelerator::new(m, k)))
}

fn check(id: &str, text: &str, accel: Option<(Modifiers, Code)>) -> CheckMenuItem {
    CheckMenuItem::with_id(
        id,
        text,
        true,
        false,
        accel.map(|(m, k)| Accelerator::new(m, k)),
    )
}

fn sep() -> PredefinedMenuItem {
    PredefinedMenuItem::separator()
}

impl NativeMenu {
    /// Installs the menu bar. Must run on the main thread after the app has launched.
    pub fn install(ctx: &egui::Context) -> Self {
        let (tx, events) = channel();
        let tx = Mutex::new(tx);
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            _ = tx.lock().map(|tx| tx.send(e.id.0));
            ctx.request_repaint();
        })));

        let about = AboutMetadata {
            name: Some(crate::APP_NAME.into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            copyright: Some(
                "© 2026 Liam Newberry · GPLv3 or later\nMP3 uses LAME © The LAME Project and contributors · LGPL\nSee Help → Licenses & Privacy.".into(),
            ),
            ..Default::default()
        };
        let app = Submenu::with_items(
            "Beat Rack",
            true,
            &[
                &PredefinedMenuItem::about(Some("About Beat Rack"), Some(about)),
                &sep(),
                &item(
                    "audio_settings",
                    "Audio && MIDI Settings…",
                    Some((CMD, Code::Comma)),
                ),
                &sep(),
                &PredefinedMenuItem::services(None),
                &sep(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &sep(),
                // Our own Quit, so unsaved changes are checked first.
                &item("quit", "Quit Beat Rack", Some((CMD, Code::KeyQ))),
            ],
        )
        .expect("app menu");

        let recent = Submenu::with_items("Open Recent", true, &[]).expect("recent menu");
        let demo_items: Vec<MenuItem> = crate::demos::SONGS
            .iter()
            .enumerate()
            .map(|(i, (title, _))| item(&format!("demo_{i}"), title, None))
            .collect();
        let demo_refs: Vec<&dyn IsMenuItem> =
            demo_items.iter().map(|m| m as &dyn IsMenuItem).collect();
        let demos = Submenu::with_items("Demo Songs", true, &demo_refs).expect("demos menu");
        let file = Submenu::with_items(
            "File",
            true,
            &[
                &item("new", "New", Some((CMD, Code::KeyN))),
                &item("open", "Open…", Some((CMD, Code::KeyO))),
                &recent,
                &item("template", "New from Template…", None),
                &item("backup", "Open Backup as Copy…", None),
                &demos,
                &sep(),
                &item("save", "Save", Some((CMD, Code::KeyS))),
                &item("save_as", "Save As…", Some((CMD_SHIFT, Code::KeyS))),
                &item("save_template", "Save as Template…", None),
                &item("relink", "Relink Missing Samples…", None),
                &item("collect", "Collect Samples Beside Project", None),
                &sep(),
                &item("export_song", "Export Song…", Some((CMD, Code::KeyE))),
                &item(
                    "export_pattern",
                    "Export Pattern…",
                    Some((CMD_SHIFT, Code::KeyE)),
                ),
                &item("export_channels", "Export Individual Channels…", None),
                &item("export_stems", "Export Stems…", None),
                &item("export_m4a", "Export Song as AAC (.m4a)…", None),
                &item("export_flac", "Export Song as FLAC…", None),
                &item("export_mp3", "Export Song as MP3…", None),
                &sep(),
                &item("import_midi", "Import MIDI…", None),
                &item("export_song_midi", "Export Song as MIDI…", None),
                &item("export_midi", "Export Pattern as MIDI…", None),
            ],
        )
        .expect("file menu");

        let edit = Submenu::with_items(
            "Edit",
            true,
            &[
                &item("undo", "Undo", Some((CMD, Code::KeyZ))),
                &item("redo", "Redo", Some((CMD_SHIFT, Code::KeyZ))),
                &sep(),
                &item("cut", "Cut", Some((CMD, Code::KeyX))),
                &item("copy", "Copy", Some((CMD, Code::KeyC))),
                &item("paste", "Paste", Some((CMD, Code::KeyV))),
                &item("duplicate", "Duplicate", Some((CMD, Code::KeyD))),
                &item("delete", "Delete", None),
                &sep(),
                &item("select_all", "Select All", Some((CMD, Code::KeyA))),
            ],
        )
        .expect("edit menu");

        let browser = check("toggle_browser", "Show Browser", None);
        let view = Submenu::with_items(
            "View",
            true,
            &[
                &item(
                    "view_playlist",
                    "Playlist",
                    Some((Modifiers::empty(), Code::F5)),
                ),
                &item(
                    "view_rack",
                    "Channel Rack",
                    Some((Modifiers::empty(), Code::F6)),
                ),
                &item(
                    "view_piano",
                    "Piano Roll",
                    Some((Modifiers::empty(), Code::F7)),
                ),
                &item("view_mixer", "Mixer", Some((Modifiers::empty(), Code::F9))),
                &sep(),
                &browser,
                &item("patterns_panel", "Toggle Left Panel", None),
                &item("inspector_panel", "Toggle Inspector", None),
                &item("focus_layout", "Focus Layout", None),
                &item("reset_layout", "Restore Panels and Zoom", None),
                &item("float_mixer", "Detach / Dock Mixer", None),
                &item("studio", "Studio Tools…", None),
                &sep(),
                &PredefinedMenuItem::fullscreen(None),
            ],
        )
        .expect("view menu");

        let (rec, song, metro, count_in, keys) = (
            check("rec", "Record", Some((CMD, Code::KeyR))),
            check("song_mode", "Song Mode", None),
            check("metro", "Metronome", None),
            check("count_in", "Count-in", None),
            check("keys", "Typing Keyboard Piano", None),
        );
        let transport = Submenu::with_items(
            "Transport",
            true,
            &[
                &item("play", "Play / Stop", None),
                &rec,
                &sep(),
                &song,
                &metro,
                &count_in,
                &sep(),
                &keys,
            ],
        )
        .expect("transport menu");

        let window = Submenu::with_items(
            "Window",
            true,
            &[
                &PredefinedMenuItem::minimize(None),
                &PredefinedMenuItem::zoom(None),
                &sep(),
                &PredefinedMenuItem::bring_all_to_front(None),
            ],
        )
        .expect("window menu");
        let help = Submenu::with_items(
            "Help",
            true,
            &[
                &item("help_guide", "User Guide", Some((CMD_SHIFT, Code::Slash))),
                &item("welcome", "Welcome and Templates…", None),
                &item("tour", "Quick Start…", None),
                &item("updates", "Check for Updates…", None),
                &item("help_readme", "Online Documentation", None),
                &item("help_shortcuts", "Keyboard Shortcuts", None),
                &item("feedback", "Report a Beta Issue…", None),
                &item("legal", "Licenses && Privacy…", None),
                &item("help_log", "Show Log in Finder", None),
            ],
        )
        .expect("help menu");

        let menu = Menu::with_items(&[&app, &file, &edit, &view, &transport, &window, &help])
            .expect("menu bar");
        menu.init_for_nsapp();
        window.set_as_windows_menu_for_nsapp();
        help.set_as_help_menu_for_nsapp();
        NativeMenu {
            _menu: menu,
            recent,
            recent_items: vec![],
            rec,
            song,
            metro,
            count_in,
            keys,
            browser,
            events,
        }
    }

    /// Rebuilds File → Open Recent; item ids are `recent:<index>`.
    pub fn set_recent(&mut self, paths: &[String]) {
        for it in self.recent_items.drain(..) {
            _ = self.recent.remove(&it);
        }
        for (i, p) in paths.iter().enumerate() {
            let name = std::path::Path::new(p)
                .file_stem()
                .map_or(p.clone(), |n| n.to_string_lossy().to_string());
            let it = item(&format!("recent:{i}"), &name, None);
            _ = self.recent.append(&it);
            self.recent_items.push(it);
        }
        if paths.is_empty() {
            let it = MenuItem::new("No Recent Projects", false, None);
            _ = self.recent.append(&it);
            self.recent_items.push(it);
        }
    }
}
