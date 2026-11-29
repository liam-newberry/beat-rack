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
- `src/app.rs` — app shell: toolbar (doubles as the title bar), shortcuts, files, undo, autosave, syncing the project to the audio thread.
- `src/menu.rs` — native macOS menu bar (muda). Edit-menu commands are replayed as egui key/clipboard events so text fields and editors handle them like typing.
- `src/ui/theme.rs` — Apple dark palette, San Francisco fonts loaded from /System/Library/Fonts, segmented control, transport buttons, meters. Use its colors instead of hard-coded ones.
- `src/kits.rs` + `build.rs` — 16 synthesized kits, plus recorded CC0 kits in `assets/kits/` that build.rs embeds into the binary. Only add samples whose license is CC0/public domain and record them in `assets/kits/CREDITS.md`.
- `src/ui/` — one file per view (rack, piano_roll, playlist, mixer, browser, side panels).

## Rules that matter

- **Audio thread is real-time**: nothing in `Engine::render`/`handle` may allocate, lock, block or free. New buffers are built on the UI thread and sent in (`Cmd`); old ones go back via `Garbage`. Preallocate any per-block tables.
- **UI owns the `Project`**; the audio thread only sees immutable `Arc<Snapshot>` copies. Any project change is picked up automatically (undo and audio sync both diff the project each frame), so views just mutate `app.project`.
- New effect parameters: add to the spec table in `fx.rs` (max 6 per effect); the mixer UI and automation pick them up.
- Saved files must keep loading: new `Project`/`Clip` fields need `#[serde(default)]`; `Project::sanitize` repairs loaded data.
- Engine features get a timing test in `engine.rs` (120 BPM at 48 kHz = 6000 samples per step).
- macOS cpal reroutes playback itself when the default output device changes; the `default output device changed` log line is informational.

## Verifying UI

Claude can't hear audio. To see the UI: `./scripts/bundle.sh && open "target/Beat Rack.app"`, then computer use with bundle id `com.writingforrights.beatrack` (the raw binary has no bundle id). Menu items can be driven with `app_menu`. Canvas editors need raw-input drags, not accessibility clicks. If the user is in a full-screen Space, the window can't be reached.
