# Beat Rack Beta — user guide

This guide covers version 0.1.0-beta.2. Keep separate copies of important projects and samples while testing.

Beat Rack makes music from patterns: write short loops, arrange them into a song, mix, export.
This guide walks through a first track. The [README](../README.md) lists every feature.

## Install

Open the disk image and drag **Beat Rack** onto **Applications**. The app isn't signed or
notarized yet: if macOS refuses to open it, allow it in **System Settings → Privacy & Security**.

## 1. Make a beat

1. **File → New**. Open the **Rack** view (F6).
2. In the left **Browser**, open a kit and double-click a kick to load it. Add more channels for a
   snare and a hat.
3. Click steps to switch hits on. Press **Space** to hear the pattern.
4. Use **Swing** in the toolbar if it sounds stiff.

## 2. Add notes

1. Add a channel and set its type to **Synth** (or load an 808 or the piano).
2. Open the **Piano roll** (F7). Click to draw a note, drag to move it, drag its right edge to
   lengthen it, right-click to delete.
3. The lane underneath sets each note's velocity, pan or fine pitch.
4. To play it in instead: press **● Rec** and use a MIDI keyboard, or turn **Keys** on and use the
   computer keyboard.

## 3. Arrange the song

1. Open the **Playlist** (F5) and switch to **Song** mode.
2. Pick a pattern as the *Brush* and click to place it. Drag clips to move them; drag the right
   edge to loop them longer.
3. Right-click the ruler to name sections or change the time signature.
4. Drop a sound file onto the playlist for loops and vocals. Select the clip to stretch it to the
   tempo, pitch it, warp it, reverse it or fade it.

## 4. Record audio

Arm **Input** in the toolbar, set the start marker, press **● Rec** then **Space**. Use headphones.
Set a loop region first to record several takes and pick the best.

## 5. Mix

1. Give each channel a mixer insert (*Mixer* in the channel panel).
2. In the **Mixer** (F9), set levels and pans, then **+ Add effect**. A compressor's *Sidechain
   from* makes one track duck to another.
3. Select **Master** to watch loudness and the spectrum. A limiter there keeps peaks under 0 dB.

## 6. Automate

Right-click any knob or fader → **Create automation clip**, then draw its curve under the
playlist. Or press **● Rec** during song playback and move the control.

## 7. Export

**File → Export Song** (⌘E) writes a WAV; the same menu has MP3, AAC, FLAC, stems and MIDI.
Choose the sample rate in **Audio & MIDI Settings**. Before moving a project to another folder or
Mac, use **File → Collect Samples Beside Project**.

## If something goes wrong

- **No sound**: check the output device in **Audio & MIDI Settings**, and that no channel or track
  is soloed.
- **Crackles**: choose a larger buffer there.
- **Missing sample**: the status bar names the file; put it back or load another.
- **The app quit unexpectedly**: it offers to recover the autosave at the next launch. What went
  wrong is written to a log: **Help → Show Log in Finder**. Send that file along with a bug report.
- **A recording couldn't be saved** in ~/Music/Beat Rack/Recordings: it goes to
  ~/Library/Application Support/Beat Rack/Recordings instead (the status bar says where).

## Protect your work

- **File → Open Backup as Copy** opens a previous version as an untitled project. Beat Rack keeps up to ten earlier saves per project path in `~/Library/Application Support/Beat Rack/Backups`. Sort by modification date to find the newest one. Sample audio stays in its original location.
- **File → Save as Template** stores a reusable project including notes and mixer settings. Choose **New from Template** for a fresh copy.
- **File → Relink Missing Samples** asks for each missing file once. Cancel keeps the replacements already chosen. Save to persist them.
- If an Audio Unit crashes during a session, choose **Recover without Audio Units** when offered. To start directly in Safe Mode with the installed app closed, run `open -a "Beat Rack" --args --safe-mode`. Restart normally to enable plugins again.
- When the recording folders cannot be written, keep the app open and choose **Save take as WAV** on a writable drive. Pending takes are only in memory.
- On an output disconnect, playback stops and Beat Rack tries to reopen the output, falling back to the system default. Check the device and re-arm the mic before recording again.

## Faster editing and export

Search in **Browser** by folder, kit or sound. Right-click to favorite a sound and click ★ to see your favorites. Click to preview and double-click to load.

Use **Piano roll → Tools → Groove** to adjust the timing of selected notes. With no selection, Groove affects the whole channel in that pattern. Start with a low strength. **Mixer → Effect chains** saves the current effects in order. Loading a chain appends it after existing effects if there are enough free slots.

In **Audio & MIDI Settings**, drag a CC number to change a mapping or use **Learn** and move a controller. Turn on **Normalize** to set the song or pattern sample peak to −1 dBFS before encoding. Leave enough temporary disk space for the stereo float render. Stem exports preserve the balance between tracks.

## Organize a large project

Right-click a playlist track header or mixer name to assign a color. These colors travel with the project. The rack and piano roll accent in **Audio & MIDI Settings** is a personal preference. For Audio Units with many controls, filter parameters by name or step through the pages with the arrow buttons.

## Beta 2 studio tools

**View → Studio Tools** opens six tabs. Choose **Help → Keyboard Shortcuts → Customize Studio Tools shortcuts** to assign an available function key to a tab. Assigning the same key again moves it to the new tab.

- **Pads** maps the current bank of sixteen rack channels to 1–4, Q–R, A–F and Z–V. Click a pad or press its key to play C4. In Pattern mode, enable Record and press Play to capture one-step notes on the nearest step. Switch away from Pads to use the normal typing keyboard.
- **Variations** creates a separate pattern with varied velocities and occasional quiet repeats. Turn Record off first. The new pattern is selected in Pattern mode. Return to the original in Patterns to make another version.
- **Routing** shows inputs, mixer destinations and sends. Select a track to edit its strip.
- **Statistics** shows arrangement duration, channel and note counts, unique sound sources, cached sample memory and active time for the current session.
- **Quick start** opens each main view in turn. Use Show me to return to the view for the current step.
- **Diagnostics** lets you copy a summary without project names or paths. **Check for Updates** requests published release metadata from GitHub, including betas. It does not install software. Review any full log before sharing it.

### Freeze a track

Right-click a playlist track header and choose **Freeze track**. Beat Rack renders the row’s pattern and audio clips through their inserts into a stereo WAV, then plays it through the master. Automation clips remain in place. Leave the project unchanged during rendering. To restore the original arrangement, right-click the same header and choose **Unfreeze track**. This restores the original placements and removes associated frozen audio, including moved or split segments. Changes to shared patterns will be heard when you unfreeze. Shared effects, solo settings and sidechains can affect the result. This does not unload plugins. Unfreeze before editing the rendered clips or opening the project in an older version.

### Work with samples

Click a sound in the Browser to audition it. The analyzer examines up to the first minute in the background. A steady rhythm works best for tempo detection. A single sustained tone can show a pitch instead of a major or minor key. **Set project BPM** applies the estimate. **Melody → pattern** writes approximate single-note pitches and timing into a new pattern on the selected channel. Choose a pitched instrument for playback. Use **File → Export Pattern as MIDI** to save the notes.

### Compare mixes and align recordings

Choose **View → Detach / Dock Mixer** to keep the mixer visible while arranging. **Store A** remembers the selected strip’s level, pan and effect chain for this session. Change settings and click **Swap A/B** to compare. Click again to switch back. Save the project with the version you prefer active.

Choose **Audio & MIDI Settings → Appearance** to switch themes. Under **Audio input**, leave recording offset at zero unless a test recording consistently lands early or late. If a hit arrives 15 ms late, set the offset to −15 ms and record again. Negative values can trim the start of the take, so allow a lead-in. Existing recordings are unchanged.
