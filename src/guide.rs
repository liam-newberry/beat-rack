//! The in-app user guide's text: short lessons (Learn) and a tree of every feature by where you
//! reach it (Reference). Plain data, drawn by `app/guide.rs`.
//!
//! Lesson bodies use light markup, one block per blank-line-separated paragraph:
//! lines starting `1. ` are steps, `- ` bullets, `> ` a tip; anything else is a paragraph.
//!
//! Every `Node::ui` label must appear as text in the UI source; a test fails when one is renamed.

pub struct Lesson {
    pub title: &'static str,
    pub body: &'static str,
}

pub struct Node {
    pub title: &'static str,
    /// What it does and how to reach it. Empty for a group.
    pub text: &'static str,
    /// Labels this entry names in the UI (checked by a test against the source).
    #[cfg_attr(not(test), allow(dead_code))]
    pub ui: &'static [&'static str],
    pub children: &'static [Node],
}

const fn group(title: &'static str, children: &'static [Node]) -> Node {
    Node {
        title,
        text: "",
        ui: &[],
        children,
    }
}

const fn leaf(title: &'static str, text: &'static str, ui: &'static [&'static str]) -> Node {
    Node {
        title,
        text,
        ui,
        children: &[],
    }
}

pub const LESSONS: &[Lesson] = &[
    Lesson {
        title: "Welcome",
        body: "Beat Rack makes music from patterns: write short loops, arrange them into a song, \
               mix, and export.\n\n\
               The window has four views, switched at the top left or with F5, F6, F7 and F9: \
               Playlist (the song), Channel Rack (the sounds and their steps), Piano Roll (notes) \
               and Mixer (levels and effects).\n\n\
               Add a channel, write a pattern, then press Space to play. Everything is also in the \
               menu bar.\n\n\
               > Right-click almost anything: knobs, faders, clips and channel names all have a \
               menu.",
    },
    Lesson {
        title: "Make a beat",
        body: "1. Choose File → New, then open the Channel Rack (F6).\n\
               1. In the left Browser, open a kit and double-click a kick to load it. Add more \
               channels the same way for a snare and a hat.\n\
               1. Click steps to switch hits on, then press Space to hear the pattern.\n\
               1. If it sounds stiff, raise Swing in the toolbar.\n\n\
               > Right-click a channel name to fill every 2nd, 4th or 8th step in one go.",
    },
    Lesson {
        title: "Add notes",
        body: "1. In the Channel Rack choose + Add channel and pick a Synth preset, or load an \
               808 or the piano from the Browser.\n\
               1. Open the Piano Roll (F7). Click to draw a note, drag to move it, drag its right \
               edge to lengthen it and right-drag to erase.\n\
               1. The lane under the grid sets each note's velocity, pan or fine pitch.\n\n\
               To play notes in instead, press Rec and use a MIDI keyboard, or switch Keys on \
               and play with the computer keyboard (Z to M and Q to I).\n\n\
               > Shift-drag selects several notes. Command-A selects all, and the arrow keys \
               nudge or transpose the selection.",
    },
    Lesson {
        title: "Arrange a song",
        body: "1. Open the Playlist (F5) and switch the toolbar's mode to SONG.\n\
               1. Pick a pattern as the brush and click to place it. Drag clips to move them and \
               drag the right edge to loop them longer.\n\
               1. Click the ruler (or switch Brush to Cursor and click the grid to play from that spot) to choose where playback starts. Shift-drag it to set a loop \
               region.\n\
               1. Right-click the ruler to name a section or change the time signature from that \
               bar on.\n\n\
               > Drop a sound file onto the playlist for loops and vocals. Select the clip to \
               stretch it to the tempo, pitch it, warp it or fade it.",
    },
    Lesson {
        title: "Record audio",
        body: "1. Pick your input in Beat Rack → Audio & MIDI Settings.\n\
               1. Arm Input in the toolbar and switch to SONG mode.\n\
               1. Set the start marker on the ruler, press Rec, then Play. You get a bar of \
               clicks first when Count-in is on.\n\
               1. Stop. The take lands on the playlist as an audio clip.\n\n\
               To record several takes, set a loop region first: each pass becomes a take on its \
               own row. Select one and press Use this take to comp.\n\n\
               > Use headphones so the speakers don't feed back into the mic.",
    },
    Lesson {
        title: "Mix",
        body: "1. In the Channel Rack, give each channel a mixer track.\n\
               1. In the Mixer (F9), set levels and pans, then press + Add effect on a track.\n\
               1. On a compressor, set Sidechain from to another track so this one ducks when \
               that one hits.\n\
               1. Select Master to see loudness and the spectrum, and put a limiter there to keep \
               peaks under 0 dB.\n\n\
               > Plugins you own show up under Audio Units in + Add effect.",
    },
    Lesson {
        title: "Automate a control",
        body: "1. Right-click a knob or fader, such as a filter cutoff or a track volume.\n\
               1. Choose Create automation clip. It lands on the playlist at the start marker.\n\
               1. Select it and draw its curve in the editor under the playlist. Hold Option and \
               drag a line to curve it.\n\n\
               Or press Rec during song playback and move the control: the move is written for \
               you.\n\n\
               > Right-click the tempo to automate tempo changes the same way.",
    },
    Lesson {
        title: "Save and export",
        body: "Save with Command-S. Projects are .beatrack files, and your samples stay where \
               they are, so use File → Collect Samples Beside Project before moving a project to \
               another folder or Mac.\n\n\
               File → Export Song (Command-E) writes a WAV. The same menu offers MP3, AAC, FLAC, \
               stems (one file per mixer track) and MIDI.\n\n\
               > If the app quits unexpectedly, it offers to recover your last autosave next time.",
    },
];

pub const REFERENCE: &[Node] = &[
    group(
        "Menu bar",
        &[
            group(
                "File",
                &[
                    leaf(
                        "New, Open…, Save, Save As…",
                        "Start, load and save a project (⌘N, ⌘O, ⌘S, ⇧⌘S). Open Recent lists your last ten. Work is autosaved every minute. When switching projects or quitting, choose Save, Don’t Save or Cancel.",
                        &["Open…", "Save As…"],
                    ),
                    leaf(
                        "Backups and templates",
                        "Open Backup as Copy opens an earlier save without changing the original. Up to ten prior saves are kept per project path. Save as Template keeps your setup and notes. New from Template starts an untitled copy.",
                        &[
                            "Open Backup as Copy…",
                            "Save as Template…",
                            "New from Template…",
                        ],
                    ),
                    leaf(
                        "Relink Missing Samples",
                        "Choose the replacement for each missing file. Every reference to that file updates together. Cancel stops the search and keeps completed changes. Save the project to remember the new locations.",
                        &["Relink Missing Samples…"],
                    ),
                    leaf(
                        "Demo Songs",
                        "Ten ready-made songs, from house and trap to ambient in 3/4, 4/4 and 6/8. Each is built \
                         from the app's own tools: open its Playlist, Mixer and Channel Rack to see how, or \
                         change anything and listen.",
                        &["Demo Songs"],
                    ),
                    leaf(
                        "Collect Samples Beside Project",
                        "Copies every sample the project uses into a folder next to it, so you can move the project.",
                        &["Collect Samples Beside Project"],
                    ),
                    leaf(
                        "Export Song…",
                        "Renders the whole song to a WAV with its reverb tail (⌘E). Bit depth, integer dither, sample rate and loop-region export are in Audio & MIDI Settings.",
                        &["Export Song…"],
                    ),
                    leaf(
                        "Export Song as MP3, AAC, FLAC",
                        "Renders the song even in Pattern mode. Watch progress or cancel in the status bar before final encoding.",
                        &[
                            "Export Song as MP3…",
                            "Export Song as AAC (.m4a)…",
                            "Export Song as FLAC…",
                        ],
                    ),
                    leaf(
                        "Export Individual Channels…",
                        "Render a separate WAV for each rack channel in pattern or song mode. Unfreeze first to recover individual parts.",
                        &["Export Individual Channels…"],
                    ),
                    leaf(
                        "Export Stems…",
                        "Choose a parent folder. Each export creates a fresh Stems folder with one WAV per used insert. Cancel in the status bar to stop. Completed tracks stay in the folder.",
                        &["Export Stems…"],
                    ),
                    leaf(
                        "Import MIDI… / Export MIDI",
                        "Drop a .mid or .midi file into any editor to import it as channels and a pattern, or export the song or current pattern as MIDI.",
                        &[
                            "Import MIDI…",
                            "Export Song as MIDI…",
                            "Export Pattern as MIDI…",
                        ],
                    ),
                ],
            ),
            group(
                "Edit",
                &[
                    leaf(
                        "Undo / Redo",
                        "Reverses any edit (⌘Z, ⇧⌘Z), including changes made in a plugin's own window.",
                        &["Undo", "Redo"],
                    ),
                    leaf(
                        "Cut, Copy, Paste, Duplicate, Delete, Select All",
                        "Work on selected notes or clips (⌘X, ⌘C, ⌘V, ⌘D, ⌘A). Paste lands under the mouse; Duplicate copies to the right.",
                        &["Duplicate", "Select All"],
                    ),
                ],
            ),
            group(
                "View",
                &[
                    leaf(
                        "Playlist, Channel Rack, Piano Roll, Mixer",
                        "Switch the main view (F5, F6, F7, F9). Detach / Dock Mixer gives the mixer its own window. Right-click a playlist header to freeze a track to audio or unfreeze its original clips.",
                        &[
                            "Playlist",
                            "Channel Rack",
                            "Piano Roll",
                            "Mixer",
                            "Detach / Dock Mixer",
                            "Freeze track",
                        ],
                    ),
                    leaf(
                        "Studio Tools",
                        "Play and record drum pads, make pattern variations, trace mixer routing, inspect session statistics and copy local diagnostics. Customize function keys in Help → Keyboard Shortcuts. Help → Quick Start walks through four views. Check for Updates contacts GitHub on request.",
                        &["Studio Tools…", "Quick Start…", "Check for Updates…"],
                    ),
                ],
            ),
            group(
                "Transport",
                &[leaf(
                    "Play / Stop",
                    "Starts or stops playback (Space).",
                    &["Play / Stop"],
                )],
            ),
            group(
                "Beat Rack",
                &[leaf(
                    "Audio & MIDI Settings…",
                    "Choose the output device and buffer size, audio input, MIDI connections, export options and the rack and piano roll accent color (⌘,). If you hear crackles, choose a larger buffer.",
                    &["Audio & MIDI Settings"],
                )],
            ),
            group(
                "Help",
                &[
                    leaf("User Guide", "Opens this guide.", &["User Guide"]),
                    leaf(
                        "Keyboard Shortcuts",
                        "A one-page list of every shortcut.",
                        &["Keyboard Shortcuts"],
                    ),
                    leaf(
                        "Show Log in Finder",
                        "Opens the log of errors and crashes. Send it with a bug report.",
                        &["Show Log in Finder"],
                    ),
                ],
            ),
        ],
    ),
    group(
        "Toolbar",
        &[
            leaf(
                "View switcher",
                "Playlist, Channel Rack, Piano Roll and Mixer, top left.",
                &["Playlist", "Channel Rack", "Piano Roll", "Mixer"],
            ),
            leaf(
                "Transport buttons",
                "Back to start, Play / Stop, and Record. Record writes notes into the current pattern, or, in song mode with Input armed, records audio.",
                &[],
            ),
            leaf(
                "Position, Tempo, Time, Swing",
                "The display in the middle. Drag or double-click the tempo to change it, or click TAP in time with music. TIME sets the time signature (2/4 to 12/8). Swing shifts off-beat 16ths.",
                &["POSITION", "TEMPO", "TAP", "TIME", "SWING"],
            ),
            leaf(
                "PAT / SONG",
                "PAT loops the current pattern. SONG plays the arrangement from the start marker.",
                &["PAT", "SONG"],
            ),
            leaf(
                "Count-in, Metronome",
                "A bar of clicks before recording, and a click while playing. The click is never exported.",
                &["Count-in", "Metronome"],
            ),
            leaf(
                "Keys",
                "Turns the computer keyboard into a piano (Z to M and Q to I). Oct sets the octave.",
                &["Keys"],
            ),
            leaf(
                "Input, Monitor",
                "Arm the audio input for recording. Monitor plays it through the speakers; use headphones.",
                &["Input", "Monitor"],
            ),
            leaf("? (Help)", "Opens this guide.", &[]),
        ],
    ),
    group(
        "Playlist (F5)",
        &[
            leaf(
                "Placing and editing clips",
                "Click to place the brush pattern, drag to move, drag the right edge to loop longer, right-drag to delete. Shift-drag box-selects. Clips can sit between bar lines; choose the snap in the playlist toolbar.",
                &[],
            ),
            leaf(
                "Ruler",
                "Click to set where song playback starts. Shift-drag to set a loop region. Right-click to name a section or change the time signature from that bar on.",
                &[],
            ),
            leaf(
                "Tracks",
                "64 rows. Each header has mute and solo, and a name you can edit.",
                &[],
            ),
            leaf(
                "Audio clips",
                "Drop a sound file onto the playlist. Select a clip for gain, mixer track, fades, reverse, normalize, pitch, tempo fitting (Tape or Stretch), warp markers, Mark hits and Quantize hits.",
                &["Fade in", "Keep formants"],
            ),
            leaf(
                "Crossfade, Bounce to audio",
                "Select two overlapping audio clips and press Crossfade; the button then reads Remove crossfade, and pressing it undoes the fade. Bounce to audio renders the selected clips, with effects and automation, into one clip, which also freezes a heavy plugin part.",
                &[],
            ),
            leaf(
                "Takes and comping",
                "With a loop region set, each recording pass becomes a take. Select one and press Use this take. Split takes (S) to pick the best section by section.",
                &[],
            ),
            leaf(
                "Automation clips",
                "Created by right-clicking a control. Select one to draw its envelope below the playlist. Option-drag a line to curve it. Plays in song mode.",
                &["Click to add a point"],
            ),
        ],
    ),
    group(
        "Channel Rack (F6)",
        &[
            leaf(
                "Step grid",
                "Click steps to switch hits on for the current pattern. Steps are ordinary notes, so the piano roll edits the same data.",
                &[],
            ),
            leaf(
                "+ Add channel",
                "Adds a built-in drum from a kit, a Slicer, a sample from a WAV file, or a Synth preset. Audio Unit instruments are in the Browser.",
                &["+ Add channel", "Slicer (chop a loop)…", "From WAV file…"],
            ),
            leaf(
                "Per-channel controls",
                "M mutes, S solos, then volume and pan, and which mixer track it plays through.",
                &[],
            ),
            leaf(
                "Channel name menu",
                "Right-click, or double-click for the piano roll: Open piano roll, Duplicate, Move up, Move down, Delete, fill every 1, 2, 4 or 8 steps, Clear steps, Automate pitch bend.",
                &[
                    "Open piano roll",
                    "Duplicate",
                    "Move up",
                    "Move down",
                    "Clear steps",
                    "Automate pitch bend",
                ],
            ),
        ],
    ),
    group(
        "Piano Roll (F7)",
        &[
            leaf(
                "Drawing and editing notes",
                "Click to draw, drag to move, drag the right edge to resize, right-drag to erase, click or slide on the keyboard to audition. ⇧-drag box-selects. ↑ ↓ transpose (⇧ for an octave), ← → nudge.",
                &[],
            ),
            leaf(
                "Snap and zoom",
                "Choose the grid (including triplets) and zoom in the roll's toolbar.",
                &[],
            ),
            leaf(
                "Velocity, Pan and Pitch lanes",
                "The lane under the grid sets each note's velocity, pan or fine pitch. Pan and pitch don't reach Audio Unit instruments.",
                &["VELOCITY", "PAN", "PITCH"],
            ),
            leaf(
                "Toggle slide",
                "A slide note glides from the previous note (808 slides).",
                &["Toggle slide"],
            ),
            leaf(
                "Tools",
                "Use Groove to move notes toward Straight, Shuffle, Laid back or Push timing. Strength controls how far they move. Strum chords up or down, humanize timing and velocity, or arpeggiate chords. They act on the selection, or every note if nothing is selected.",
                &["Tools"],
            ),
        ],
    ),
    group(
        "Mixer (F9)",
        &[
            leaf(
                "Tracks",
                "Master plus 24 inserts, each with a fader, pan, mute, solo and meter.",
                &[],
            ),
            leaf(
                "+ Add effect",
                "Up to 8 per track: EQ, parametric EQ, filter, delay, reverb, compressor, distortion, saturator, bitcrusher, limiter, chorus, flanger, phaser, transient shaper, stereo width, and Audio Unit effects. Reorder or bypass them on the track. ★ saves an effect's settings as a preset. Store A remembers level, pan and effects until you change projects. Swap A/B compares changes. Use Effect chains to save the rack in order or append a saved chain to free slots. Right-click a mixer name or playlist track header to choose its color.",
                &["+ Add effect"],
            ),
            leaf(
                "Sidechain",
                "On a compressor, set Sidechain from to a track number so it ducks to that track.",
                &["Sidechain from"],
            ),
            leaf(
                "Sends and routing",
                "Each insert can output to master or to a higher-numbered insert, and send to others.",
                &[],
            ),
            leaf(
                "Master loudness",
                "Select Master to see momentary, short-term and integrated LUFS, plus a spectrum.",
                &[],
            ),
        ],
    ),
    group(
        "Left panel",
        &[
            leaf(
                "Patterns",
                "List, create, clone, delete and rename patterns, and set each one's length.",
                &["Patterns"],
            ),
            leaf(
                "Browser",
                "Search by kit, folder or file name. Right-click a sound to save it as a favorite. Use ★ to filter favorites. Click a sound to estimate tempo and key. Melody → pattern creates a single-note transcription on the selected channel. Instruments (a recorded piano), 20 built-in kits (click to audition, double-click to load, or Load kit into rack), and a folder of your own sounds (WAV, FLAC, AIFF, CAF, MP3, M4A and SFZ instruments) chosen with Folder….",
                &["Browser", "Load kit into rack"],
            ),
            leaf(
                "Audio Unit plugins",
                "Browser → Plugins adds an Audio Unit instrument as a channel. Use the parameter filter and page arrows to find controls on large plugins. Plugins installed while the app is running appear after a restart. If a plugin causes a crash, choose Recover without Audio Units at recovery. Restart to enable plugins again.",
                &[],
            ),
        ],
    ),
    group(
        "Right panel",
        &[
            leaf(
                "Sampler",
                "Tune, attack, release, one-shot, reverse, loop points, a low-pass filter and a pitch envelope.",
                &[],
            ),
            leaf(
                "Synth",
                "Two oscillators with FM and a wavetable, sub, noise, filter, envelopes, LFO, glide and unison. Choose a preset (the menu shows its name, or Custom once you change a knob), or Save preset for your own.",
                &["Save preset"],
            ),
            leaf(
                "Slicer",
                "Chops a loop into playable slices: note C4 plays slice 1, C#4 slice 2, and so on.",
                &[],
            ),
            leaf(
                "Plugin instruments",
                "Parameters appear as sliders with a filter box. Open window shows the plugin's own interface; its settings save with the project.",
                &[],
            ),
        ],
    ),
    group(
        "Controls and automation",
        &[
            leaf(
                "Right-click a control",
                "Create automation clip, or MIDI Learn. Works on channel volume and pan, synth controls, mixer faders and every effect or plugin parameter.",
                &[],
            ),
            leaf(
                "MIDI Learn",
                "Choose MIDI Learn, then move a control on your keyboard. Mappings save with the project.",
                &[],
            ),
            leaf(
                "Recording knob moves",
                "With Rec on in song mode, moving a control writes it into an automation clip.",
                &[],
            ),
            leaf(
                "Pedal and pitch wheel",
                "A sustain pedal holds notes. The pitch wheel bends the selected channel by two semitones and can be recorded into an automation clip.",
                &[],
            ),
        ],
    ),
    group(
        "Settings",
        &[
            leaf(
                "Audio output",
                "Device and buffer size. Smaller buffers feel tighter when playing live but need more CPU.",
                &["Apply and restart audio"],
            ),
            leaf(
                "Export",
                "Choose 44.1, 48 or 96 kHz and optionally export only the loop. Normalize sets the mix sample peak to −1 dBFS before encoding. Stems keep their relative levels.",
                &["Export"],
            ),
            leaf(
                "Audio input",
                "Pick the recording device, and tick Record in stereo for two-channel takes.",
                &["Audio input"],
            ),
            leaf(
                "MIDI",
                "Choose a MIDI output, send MIDI clock, and manage MIDI mappings.",
                &["Send MIDI clock, start and stop"],
            ),
        ],
    ),
];

/// Breadcrumb paths and nodes for a search: every leaf whose title or text contains `query`.
pub fn search(query: &str) -> Vec<(String, &'static Node)> {
    fn walk(nodes: &'static [Node], path: &str, q: &str, out: &mut Vec<(String, &'static Node)>) {
        for n in nodes {
            if n.children.is_empty() {
                let hit = n.title.to_lowercase().contains(q) || n.text.to_lowercase().contains(q);
                if hit {
                    out.push((path.to_string(), n));
                }
            } else {
                let next = if path.is_empty() {
                    n.title.to_string()
                } else {
                    format!("{path} › {}", n.title)
                };
                walk(n.children, &next, q, out);
            }
        }
    }
    let mut out = vec![];
    let q = query.trim().to_lowercase();
    if !q.is_empty() {
        walk(REFERENCE, "", &q, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every UI source file, so a label renamed anywhere fails the guide's check.
    const SOURCES: &[&str] = &[
        include_str!("menu.rs"),
        include_str!("fx.rs"),
        include_str!("app/mod.rs"),
        include_str!("app/windows.rs"),
        include_str!("ui/toolbar.rs"),
        include_str!("ui/rack.rs"),
        include_str!("ui/piano_roll.rs"),
        include_str!("ui/playlist.rs"),
        include_str!("ui/mixer.rs"),
        include_str!("ui/browser.rs"),
        include_str!("ui/side.rs"),
        include_str!("ui/mod.rs"),
    ];

    fn labels(nodes: &'static [Node], out: &mut Vec<&'static str>) {
        for n in nodes {
            out.extend(n.ui.iter().copied());
            labels(n.children, out);
        }
    }

    #[test]
    fn every_label_the_reference_names_exists_in_the_ui() {
        let mut all = vec![];
        labels(REFERENCE, &mut all);
        assert!(all.len() > 40);
        let missing: Vec<_> = all
            .into_iter()
            .filter(|l| !SOURCES.iter().any(|s| s.contains(&format!("\"{l}"))))
            .collect();
        assert!(
            missing.is_empty(),
            "guide names UI text that is gone: {missing:?}"
        );
    }

    #[test]
    fn lessons_and_search_work() {
        assert!(LESSONS.len() >= 6 && LESSONS.iter().all(|l| !l.body.is_empty()));
        assert!(
            search("sidechain")
                .iter()
                .any(|(p, _)| p.starts_with("Mixer"))
        );
        assert!(search("zzzz-nothing").is_empty());
    }
}
