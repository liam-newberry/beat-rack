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
    pub(super) query: String,
    /// The reference entry being read, and the path it sits under.
    entry: Option<(String, &'static Node)>,
}

const LIST_W: f32 = 230.0;
const PAGE_W: f32 = 520.0;

const WELCOME: &str = "Beat Rack makes music from patterns: build a beat, arrange it into a \
                       song, mix, and export. The User Guide has short lessons and a reference \
                       for every feature. You can open it any time from the ? button in the \
                       toolbar or from Help → User Guide.";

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
        let (mut open_guide, mut later) = (false, false);
        egui::Window::new(format!("Welcome to {}", crate::APP_NAME))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(RichText::new(WELCOME).color(theme::TEXT2));
                ui.add_space(8.0);
                if !self.settings.recent.is_empty() {
                    ui.strong("Recent projects");
                    for path in self.settings.recent.iter().take(4) {
                        let file = std::path::Path::new(path);
                        let name = file.file_name().unwrap_or_default().to_string_lossy();
                        if ui.link(name.as_ref()).on_hover_text(path).clicked() {
                            recent = Some(file.to_owned());
                        }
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
                });
            });
        if let Some(path) = recent
            && self.confirm_discard()
        {
            self.open_path(path);
            later = true;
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
                    if g.tab == Tab::Reference {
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
                                .id_salt("guide_list")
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
                                .id_salt("guide_page")
                                .max_height(400.0)
                                .show(ui, |ui| {
                                    ui.set_width(PAGE_W - 16.0);
                                    match g.tab {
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
    for (i, l) in LESSONS.iter().enumerate() {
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
