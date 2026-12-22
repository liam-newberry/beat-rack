//! The User Guide window (Learn and Reference tabs) and the first-launch welcome card.

use super::App;
use crate::guide::{self, LESSONS, Node, REFERENCE};
use crate::ui::theme;
use eframe::egui::{self, RichText};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Tab {
    #[default]
    Learn,
    Reference,
}

#[derive(Default)]
pub(super) struct GuideState {
    pub(super) tab: Tab,
    lesson: usize,
    lesson_query: String,
    last_search: String,
    lesson_hits: Vec<usize>,
    pub(super) query: String,
    /// The reference entry being read, and the path it sits under.
    entry: Option<(String, &'static Node)>,
}

const LIST_W: f32 = 230.0;
const PAGE_W: f32 = 520.0;

const WELCOME: &str = "New to Beat Rack? Quick Start walks you through the editors. Open the guide for step-by-step lessons and shortcuts.";

impl App {
    pub fn open_guide(&mut self) {
        self.show_guide = true;
        self.mark_welcome_seen();
    }

    fn mark_welcome_seen(&mut self) {
        self.show_welcome = false;
        if !self.settings.welcome_seen {
            self.settings.welcome_seen = true;
            self.settings.save();
        }
    }

    pub(super) fn welcome_window(&mut self, ctx: &egui::Context) {
        if !self.show_welcome {
            return;
        }
        let mut recent = None;
        let mut demo = None;
        let mut forget = None;
        let (mut open_guide, mut later) = (false, false);
        egui::Window::new(format!("Welcome to {}", crate::APP_NAME))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(476.);
                ui.spacing_mut().item_spacing = egui::vec2(8., 8.);
                theme::section(ui, "Start a project");
                ui.horizontal(|ui| {
                    for (title, hint) in [
                        ("Beat starter", "Trap Hard kit and lead synth"),
                        ("Keys", "Write chords on electric keys"),
                        ("Pad", "Start a spacious synth part"),
                    ] {
                        let button = egui::Button::new(RichText::new(title).strong().size(15.))
                            .corner_radius(8.);
                        if ui
                            .add_sized([148., 54.], button)
                            .on_hover_text(hint)
                            .clicked()
                        {
                            if title == "Beat starter" {
                                self.new_file();
                            } else {
                                self.start_keys(title);
                            }
                            later = !self.show_welcome;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Open project…").clicked() {
                        self.open();
                        later = !self.show_welcome;
                    }
                    if ui
                        .button("My templates…")
                        .on_hover_text("Open a project as a new untitled copy")
                        .clicked()
                    {
                        self.open_copy(false);
                        later = !self.show_welcome;
                    }
                    ui.menu_button("Demo songs", |ui| {
                        for &(name, build) in &crate::demos::SONGS {
                            if ui.button(name).clicked() {
                                demo = Some((name, build));
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text("Explore ten complete arrangements built in Beat Rack");
                });
                ui.separator();
                ui.label(RichText::new(WELCOME).color(theme::TEXT2));
                ui.add_space(8.0);
                if !self.settings.recent.is_empty() {
                    ui.strong("Recent projects");
                    for path in self.settings.recent.iter().take(4) {
                        let file = std::path::Path::new(path);
                        let name = file.file_name().unwrap_or_default().to_string_lossy();
                        ui.horizontal(|ui| {
                            if ui
                                .small_button("×")
                                .on_hover_text("Remove from Recent without deleting the file")
                                .clicked()
                            {
                                forget = Some(path.clone());
                            }
                            let label =
                                egui::Label::new(RichText::new(name.as_ref()).color(theme::BLUE))
                                    .truncate()
                                    .sense(egui::Sense::click());
                            if ui.add(label).on_hover_text(path).clicked() {
                                recent = Some(file.to_owned());
                            }
                        });
                    }
                    ui.separator();
                }
                ui.checkbox(&mut self.welcome_never, "Don't show this again");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    open_guide = ui.button("Open the User Guide").clicked();
                    if ui.button("Quick Start").clicked() {
                        self.studio_open(4);
                        later = true;
                    }
                    later |= ui.button("Maybe later").clicked();
                    if ui.button("Privacy").clicked() {
                        self.show_legal = true;
                        later = true;
                    }
                });
            });
        if let Some(path) = forget {
            self.settings.recent.retain(|p| p != &path);
            self.settings.save();
            self.refresh_recent_menu();
        }
        if let Some((name, build)) = demo {
            self.load_demo(build, name);
            later = !self.show_welcome;
        }
        if let Some(path) = recent
            && self.confirm_discard()
        {
            self.open_path(path);
            later = !self.show_welcome;
        }
        if open_guide {
            self.open_guide();
        } else if later {
            self.show_welcome = false;
            if self.welcome_never {
                self.mark_welcome_seen();
            }
        }
    }

    pub(super) fn guide_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_guide;
        egui::Window::new("User Guide")
            .open(&mut open)
            .resizable(false)
            .fixed_size([LIST_W + PAGE_W + 40.0, 470.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let g = &mut self.guide;
                ui.horizontal(|ui| {
                    theme::segmented(
                        ui,
                        &mut g.tab,
                        &[(Tab::Learn, "Learn"), (Tab::Reference, "Reference")],
                    );
                    if g.tab == Tab::Learn {
                        ui.add(
                            egui::TextEdit::singleline(&mut g.lesson_query)
                                .hint_text("Search lessons")
                                .desired_width(220.),
                        );
                    } else {
                        ui.add(
                            egui::TextEdit::singleline(&mut g.query)
                                .hint_text("Search features")
                                .desired_width(220.0),
                        );
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(LIST_W, 400.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt((
                                    "guide_list",
                                    g.tab == Tab::Learn,
                                    g.lesson_query.as_str(),
                                ))
                                .max_height(400.0)
                                .show(ui, |ui| match g.tab {
                                    Tab::Learn => lesson_list(g, ui),
                                    Tab::Reference => reference_list(g, ui),
                                });
                        },
                    );
                    ui.separator();
                    // A horizontal layout doesn't wrap, so the page gets a column of fixed width.
                    ui.allocate_ui_with_layout(
                        egui::vec2(PAGE_W, 400.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt((
                                    "guide_page",
                                    g.tab == Tab::Learn,
                                    g.lesson,
                                    g.entry.as_ref().map(|e| e.0.as_str()),
                                ))
                                .max_height(400.0)
                                .show(ui, |ui| {
                                    ui.set_width(PAGE_W - 16.0);
                                    match g.tab {
                                        Tab::Learn if g.lesson_hits.is_empty() => {
                                            ui.weak("Try a shorter search or clear the filter.");
                                        }
                                        Tab::Learn => lesson_page(g.lesson, ui),
                                        Tab::Reference => entry_page(g, ui),
                                    }
                                });
                        },
                    );
                });
            });
        self.show_guide = open;
    }
}

fn lesson_list(g: &mut GuideState, ui: &mut egui::Ui) {
    let query = g.lesson_query.trim().to_lowercase();
    let changed = query != g.last_search;
    if changed || query.is_empty() && g.lesson_hits.is_empty() {
        let mut hits = Vec::new();
        for (i, l) in LESSONS.iter().enumerate() {
            let rank = if query.is_empty() || l.title.eq_ignore_ascii_case(&query) {
                0
            } else if l.title.to_lowercase().contains(&query) {
                1
            } else if l.body.to_lowercase().contains(&query) {
                2
            } else {
                continue;
            };
            hits.push((rank, i));
        }
        hits.sort_unstable();
        g.lesson_hits = hits.into_iter().map(|(_, i)| i).collect();
        if !query.is_empty()
            && let Some(&first) = g.lesson_hits.first()
        {
            g.lesson = first;
        }
        g.last_search = query;
    }
    if g.lesson_hits.is_empty() {
        ui.weak("No matching lessons.");
        if ui.small_button("Clear search").clicked() {
            g.lesson_query.clear();
        }
    }
    for &i in &g.lesson_hits {
        let l = &LESSONS[i];
        let text = format!("{}. {}", i + 1, l.title);
        if ui.selectable_label(g.lesson == i, text).clicked() {
            g.lesson = i;
        }
    }
}

fn lesson_page(i: usize, ui: &mut egui::Ui) {
    let l = &LESSONS[i.min(LESSONS.len() - 1)];
    ui.heading(l.title);
    ui.add_space(6.0);
    for block in l.body.split("\n\n") {
        markup(ui, block);
        ui.add_space(8.0);
    }
}

/// One blank-line-separated block of lesson text: numbered steps, bullets, a tip or a paragraph.
fn markup(ui: &mut egui::Ui, block: &str) {
    if let Some(tip) = block.strip_prefix("> ") {
        theme::card(ui, |ui| {
            ui.label(RichText::new(format!("Tip: {tip}")).color(theme::TEXT));
        });
        return;
    }
    let mut step = 0;
    for line in block.lines() {
        if let Some(s) = line.strip_prefix("1. ") {
            step += 1;
            ui.label(RichText::new(format!("{step}.  {s}")).color(theme::TEXT));
        } else if let Some(s) = line.strip_prefix("- ") {
            ui.label(RichText::new(format!("•  {s}")).color(theme::TEXT));
        } else {
            ui.label(RichText::new(line).color(theme::TEXT2));
        }
    }
}

fn reference_list(g: &mut GuideState, ui: &mut egui::Ui) {
    if !g.query.trim().is_empty() {
        let hits = guide::search(&g.query);
        if hits.is_empty() {
            ui.weak("Nothing matches.");
        }
        for (path, n) in hits {
            let sel = g.entry.as_ref().is_some_and(|(_, e)| std::ptr::eq(*e, n));
            if ui
                .selectable_label(sel, n.title)
                .on_hover_text(&path)
                .clicked()
            {
                g.entry = Some((path, n));
            }
        }
        return;
    }
    tree(g, ui, REFERENCE, "");
}

fn tree(g: &mut GuideState, ui: &mut egui::Ui, nodes: &'static [Node], path: &str) {
    for n in nodes {
        if n.children.is_empty() {
            let sel = g.entry.as_ref().is_some_and(|(_, e)| std::ptr::eq(*e, n));
            if ui.selectable_label(sel, n.title).clicked() {
                g.entry = Some((path.to_string(), n));
            }
        } else {
            let next = if path.is_empty() {
                n.title.to_string()
            } else {
                format!("{path} › {}", n.title)
            };
            egui::CollapsingHeader::new(RichText::new(n.title).strong())
                .id_salt(&next)
                .default_open(path.is_empty() && n.title == "Menu bar")
                .show(ui, |ui| tree(g, ui, n.children, &next));
        }
    }
}

fn entry_page(g: &GuideState, ui: &mut egui::Ui) {
    let Some((path, n)) = &g.entry else {
        ui.weak("Pick a feature on the left, or search for one. The list follows where you find each thing: the menu bar, the toolbar, each view and each panel.");
        return;
    };
    ui.label(RichText::new(path).size(11.0).color(theme::TEXT3));
    ui.heading(n.title);
    ui.add_space(6.0);
    ui.label(RichText::new(n.text).color(theme::TEXT));
}

#[test]
fn every_lesson_is_searchable_and_renders() {
    let ctx = egui::Context::default();
    for (i, lesson) in LESSONS.iter().enumerate() {
        let mut state = GuideState {
            lesson_query: lesson.title.to_uppercase(),
            ..Default::default()
        };
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            lesson_list(&mut state, ui);
            assert_eq!(state.lesson, i, "{}", lesson.title);
            lesson_page(state.lesson, ui);
        });
    }
}

impl App {
    pub(super) fn legal_window(&mut self, ctx: &egui::Context) {
        if self.legacy_drums {
            egui::Window::new("Drum sounds in this project")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .show(ctx, |ui| {
                    ui.set_width(390.);
                    ui.label(concat!(
                        "This project uses a retired recorded kit. ",
                        "Circuit Drums now synthesizes those sounds. ",
                        "Your notes and original sound references are preserved."
                    ));
                    ui.label("Listen before exporting. Use Save As to keep a separate copy.");
                    if ui.button("Continue").clicked() {
                        self.legacy_drums = false;
                    }
                });
        }
        if !self.show_legal {
            return;
        }
        egui::Window::new("Licenses & Privacy").open(&mut self.show_legal)
        .default_size([534.,425.]).vscroll(true).collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER,[0.,0.]).show(ctx,|ui|{
            ui.heading(format!("Beat Rack {}",env!("CARGO_PKG_VERSION")));
            ui.label("© 2026 Liam Newberry · GNU GPL version 3 or later");
            ui.weak("You may modify and redistribute this software under the GPL. No warranty.");
            theme::section(ui,"Audio and files");
            ui.label(concat!("Input opens your audio device. Projects, recovery files and logs are stored locally. ",
                "Check for Updates contacts GitHub on request. Plugins may use separate services."));
            theme::section(ui,"Credits");
            ui.label(concat!("MP3 export uses LAME © The LAME Project and contributors, ",
                "via mp3lame-encoder and mp3lame-sys under LGPLv3. ",
                "Recorded samples come from Sonic Pi and FreePats."));
            let folder=std::env::current_exe().ok().and_then(|p|Some(p.parent()?.parent()?.join("Resources/Legal")));
            if let Some(folder)=folder.filter(|p|p.is_dir()){
                ui.horizontal_wrapped(|ui|{
                    for (title,name) in [("Privacy guide","PRIVACY.md"),("GPL","GPL-3.0.txt"),("Library licenses","Third-party notices.txt"),("Sample credits","Sample Credits.md"),("Rebuild instructions","REBUILD.md"),("All files","")]{
                        if ui.button(title).clicked() && std::process::Command::new("/usr/bin/open").arg(folder.join(name)).spawn().is_err(){
                            self.status=format!("See {}",folder.display());
                        }
                    }
                });
            } else {ui.weak("See LICENSE, docs/NOTICES.txt and docs/PRIVACY.md in the source tree.");}
            ui.hyperlink_to("Source and release files","https://github.com/liam-newberry/beat-rack");
        });
    }
}
