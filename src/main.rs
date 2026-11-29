mod engine;
mod sounds;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui;
use engine::{CHANNELS, Engine, Pattern, STEPS, Sample};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

enum Cmd {
    Pattern(Pattern),
    Sample(usize, Arc<Sample>),
}

const BLOCK: usize = 4096;

fn start_audio(
    samples: [Arc<Sample>; CHANNELS],
    pattern: Pattern,
    cmds: Receiver<Cmd>,
    garbage: SyncSender<Arc<Sample>>,
    playhead: Arc<AtomicUsize>,
) -> Result<cpal::Stream, String> {
    let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    // shortcut: f32 output only (the CoreAudio default); add a sample-format match if a device needs it.
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("unsupported sample format {:?}", supported.sample_format()));
    }
    let config: cpal::StreamConfig = supported.into();
    let out_ch = config.channels as usize;
    let mut engine = Engine::new(config.sample_rate as f32, samples, pattern);
    let mut scratch = vec![0.0f32; BLOCK * 2];

    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                while let Ok(cmd) = cmds.try_recv() {
                    match cmd {
                        Cmd::Pattern(p) => engine.set_pattern(p),
                        // Hand the old sample back so it is freed on the UI thread, not here.
                        Cmd::Sample(i, s) => _ = garbage.try_send(std::mem::replace(&mut engine.samples[i], s)),
                    }
                }
                for block in data.chunks_mut(BLOCK * out_ch) {
                    let st = &mut scratch[..block.len() / out_ch * 2];
                    engine.render(st);
                    for (o, s) in block.chunks_mut(out_ch).zip(st.chunks(2)) {
                        if out_ch == 1 {
                            o[0] = (s[0] + s[1]) * 0.5;
                        } else {
                            o[0] = s[0];
                            o[1] = s[1];
                            o[2..].fill(0.0);
                        }
                    }
                }
                playhead.store(engine.current_step(), Ordering::Relaxed);
            },
            |e| eprintln!("audio error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

struct App {
    pattern: Pattern,
    sent: Pattern,
    samples: [Arc<Sample>; CHANNELS],
    names: [String; CHANNELS],
    selected: usize,
    tx: SyncSender<Cmd>,
    garbage: Receiver<Arc<Sample>>,
    playhead: Arc<AtomicUsize>,
    status: String,
    _stream: Option<cpal::Stream>,
}

impl App {
    fn load(&mut self, path: &std::path::Path) {
        let c = self.selected;
        match sounds::load_wav(path) {
            Ok(s) => {
                self.samples[c] = s.clone();
                _ = self.tx.send(Cmd::Sample(c, s));
                self.names[c] = path.file_stem().map_or("sample".into(), |n| n.to_string_lossy().into());
                self.status = format!("Loaded {} into channel {}.", path.display(), c + 1);
            }
            Err(e) => self.status = format!("Could not load {}: {e}", path.display()),
        }
    }

    fn export(&mut self) {
        // shortcut: fixed name in the working directory, add a save dialog if people run it outside the repo.
        let path = std::env::current_dir().unwrap_or_default().join("beat.wav");
        self.status = match sounds::export_wav(&path, &self.samples, self.pattern, 4) {
            Ok(()) => format!("Exported 4 bars to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    fn rack(&mut self, ui: &mut egui::Ui) {
        let playhead = self.pattern.playing.then(|| self.playhead.load(Ordering::Relaxed));
        ui.spacing_mut().slider_width = 70.0;
        egui::Grid::new("rack").spacing([8.0, 6.0]).show(ui, |ui| {
            for c in 0..CHANNELS {
                if ui.selectable_label(self.selected == c, &self.names[c]).clicked() {
                    self.selected = c;
                }
                let ch = &mut self.pattern.channels[c];
                ui.toggle_value(&mut ch.mute, "M").on_hover_text("Mute");
                ui.add(egui::Slider::new(&mut ch.vol, 0.0..=1.0).show_value(false)).on_hover_text("Volume");
                ui.add(egui::Slider::new(&mut ch.pan, -1.0..=1.0).show_value(false)).on_hover_text("Pan");
                ui.add(egui::DragValue::new(&mut ch.pitch).range(-24.0..=24.0).speed(0.1).fixed_decimals(0).suffix(" st"))
                    .on_hover_text("Pitch (semitones)");
                ui.horizontal(|ui| {
                    for s in 0..STEPS {
                        let fill = if ch.steps[s] {
                            egui::Color32::from_rgb(255, 140, 40)
                        } else if (s / 4) % 2 == 0 {
                            egui::Color32::from_gray(70)
                        } else {
                            egui::Color32::from_gray(50)
                        };
                        let mut b = egui::Button::new("").fill(fill).min_size(egui::vec2(26.0, 26.0));
                        if playhead == Some(s) {
                            b = b.stroke(egui::Stroke::new(2.0, egui::Color32::WHITE));
                        }
                        if ui.add(b).clicked() {
                            ch.steps[s] ^= true;
                        }
                    }
                });
                ui.end_row();
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while self.garbage.try_recv().is_ok() {}
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.pattern.playing ^= true;
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            self.load(f.path());
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                let label = if self.pattern.playing { "■ Stop" } else { "▶ Play" };
                if ui.button(label).clicked() {
                    self.pattern.playing ^= true;
                }
                ui.label("BPM");
                ui.add(egui::DragValue::new(&mut self.pattern.bpm).range(40.0..=300.0).speed(0.5).fixed_decimals(0));
                ui.label("Master");
                ui.add(egui::Slider::new(&mut self.pattern.master, 0.0..=1.0).show_value(false));
                if ui.button("Export WAV").clicked() {
                    self.export();
                }
                if ui.button("Clear").clicked() {
                    for ch in &mut self.pattern.channels {
                        ch.steps = [false; STEPS];
                    }
                }
            });
            ui.separator();
            self.rack(ui);
            ui.separator();
            ui.weak("Click a channel name to select it, then drop a .wav file on the window to load it. Space = play/stop.");
            ui.label(&self.status);
        });

        if self.pattern != self.sent && self.tx.try_send(Cmd::Pattern(self.pattern)).is_ok() {
            self.sent = self.pattern;
        }
        if self.pattern.playing {
            ctx.request_repaint();
        }
    }
}

fn main() -> eframe::Result {
    let samples = sounds::defaults();
    let pattern = Pattern::default();
    let (tx, rx) = sync_channel(64);
    let (garbage_tx, garbage) = sync_channel(64);
    let playhead = Arc::new(AtomicUsize::new(0));
    let (stream, status) = match start_audio(samples.clone(), pattern, rx, garbage_tx, playhead.clone()) {
        Ok(s) => (Some(s), "Press Space to play.".to_string()),
        Err(e) => (None, format!("Audio unavailable ({e}); export still works.")),
    };
    let app = App {
        pattern,
        sent: pattern,
        samples,
        names: sounds::NAMES.map(String::from),
        selected: 0,
        tx,
        garbage,
        playhead,
        status,
        _stream: stream,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([960.0, 440.0]).with_title("Beat Rack"),
        ..Default::default()
    };
    eframe::run_native("Beat Rack", options, Box::new(|_| Ok(Box::new(app))))
}
