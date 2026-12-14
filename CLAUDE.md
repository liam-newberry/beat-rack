# Beat Rack

Pattern-based DAW for macOS in Rust (egui UI, cpal audio). See README.md for features and PLAN.md for architecture and roadmap.

## Commands

```bash
cargo run --release      # run the app (opens an empty project; File → Demo Songs has ten)
cargo test --release     # engine timing, effects, automation, sidechain, demo song renders
cargo build --release    # must finish with zero warnings
```

When asking the user to test, always give them the full run command:
`cd "/Users/liamnewberry/Documents/Personal Coding/beat-rack" && cargo run --release`
If `cargo` isn't found in their shell: `source ~/.cargo/env`.

## Layout

- `src/project.rs` — serializable model: channels, patterns (notes keyed by channel id), playlist clips (pattern / automation / audio), mixer, effects. `src/demos/` — the ten demo songs, one file each, plus shared helpers in `mod.rs` (`SONGS` is the menu list; `Project::demo` is the house song the unit tests read).
- `src/engine.rs` — audio engine: sample-accurate scheduling in 32-frame blocks, voices, audio clips, automation overrides, mixer bus, metronome. Tests live here.
- `src/synth.rs` — synth and sampler voice DSP. `src/fx.rs` — effects and their parameter specs.
- `src/audio.rs` — cpal stream and MIDI input. `src/au.rs` — Audio Unit hosting.
- `src/sounds.rs` — samples and instruments: WAV/SFZ loading, collecting a project's files. `src/stretch.rs` — time-stretch and pitch-shift. `src/render.rs` — offline render, bounce, WAV/MP3 export. `src/midi_file.rs` — MIDI import/export.
- `src/app/` — app shell, one file per concern: `mod.rs` (state and frame loop), `files.rs` (settings, open/save, autosave), `history.rs` (undo), `input.rs` (shortcuts, menu commands), `audio_sync.rs` (snapshots and plugins to the audio thread), `recording.rs`, `export.rs`, `edit.rs`, `windows.rs`.
- `src/menu.rs` — native macOS menu bar (muda). Edit-menu commands are replayed as egui key/clipboard events so text fields and editors handle them like typing.
- `src/ui/theme.rs` — Apple dark palette, San Francisco fonts loaded from /System/Library/Fonts, segmented control, transport buttons, meters. Use its colors instead of hard-coded ones.
- `src/kits.rs` + `build.rs` — 16 synthesized kits, plus recorded CC0 kits in `assets/kits/` that build.rs embeds into the binary. Only add samples whose license is CC0/public domain and record them in `assets/kits/CREDITS.md`.
- `src/ui/` — one file per view (toolbar, rack, piano_roll, playlist, mixer, browser, side panels).

## Rules that matter

- **Audio thread is real-time**: nothing in `Engine::render`/`handle` may allocate, lock, block or free. New buffers are built on the UI thread and sent in (`Cmd`); old ones go back via `Garbage`. Preallocate any per-block tables.
- **Stop is one protocol** (`Engine::release_all`, see docs/ARCHITECTURE.md): sources fade out in ~20 ms, then effect buffers are flushed. New sound sources and stateful effects must join it and `stop_silences_every_kind_of_sound`.
- **UI owns the `Project`**; the audio thread only sees immutable `Arc<Snapshot>` copies. Any project change is picked up automatically (undo and audio sync both diff the project each frame), so views just mutate `app.project`.
- New effect parameters: add to the spec table in `fx.rs` (max 6 per effect); the mixer UI and automation pick them up.
- Saved files must keep loading: new `Project`/`Clip` fields need `#[serde(default)]`; `Project::sanitize` repairs loaded data.
- Engine features get a timing test in `engine.rs` (120 BPM at 48 kHz = 6000 samples per step).
- Keep code rustfmt can format: it silently skips a statement it can't fit in 100 columns. Put long tooltips in constants or wrapped strings and split big UI closures into functions.
- macOS cpal reroutes playback itself when the default output device changes; the `default output device changed` log line is informational.

## Verifying UI

Claude can't hear audio. To see the UI: `./scripts/bundle.sh && open "target/Beat Rack.app"`, then computer use with bundle id `com.writingforrights.beatrack`. `cargo run` also starts the app inside `target/release/Beat Rack.app` (the runner in `.cargo/config.toml`), so it has the same name and bundle id. Menu items can be driven with `app_menu`. Canvas editors need raw-input drags, not accessibility clicks. If the user is in a full-screen Space, the window can't be reached.
