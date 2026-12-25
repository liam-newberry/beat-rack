# Beat Rack Beta

**0.1.0-beta.4** is an Apple silicon macOS beta candidate. Back up important sessions and samples before testing. Open **Help → User Guide → Learn** for 22 searchable lessons.

**Upgrading from Beta 3?** Circuit Drums replaces a recorded kit. All 116 legacy sound names still work but the audio has changed. Listen before exporting. See the [release notes](CHANGELOG.md), [privacy guide](docs/PRIVACY.md) and [Beta 3 notice supplement](docs/BETA-3-NOTICES.md).

A pattern-based DAW for macOS, written in Rust. Channel rack, piano roll, playlist, mixer with effects, MIDI input, WAV export.

```bash
cargo run --release
```

Or build a double-clickable app with `./scripts/bundle.sh` → `target/Beat Rack.app`.

Choose a template on the welcome screen or start with an empty project. To get started, add a channel, write a pattern, then press **Space** to play. **File → Demo Songs** has ten finished songs (house, trap, lo-fi, drum and bass, synthwave, Afrobeats, techno, ambient, Jersey club and a 7/8 fusion piece) built only from the app's own channels, effects and automation; open one to see how it is made. The **?** button in the toolbar (or **Help → User Guide**, ⇧⌘/) opens the in-app guide: short lessons plus a searchable reference. Everything is also in the macOS menu bar (File, Edit, View, Transport, Window, Help); **Help → Keyboard Shortcuts** lists every shortcut.

New here? Start with the [user guide](docs/GUIDE.md). Contributing? See the [developer guide](docs/ARCHITECTURE.md). `./scripts/package.sh` builds an installable disk image, signed and notarized when `DEVELOPER_ID` and `NOTARY_PROFILE` are set (see the script). `./scripts/licenses.sh` refreshes [the third-party notices](docs/THIRD_PARTY.md) shipped with it.

## Views

| View | Key | What it does |
|------|-----|--------------|
| Playlist | F5 | Arrange patterns into a song. Click to place the brush pattern, drag to move, drag the right edge to loop it longer, right-drag to delete. Click the ruler to set where song playback starts, or switch the toolbar's **Brush** to **Cursor** and click anywhere in the grid to play the song from exactly that spot (like clicking a video's timeline). |
| Channel Rack | F6 | Step-sequence the current pattern. Mute/solo, volume, pan and mixer routing per channel. Double-click a name for its piano roll; right-click for duplicate/move/delete, or to fill every 1, 2, 4 or 8 steps (or clear them). **+ Add channel** for built-in drums, a WAV, or a synth preset. |
| Piano Roll | F7 | Click to draw, drag to move, drag the right edge to resize, right-drag to erase, click the keyboard to audition. Snap, zoom, quantize. Drag in the velocity lane to set velocities. |
| Mixer | F9 | Master + 24 inserts with faders, pan, mute/solo and meters. Up to 8 effects per track: EQ, parametric EQ, filter, delay, reverb, compressor, distortion, saturator, bitcrusher, limiter, chorus, flanger, phaser, transient shaper, stereo width, and Audio Unit effects. |

**Editing (piano roll and playlist):** ⇧-drag to box-select, drag any selected item to move the whole selection, ⌘A select all, ⌘C / ⌘V copy and paste (pastes under the mouse), ⌘D duplicate to the right, ⌫ delete, ←→ nudge. In the piano roll ↑↓ transpose (⇧ = octave).

**Automation:** right-click any knob or fader (channel volume/pan, synth cutoff/resonance, mixer faders/pan, every effect parameter, plugin parameter sliders) → *Create automation clip*. It lands on the playlist at the start marker; select it and draw its envelope in the editor under the playlist. Automation plays in song mode.

**Audio clips:** drop a WAV onto the playlist (or use the browser's *+ Playlist*). Select it to set gain, mixer track, pitch, tempo fitting and warp markers. Audio plays at its original speed and pitch until you change them.

**Sidechain:** set a compressor's *Sidechain from* to a mixer track number; e.g. put the kick on its own track and duck bass and synths to it.

The **left panel** has two tabs. **Patterns** lists patterns (new, clone, delete, rename, length). **Browser** starts with **Instruments**: a recorded CC0 upright piano played as a multi-sample (each key uses the nearest recorded note, and hard hits use the loud recordings). The 20 kits include three recorded Sonic Pi kits, 116 synthesized Circuit Drums variations and 16 other synthesized kits (208 more sounds including Classic 808, Trap Hard, Trap Dark, Bay Slap, Hyphy, Drill, Boom Bap, Lo-Fi Dusty, Memphis, G-Funk, House, Techno, Afrobeats, Jersey Club, Phonk, Rage); click to audition, double-click to load, or *Load kit into rack*. Below that it shows a folder of sound files (pick it with *Folder…*): WAV, FLAC, AIFF, CAF, MP3 and M4A, plus **SFZ instruments**, which load as multi-samples with their velocity layers. Click to audition, double-click to load into the selected channel, or add as a new channel or audio clip (SFZ instruments go in channels only). Formats other than WAV are decoded with macOS's built-in `afconvert`. SFZ instruments load in the background (the status bar says when they're ready; the channel is silent until then). The **right panel** edits the selected channel: sampler settings (tune, attack/release, one-shot, reverse) or the synth (2 oscillators, sub, noise, filter, envelopes, presets: the preset menu shows the one you loaded, or *Custom* once you change a knob).

## Playing and recording

- **PAT / SONG** switches between looping the current pattern and playing the arrangement.
- Any connected **MIDI keyboard** plays the selected channel. **⌨ Keys** turns your computer keyboard into a piano (Z–M and Q–I rows).
- **● Rec** in pattern mode records what you play into the current pattern, snapped to the piano-roll grid. With **Count-in** on, you get one bar of clicks first.
- **Stereo**: two-channel sound files, clips and takes play in stereo; channel and insert pan balance the two sides. Takes record in mono (all inputs mixed) unless *Record in stereo* is ticked in Audio & MIDI Settings, which records inputs 1 and 2. Input monitoring is mono.
- **Audio recording**: arm **Input** in the toolbar (pick the device in Audio & MIDI Settings), switch to song mode, press **● Rec** and play. Recording starts at the song start marker after the count-in. When you stop, the take is saved as a WAV in `~/Music/Beat Rack/Recordings` and dropped on a free playlist row at that bar, where it can be moved, split, faded and routed like any audio clip. Takes are placed where you heard the song while playing (cpal's capture and playback timestamps cancel the interface's input and output latency). **Monitor** (shown once Input is armed) plays the input through the output; use headphones.
- **Punch-in and takes**: set a loop region (⇧-drag the ruler, or press **Loop** next to the start marker for 4 bars) before recording and only that section is recorded, once per pass. Each pass becomes a take on its own row. While you record, the takes are muted so earlier passes don't play into the mic. When you stop, the last full pass plays. To comp, select a take and press **Use this take**: it plays and the other takes over those bars are muted. Split the takes (select them, press S) to pick the best take section by section. An older recording under the punch keeps playing: split it and tick **Mute** on that section.
- **Metro** toggles a metronome click (never exported).
- **Recording knob moves**: with **● Rec** on in song mode, moving a volume, pan, filter, effect or plugin control writes it into an automation clip (a new one if none covers that spot). MIDI-learned knobs record the same way. The tempo isn't recorded. ⌥-drag a line in an automation clip to curve it.
- **Pedal and wheel**: a MIDI sustain pedal holds notes (recorded at their held length), and the pitch wheel bends the selected channel ±2 semitones. Moving the wheel while recording over the song writes a pitch-bend automation clip (or right-click a channel name → Automate pitch bend to draw one); bend clips reach plugin instruments and MIDI out too, and a held wheel wins over a clip.
- **MIDI out**: pick an output in Audio & MIDI Settings, set a channel's *MIDI out* channel, and its notes play the external gear. *Send MIDI clock* adds clock, start and stop. Beat Rack doesn't follow an external clock.
- **Piano roll extras**: triplet grids, and a lane under the grid for each note's velocity, pan or fine pitch (pan and pitch don't reach Audio Unit instruments).
- **Sound design**: the sampler has loop points (the seam is crossfaded when the loop starts past the first frame), a low-pass filter and a pitch envelope; the synth has FM and a wavetable oscillator that morphs through four waveforms. SFZ files may use loops, tuning, volume, attack/release and round robins. Save your own synth presets (*Save preset*) and effect settings (★ on an effect).
- **Plugin windows**: changes made in a plugin's own window join undo (while a window is open, parameter changes are picked up about once a second).
- **Mixing**: 24 inserts. With Master selected, the mixer shows loudness (momentary, short-term, integrated LUFS) and a spectrum.
- **Export options** (Audio & MIDI Settings): 44.1, 48 or 96 kHz, and just the loop region. **File → Collect Samples Beside Project** copies every sample into a "<name> Samples" folder, so the project can be moved.
- **Timeline**: the playlist snaps to bars, beats or 1/16s. Right-click the ruler to name a section or change the time signature from that bar on. Track headers have mute and solo (solo leaves automation running). There are 64 tracks.
- **Tap tempo**: click **TAP** next to *TEMPO* in time with the music; the tempo follows the last eight taps (pause for two seconds to start over).
- **Tempo changes**: right-click the tempo → *Create automation clip*. Where the clip plays, its envelope sets the song tempo (draw a ramp for a speed-up or slow-down; click a point to type an exact BPM). Outside tempo clips the toolbar tempo applies. Notes, audio clips (including *Tape*/*Stretch* ones and warp markers), recording, the metronome and exports follow it; synced delays still follow the toolbar tempo.
- **Time signature**: pick it under **TIME** in the toolbar (2/4 to 12/8). It applies to the whole song: bars, the metronome accent, the count-in and the position readout follow it, and clips stay on their bar numbers. Set pattern lengths to match (12 steps for a 3/4 bar).
- **Editing audio clips**: *Reverse*, *Normalize*, *Keep formants* (for pitch-shifting voices), *Mark hits* / *Quantize hits* (warp markers on every transient). Select two overlapping audio clips and press **Crossfade**; the button reads **Remove crossfade** once they're crossfaded, and pressing it undoes the fade. **Bounce to audio** renders the selected clips, with their insert effects and automation, into one audio clip in their place (this is also how to freeze a heavy plugin part).
- **Fitting loops to the tempo**: select an audio clip and pick *Tempo → Tape* (speed and pitch follow the tempo) or *Stretch* (follows the tempo, keeps the pitch). *Recorded at* is read from the file name when it says e.g. `92bpm`; otherwise type it. *Fit length* resizes the clip to match. While you drag the tempo, Stretch clips play the Tape version until you let go.
- **Pitch-shift**: *Pitch* on a selected audio clip moves it up or down by up to 24 semitones (decimals are cents) without changing its timing, in any tempo mode.
- **Warp markers**: to put a late or early hit on the beat, select the clip, click that hit in the waveform under the playlist and drag the marker to the grid line (it snaps to 1/16; hold ⌘ to place it freely). The audio between markers is stretched to fit, keeping its pitch; after the last marker it plays at the clip's own speed. Right-click deletes a marker, *Clear warp* removes all, and dragging the first marker onto the start trims what comes before it. Adding a marker switches the clip to *Stretch*; markers are ignored (but kept) in *Off* and *Tape*. Like *Stretch*, they follow the song tempo, tempo clips included. While you drag, the clip plays without pitch or warp until you let go.
- Drop a **.wav** anywhere on the window to load it into the selected channel.

## Plugins

Beat Rack hosts **Audio Unit** plugins (macOS's native format; most commercial and free plugins ship one).
- **Instruments**: Browser → *Plugins → Audio Unit instruments* adds one as a channel, or pick *Plugin…* in a channel's Type row. Patterns, the piano roll, MIDI keyboards and recording drive it like any channel.
- **Effects**: Mixer → *+ Add effect → Audio Units* puts one in an insert slot (it adds 32 samples, 0.7 ms, of latency, plus whatever the plugin reports; the mixer delays the other tracks to match).
- Parameters show as sliders (instruments in the channel panel, with a filter box; effects on their mixer card), and changed values save with the project. **Open window** (channel panel) or **Window** (mixer card) shows the plugin's own interface; presets and settings made there save with the project. Right-click a parameter slider to automate it or MIDI-learn it; automation hands the parameter back to its own value when it ends. A plugin that's missing when a project opens is bypassed.
- Plugins installed while Beat Rack is running appear after a restart.

## Tools and settings

- **Piano roll → Tools ▾**: strum chords up/down, humanize timing and velocity, or arpeggiate chords (1/32 to 1/4, up/down/up-down/random). Works on the selection, or every note if nothing is selected.
- **Beat Rack → Audio & MIDI Settings… (⌘,)**: pick the output device and buffer size (restarts audio live), see CPU load, and manage MIDI mappings. The status bar shows CPU at all times.
- **MIDI Learn**: right-click any knob or fader → *MIDI Learn*, then move a control on your MIDI keyboard. Mappings save with the project.

## Files

- **⌘S / ⇧⌘S / ⌘O / ⌘N** — save, save as, open, new. Projects are `.beatrack` JSON; samples are referenced by path, so keep them where they are.
- **⌘Z / ⇧⌘Z** — undo / redo any edit.
- **File → Open Recent** lists your last 10 projects. Unsaved work is autosaved every minute; if the app ever quits uncleanly, it offers to recover on the next launch. Saves replace the file in one step, so a crash mid-save leaves the old file intact. **Help → Show Log in Finder** opens the log of errors and crashes.
- **Export progress** appears in the status bar. Cancel during rendering to keep an existing mix intact. Each stem export creates a new Stems folder inside the chosen folder. Completed stems remain if you cancel.
- **File → Export** renders the song or the current pattern to a 16-bit, 24-bit or 32-bit float WAV (with a reverb tail), the song to MP3 (320 kbps), AAC (.m4a) or FLAC, stems (one WAV per mixer insert or individual rack channel), or the song or the current pattern to a MIDI file (notes as written, without swing; a song file also carries its tempo and time-signature changes). **File → Import MIDI** brings a .mid in as channels and a pattern.

See [PLAN.md](PLAN.md) for the architecture and what's next.

## Licenses

MP3 export uses the [LAME](https://lame.sourceforge.io) encoder (LGPL-3.0), built in via the `mp3lame-encoder` crate. See [sample credits](assets/kits/CREDITS.md), [complete notice collection](docs/NOTICES.txt) and [source and relinking instructions](docs/REBUILD.md).

## License

Beat Rack is free software: you can redistribute it and/or modify it under the terms of the GNU
General Public License as published by the Free Software Foundation, either version 3 of the
License, or (at your option) any later version. It is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; see [LICENSE](LICENSE) for details. Copyright © 2026 Liam
Newberry. The libraries it uses keep their own licenses: [third-party notices](docs/THIRD_PARTY.md).

## Local release check

On macOS, run `./scripts/check-release.sh` with Rust, rustfmt and Clippy installed. It checks formatting, lints all targets, runs the optimized tests including all ten demo renders, then rebuilds and verifies `target/Beat Rack.app`. It also checks the notices, sample hashes and installed legal files. Build the matching offline sources with `./scripts/source-archive.sh` from a clean checkout. Signing, notarization and publishing are separate steps.
