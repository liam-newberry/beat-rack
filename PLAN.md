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
  app/        — app shell: state and frame loop, files, undo, input, audio sync, recording, export
  project.rs  — serializable data model (channels, patterns, notes, playlist, mixer, effects)
  demos/      — the ten demo songs
  engine.rs   — audio engine: transport, sample-accurate scheduling, voices, mixer bus
  synth.rs    — synth + sampler voice DSP (PolyBLEP oscillators, SVF filter, ADSR)
  fx.rs       — effects DSP
  au.rs       — Audio Unit hosting
  sounds.rs   — samples, WAV/SFZ loading, built-in kits, collecting files
  stretch.rs  — time-stretch and pitch-shift
  render.rs   — offline render and export
  midi_file.rs — MIDI file import/export
  audio.rs    — cpal stream + MIDI input
  ui/         — toolbar, rack, piano_roll, playlist, mixer, browser, side panels, theme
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

## v0.3 (done) — top 8 by weighted score

Picked with `score = 0.6 × importance + 0.4 × ease` (each 1–10) from the gap list against a full DAW.

| # | Feature | Score | Design |
|---|---------|:---:|--------|
| 1 | Piano roll select / copy / paste / transpose | 8.6 | Shift-drag box select, click-drag moves the whole selection, ⌘A/⌘C/⌘V/⌘D, Delete, ↑↓ transpose (⇧ = octave), ←→ nudge by snap. |
| 2 | Playlist multi-select / copy / paste | 8.0 | Same gestures and shortcuts for clips; paste lands under the mouse. |
| 3 | Automation clips | 8.0 | Right-click any automatable control → *Create automation clip*. Clips live on the playlist; an envelope editor under the playlist edits points. Targets: channel vol/pan, synth cutoff/res, mixer vol/pan, every effect parameter. Applied per audio block in song mode. |
| 4 | Autosave + recent projects | 7.8 | Autosave every 60 s while dirty to `~/Library/Application Support/Beat Rack/`; offered for recovery on next launch if the app did not quit cleanly. File → Open Recent (10). |
| 5 | Audio clips | 7.4 | Drop a WAV on the playlist (or send from the browser) to place it; plays at native speed from its start, routed to a mixer track with gain. Waveform preview in the clip. Starts mid-clip when playback starts mid-clip. |
| 6 | Sample browser | 7.0 | Left-panel tab: pick a folder, expandable tree, click to audition, double-click to load into the selected channel, buttons to add as a new channel or audio clip. |
| 7 | Sidechain compression | 6.6 | Compressor gets a *Sidechain from* parameter (mixer track); its detector listens to that track's input. Demo: kick on its own track ducks bass and synths. |
| 8 | Metronome + count-in | 6.6 | Toolbar toggles. Click on every beat (accent on the bar), never exported. Count-in plays one bar of clicks before recording starts. |

Engine changes stay real-time safe: automation overrides and audio-clip voices use preallocated arrays; audition and audio-clip samples are `Arc`s whose last reference always lives on the UI side (sample cache), so the audio thread never frees memory.


## v0.4 (done) — next top 8 by weighted score

Same formula, `score = 0.6 × importance + 0.4 × ease`, over the gaps left after v0.3.

| Feature | Imp | Ease | Score | Pick |
|---|:-:|:-:|:-:|:-:|
| More effects (chorus, phaser, flanger, parametric EQ, saturator, bitcrusher, transient shaper, stereo width) | 7 | 8 | **7.4** | ✓ |
| Sample slicer (chop a loop into playable slices) | 8 | 6 | **7.2** | ✓ |
| Synth upgrade: LFO, glide, unison | 7 | 7 | **7.0** | ✓ |
| Mixer sends/returns and track-to-track routing | 7 | 7 | **7.0** | ✓ |
| Playlist depth: track names/mute, split clips, audio fades, loop region | 7 | 7 | **7.0** | ✓ |
| MIDI file import/export | 6 | 8 | **6.8** | ✓ |
| Piano roll depth: slide notes, ghost notes, scale highlight, chord stamp | 6 | 7 | **6.4** | ✓ |
| Stem export (one WAV per mixer track) | 6 | 7 | **6.4** | ✓ |
| Plugin hosting (VST3/AU/CLAP) | 10 | 1 | 6.4 | |
| Audio recording + clip editing | 8 | 4 | 6.4 | |
| Arpeggiator / strum / humanize | 5 | 8 | 6.2 | |
| Audio device + buffer picker, CPU meter | 5 | 8 | 6.2 | |
| MIDI controller mapping | 6 | 6 | 6.0 | |
| Sampled melodic instruments / SFZ | 7 | 4 | 5.8 | |
| Signing, notarization, installer | 6 | 5 | 5.6 | |
| Time-stretch / pitch-shift | 7 | 3 | 5.4 | |
| Tempo and time-signature changes | 5 | 4 | 4.6 | |

Ties at 6.4 broken by ease (plugin hosting and recording are much bigger jobs).

### Design
- **Effects**: eight new `FxKind`s using the existing 6-parameter slots; old projects unaffected.
- **Slicer**: new `Instrument::Slicer { source, slices, tune }`. Note C4 plays slice 1, C#4 slice 2, …. Auto-slice by transients or equal divisions, edit markers on a waveform, "Fill pattern" writes one note per slice.
- **Synth**: LFO (shape, rate, depth → pitch / cutoff / volume), glide time, unison (up to 7 detuned voices). New fields default so old files load.
- **Slide notes**: per-note flag; a slide note glides from the channel's previous note and cuts it (808 slides). Works for samplers and synths.
- **Routing**: each insert outputs to master or a higher-numbered insert, plus post-fader sends to higher-numbered inserts (so processing stays one pass, no cycles).
- **Playlist**: named, mutable track rows; clips get a start offset so splitting a clip keeps its place in the pattern or audio; audio fade-in/out; shift-drag the ruler for a loop region.
- **MIDI**: `midly` crate. Import creates a channel per MIDI track and one pattern; export writes the current pattern.
- **Stems**: renders each used insert soloed, off the UI thread, into a chosen folder.

## Done since v0.4

Audio recording (latency-compensated, with input monitoring), SFZ and multi-sample instruments (loaded in the background), time-stretch (audio clips follow the tempo, tape or pitch-kept WSOLA), and Audio Unit hosting: instruments as channels, effects in mixer slots, generic parameter sliders, the plugin's own window, and its full state (presets) saved with the project.

## Next

| # | Feature | Size | Notes |
|---|---|:-:|---|
| ~~1~~ | ~~Automate plugin parameters~~ | done | Right-click a plugin slider → automation clip or MIDI Learn. |
| ~~2~~ | ~~Recording: punch-in and comping~~ | done | Loop region = punch range, one take per pass, *Use this take* comps (split for sections). |
| ~~3~~ | ~~Tempo changes and time signature~~ | done | Tempo automation clips drive song timing; one time signature per song. |
| ~~3b~~ | ~~Time-signature changes mid-song~~ | done | Clip positions are fractional bars; `Project::at` maps bars to steps. Patterns count in the opening signature. |
| ~~4~~ | ~~Pitch-shift and warp markers on audio clips~~ | done | Per-clip semitones; markers pin moments of the audio to steps, WSOLA stretches between them. Built on the UI thread; the engine is unchanged. |

## Rough-draft build-out

Everything in the feature report except code signing and notarization, one batch per branch.

- [x] 1. Stereo audio: stereo files, clips, instruments, stretching and optional stereo recording.
- [x] 2. Plugin delay compensation and limiter lookahead (1.5 ms).
- [x] 3. Timeline: clips between bar lines, time-signature changes (3b), section markers, track solo, 64 tracks, stretch and warp following tempo automation.
- [x] 4. Performance: recording knob moves, curved automation, pitch bend, sustain pedal, MIDI out and clock out. Pitch bend records into automation clips. Not done: following an external clock.
- [x] 5. Audio editing: crossfades (linear), reverse, normalize, hit detection and quantize, formant preservation (LPC), bounce selection to audio.
- [x] 6. Smaller: triplet grid, per-note pan and fine pitch, export rate and range, collect samples, user and effect presets, sample loop points, sampler filter and pitch envelope, FM, fuller SFZ, 24 inserts, LUFS meter, spectrum. Wavetable oscillator and plugin-window edits in undo followed.
- [ ] 7. Done: app icon, disk-image installer that signs and notarizes given a Developer ID (`scripts/package.sh`; not yet run with a real certificate), third-party notices, crash log, user guide. To do: CLAP and VST3 hosting.

## To check (cleanup pass)

- Turn a knob in an Audio Unit window, then undo and redo (only the state restore is unit-tested). Wavetable by ear.
- By ear and eye: the loudness figures against another meter. (FM, preset menus and the crossfaded sampler loop checked 2026-12-01.)
- In the app: bounce or export a song with a plugin channel, then open its plugin window again.
- With a MIDI keyboard and an external synth: pedal, pitch wheel, MIDI out timing and clock; recording knob moves and the pitch wheel in the app.
- A stretched loop under a tempo ramp, by ear. Without a pinning marker or tempo change, stretching can place a hit up to ~60 ms early at half speed.
- A latent Audio Unit effect on one insert: it stays in time with the others.
- Stereo by ear: a wide loop through *Stretch*/pitch, a stereo SFZ instrument, and a stereo recording from a real interface.
- Stretching by ear: a repeat or double hit just before a warp marker at large stretches; smearing on pitch-shifted drums and vocals.
- Warp editor in the app: right-click delete; adding a marker to a clip set to *Off* pins the clicked spot (unit-tested only).
- Export a song with warped and pitched clips and compare it with playback.
- `cargo test --release` segfaulted once (2026-11-30); 25 back-to-back runs, then 150 more, on 2026-12-01 all passed. Cause unconfirmed, Audio Unit tests suspected; crashes now land in the log (Help → Show Log in Finder) with a backtrace.

### From the 2026-12-01 hands-on pass (fixes merged to main; re-check by eye/ear)

Passed and removed from the list: limiter on a hot master, 25-strip mixer, playlist snap and solo, crossfade, FM, preset menus, grid dragging and splitting, ruler menu, crossfaded sampler loop. MIDI-gear items were skipped.

- **Fixed and checked in the app (header clicks, stale selection, crossfade removal):** track-header S/M clicks no longer also place the brush pattern (the grid ignores clicks under the sticky header). Opening a project no longer keeps the old project's clip selection, which made unrelated clips look selected. Pressing *Crossfade* on an already crossfaded pair now removes it.
- **Quantize hits: changed, re-check by ear.** The hit detector now compares each window with the loudest of the last four, so dips inside a hit's tail stop reading as new hits (on the test loop it went from 17 markers to 16 for 16 hits). Still judged ~90% right and in need of more testing on real loops; a second blip the user heard was never located.
- **Keep formants clicks: not reproduced.** Offline, the formant output of the test voice (synthetic pulse-train "ah", +5 semitones) has fewer sample-to-sample jumps than plain shifting. Retry by ear with a real vocal before touching the LPC code.
- **Sampler loop from the first frame clicks:** by design (no crossfade there, and the test tone was not phase-matched). Retry with a real loop; decide whether to crossfade that case too.
- **Polish, fixed and checked:** the ruler menu's *Section name* field is padded, and the synth preset menu shows the loaded preset's name (*Custom* once a knob changes; a ★ saved preset is untested).
- **Window title (project name)** is set but hidden on purpose (the toolbar is the title bar). Decide whether to show the project name in the toolbar.

## In-app user guide (window and hints done; reference content to refresh before launch)

One Help window with two tabs: **Learn** (short task lessons: make a beat, record, mix, export) and **Reference** (collapsible tree by where each feature lives: menu bar, toolbar, each view, panels, settings; searchable; each entry says what it does, how to reach it, its shortcut). Opened from **Help → User Guide**, a toolbar **?** button, and a one-time first-launch welcome card (with "don't show again"). Empty views also show a one-line hint ("Click a step to add a hit").

- **Done**: the window, tabs, search, entry points and hints. Pages are plain text embedded in the binary; the existing `docs/GUIDE.md` seeds Learn.
- **Before launch**: re-read and refresh the Reference content (`src/guide.rs`, checked against the UI by a test) and add and any screenshots, since menus and buttons will keep moving. Generate the tree from the real menu and UI code, and add a test that fails when the guide names a menu item that no longer exists.
- Not doing: a guided tour overlay (breaks when the layout changes). A web copy (GitHub Pages) and an annotated demo project are possible later, from the same text.

## Local AI assistant (after launch, not started)

Decision: ship the first release without it. It needs listening and tuning by ear, and a model download plus its own testing, none of which belongs on the launch path. Target the release after the first one (1.1 if the first is 1.0). Offline only: nothing leaves the machine.

Two ideas, built on one foundation:

- **Command box.** Type "add a 1-4-3 piano progression", "make the 808 punchier", "add a kick on each 808 note". A small local model turns the sentence into a structured command; normal code applies it to `app.project`, so undo and audio sync work unchanged, and the user can Apply or Undo a preview. The model translates; it never writes notes directly.
- **Pattern variations.** "All that's left is an 808 pattern." Code generates many candidates that follow the song (the 808 on chord roots, gaps where the kick hits, slides, rhythm varied by seed), and the user auditions them in a loop with the other tracks, keeps or discards each, and circles back. Kept ones become named patterns ("808 A", "808 B") in the existing pattern list. Candidates are held outside the project while auditioning, since undo diffs the project every frame and a preview would pollute history.

Stages (each useful on its own):

1. **Command layer and text box**, with a keyword parser instead of a model: typed commands (add chord progression, set a parameter within bounds, add a note per note on another channel). Works with no download.
2. **Variation generator and audition panel** (next, previous, keep, discard), also without a model. Musical quality needs tuning by ear; tests can check structure (notes on chord roots, no overlaps, in range) but not taste.
3. **Optional model add-on** as the parser for both: offered the first time the box is opened (size stated, runs offline), downloaded straight from the model host, hash-checked, kept in `~/Library/Application Support/Beat Rack/Models/`, deletable. Constrained decoding so it can only output valid commands; run off the audio thread with limited threads. Pick permissively licensed weights. Check Apple's on-device model on macOS 26 as an alternative that avoids the download, and whether a notarized build needs a network entitlement.

## Later

CLAP and VST3 hosting (batch 7; Surge XT is installed in both formats to test with). Signing and notarization, once the app is shared.

Known limits are `shortcut:` comments in the code; `/ponytail-debt` lists them.
