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
    Lesson {
        title: "Choose a starter",
        body: "1. Open Help → Welcome and Templates. Save any changes to the current project before switching.\n\
               1. Pick Beat starter for a kit and lead, Keys for chords or Pad for sustained notes. Keys and Pad open the piano roll.\n\
               1. Press F6 to check the channels. Use File → Save As to give this project its own name.\n\n\
               > My templates opens a saved template as an untitled copy. Recent projects opens the original.",
    },
    Lesson {
        title: "Generate a beat",
        body: "1. Open the Channel Rack (F6) and turn Record off. Choose Drum pattern.\n\
               1. Pick House for a steady kick, Boom bap for syncopation or Half-time for a slower backbeat. Enable Hat fill for variation.\n\
               1. Choose Create new pattern. Press Space to listen to the two bars, then click steps to edit the hits.\n\n\
               > The generator reuses matching Trap Hard channels or adds the missing ones. Your earlier pattern stays in the left panel.",
    },
    Lesson {
        title: "Write a progression",
        body: "1. Start with Keys or select a pitched channel. Open Piano Roll (F7), turn Record off and choose Progression.\n\
               1. Choose C and leave Minor off. Select I – V – vi – IV for C, G, A minor and F. Leave Seventh chords off for triads.\n\
               1. Choose Create new pattern and press Space. Each chord occupies one bar. Move individual notes to change the voicing.\n\n\
               > Generate again with Minor or Seventh chords enabled. Compare the two patterns using the pattern list.",
    },
    Lesson {
        title: "Bring in MIDI",
        body: "1. Drop a .mid or .midi file onto any editor. File → Import MIDI opens the same importer.\n\
               1. Look for the new pattern named after the file. The piano roll selects its first imported channel. Use the channel menu to inspect the other parts.\n\
               1. Select PAT and press Space. Compare the file tempo in the status bar, when available, with the project tempo before adjusting it.\n\n\
               > Each track with notes needs a free Keys channel. Split files longer than 8192 steps. Timecode-based MIDI is unsupported.",
    },
    Lesson {
        title: "Find tempo and key",
        body: "1. Open Browser in the left panel and audition a steady loop. Wait for the BPM and key estimate below the selected sound.\n\
               1. Compare the beat with the metronome. If the pulse feels twice or half as fast, check by ear before choosing Set project BPM. This changes the whole project.\n\
               1. For a single-note melody, select a pitched channel and choose Melody → pattern when available. Open the piano roll to correct short or missing notes.\n\n\
               > Analysis covers the first minute. A pitch label identifies one strong note. It does not establish a major or minor key.",
    },
    Lesson {
        title: "Trim a sample",
        body: "1. Select a single-sample channel. Show the inspector from View if it is hidden, then expand Trim sample.\n\
               1. Play a repeating note. Raise Start to remove leading silence and lower End to shorten the tail. A value of 0.25 means one quarter of the source length.\n\
               1. Check the attack and release, including reverse playback if used. Choose Restore full sample to recover the full range.\n\n\
               > The project stores playback boundaries. The audio file stays intact. Multisample zones retain their own boundaries.",
    },
    Lesson {
        title: "Make a drum bus",
        body: "1. In Channel Rack, send a kick to insert 1 and a clap to insert 2. Open Mixer (F9) and select insert 3.\n\
               1. Choose Group into bus, check inserts 1 and 2 and click Route selected. Play the beat and lower insert 3 to hear both parts change together.\n\
               1. Set the level, pan and effects. Stop playback, open Bus presets, enter a name and choose Save bus preset.\n\n\
               > Choose the preset on another strip to replace its level, pan and effects. Routing stays unchanged. Grouping keeps existing sends, so check for parallel signals.",
    },
    Lesson {
        title: "Freeze and restore",
        body: "1. In Playlist (F5), stop playback and right-click the header of an unmuted track. Choose Freeze track. Wait until the render finishes before editing.\n\
               1. Switch to SONG and play the same section. Compare the sound, especially when using shared effects or sidechains.\n\
               1. Right-click the same header and choose Unfreeze track before changing the source notes or exporting individual parts.\n\n\
               > Song mode can unload Audio Units used only by frozen clips. Shared paths and the selected live channel stay active. Pattern mode and pads can load instruments again.",
    },
    Lesson {
        title: "Choose WAV quality",
        body: "1. Open Audio & MIDI Settings and find WAV under Export. Choose 24-bit for an integer mix, 16-bit when required for delivery or 32-bit float for further processing.\n\
               1. For a final integer export, enable TPDF dither to add a small amount of noise before rounding. Leave it off if another mastering stage will handle dithering.\n\
               1. Check the sample rate and loop setting. Use File → Export Song for the arrangement or Export Pattern for the current pattern.\n\n\
               > Floating-point output skips dithering. If you enable normalization, song and pattern peaks target −1 dBFS.",
    },
    Lesson {
        title: "Export separate parts",
        body: "1. Unfreeze any parts you want to separate. Choose PAT for the current pattern or SONG for the arrangement. Check the loop range in settings.\n\
               1. Choose File → Export Individual Channels and select a parent folder. Each rack channel gets a numbered WAV in a fresh Stems folder, including muted channels.\n\
               1. For playlist audio routed to inserts, use File → Export Stems instead. Check the files together from the same start position.\n\n\
               > Separate channel renders exclude playlist audio. Stems skip normalization. Shared compressors and effects can react differently when parts play alone.",
    },
    Lesson {
        title: "Set up your workspace",
        body: "1. In View, toggle the left panel and inspector independently. Drag the panel edges to resize. Choose Focus Layout to hide both.\n\
               1. In Piano Roll or Playlist, hold Option and scroll over the grid to zoom smoothly. Change Editor scrolling under Appearance in Audio & MIDI Settings.\n\
               1. Choose View → Restore Panels and Zoom to bring back both panels and the default zoom.\n\n\
               > On narrow windows use the editor menu at the left and Options at the right. When input is armed, the button reads Input armed. Hover over controls for hints.",
    },
    Lesson {
        title: "Assign a shortcut",
        body: "1. Open Help → Keyboard Shortcuts and search the reference list by key or action. Try Record.\n\
               1. Expand Customize Studio Tools shortcuts. Choose an available function key beside Diagnostics. Occupied keys display their current owner.\n\
               1. Close the window and try the key. If macOS uses it for a system control, try holding Fn as well.\n\n\
               > Choosing an occupied key transfers it. Choose Off to remove one binding or Clear custom bindings to remove all Studio Tools bindings. Editor keys F5, F6, F7 and F9 stay fixed.",
    },
    Lesson {
        title: "Check for dropouts",
        body: "1. Open View → Studio Tools → Diagnostics. Choose Reset audio counters, play a busy section and watch for Audio ! in the status bar.\n\
               1. Hover over the warning. A device xrun is reported by the audio driver. A late buffer exceeded its time budget. Monitor underruns mean monitoring ran short. Lost input blocks can leave gaps in a take.\n\
               1. Try a larger output buffer in Audio & MIDI Settings, then apply and restart audio. Reset the counters and replay the same section.\n\n\
               > Counts can overlap. Compare the same section before and after freezing a busy track. If input blocks were lost, check the recording before keeping it.",
    },
    Lesson {
        title: "Recover a project",
        body: "1. If Beat Rack reports that the file changed on disk, use Save As and choose a different name. Compare both copies before deciding which one to keep.\n\
               1. If a damaged file cannot open, accept the newest readable backup when offered. To choose a different version, use File → Open Backup as Copy.\n\
               1. Check the arrangement, plugins and samples. Relink missing sounds and save the recovered project under a new name.\n\n\
               > Backups depend on local save history. After an unexpected quit, the startup autosave prompt may offer newer unsaved work. Keep independent copies of samples.",
    },
];

pub const REFERENCE: &[Node] = &[
    group(
        "Beta tools",
        &[
            leaf(
                "Circuit Drums",
                "Choose Circuit Drums in the Browser for 116 synthesized sounds. Projects using the retired Fischer kit retain their original references but will sound different. Audition before exporting.",
                &[],
            ),
            leaf(
                "Beta feedback and privacy",
                "Help → Report a Beta Issue opens Diagnostics. Copy a summary, review it and use the GitHub link for the public form. Help → Licenses & Privacy explains local files and network use.",
                &["Report a Beta Issue", "Copy diagnostics"],
            ),
            leaf(
                "Templates and workspace",
                "Use Help → Welcome and Templates for starter projects. View controls the side panels. Option-scroll zooms the grid.",
                &[
                    "Welcome and Templates",
                    "Focus Layout",
                    "Restore Panels and Zoom",
                ],
            ),
            leaf(
                "Chords and drums",
                "Generate a chord progression on a pitched channel in Piano Roll or a drum pattern in Channel Rack.",
                &["Progression", "Drum pattern", "Create new pattern"],
            ),
            leaf(
                "Sample analysis and trimming",
                "Audition a sound in Browser for BPM and key estimates. Trim single samples in the inspector.",
                &["Set project BPM", "Trim sample", "Restore full sample"],
            ),
            leaf(
                "Mixer groups and bus presets",
                "Select a later insert as a bus. Route earlier inserts to it. Presets store effects, pan and level.",
                &["Group into bus", "Route selected", "Bus presets"],
            ),
            leaf(
                "WAV quality and channels",
                "Choose 16-bit, 24-bit or 32-bit float WAV. Integer exports support TPDF dither. Export separate channels from File.",
                &["TPDF dither", "Export Individual Channels"],
            ),
            leaf(
                "Audio diagnostics",
                "Inspect dropout, xrun and underrun counts in Studio Tools. Reset before replaying a problem section.",
                &["Diagnostics", "Reset audio counters"],
            ),
            leaf(
                "Project recovery",
                "Save external conflicts under another name. Open a readable backup as an untitled copy.",
                &["Open Backup as Copy"],
            ),
            leaf(
                "Custom shortcuts",
                "Find actions in Help → Keyboard Shortcuts. Assigned function keys show the previous owner.",
                &["Clear custom bindings"],
            ),
        ],
    ),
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
        include_str!("app/guide.rs"),
        include_str!("app/generate.rs"),
        include_str!("app/studio.rs"),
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
