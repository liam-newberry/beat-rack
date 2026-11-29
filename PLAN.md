# Beat Rack — Plan

A small pattern-based beat maker in Rust, in the spirit of a DAW channel rack. Goal of v0.1: open it on a Mac, click steps, hear a beat, export a WAV.

## Stack

| Need | Crate |
|------|-------|
| Audio output (CoreAudio on macOS) | `cpal` |
| UI | `eframe` / `egui` |
| WAV read/write | `hound` |

No other dependencies. Builds with `cargo run --release` on macOS (Apple Silicon and Intel).

## v0.1 scope (MVP)

1. **Channel rack** — 8 channels × 16 steps, one bar of 16th notes.
2. **Built-in sounds** — every channel starts with a synthesized sound (kick, snare, clap, closed hat, open hat, tom, bass, pluck), so it makes noise with zero setup.
3. **Sampler** — every channel is a sample player. Drop a `.wav` on the window to replace the selected channel's sound (any rate, mono or stereo).
4. **Per-channel controls** — mute, volume, pan, pitch (semitones).
5. **Transport** — play/stop (button or Space), BPM, master volume, playhead.
6. **Export** — render 4 bars to `beat.wav` (44.1 kHz, 16-bit stereo) with the same engine code as playback.

## Architecture

```
src/
  main.rs    — audio stream setup + egui UI
  engine.rs  — Pattern (plain Copy data), Engine (voices, sequencer clock, mixer), offline-render test
  sounds.rs  — synthesized default sounds, WAV load/save
```

- **UI thread** owns the `Pattern` and sends a copy to the audio thread whenever it changes.
- **Audio thread** owns the `Engine`. Rules: no locks, no allocation, no blocking in the callback.
  - UI → audio: bounded `sync_channel` (preallocated, no allocation on send) carrying `Pattern` copies and new samples (`Arc<Sample>`).
  - Audio → UI: replaced samples are sent back on a second bounded channel so they are freed on the UI thread; the playhead step is an `AtomicUsize`.
- **Sequencer clock** is counted in samples (`samples_per_step = sr * 60 / bpm / 4`), so steps are sample-accurate.
- **Voices**: one per channel, retriggered on each step (mono like a drum machine), linear-interpolated playback, equal-power pan, `tanh` soft clip on master.
- **Export** builds a fresh `Engine` at 44.1 kHz and renders offline — same code path as live playback.

## Verification

- `cargo test`: renders one bar offline with an impulse sample and asserts hits land on the exact expected sample indices.
- Manual: `cargo run --release`, press Space, hear the default beat; drop a WAV; export and play `beat.wav`.

## Later (not in v0.1)

Piano roll · multiple patterns + playlist · mixer inserts/effects (delay, reverb, EQ) · project save/load · swing · undo · automation · audio recording · VST/CLAP hosting.
