# Beat Rack — user guide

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
