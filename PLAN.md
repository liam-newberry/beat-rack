# Beat Rack — Plan

A pattern-based DAW in Rust, in the spirit of a channel-rack workflow: build patterns, arrange them in a playlist, mix with effects, export a song.

## Stack

| Need | Crate |
|------|-------|
| Audio output (CoreAudio on macOS) | `cpal` |
| UI | `eframe` / `egui` |
| WAV read/write | `hound` |
| Project files | `serde`, `serde_json` |
| Native open/save dialogs | `rfd` |
| MIDI keyboard input | `midir` |

Builds with `cargo run --release` on macOS (Apple Silicon and Intel).

## v0.1 (done)

8×16 step sequencer, built-in drum/bass sounds, WAV drop-in, per-channel mute/vol/pan/pitch, WAV export.

## v0.2 (done) — "a producer can make a track in it"

### Composition
1. **Channel rack** — any number of channels (add/duplicate/delete/rename). Step grid for the current pattern, 16/32/64 steps. Mute/solo, vol, pan, mixer-track routing per channel.
2. **Instruments**
   - **Sampler** — built-in sounds or any WAV; root pitch, one-shot or gated, attack/release, reverse.
   - **Synth** — polyphonic, 2 PolyBLEP oscillators (saw/square/triangle/sine) with detune and mix, sub-osc, noise, resonant 12 dB filter (LP/HP/BP) with envelope amount, amp ADSR, filter ADSR, glide-free, voice spread. Presets: Bass, Lead, Pad, Pluck, Keys.
3. **Piano roll** — per channel per pattern. Draw, move, resize, delete notes; snap (1/16, 1/32, 1/64, off); velocity lane; note preview on click; zoom; scroll. Steps are just notes, so the step grid and piano roll edit the same data.
4. **Patterns** — any number; create, clone, rename, delete, set length.
5. **Playlist** — arrange pattern clips on tracks by bar; place, move, resize (loops the pattern), delete. Song mode vs pattern mode. Loop region = song length.
6. **Swing** — global, applied to off-beat 16ths.

### Mixing
7. **Mixer** — master + 12 insert tracks. Fader, pan, mute, solo, stereo peak meters.
8. **Effects** (up to 8 per track, reorderable, bypassable): 3-band EQ, filter (LP/HP/BP), tempo-synced delay (ping-pong option), reverb (Freeverb), compressor, distortion, limiter.

### Workflow
9. **Project save/load** (`.beatrack` JSON; samples referenced by path).
10. **Undo/redo** (Cmd+Z / Cmd+Shift+Z) for every edit.
11. **Input** — MIDI keyboard (all connected inputs) and computer-keyboard piano play the selected channel; record-to-pattern while playing.
12. **Export** — song or pattern to WAV (44.1 kHz, 16 or 24-bit) with reverb tail, rendered off the UI thread.
13. **Shortcuts** — Space play/stop, Cmd+S save, Cmd+O open, Cmd+N new, Cmd+Z undo, F5–F9 switch views.

## Architecture

```
src/
  main.rs     — app shell: toolbar, views, shortcuts, file ops, undo
  project.rs  — serializable data model (channels, patterns, notes, playlist, mixer, effects)
  engine.rs   — audio engine: transport, sample-accurate scheduling, voices, mixer bus
  synth.rs    — synth + sampler voice DSP (PolyBLEP oscillators, SVF filter, ADSR)
  fx.rs       — effects DSP
  sounds.rs   — built-in sounds, WAV load/save, offline export
  audio.rs    — cpal stream + MIDI input
  ui/         — rack.rs, piano_roll.rs, playlist.rs, mixer.rs, inspector.rs
```

- **One source of truth**: the UI owns the `Project`. When it changes, the UI builds an immutable `Arc<Snapshot>` (project + loaded samples) and sends it to the audio thread over a bounded channel. The audio thread swaps it in and sends the old one back to be freed on the UI thread.
- **Real-time rules** in the audio callback: no locks, no allocation, no blocking. Effect state (delay lines, reverb buffers) is allocated on the UI thread and handed over the same way.
- **Scheduling**: the engine processes 32-frame blocks; for each block it finds every note starting inside it (pattern loop or playlist clips, swing applied) and triggers it at its exact frame offset. Note-offs are counted in frames.
- **Voices**: fixed pool of 128, oldest-steal. Each channel routes to a mixer track; tracks run their effect chains, then sum into master.
- **Export** builds a fresh engine and renders offline — same code path as live playback.
- **Undo**: whenever the project differs from the last committed state and no mouse button is held, the old state is pushed onto the undo stack.

## Verification

- `cargo test`: timing (note hits land on exact sample indices, in pattern and song mode, with swing), project JSON round-trip, effects stay finite on noise input.
- Manual: open, play demo song, edit in each view, save/reopen, export.

## Later

Sidechain, sends, automation clips, audio clips/recording, time-stretching, VST/CLAP hosting, MIDI file import/export, plugin delay compensation.
