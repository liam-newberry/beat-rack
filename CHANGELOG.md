# Beat Rack release notes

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
