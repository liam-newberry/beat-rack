use super::App;
use crate::project::{Project, b64_decode};
use eframe::egui;
use std::time::{Duration, Instant};

impl App {
    /// Brings edits made in plugin windows into the project, so they can be undone.
    // shortcut: noticed by parameter values, so a window change that moves none of them (some preset loads) only reaches the project on save.
    pub(super) fn capture_window_edits(&mut self) {
        if self.window_checked.elapsed() < Duration::from_secs(1) || !crate::au::any_window_open() {
            return;
        }
        self.window_checked = Instant::now();
        let before = self.project.clone();
        self.capture_plugin_state();
        // Some plugins save different bytes every time; that alone isn't an edit.
        if self
            .project
            .plugins()
            .map(|p| &p.1.params)
            .eq(before.plugins().map(|p| &p.1.params))
        {
            self.project = before;
        }
    }

    /// Gives running plugins the state the project now holds, after a change (undo, redo, moving
    /// effects) from project `was` that left the same plugin in a slot with another state.
    pub fn restore_plugins(&mut self, was: &Project) {
        let slots: Vec<_> = self
            .project
            .plugins()
            .filter(|&(slot, now)| {
                was.plugins()
                    .any(|(s, old)| s == slot && old.id() == now.id() && old.state != now.state)
            })
            .map(|(slot, now)| (slot, now.state.as_deref().and_then(b64_decode)))
            .collect();
        for (slot, state) in slots {
            if !state.is_some_and(|bytes| crate::au::restore(slot, &bytes)) {
                self.reopen_plugin(slot);
            }
        }
    }

    pub(super) fn commit_history(&mut self, ctx: &egui::Context) {
        // A knob turned on a MIDI controller is one edit, not one per message.
        let turning = self.last_cc.elapsed() < Duration::from_millis(400);
        if self.project != self.committed && !ctx.input(|i| i.pointer.any_down()) && !turning {
            self.undo
                .push(std::mem::replace(&mut self.committed, self.project.clone()));
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub(super) fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.committed, prev.clone()));
            let was = std::mem::replace(&mut self.project, prev);
            self.restore_plugins(&was);
            self.clamp_selection();
        }
    }

    pub(super) fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo
                .push(std::mem::replace(&mut self.committed, next.clone()));
            let was = std::mem::replace(&mut self.project, next);
            self.restore_plugins(&was);
            self.clamp_selection();
        }
    }
}
