# Beat Rack

A pattern-based DAW for macOS, written in Rust. Channel rack, piano roll, playlist, mixer with effects, MIDI input, WAV export.

```bash
cargo run --release
```

It opens with a short demo song. Press **Space** to play.

## Views

| View | Key | What it does |
|------|-----|--------------|
| Playlist | F5 | Arrange patterns into a song. Click to place the brush pattern, drag to move, drag the right edge to loop it longer, right-drag to delete. Click the ruler to set where song playback starts. |
| Channel Rack | F6 | Step-sequence the current pattern. Mute/solo, volume, pan and mixer routing per channel. Double-click a name for its piano roll; right-click for duplicate/move/delete. **+ Add channel** for built-in drums, a WAV, or a synth preset. |
| Piano Roll | F7 | Click to draw, drag to move, drag the right edge to resize, right-drag to erase, click the keyboard to audition. Snap, zoom, quantize. Drag in the velocity lane to set velocities. |
| Mixer | F9 | Master + 12 inserts with faders, pan, mute/solo and meters. Up to 8 effects per track: EQ, filter, delay, reverb, compressor, distortion, limiter. |

The **left panel** lists patterns (new, clone, delete, rename, length). The **right panel** edits the selected channel: sampler settings (tune, attack/release, one-shot, reverse) or the synth (2 oscillators, sub, noise, filter, envelopes, presets).

## Playing and recording

- **PAT / SONG** switches between looping the current pattern and playing the arrangement.
- Any connected **MIDI keyboard** plays the selected channel. **⌨ Keys** turns your computer keyboard into a piano (Z–M and Q–I rows).
- **● Rec** in pattern mode records what you play into the current pattern, snapped to the piano-roll grid.
- Drop a **.wav** anywhere on the window to load it into the selected channel.

## Files

- **⌘S / ⇧⌘S / ⌘O / ⌘N** — save, save as, open, new. Projects are `.beatrack` JSON; samples are referenced by path, so keep them where they are.
- **⌘Z / ⇧⌘Z** — undo / redo any edit.
- **File → Export** renders the song or the current pattern to a 24-bit WAV, with a reverb tail.

See [PLAN.md](PLAN.md) for the architecture and what's next.
