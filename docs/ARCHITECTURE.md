# Beat Rack Beta 4 developer guide

How the code is organised and the invariants to keep. For features see the [README](../README.md),
for the roadmap [PLAN.md](../PLAN.md), for rules aimed at contributors [CLAUDE.md](../CLAUDE.md).

Rust 2024, macOS only. UI is `egui`/`eframe`, audio is `cpal` (CoreAudio), plugins are Audio Units.

```bash
cargo run --release      # run (opens an empty project; File → Demo Songs has ten)
./scripts/check-release.sh  # format, lint, test, build and verify the app bundle
cargo build --release    # must finish with zero warnings
./scripts/bundle.sh      # target/Beat Rack.app
./scripts/package.sh     # disk image; signs and notarizes if DEVELOPER_ID + NOTARY_PROFILE are set
./scripts/licenses.sh    # regenerate docs/THIRD_PARTY.md
```

## Big picture

```
 UI thread (egui frame loop)                         audio thread (cpal callback)
 ┌──────────────────────────────┐   Cmd (SyncSender)  ┌───────────────────────────┐
 │ App owns Project             │ ───────────────────▶│ Engine::render            │
 │ views mutate app.project     │   Arc<Snapshot>     │  schedule → voices → mixer│
 │ audio_sync diffs & sends     │ ◀───────────────────│  → master → output buffer │
 │ history diffs for undo       │   Garbage (Receiver)│  never allocs/locks/frees │
 └──────────────────────────────┘                     └───────────────────────────┘
        ▲  atomics (Shared): position, meters, CPU load, scope/loudness rings
        │
 MIDI input thread (midir) → MidiMsg → App;   input stream (cpal) → InChunk → App (recording)
```

- **The UI owns the `Project`.** Views just mutate `app.project`. Every frame, `app/history.rs`
  diffs it against the last committed copy (undo/redo) and `app/audio_sync.rs` diffs it against
  what the engine last got (sends a new `Snapshot`, or a targeted `Cmd` for effects and plugins).
  No view talks to the engine directly for edits.
- **The audio thread only sees immutable `Arc<Snapshot>`** (project + decoded samples). New
  buffers are built on the UI thread and sent in via `Cmd`; anything the engine retires goes back
  through `Garbage` so it is freed on the UI thread.
- **Time is in steps** (`f64`, 1/16 note; `BAR` = 16 steps). Clip positions are fractional bars;
  `Project::at` maps bars to steps across time-signature changes. Tempo automation makes
  steps→seconds non-linear (`Project::secs_between`).

## Modules

| File | Role |
|---|---|
| `main.rs` | Opens the window, installs the theme and the log, builds `App`. |
| `project.rs` | Serializable model and edit helpers: `Project`, `Channel`/`Instrument` (Sampler, Synth, Slicer, Plugin), `Pattern`/`Note`, `Clip` (pattern, automation or `AudioClip`), `MixerTrack`/`Effect`, `AutoTarget` (every automatable control), `Automation`, tempo map, `sanitize`, strum/humanize/arpeggiate. |
| `demos/` | The ten demo songs, built as `Project`s (`mod.rs` has the list and helpers). |
| `engine.rs` | Real-time engine: `Snapshot`, `Cmd`, `Garbage`, `Shared`, `Engine`. Sample-accurate event scheduling in `BLOCK` = 32-frame blocks, voices (128 synth/sampler, 32 audio), audio clips, automation overrides, mixer bus with routing/sends/sidechain, plugin delay compensation, metronome, MIDI out and clock. Tests at the bottom. |
| `synth.rs` | Voice DSP: PolyBLEP oscillators, wavetable, FM, unison, LFO, filter, ADSRs, glide; sampler playback with loops, filter, pitch envelope. |
| `fx.rs` | `FxKind` + per-effect parameter spec tables (`Param`, max 6) and `FxState` DSP: EQ, parametric EQ, filter, delay, reverb, compressor (sidechain), distortion, saturator, bitcrusher, limiter (1.5 ms lookahead), chorus, flanger, phaser, transient shaper, width. |
| `au.rs` | Audio Unit v2 hosting: enumerate, instantiate, MIDI in, pull audio, parameters, state save/restore, native plugin windows (via objc2). `render`/`midi` never allocate. |
| `audio.rs` | cpal output/input streams, device lists, MIDI input and output threads. |
| `sounds.rs` | `Sample` and `Zone`; loading WAV, SFZ (multi-sample) and anything `afconvert` reads; auto-slicing; collecting/relocating a project's samples. |
| `kits.rs` + `build.rs` | 17 synthesized kits including the 116 Circuit Drums variations. `build.rs` embeds the recorded CC0 kits from `assets/kits/` (credits in `assets/kits/CREDITS.md`). |
| `stretch.rs` | Time-stretch/pitch-shift: WSOLA, tape resampling, LPC formant preservation, warp-marker resampling. UI-thread only. |
| `render.rs` | Offline render through the live `Engine`: bounce, WAV (16/24-bit PCM or 32-bit float), MP3 (LAME). Other formats go through `afconvert`. |
| `midi_file.rs` | Standard MIDI import/export (`midly`). |
| `analysis.rs` | Estimates tempo, key and single-note melody from the first minute of a browser preview on a cancellable worker. |
| `atomic.rs` | Stages files on the destination volume, flushes them and renames only on success. |
| `guide.rs` | Lesson text, reference tree, feature search and interface label checks. |
| `meter.rs` | BS.1770 LUFS (momentary/short/integrated) and master spectrum. |
| `presets.rs` | User presets as one JSON file each. `logfile.rs`: crash/error log in `~/Library/Logs/Beat Rack/`. |
| `menu.rs` | Native menu bar (muda). Edit commands are replayed as egui key/clipboard events. |

### `app/` — the shell, one `impl App` block per concern

| File | Concern |
|---|---|
| `mod.rs` | `App` state, `View` (Playlist/Rack/PianoRoll/Mixer), `new`, frame loop. |
| `audio_sync.rs` | Snapshot building, sample cache, plugin lifecycle, engine (re)start. |
| `history.rs` | Undo/redo by project diff; plugin-window edits join undo. |
| `files.rs` | `Settings`, open/save (atomic writes), recents, autosave and crash recovery, user data dir `~/Library/Application Support/Beat Rack`. |
| `input.rs` | Keyboard shortcuts and menu commands. |
| `recording.rs` | MIDI note and audio take recording (latency-compensated punch/loop takes), recording knob moves into automation, MIDI CC/learn. |
| `export.rs` | Export (WAV/MP3/AAC/FLAC/stems/MIDI), bounce-to-audio, MIDI import. |
| `generate.rs` | Builds four-bar diatonic progressions or two-bar drum patterns in the project meter. Drum generation checks channel capacity before inserting missing sounds. |
| `studio.rs` | Pads, variations, routing, statistics, Quick Start, diagnostics, mixer comparison and on-demand release checks. |
| `guide.rs` | Welcome templates, searchable lessons and reference navigation. |
| `edit.rs`, `windows.rs` | Selection/clipboard edits; dialogs and secondary windows. |

### `ui/` — one file per view

`toolbar`, `rack` (channel rack), `piano_roll`, `playlist` (clips, ruler, automation and warp
editors), `mixer`, `browser`, `side` (pattern list and channel panel). `theme.rs` holds the Apple
dark palette, fonts, and custom widgets (segmented control, meters); use its colors. `mod.rs` has
shared helpers (`automatable` wraps a control with the automation / MIDI-learn context menu).

## Data model and files

- Projects are `.beatrack` JSON: `Project` serialized with serde. Samples are referenced by path
  (see `sounds::collect_samples`). Plugin state is stored base64-encoded.
- Notes are keyed by channel id inside each `Pattern`; the step grid and piano roll edit the same
  notes. The playlist is a flat `Vec<Clip>` on `PlaylistRow`s (64 rows).
- Limits: 25 mixer tracks (master + 24 inserts), 8 effects per track, 128 channels, 6 parameters
  per effect.

## Project changes and recovery

The undo baseline, last saved project and engine snapshot serve different purposes. A committed edit can still be unsaved. The separate `disk_version` stores the exact bytes last opened or written. A normal save checks those bytes before backing up and again through `atomic::publish_checked` after flushing the staged file. A mismatch or missing file blocks replacement. This is an optimistic check, with no cross-process lock between the final check and rename.

`app/files.rs` keeps up to ten previous versions per project under `Backups` in the application support directory. The history folder key includes the project path, so moving the file can break automatic discovery. If parsing fails, recovery scans newest first and skips unreadable versions. An accepted backup is sanitized, has its sample references relocated and opens without a save path. Startup autosave recovery is a separate flow. Neither mechanism embeds external samples.

## Playback and editing paths

### Freeze and plugin lifetime

1. `App::toggle_freeze` captures plugin state and starts a background bounce of the row. Automation stays in the arrangement. The source project is retained to detect edits during rendering.
2. `poll_bounce` replaces the source clips with rendered audio routed to master. `PlaylistRow::frozen` holds the originals. The render carries a row identifier so unfreezing can find moved or split pieces.
3. `Idle::calculate` compares frozen and live clip references by channel ID. It propagates mixer usage through later routes and sends. Master, shared routes and the selected live channel stay available. Pattern mode and active pads disable this optimization.
4. `sync_audio` removes idle instruments with `Cmd::Plugin(id, None)` and effects with `Cmd::DropFx`. Retired instances return through `Garbage`. Selection and playback mode changes can require another sync even when project data is identical.

### Audio diagnostics and large projects

The output callback reports elapsed time divided by the buffer duration. A ratio above one increments `late_buffers`. Device xrun notifications, missing monitor samples and full input queues have separate atomic counters in `Shared`. They can describe overlapping events. Read or reset them from the UI. Keep logging, formatting and file access outside the callback.

The rack reserves the full scrollable width and builds buttons only for visible steps. Playlist waveform lookup deduplicates sources. Snapshot construction uses a set of active clip keys to evict obsolete stretched samples. The 768-clip regression renders at five positions across twelve tracks. It checks finite, audible output and does not establish a real-time CPU budget.

### Instruments, import and export

- Single-sample trim bounds are fractions stored in `SamplerParams`. A zero end means the full sample. Voice setup applies the range before forward or reverse playback. Multisample zones keep their own bounds.
- File drops and the MIDI picker both reach `App::import_midi_path`. The importer checks free channels and an 8192-step limit before editing. Each nonempty track adds a Keys channel. The file tempo is informational.
- Mixer grouping changes earlier inserts’ main routes while preserving sends. Bus presets serialize level, pan and effects. Loading validates the chain before replacing the strip and retains routing.
- `export_stems` clones the snapshot project for each part. Insert export solos the destination. Channel export isolates one rack channel and mutes playlist audio. Both skip normalization and use a new output directory. Integer WAV output can add triangular dither before rounding. Float output bypasses quantization.

### UI state and documentation

Panel visibility, scrolling speed and Studio Tools function keys belong to `Settings`. They must not mark the song dirty. The welcome screen loads starter projects through the normal discard flow. For new controls, update `src/guide.rs` and `docs/GUIDE.md`. Add new label sources to the guide test when introducing a UI module. Lesson search matches titles and body text independently of Reference search.

## Rules to keep

- **Real-time safety**: nothing in `Engine::render`/`handle` may allocate, lock, block or free.
  Preallocate per-block tables; send big buffers in via `Cmd`; return old ones via `Garbage`.
- **Saved files must keep loading**: new `Project`/`Clip` fields need `#[serde(default)]`
  (and `skip_serializing_if` to keep files small); repair loaded data in `Project::sanitize`.
- **New effect parameter**: add it to the spec table in `fx.rs` (≤ 6 per effect). The mixer UI and
  automation pick it up. New automatable control: add an `AutoTarget` variant in `project.rs`.
- **Stop is one protocol, `Engine::release_all`** (Stop, and every `Play`, so a jump or resume
  starts clean). Every sound source must go quiet through it, in this order:
  1. *Sources fade, never ring out.* Synth, sampler and slicer voices are choked (about 20 ms,
     whatever their release; one-shot samples included). Audio clips and the audition are
     dropped. Plugin instruments get all-notes-off, and MIDI out gets note-offs.
  2. *Then the effects are flushed* (`flush_fx`, after the fade, or the fade refills them):
     delay, chorus/flanger and reverb buffers are zeroed. Filters, EQ and dynamics hold almost no
     memory, so they settle by themselves.
  3. *Play* does steps 1 and 2 at once and also restarts the notes still held at the playhead
     (`sustaining`), so resuming inside a pad sounds straight away.
  A new sound source or stateful effect has to be added to this list, and to the test
  `stop_silences_every_kind_of_sound`. Known gaps: Audio Unit effect tails and plugin-instrument
  releases are the plugin's own; the app only sends all-notes-off.
- **A render that reaches its end isn't a Stop** (`Engine::ended`; live playback always loops): held
  notes are released, echoes and reverbs ring out into the file, and automation stays at its last
  values, so a fade-out doesn't jump back up under the tail.
- **When the song jumps while playing** (`Kind::Jump`: a loop coming round, a moved loop region),
  audio clips are cut and the ones under the new position start part-way in.
- **Replacing a plugin's project data** goes through `App::restore_plugins` (same slot, other state)
  or `reopen_plugin` (another project), or the running instance keeps its old settings and the next
  save writes them over the new ones. Reordering effects goes through `Project::swap_fx`/`remove_fx`,
  which take automation and MIDI controls along.
- **Engine features get a timing test** in `engine.rs` (120 BPM at 48 kHz = 6000 samples/step).
- **rustfmt must be able to format it**: it silently skips statements it cannot fit in 100
  columns. Put long tooltips in constants and split big UI closures into functions.
- **Zero warnings** in `cargo build --release`.
- Only add samples that are CC0/public domain, and record them in `assets/kits/CREDITS.md`.
- Known shortcuts are marked `shortcut:` in the code (`/ponytail-debt` lists them).

## Adding things — where to touch

| Task | Touch |
|---|---|
| Effect | `FxKind` + spec table + `FxState` in `fx.rs`; add a test. |
| Instrument parameter | `project.rs` params struct (`#[serde(default)]`), `synth.rs` DSP, `ui/side.rs`. |
| Automatable control | `AutoTarget` in `project.rs`, override array in `engine.rs`, wrap the widget with `ui::automatable`. |
| Engine command | `Cmd` in `engine.rs`, handler in `Engine::handle`, send from `app/audio_sync.rs`. |
| Export format | `app/export.rs` + `render.rs`. |
| View | New file in `ui/`, add a `View` variant in `app/mod.rs`, route in `input.rs` and `menu.rs`. |

## Testing and verifying

Run `./scripts/check-release.sh` on macOS. The same command runs on pushes and pull requests in [the regression workflow](../.github/workflows/regression.yml). It checks formatting, treats Clippy warnings as errors, runs locked release tests, builds the app and compares its executable with the release binary. It does not publish anything.

| Change | Quick local check |
|---|---|
| Guide content and lesson navigation | `cargo test --locked --release guide` |
| Freeze routing | `cargo test --locked --release shared_routes` |
| MIDI drop and small windows | `cargo test --locked --release compact_editors` |
| Large arrangement | `cargo test --locked --release stress_768` |
| Save conflict during staging | `cargo test --locked --release conflict_during_staging` |

Before distribution, listen on real hardware, exercise monitoring and recording, and compare a third-party Audio Unit before freeze and after unfreeze. Run `./scripts/package.sh` separately. Verify the mounted image contains the tested binary and opens to the install window (`scripts/install-background.swift` draws its background, `package.sh` places the icons). Attach the user guide and release notes to the GitHub release. Publish beta tags as prereleases with architecture and signing status clearly identified. The in-app release checker reads published GitHub tags, skips drafts and compares semantic versions.


## Beta 4 distribution checks

The kit builder generates preset names from five knob positions. The renderer accepts both Circuit Drums and the legacy identifier without rewriting old projects. Old recordings stay out of the current tree. The sample manifest covers Sonic Pi and the FreePats upright.

The release script runs scripts/licenses.sh --check against locked Cargo metadata. scripts/notices.py groups identical license texts, extracts nested native and font notices and validates the sample inventory. Review dependencies when upgrading. Run scripts/licenses.sh after reviewing new licenses and sample rights. Never accept a regenerated inventory without reviewing its diff.

scripts/make-app.sh copies notices and privacy information into Contents/Resources/Legal. The packager includes a second copy beside the app. scripts/source-archive.sh archives committed project files and vendors the locked dependencies for an offline build. See [REBUILD.md](REBUILD.md). The issue form is under .github/ISSUE_TEMPLATE. Diagnostics stay local until a user chooses to share them.
