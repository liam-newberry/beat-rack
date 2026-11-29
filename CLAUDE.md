# Beat Rack

Pattern-based DAW for macOS in Rust (egui UI, cpal audio). See README.md for features and PLAN.md for architecture and roadmap.

## Commands

```bash
cargo run --release      # run the app (opens the house demo; File → Demo songs → Trap for the other)
cargo test --release     # engine timing, effects, automation, sidechain, demo renders
cargo build --release    # must finish with zero warnings
```

When asking the user to test, always give them the full run command:
`cd "/Users/liamnewberry/Documents/Writing For Rights/audio-mixer-clone" && cargo run --release`
If `cargo` isn't found in their shell: `source ~/.cargo/env`.

## Layout

- `src/project.rs` — serializable model: channels, patterns (notes keyed by channel id), playlist clips (pattern / automation / audio), mixer, effects, demo songs.
- `src/engine.rs` — audio engine: sample-accurate scheduling in 32-frame blocks, voices, audio clips, automation overrides, mixer bus, metronome. Tests live here.
- `src/synth.rs` — synth and sampler voice DSP. `src/fx.rs` — effects and their parameter specs.
- `src/audio.rs` — cpal stream and MIDI input. `src/sounds.rs` — built-in sounds, WAV I/O, offline export.
- `src/app.rs` — app shell: toolbar, shortcuts, files, undo, autosave, syncing the project to the audio thread.
- `src/ui/` — one file per view (rack, piano_roll, playlist, mixer, browser, side panels).

## Rules that matter

- **Audio thread is real-time**: nothing in `Engine::render`/`handle` may allocate, lock, block or free. New buffers are built on the UI thread and sent in (`Cmd`); old ones go back via `Garbage`. Preallocate any per-block tables.
- **UI owns the `Project`**; the audio thread only sees immutable `Arc<Snapshot>` copies. Any project change is picked up automatically (undo and audio sync both diff the project each frame), so views just mutate `app.project`.
- New effect parameters: add to the spec table in `fx.rs` (max 6 per effect); the mixer UI and automation pick them up.
- Saved files must keep loading: new `Project`/`Clip` fields need `#[serde(default)]`; `Project::sanitize` repairs loaded data.
- Engine features get a timing test in `engine.rs` (120 BPM at 48 kHz = 6000 samples per step).
- macOS cpal reroutes playback itself when the default output device changes; the `default output device changed` log line is informational.

## Verifying UI

Claude can't hear audio. To see the UI it needs Computer use (Claude desktop app → Settings → Computer use); `screencapture` from the shell is blocked without Screen Recording permission.
