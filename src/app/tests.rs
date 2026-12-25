//! Draws the whole UI without a window, so a panic in any view fails a test.

use super::{App, View};
use crate::project::{AudioClip, Clip};
use crate::ui::theme;
use eframe::egui;
use std::sync::mpsc::{Receiver, channel, sync_channel};

/// Every piece of text one frame painted, a line each.
fn painted(out: &egui::FullOutput) -> String {
    fn walk(s: &egui::Shape, text: &mut String) {
        match s {
            egui::Shape::Text(t) => {
                text.push_str(t.galley.text());
                text.push('\n');
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, text)),
            _ => {}
        }
    }
    let mut text = String::new();
    out.shapes.iter().for_each(|c| walk(&c.shape, &mut text));
    text
}

struct Harness {
    ctx: egui::Context,
    app: App,
    /// The engine's end of the command line, emptied after each frame.
    rx: Receiver<crate::engine::Cmd>,
}

impl Harness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let (tx, rx) = sync_channel(256);
        let (_, garbage) = sync_channel(1);
        let (_, midi_rx) = channel();
        let app = App::offline(tx, garbage, midi_rx);
        Harness { ctx, app, rx }
    }

    /// Runs `n` frames and returns the text of the last.
    fn frames(&mut self, n: usize) -> String {
        let mut text = String::new();
        for _ in 0..n {
            let mut out = self
                .ctx
                .run_ui(egui::RawInput::default(), |ui| self.app.run_frame(ui));
            text = painted(&out);
            // No GPU backend consumes the texture updates in this harness.
            out.textures_delta.clear();
            while self.rx.try_recv().is_ok() {}
        }
        text
    }
}

/// Half a second of tone in a temporary WAV.
fn tone_wav(name: &str) -> std::path::PathBuf {
    let id = std::process::id();
    let wav = std::env::temp_dir().join(format!("beat-rack-ui-test-{name}-{id}.wav"));
    let tone = (0..22_050).map(|i| (i as f32 * 0.05).sin() * 0.5);
    crate::render::write_float_wav(&wav, 1, 44_100, tone).unwrap();
    wav
}

#[test]
fn a_finished_bounce_takes_the_place_of_its_clips() {
    let mut h = Harness::new();
    let playlist = &h.app.project.playlist;
    let picked: Vec<usize> = (0..playlist.len())
        .filter(|&i| playlist[i].is_pattern())
        .take(2)
        .collect();
    let clips: Vec<Clip> = picked.iter().map(|&i| playlist[i].clone()).collect();
    let wav = tone_wav("bounce");
    let bounce = |done, clips| super::export::Bounce {
        freeze: None,
        done,
        path: wav.clone(),
        n: 1,
        clips,
        row: 3,
        start: 2.0,
    };

    // A failed render leaves the song alone.
    let (tx, done) = channel();
    tx.send(Err("disk full".into())).unwrap();
    h.app.bouncing = Some(bounce(done, clips.clone()));
    let before = h.app.project.clone();
    h.app.poll_bounce();
    assert!(h.app.project == before && h.app.status.contains("disk full"));

    // The second clip was moved while the bounce rendered, so it stays.
    h.app.project.playlist[picked[1]].start += 1.0;
    let (tx, done) = channel();
    tx.send(Ok(())).unwrap();
    h.app.bouncing = Some(bounce(done, clips.clone()));
    let count = h.app.project.playlist.len();
    h.app.poll_bounce();
    let playlist = &h.app.project.playlist;
    assert!(h.app.bouncing.is_none());
    assert_eq!(playlist.len(), count, "one clip out, the bounce in");
    assert!(!playlist.contains(&clips[0]));
    let moved = Clip {
        start: clips[1].start + 1.0,
        ..clips[1].clone()
    };
    assert!(playlist.contains(&moved));
    let new = playlist.last().unwrap();
    let track = new.audio.as_ref().map(|a| a.track);
    assert_eq!((new.row, new.start, track), (3, 2.0, Some(0)));
    assert_eq!(h.app.playlist.sel, [playlist.len() - 1]);
    _ = std::fs::remove_file(&wav);
}

#[test]
fn old_previews_leave_the_sample_cache() {
    use crate::project::{Instrument, SamplerParams};
    use std::sync::Arc;
    let mut h = Harness::new();
    let sound = || {
        Arc::new(crate::sounds::Sample {
            data: vec![0.0; 1000],
            rate: 44_100.0,
            zones: vec![],
            right: vec![],
        })
    };
    for key in ["a", "b", "c", "d"] {
        h.app.cache.insert(key.into(), sound());
        h.app.previews.push_back(key.into());
    }
    let _playing = h.app.cache["b"].clone();
    h.app.project.channels[0].inst = Instrument::Sampler(SamplerParams::new("c"));
    // Room for one: "a" goes, "b" is still held, the project uses "c", and "d" is the newest.
    h.app.forget_old_previews(4000);
    let kept: Vec<bool> = ["a", "b", "c", "d"]
        .iter()
        .map(|k| h.app.cache.contains_key(*k))
        .collect();
    assert_eq!(kept, [false, true, true, true]);
    assert_eq!(h.app.previews, ["d"]);
}

#[test]
fn the_pitch_wheel_records_into_a_bend_clip() {
    use crate::project::AutoTarget;
    let mut h = Harness::new();
    let bend = AutoTarget::Bend(h.app.project.channels[0].id);
    let count = h.app.project.playlist.len();
    // Only while recording over the playing song.
    h.app.record_value(bend, 0.5);
    assert_eq!(h.app.project.playlist.len(), count);
    (h.app.recording, h.app.song_mode, h.app.playing) = (true, true, true);
    h.app.record_value(bend, 0.5);
    let auto = h.app.project.playlist.last().and_then(|c| c.auto.as_ref());
    assert!(auto.is_some_and(|a| a.target == bend && a.points.contains(&(0.0, 0.75))));
    // A wheel message for a channel deleted since writes nothing.
    h.app.record_value(AutoTarget::Bend(u32::MAX), 0.5);
    assert_eq!(h.app.project.playlist.len(), count + 1);
}

#[test]
fn every_view_draws_for_every_demo() {
    let mut h = Harness::new();
    let views = [
        (View::Playlist, "Select one automation or audio clip"),
        (View::Rack, "+ Add channel"),
        (View::PianoRoll, "VELOCITY"),
        (View::Mixer, "Sends"),
    ];
    for (_, make) in crate::demos::SONGS {
        h.app.project = make();
        (h.app.sel_channel, h.app.sel_track) = (0, 1);
        for (view, want) in views {
            h.app.view = view;
            let text = h.frames(2);
            for want in ["TEMPO", "TAP", want] {
                assert!(text.contains(want), "{want} missing from:\n{text}");
            }
        }
        // The channel panel differs by instrument; the piano roll shows the channel's notes.
        h.app.view = View::PianoRoll;
        for ch in 0..h.app.project.channels.len() {
            h.app.sel_channel = ch;
            h.frames(2);
        }
        // The mixer shows the selected track's effects.
        h.app.view = View::Mixer;
        for t in 0..h.app.project.mixer.len() {
            h.app.sel_track = t;
            h.frames(1);
        }
        h.app.browser_tab = true;
        h.frames(2);
        h.app.browser_tab = false;
    }
}

#[test]
fn clip_editors_draw() {
    let mut h = Harness::new();
    h.app.view = View::Playlist;
    let auto = h.app.project.playlist.iter().position(|c| c.auto.is_some());
    h.app.playlist.sel = vec![auto.expect("the demo has automation")];
    assert!(h.frames(2).contains("Click to add a point"));

    let wav = tone_wav("clip");
    h.app.project.playlist.push(Clip {
        audio: Some(AudioClip {
            source: wav.to_string_lossy().into(),
            gain: 1.0,
            track: 1,
            ..Default::default()
        }),
        ..Clip::pattern(0, 0, 0.0, 1.0)
    });
    h.app.playlist.sel = vec![h.app.project.playlist.len() - 1];
    let text = h.frames(2);
    _ = std::fs::remove_file(&wav);
    // "Warp:" only shows once the audio loaded.
    for want in ["Fade in", "Keep formants", "Warp:"] {
        assert!(text.contains(want), "{want} missing from:\n{text}");
    }
}

#[test]
fn settings_and_shortcuts_windows_draw() {
    let mut h = Harness::new();
    h.app.show_audio_settings = true;
    h.app.show_shortcuts = true;
    let text = h.frames(3);
    for want in [
        "Audio & MIDI Settings",
        "AUDIO OUTPUT",
        "Apply and restart audio",
        "EXPORT",
        "AUDIO INPUT",
        "Send MIDI clock, start and stop",
        "Keyboard Shortcuts",
    ] {
        assert!(text.contains(want), "{want} missing from:\n{text}");
    }
}

#[test]
fn the_guide_and_welcome_card_draw() {
    let mut h = Harness::new();
    h.app.show_welcome = true;
    h.app.show_guide = true;
    let text = h.frames(3);
    for want in [
        "Welcome to Beat Rack",
        "Open the User Guide",
        "User Guide",
        "Make a beat",
    ] {
        assert!(text.contains(want), "{want} missing from:\n{text}");
    }
    h.app.guide.tab = super::guide::Tab::Reference;
    h.app.guide.query = "sidechain".into();
    let text = h.frames(3);
    assert!(
        text.contains("Sidechain"),
        "search results missing from:\n{text}"
    );
}

#[test]
fn empty_views_say_what_to_do() {
    let mut h = Harness::new();
    h.app.project.playlist.clear();
    h.app.view = View::Playlist;
    assert!(h.frames(2).contains("Empty song"));
    h.app.project.channels.clear();
    h.app.view = View::Rack;
    assert!(h.frames(2).contains("No channels yet"));
}

#[test]
fn resuming_an_empty_song_carries_on_from_where_it_stopped() {
    let mut h = Harness::new();
    h.app.project = crate::project::Project::empty();
    h.app.song_mode = true;
    h.app.paused_at = Some(40.0); // 2.5 bars in, inside the empty song's four-bar loop
    h.app.play();
    let from = std::iter::from_fn(|| h.rx.try_recv().ok())
        .find_map(|c| match c {
            crate::engine::Cmd::Play { from, .. } => Some(from),
            _ => None,
        })
        .expect("play was sent");
    assert_eq!(from, 40.0);
}

#[test]
fn render_status_reports_progress_and_worker_failure() {
    let mut h = Harness::new();
    let (tx, rx) = channel();
    h.app.export_rx = Some(rx);
    h.app
        .export_progress
        .percent
        .store(38, std::sync::atomic::Ordering::Relaxed);
    let text = h.frames(2);
    assert!(text.contains("Rendering 38%") && text.contains("Cancel"));
    drop(tx);
    assert!(h.frames(2).contains("Export stopped unexpectedly"));
    assert!(h.app.export_rx.is_none());
}

#[test]
fn unsaved_recordings_survive_write_errors_and_block_project_switches() {
    let mut h = Harness::new();
    h.app
        .pending_takes
        .push_back(super::recording::PendingTake {
            rate: 48000,
            channels: 2,
            bar: 4.,
            samples: vec![0.125, -0.25, 0.5, 0.625],
        });
    let dir = tempfile::tempdir().unwrap();
    let take = &h.app.pending_takes[0];
    assert!(take.save(dir.path()).is_err());
    assert!(!h.app.confirm_discard());
    assert!(h.frames(2).contains("Save take as WAV"));
    let path = dir.path().join("take.wav");
    h.app.pending_takes[0].save(&path).unwrap();
    let mut wav = hound::WavReader::open(path).unwrap();
    assert_eq!(wav.spec().channels, 2);
    assert_eq!(wav.spec().sample_rate, 48000);
    assert_eq!(
        wav.samples::<f32>().map(Result::unwrap).collect::<Vec<_>>(),
        h.app.pending_takes[0].samples
    );
}

#[test]
fn relearning_a_controller_replaces_its_old_cc() {
    let mut h = Harness::new();
    let target = crate::project::AutoTarget::TrackVol(1);
    h.app.project.midi_map = vec![(12, target)];
    h.app.learning = Some(target);
    h.app.midi_cc(20, 100);
    assert_eq!(h.app.project.midi_map, [(20, target)]);
}

#[test]
fn disconnected_sample_loader_does_not_stall_the_ui() {
    let mut h = Harness::new();
    let (tx, rx) = channel();
    h.app.loading.insert("failed.sfz".into(), rx);
    drop(tx);
    h.frames(2);
    assert!(h.app.loading.is_empty());
    assert!(h.app.status.contains("Sample loader stopped"));
}

#[test]
fn track_colors_round_trip_and_out_of_range_swatches_are_safe() {
    let mut project = crate::project::Project::demo();
    project.rows[0].color = Some(3);
    project.mixer[1].color = Some(5);
    let json = serde_json::to_vec(&project).unwrap();
    let mut loaded: crate::project::Project = serde_json::from_slice(&json).unwrap();
    loaded.sanitize();
    assert_eq!(loaded.rows[0].color, Some(3));
    assert_eq!(loaded.mixer[1].color, Some(5));
    assert_eq!(theme::swatch(Some(255)), None);
}

#[test]
fn studio_tabs_draw_and_mixer_swap_is_reversible() {
    let mut h = Harness::new();
    for (i, want) in [
        "Bank 1",
        "Create variation",
        "Output",
        "Unique sounds",
        "Show me",
        "Copy diagnostics",
    ]
    .into_iter()
    .enumerate()
    {
        h.app.studio_open(i);
        assert!(h.frames(3).contains(want), "missing tab content {want}");
    }
    h.app.studio.ab.insert(1, h.app.project.mixer[1].clone());
    let before = h.app.project.mixer[1].vol;
    h.app.project.mixer[1].vol = 0.123;
    h.app.swap_strip(1);
    assert_eq!(h.app.project.mixer[1].vol, before);
    h.app.swap_strip(1);
    assert_eq!(h.app.project.mixer[1].vol, 0.123);
}

#[test]
fn freeze_survives_project_roundtrip_and_rejects_stale_renders() {
    let mut h = Harness::new();
    let original = Clip::pattern(0, 0, 0, 1);
    h.app.project.playlist = vec![original.clone()];
    let path = tone_wav("freeze");
    for stale in [true, false] {
        let (tx, done) = channel();
        tx.send(Ok(())).unwrap();
        h.app.bouncing = Some(super::export::Bounce {
            freeze: Some(Box::new(h.app.project.clone())),
            done,
            path: path.clone(),
            n: 1,
            clips: vec![original.clone()],
            row: 0,
            start: 0.,
        });
        if stale {
            h.app.project.bpm += 1.;
        }
        h.app.poll_bounce();
        if stale {
            assert!(h.app.project.playlist == [original.clone()]);
        }
    }
    assert_eq!(
        h.app.project.playlist[0].audio.as_ref().unwrap().frozen_row,
        Some(0)
    );
    h.app.project = serde_json::from_slice(&serde_json::to_vec(&h.app.project).unwrap()).unwrap();
    h.app.project.sanitize();
    h.app.toggle_freeze(0);
    assert!(h.app.project.playlist == [original]);
    assert!(h.app.project.rows[0].frozen.is_empty());
    _ = std::fs::remove_file(path);
}

#[test]
fn mixer_window_and_themes_draw() {
    let mut h = Harness::new();
    h.app.detached_mixer = true;
    h.app.view = View::Playlist;
    for i in 0..theme::THEMES.len() {
        theme::apply(&h.ctx, i);
        let text = h.frames(3);
        assert!(text.contains("Dock mixer"), "{text}");
    }
}

#[test]
fn freeze_renders_sound_and_restores_the_source_after_reopen() {
    let mut h = Harness::new();
    let original = Clip::pattern(0, 0, 0, 1);
    h.app.project.playlist = vec![original.clone()];
    // An echo rings past the end, which must not make the song longer.
    let id = *h.app.project.patterns[0].notes.keys().next().unwrap();
    let ch = h.app.project.channel_index(id).unwrap();
    let track = h.app.project.channels[ch].track;
    let mut echo = crate::project::Effect::new(crate::fx::FxKind::Delay);
    (echo.p[1], echo.p[2]) = (0.8, 0.8); // feedback, mix
    h.app.project.mixer[track].fx = vec![echo];
    let length = h.app.project.song_len();
    h.app.toggle_freeze(0);
    let path = h.app.bouncing.as_ref().unwrap().path.clone();
    let started = std::time::Instant::now();
    while h.app.bouncing.is_some() {
        h.app.poll_bounce();
        assert!(started.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let wave = crate::sounds::load_wav(&path).unwrap();
    assert!(wave.data.iter().any(|v| v.abs() > 0.01));
    assert!(!h.app.project.rows[0].frozen.is_empty());
    let secs = wave.data.len() as f64 / wave.rate as f64;
    assert!(
        h.app.project.step_after(0.0, secs) > length + 1.0,
        "it rings"
    );
    assert_eq!(h.app.project.song_len(), length);
    let file = path.with_extension("beatrack");
    super::files::write_atomic(&file, &serde_json::to_vec(&h.app.project).unwrap()).unwrap();
    let mut reopened = Harness::new();
    reopened.app.project = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    reopened.app.project.sanitize();
    reopened.app.toggle_freeze(0);
    assert!(reopened.app.project.playlist == [original]);
}

#[test]
fn late_buffers_count_only_callback_overruns() {
    let shared = crate::engine::Shared::new();
    for x in [0.2, 1., 1.01, 0.9, 1.5] {
        shared.report_load(x);
    }
    assert_eq!(
        shared
            .late_buffers
            .load(std::sync::atomic::Ordering::Relaxed),
        2
    );
}

#[test]
fn compact_editors_and_midi_drop() {
    let mut h = Harness::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("phrase.MIDI");
    let original = h.app.project.clone();
    std::fs::write(&path, crate::midi_file::pattern_midi(&original, 0)).unwrap();
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1024., 580.),
        )),
        ..Default::default()
    };
    input
        .dropped_files
        .push(std::sync::Arc::new(TestDrop(path)));
    let _ = h.ctx.run_ui(input, |ui| h.app.run_frame(ui));
    assert!(h.app.view == View::PianoRoll);
    assert_eq!(h.app.project.patterns.len(), original.patterns.len() + 1);
    assert!(h.app.project.channels.len() > original.channels.len());
    assert_eq!(h.app.project.bpm, original.bpm);
    for focus in [false, true] {
        h.app.settings.hide_patterns = focus;
        h.app.settings.hide_inspector = focus;
        for view in [View::PianoRoll, View::Rack, View::Mixer, View::Playlist] {
            h.app.view = view;
            let text = h.frames(2);
            assert!(text.contains("Options") && text.contains("TEMPO"));
        }
    }
}

#[derive(Debug)]
struct TestDrop(std::path::PathBuf);
impl egui::DroppedFile for TestDrop {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn file_drops_preserve_work_and_legacy_sound_ids() {
    let mut h = Harness::new();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("legacy.beatrack");
    let mut project = crate::project::Project::empty();
    let src = "builtin:TR-808 (Fischer)/Kick (tone 5, decay 5)";
    project.add_channel(
        "Old kick",
        crate::project::Instrument::Sampler(crate::project::SamplerParams::new(src)),
        0,
    );
    let bytes = serde_json::to_vec(&project).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let drop_files = |h: &mut Harness, paths: Vec<std::path::PathBuf>| {
        let mut input = egui::RawInput::default();
        for p in paths {
            input.dropped_files.push(std::sync::Arc::new(TestDrop(p)));
        }
        let _ = h.ctx.run_ui(input, |ui| h.app.run_frame(ui));
    };
    let before = h.app.project.clone();
    drop_files(&mut h, vec![path.clone(), tmp.path().join("wrong.wav")]);
    assert!(h.app.project == before);
    drop_files(&mut h, vec![path.clone()]);
    assert!(h.app.legacy_drums);
    assert_eq!(h.app.project.channels[0].inst.source(), Some(src));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    h.app.legacy_drums = false;
    h.app.show_legal = true;
    assert!(h.frames(3).contains("Licenses & Privacy"));
    h.app.show_legal = false;
    h.app.view = View::Rack;
    let files: Vec<_> = ["first.wav", "second.wav"]
        .iter()
        .map(|name| {
            let p = tmp.path().join(name);
            crate::render::write_float_wav(&p, 1, 44100, [0.1; 100]).unwrap();
            p
        })
        .collect();
    drop_files(&mut h, files);
    assert_eq!(h.app.project.channels.len(), 3);
    assert_eq!(h.app.project.channels[0].inst.source(), Some(src));
}

#[test]
fn kit_load_is_atomic_at_capacity() {
    let mut h = Harness::new();
    while h.app.project.channels.len() < crate::project::MAX_CHANNELS - 1 {
        h.app.project.add_channel(
            "Lead",
            crate::project::Instrument::Synth(crate::project::SynthParams::preset("Lead")),
            0,
        );
    }
    let original = h.app.project.clone();
    h.app.load_kit("Circuit Drums");
    assert!(h.app.project == original);
    assert!(h.app.status.contains("Free up"));
}

#[test]
fn opening_or_reordering_brings_each_plugin_its_own_state() {
    use crate::au::{Au, EFFECT, Plugin, Slot, param_of, state_of};
    use crate::engine::Cmd;
    use crate::project::{Effect, PluginParams, Project, b64_encode};
    const T: usize = 7;
    let delay = Plugin {
        kind: EFFECT,
        sub: u32::from_be_bytes(*b"dely"),
        maker: u32::from_be_bytes(*b"appl"),
    };
    let mut au = Au::new(delay, 44_100.0, 32).unwrap();
    let info = au.params()[1].clone();
    let at = |x: f32| info.min + (info.max - info.min) * x;
    au.tag(Slot::Fx(901, 0));
    // As set in the plugin's own window: only the saved state knows about it.
    let mut set = |x: f32| {
        au.set_param(info.id, at(x));
        let mut p = PluginParams::new("Delay", delay);
        p.state = Some(b64_encode(&state_of(Slot::Fx(901, 0)).unwrap()));
        Effect::plugin(p)
    };
    let project = |fx: Vec<Effect>| {
        let mut p = Project::empty();
        p.mixer[T].fx = fx;
        p
    };
    let (a, b) = (set(0.2), set(0.7));
    let mut h = Harness::new();
    h.app.audio_ok = true;
    let mut running = vec![]; // stands in for the audio thread, which owns the instances
    let mut sync = |h: &mut Harness| {
        h.app.sync_audio(false);
        running.extend(h.rx.try_iter().filter(|c| matches!(c, Cmd::Fx(..))));
    };
    let value = |slot: usize| param_of(Slot::Fx(T, slot), info.id).unwrap();
    let near = |x: f32, y: f32| (x - y).abs() < 1e-3 * (info.max - info.min);

    h.app
        .load_project(project(vec![a.clone(), b.clone()]), None);
    sync(&mut h);
    assert!(near(value(0), at(0.2)) && near(value(1), at(0.7)));

    let was = h.app.project.clone();
    h.app.project.swap_fx(T, 0, 1);
    h.app.restore_plugins(&was);
    sync(&mut h);
    assert!(
        near(value(0), at(0.7)) && near(value(1), at(0.2)),
        "swapped"
    );

    // Another project with the same plugins in the same slots, one of them never touched.
    let fresh = Effect::plugin(PluginParams::new("Delay", delay));
    h.app.load_project(project(vec![fresh, b]), None);
    h.app.capture_plugin_state(); // before the instances are replaced: must not read the old ones
    sync(&mut h);
    assert!(near(value(0), info.default), "{} is stale", value(0));
    assert!(near(value(1), at(0.7)));
}

#[test]
fn a_typed_note_ends_on_its_own_key_whatever_changed_meanwhile() {
    use crate::engine::Cmd;
    let mut h = Harness::new();
    h.app.typing_keys = true;
    let id = h.app.project.channels[0].id;
    let frame = |h: &mut Harness, pressed: Option<bool>| {
        let events = pressed.map(|pressed| egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let input = egui::RawInput {
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let mut out = h.ctx.run_ui(input, |ui| h.app.run_frame(ui));
        out.textures_delta.clear();
        let sent: Vec<(bool, u32, u8)> =
            h.rx.try_iter()
                .filter_map(|c| match c {
                    Cmd::NoteOn(id, key, _) => Some((true, id, key)),
                    Cmd::NoteOff(id, key) => Some((false, id, key)),
                    _ => None,
                })
                .collect();
        sent
    };
    h.app.sel_channel = 0;
    let on = frame(&mut h, Some(true));
    assert!(matches!(on[..], [(true, i, _)] if i == id));
    // Another channel and octave are chosen while the key is down.
    h.app.sel_channel = 1;
    h.app.key_octave += 1;
    assert!(frame(&mut h, None).is_empty());
    assert_eq!(frame(&mut h, Some(false)), [(false, id, on[0].2)]);
}

#[test]
fn a_split_automation_clip_edits_the_half_it_plays() {
    use crate::project::{AutoTarget, Automation};
    let mut h = Harness::new();
    h.app.view = View::Playlist;
    // The right half of a two-bar envelope: it starts a bar (16 steps) in.
    let auto = Automation {
        target: AutoTarget::TrackVol(1),
        points: vec![(0.0, 0.0), (16.0, 0.5), (32.0, 0.5)],
        curves: vec![],
    };
    h.app.project.playlist = vec![Clip {
        offset: 1.0,
        auto: Some(auto),
        ..Clip::pattern(0, 0, 1, 1)
    }];
    h.app.playlist.sel = vec![0];
    let frame = |h: &mut Harness, events: Vec<egui::Event>| {
        let size = egui::vec2(1400.0, 900.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut out = h.ctx.run_ui(input, |ui| h.app.run_frame(ui));
        out.textures_delta.clear();
        while h.rx.try_recv().is_ok() {}
        out
    };
    frame(&mut h, vec![]);
    let out = frame(&mut h, vec![]);
    // The envelope's points are the only circles of this size.
    let dots: Vec<egui::Pos2> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Circle(c) if c.radius == 4.0 => Some(c.center),
            _ => None,
        })
        .collect();
    let [_, start, end] = dots[..] else {
        panic!("{dots:?}")
    };
    // Click a quarter of the way through what the clip shows.
    let pos = start + (end - start) * 0.25 + egui::vec2(0.0, -20.0);
    frame(&mut h, vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let click = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut h, vec![click]);
    }
    let points = &h.app.project.playlist[0].auto.as_ref().unwrap().points;
    assert_eq!(points.len(), 4, "{points:?}");
    assert!((points[2].0 - 20.0).abs() < 0.1, "{points:?}");
}

#[test]
fn notes_still_held_at_stop_are_recorded() {
    let mut h = Harness::new();
    h.app.set_song_mode(false);
    h.app.sel_channel = 0;
    let id = h.app.project.channels[0].id;
    h.app.pattern().notes.clear();
    (h.app.recording, h.app.playing, h.app.pedal) = (true, true, true);
    h.app.record(60, 0.8, true);
    h.app.stop();
    let keys: Vec<u8> = h.app.pattern().notes[&id].iter().map(|n| n.key).collect();
    assert_eq!(keys, [60]);
    assert!(h.app.pedal, "the pedal is still down");
}
