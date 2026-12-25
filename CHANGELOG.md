# Beat Rack release notes

## 0.1.0-beta.4

**Compatibility note** — Circuit Drums replaces the 116 recorded Fischer sounds with synthesized variants. Older projects keep their original references and display a warning. The sound changes. Listen before exporting, particularly in the House and Techno demos.

- Open a project by dropping its .beatrack file. Add multiple audio files to separate rack channels or successive playlist rows.
- The welcome screen now opens all ten demos and lets you remove stale recent items. Lesson search reuses results. The smaller initial window fits more laptop screens.
- Save As checks for changes to its destination during the save. Damaged frozen clips, invalid notes, bad routing and channel ID overflow receive additional checks. Kit loading stops before a partial import when channels are full.
- Long arrangements draw only the visible ruler and automation previews.
- Help → Report a Beta Issue opens local diagnostics and a link to the public feedback form. Help → Licenses & Privacy opens the installed notice collection.
- Exports, bounces and frozen tracks now keep their echo and reverb tails, and stay faded out after an automated fade. Before, the tail was silent. A bounced or frozen clip at the very end of a song still stops where the song does, so its length stays the same.
- Opening another project no longer leaves a plugin with the previous project's settings. Moving a plugin along the effect chain takes its settings with it.
- Moving or removing a mixer effect keeps automation clips and learned MIDI controls on the right effect. Removing one also removes the clips that drove it.
- Audio clips restart in the right place when a loop comes round. Stop also silences a browser preview.
- Automation on the right half of a split clip shows and edits its real curve. Quantize no longer pushes late notes out of the pattern. Bar and Beat snap follow the time signature.
- Notes played on the computer keyboard end when you let go, even after changing channel or octave. Notes still held when you press Stop are recorded.
- Duplicating a channel copies its volume, pan and MIDI output. MIDI import keeps overlapping and unfinished notes.
- Added an offline source archive builder and release checks for library notices, recorded sample hashes and packaged files.

This candidate targets Apple silicon. It is unsigned and unnotarized. Keep an independent copy of important work and test your own audio device and plugins before relying on a session.

## 0.1.0-beta.3

- Search 22 in-app lessons under Help → User Guide → Learn, including 14 new walkthroughs. The developer guide now covers audio diagnostics, freeze routing, recovery and release checks.
- Start with Beat starter, Keys or Pad from the welcome screen. Generate drum patterns in the rack and four-bar progressions in the piano roll. Drop MIDI files into either editor.
- Trim single samples without changing the source file. Group inserts into buses and save bus settings.
- Export separate WAV files for rack channels. Choose 16-bit, 24-bit or 32-bit floating point, with optional TPDF dither on integer output.
- Song mode releases Audio Units used exclusively by frozen material. Shared routes and the selected live channel stay available. The rack skips offscreen steps and the playlist reuses waveform data.
- Sample analysis uses finer tempo estimates and checks both stereo channels. Results are estimates, especially for syncopated beats and ambiguous keys.
- View can hide either side panel. Option-scroll zooms the playlist and piano roll. Small windows use a compact toolbar. Keyboard Shortcuts shows occupied keys and supports search.
- Beat Rack checks for external project changes before saving and offers readable history when opening a damaged file. Studio Tools reports device xruns, missed deadlines, monitor underruns and dropped input blocks.
- The macOS regression workflow checks formatting, lint, tests and the app bundle, including a 768-clip playback test.

### Testing notes

Keep a separate copy of projects and samples. Older versions can ignore trim settings. Unfreeze before exporting the original channels or moving projects back to an earlier beta. Shared effects can change how isolated renders sound. This Apple silicon test build is unsigned and has not been notarized.

## 0.1.0-beta.2

Open **View → Studio Tools** to play the rack from sixteen pads, make variations, inspect mixer routing and see project statistics. **Help → Quick Start** walks through the four main views.

- Right-click a playlist track header to freeze it to audio. Unfreeze restores the original clips, even after closing and reopening a Beta 2 project.
- Audition a sample to estimate its tempo and musical key. Turn a simple monophonic melody into a new pattern for MIDI export.
- Use **Store A** and **Swap A/B** to compare a track’s level, pan and effects. Open **View → Detach / Dock Mixer** for a separate mixer window.
- Choose Graphite, Midnight or Evergreen in settings. Assign function keys to Studio Tools tabs under **Help → Keyboard Shortcuts**.
- Fine-tune recording alignment by up to 500 ms in either direction. Changes apply to future takes.
- Copy local diagnostics or check GitHub releases on demand. The app never downloads an update automatically.
- Reduced repeated trigonometry in the spectrum analyzer. Switching sounds cancels obsolete analysis work.

### Testing notes

Save a copy before opening an existing project. Older builds cannot restore frozen clips, so unfreeze before taking a project back to Beta 1. Freezing renders a row in isolation, which can change the sound of shared effects and sidechains. Keep the original samples available. Key, tempo and melody detection are estimates. This build is unsigned and intended for testing.

## 0.1.0-beta.1

First labeled macOS beta. Includes versioned project backups, recovery without Audio Units, recording rescue, templates, missing-file relinking, searchable favorites, track colors, groove presets, mixer effect chains, export progress and cancellation, and optional peak normalization.
