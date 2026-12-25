use crate::au::Au;
use crate::fx::{FxKind, FxState};
use crate::project::{
    AutoTarget, Instrument, MAX_CHANNELS, MAX_FX, MIXER_TRACKS, Note, Project, bar_steps,
    beat_steps,
};
use crate::sounds::Sample;
use crate::synth::{Glide, LIVE_GATE, Voice};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

pub const BLOCK: usize = 32;
const MAX_VOICES: usize = 128;
const MAX_AUDIO_VOICES: usize = 32;
/// Length of each mixer input's delay line, so the most latency that can be compensated (a power of two).
const MAX_LATENCY: usize = 1 << 15;
const MAX_EVENTS: usize = 4096;
/// Plugin notes waiting for their note-off.
const MAX_PLUGIN_NOTES: usize = 1024;
// Both bounds of a scheduling range shift by a hair so an event exactly on a block boundary always
// lands in the later block, whichever way float drift in `pos` went.
const EPS: f64 = 1e-6;

/// Immutable view of the project handed to the audio thread.
pub struct Snapshot {
    pub project: Project,
    /// Parallel to `project.channels`.
    pub samples: Vec<Arc<Sample>>,
    /// Parallel to `project.playlist`; `Some` for audio clips.
    pub clip_samples: Vec<Option<Arc<Sample>>>,
}

pub enum Cmd {
    Snapshot(Arc<Snapshot>),
    DropFx(usize, usize),
    Fx(usize, usize, Box<FxState>),
    Play {
        song: bool,
        pattern: usize,
        from: f64,
        count_in: bool,
    },
    Stop,
    Pattern(usize),
    NoteOn(u32, u8, f32),
    NoteOff(u32, u8),
    Preview(u32, u8, f32),
    Metronome(bool),
    Audition(Option<Arc<Sample>>),
    /// Song-mode loop region in steps; None loops the whole song.
    LoopRange(Option<(f64, f64)>),
    /// Installs (or with None removes) the plugin instance for a channel id.
    Plugin(u32, Option<Box<Au>>),
    /// Channel id, parameter id, value.
    PluginParam(u32, u32, f32),
    /// Mixer track, slot, parameter id, value for a plugin effect.
    FxParam(usize, usize, u32, f32),
    /// Pitch wheel on a channel id, -1..1 of its range.
    Bend(u32, f32),
    /// Sustain pedal on a channel id.
    Sustain(u32, bool),
    /// Send MIDI clock, start and stop to the MIDI output.
    MidiClock(bool),
}

/// Pitch-wheel range in semitones either way.
const BEND_SEMIS: f32 = 2.0;
/// Most notes sent to the MIDI output that can be waiting for their note-off.
const MAX_MIDI_NOTES: usize = 1024;

/// A message for the MIDI output thread: send the first `len` bytes at time `at`.
#[derive(Clone, Copy, Debug)]
pub struct MidiOut {
    pub at: std::time::Instant,
    pub bytes: [u8; 3],
    pub len: u8,
}

/// Things the audio thread hands back so they are freed off the real-time thread.
#[allow(dead_code)] // held only to be dropped on the UI thread
pub enum Garbage {
    Snapshot(Arc<Snapshot>),
    Fx(Box<FxState>),
    Sample(Arc<Sample>),
    Plugin(Box<Au>),
}

/// Engine state the UI reads without locking.
pub struct Shared {
    pos: AtomicU64,
    pub playing: AtomicBool,
    pub counting_in: AtomicBool,
    meters: [AtomicU32; MIXER_TRACKS * 2],
    load: AtomicU32,
    /// What the listener is hearing: song position (steps) at the start of the last output buffer,
    /// the stream instant (ns) that buffer reaches the speakers, steps per second, and whether the
    /// song was rolling. Lets recorded input be placed where the performer heard it.
    heard_pos: AtomicU64,
    heard_at: AtomicU64,
    heard_rate: AtomicU64,
    heard_rolling: AtomicBool,
    /// Input monitoring: the input callback writes, the output callback reads.
    pub xruns: AtomicU64,
    pub monitor_underruns: AtomicU64,
    pub late_buffers: AtomicU64,
    pub dropped_input: AtomicU64,
    pub output_lost: AtomicBool,
    pub input_lost: AtomicBool,
    pub monitor_on: AtomicBool,
    pub monitor: Ring,
    /// Master loudness blocks and samples, for the UI's meters.
    pub loudness: Ring,
    pub scope: Ring,
}

/// Single-producer single-consumer ring of mono samples, preallocated; neither side blocks or allocates.
pub struct Ring {
    buf: Vec<AtomicU32>,
    write: AtomicU64,
    read: AtomicU64,
}

impl Ring {
    pub fn new(cap: usize) -> Self {
        Ring {
            buf: (0..cap).map(|_| AtomicU32::new(0)).collect(),
            write: AtomicU64::new(0),
            read: AtomicU64::new(0),
        }
    }
    /// Producer side. Drops samples when full.
    pub fn push(&self, data: &[f32]) {
        let (w, r) = (
            self.write.load(Ordering::Relaxed),
            self.read.load(Ordering::Acquire),
        );
        let n = data.len().min(self.buf.len() - (w - r) as usize);
        for (i, x) in data[..n].iter().enumerate() {
            self.buf[(w as usize + i) % self.buf.len()].store(x.to_bits(), Ordering::Relaxed);
        }
        self.write.store(w + n as u64, Ordering::Release);
    }
    /// Consumer side: appends everything waiting to `out`.
    pub fn drain(&self, out: &mut Vec<f32>) {
        let w = self.write.load(Ordering::Acquire);
        let r = self.read.load(Ordering::Relaxed);
        out.extend((r..w).map(|i| {
            f32::from_bits(self.buf[i as usize % self.buf.len()].load(Ordering::Relaxed))
        }));
        self.read.store(w, Ordering::Release);
    }
    /// Consumer side: fills `out` (zeros where nothing is waiting), skipping ahead if more than
    /// `max_lag` samples have piled up so monitoring latency can't creep.
    pub fn pop(&self, out: &mut [f32], max_lag: usize) -> bool {
        let w = self.write.load(Ordering::Acquire);
        let mut r = self.read.load(Ordering::Relaxed);
        if (w - r) as usize > max_lag {
            r = w - max_lag as u64;
        }
        let underrun = w - r < out.len() as u64;
        for o in out.iter_mut() {
            *o = if r < w {
                r += 1;
                f32::from_bits(self.buf[(r as usize - 1) % self.buf.len()].load(Ordering::Relaxed))
            } else {
                0.0
            };
        }
        self.read.store(r, Ordering::Release);
        underrun
    }
}

impl Shared {
    pub fn new() -> Self {
        Shared {
            pos: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            counting_in: AtomicBool::new(false),
            meters: std::array::from_fn(|_| AtomicU32::new(0)),
            load: AtomicU32::new(0),
            heard_pos: AtomicU64::new(0),
            heard_at: AtomicU64::new(0),
            heard_rate: AtomicU64::new(0),
            heard_rolling: AtomicBool::new(false),
            xruns: AtomicU64::new(0),
            monitor_underruns: AtomicU64::new(0),
            late_buffers: AtomicU64::new(0),
            dropped_input: AtomicU64::new(0),
            output_lost: AtomicBool::new(false),
            input_lost: AtomicBool::new(false),
            monitor_on: AtomicBool::new(false),
            monitor: Ring::new(16_384),
            loudness: Ring::new(256),
            scope: Ring::new(16_384),
        }
    }

    /// Output side: the buffer starting at song position `pos` plays at stream instant `at_ns`.
    pub fn mark_heard(&self, pos: f64, at_ns: u64, steps_per_sec: f64, rolling: bool) {
        self.heard_pos.store(pos.to_bits(), Ordering::Relaxed);
        self.heard_at.store(at_ns, Ordering::Relaxed);
        self.heard_rate
            .store(steps_per_sec.to_bits(), Ordering::Relaxed);
        self.heard_rolling.store(rolling, Ordering::Release);
    }

    /// Input side: the song position the listener was hearing at stream instant `at_ns`, or a
    /// negative value while the song isn't rolling.
    pub fn heard_at(&self, at_ns: u64) -> f64 {
        if !self.heard_rolling.load(Ordering::Acquire) {
            return -1.0;
        }
        let (pos, t0, rate) = (
            f64::from_bits(self.heard_pos.load(Ordering::Relaxed)),
            self.heard_at.load(Ordering::Relaxed),
            f64::from_bits(self.heard_rate.load(Ordering::Relaxed)),
        );
        (pos + (at_ns as f64 - t0 as f64) * 1e-9 * rate).max(0.0)
    }
    /// Playback position in steps (pattern-local in pattern mode).
    pub fn pos(&self) -> f64 {
        f64::from_bits(self.pos.load(Ordering::Relaxed))
    }
    /// Audio callback load: peak-hold that decays, as a fraction of the real-time budget.
    pub fn report_load(&self, x: f32) {
        if x > 1. {
            self.late_buffers.fetch_add(1, Ordering::Relaxed);
        }
        let prev = f32::from_bits(self.load.load(Ordering::Relaxed));
        self.load
            .store(x.max(prev * 0.98).to_bits(), Ordering::Relaxed);
    }
    pub fn load(&self) -> f32 {
        f32::from_bits(self.load.load(Ordering::Relaxed))
    }

    /// Peak since the last read, for track `t`, side 0/1.
    pub fn take_meter(&self, t: usize, side: usize) -> f32 {
        f32::from_bits(self.meters[t * 2 + side].swap(0, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// A MIDI clock tick (24 per quarter note).
    Tick,
    Note {
        ch: usize,
        key: u8,
        vel: f32,
        len: f64,
        slide: bool,
        pan: f32,
        fine: f32,
        /// Frames the note has already been sounding: a resumed song starts it part-way through.
        skip: f32,
    },
    Click {
        accent: bool,
    },
    Audio {
        clip: usize,
    },
    /// The song jumped to step `to` (the loop came round): audio clips carry on from there.
    Jump {
        to: f64,
    },
}

#[derive(Clone, Copy)]
struct Event {
    frame: usize,
    kind: Kind,
}

/// Plays one sample buffer straight into a mixer track (audio clips, browser audition).
#[derive(Clone, Default)]
struct AudioVoice {
    sample: Option<Arc<Sample>>,
    pos: f64,
    inc: f64,
    left: i64,
    gain: f32,
    track: usize,
    elapsed: f32,
    fade_in: f32,  // frames
    fade_out: f32, // frames
}

impl AudioVoice {
    fn next(&mut self) -> (f32, f32) {
        let Some(s) = &self.sample else {
            return (0.0, 0.0);
        };
        let i = self.pos as usize;
        self.left -= 1;
        if i + 1 >= s.data.len() || self.left <= 0 {
            self.left = 0;
            return (0.0, 0.0);
        }
        let frac = (self.pos - i as f64) as f32;
        self.pos += self.inc;
        self.elapsed += 1.0;
        let fade = (self.elapsed / self.fade_in.max(1.0)).min(1.0)
            * (self.left as f32 / self.fade_out.max(1.0)).min(1.0);
        let g = self.gain * fade;
        let lerp = |d: &[f32]| (d[i] + (d[i + 1] - d[i]) * frac) * g;
        (lerp(&s.data), lerp(s.right()))
    }
}

fn pan_gains(vol: f32, pan: f32) -> (f32, f32) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (
        vol * angle.cos() * std::f32::consts::SQRT_2,
        vol * angle.sin() * std::f32::consts::SQRT_2,
    )
}

/// Whether a pitch-wheel ratio is off centre, past the jitter of a wheel at rest.
fn held(ratio: f32) -> bool {
    (ratio - 1.0).abs() > 1e-4
}

/// Swing pushes off-beat 16ths later by up to half a step.
fn swung(start: f64, swing: f32) -> f64 {
    if start.fract() == 0.0 && (start as i64) % 2 == 1 {
        start + swing as f64 * 0.5
    } else {
        start
    }
}

/// The song steps [r0, r1) as they fall in a block of `frames`: step `r0` lands `base` frames in,
/// and each step lasts `sps` frames.
#[derive(Clone, Copy)]
struct Window {
    r0: f64,
    r1: f64,
    base: f64,
    sps: f64,
    frames: usize,
}

impl Window {
    /// The block frame step `t` falls on.
    fn frame(&self, t: f64) -> usize {
        (((self.base + (t - self.r0) * self.sps) - 1e-6)
            .ceil()
            .max(0.0) as usize)
            .min(self.frames - 1)
    }

    fn push(&self, out: &mut Vec<Event>, t: f64, kind: Kind) {
        if out.len() < MAX_EVENTS {
            out.push(Event {
                frame: self.frame(t),
                kind,
            });
        }
    }
}

/// Finds every note and audio-clip start in the window and pushes it with its frame offset.
fn collect(p: &Project, song: bool, pattern: usize, w: Window, out: &mut Vec<Event>) {
    let any_solo = p.channels.iter().any(|c| c.solo);
    let (q0, q1) = (w.r0 - EPS, w.r1 - EPS);
    // `origin` is where the pattern's step 0 would fall; a split clip starts part-way in.
    let notes_of = |pat: usize, origin: f64, cs: f64, ce: f64, out: &mut Vec<Event>| {
        let Some(pat) = p.patterns.get(pat) else {
            return;
        };
        let (a, b) = (q0.max(cs), q1.min(ce));
        let len = pat.len.max(1) as f64;
        if a >= b {
            return;
        }
        for (id, notes) in &pat.notes {
            let Some(ch) = p.channel_index(*id) else {
                continue;
            };
            let c = &p.channels[ch];
            if c.mute || (any_solo && !c.solo) {
                continue;
            }
            for n in notes {
                if n.start >= len {
                    continue;
                }
                let s = swung(n.start, p.swing);
                let k = ((a - origin - s) / len).ceil();
                let t = origin + k * len + s;
                if t >= a && t < b {
                    let kind = Kind::Note {
                        ch,
                        key: n.key,
                        vel: n.vel,
                        len: n.len * w.sps,
                        slide: n.slide,
                        pan: n.pan,
                        fine: n.fine,
                        skip: 0.0,
                    };
                    w.push(out, t, kind);
                }
            }
        }
    };
    if !song {
        notes_of(pattern, 0.0, 0.0, f64::INFINITY, out);
        return;
    }
    for (i, c) in p.playlist.iter().enumerate() {
        if p.row_silent(c.row) || c.audio.as_ref().is_some_and(|a| a.muted) {
            continue;
        }
        let (cs, ce) = p.span(c);
        if c.audio.is_some() {
            if cs >= q0 && cs < q1 {
                w.push(out, cs, Kind::Audio { clip: i });
            }
        } else if c.is_pattern() {
            notes_of(c.pattern, p.origin(c), cs, ce, out);
        }
    }
}

/// Notes that began before song step `at` and are still held there, as events at frame 0 with
/// their remaining length: what makes a pad carry on when playback resumes or jumps into it.
fn sustaining(p: &Project, at: f64, sps: f64, out: &mut Vec<Event>) {
    let any_solo = p.channels.iter().any(|c| c.solo);
    for c in p.playlist.iter().filter(|c| c.is_pattern()) {
        let (cs, ce) = p.span(c);
        let Some(pat) = p.patterns.get(c.pattern).filter(|_| at > cs && at < ce) else {
            continue;
        };
        if p.row_silent(c.row) {
            continue;
        }
        let (origin, len) = (p.origin(c), pat.len.max(1) as f64);
        for (id, notes) in &pat.notes {
            let Some(ch) = p.channel_index(*id) else {
                continue;
            };
            let chan = &p.channels[ch];
            if chan.mute || (any_solo && !chan.solo) {
                continue;
            }
            for n in notes.iter().filter(|n| n.start < len) {
                let s = swung(n.start, p.swing);
                let t = origin + ((at - origin - s) / len).floor() * len + s;
                let end = t + n.len;
                if t >= cs && t < at - EPS && end > at + EPS && out.len() < MAX_EVENTS {
                    let kind = Kind::Note {
                        ch,
                        key: n.key,
                        vel: n.vel,
                        len: (end - at) * sps,
                        slide: false,
                        pan: n.pan,
                        fine: n.fine,
                        skip: ((at - t) * sps) as f32,
                    };
                    out.push(Event { frame: 0, kind });
                }
            }
        }
    }
}

/// Every note the song plays, as (channel index, note), with times in steps rounded to `1/tps`.
/// Swing is left out: like a pattern's own notes, these are the notes as written.
pub fn song_notes(p: &Project, tps: f64) -> Vec<(usize, Note)> {
    let p = &Project {
        swing: 0.0,
        ..p.clone()
    };
    let (mut events, mut notes) = (Vec::with_capacity(MAX_EVENTS), vec![]);
    // A step at a time, so no window comes near the event limit.
    for step in 0..p.song_len().ceil() as usize {
        let r0 = step as f64;
        let w = Window {
            r0,
            r1: r0 + 1.0,
            base: r0 * tps,
            sps: tps,
            frames: usize::MAX,
        };
        events.clear();
        collect(p, true, 0, w, &mut events);
        for e in &events {
            if let Kind::Note {
                ch, key, vel, len, ..
            } = e.kind
            {
                notes.push((ch, Note::new(e.frame as f64 / tps, len / tps, key, vel)));
            }
        }
    }
    notes
}

/// Metronome clicks on every beat in the window, accented on each bar. `grid` is the signature
/// to count in; None follows the song's signature changes.
fn clicks(p: &Project, grid: Option<(u32, u32)>, w: Window, out: &mut Vec<Event>) {
    let (r0, r1) = (w.r0, w.r1);
    let mut t = r0 - EPS;
    while t < r1 - EPS {
        // The bar holding `t`: where it starts, and its signature.
        let (start, sig) = match grid {
            Some(sig) => ((t / bar_steps(sig)).floor() * bar_steps(sig), sig),
            None => {
                let bar = (p.bar_at(t.max(0.0)) + EPS).floor().max(0.0);
                (p.at(bar), p.sig_at(bar as u32))
            }
        };
        let (beat, end) = (beat_steps(sig), start + bar_steps(sig));
        let mut b = start + ((r0 - EPS - start) / beat).ceil().max(0.0) * beat;
        while b < end - EPS && b < r1 - EPS {
            let accent = b - start < EPS;
            w.push(out, b, Kind::Click { accent });
            b += beat;
        }
        t = end.max(t + EPS * 2.0);
    }
}

/// MIDI clock ticks in the window: 24 per quarter note, which is 6 per step.
fn ticks(w: Window, out: &mut Vec<Event>) {
    let mut k = ((w.r0 - EPS) * 6.0).ceil();
    while k / 6.0 < w.r1 - EPS {
        w.push(out, k / 6.0, Kind::Tick);
        k += 1.0;
    }
}

pub struct Engine {
    sr: f32,
    snap: Arc<Snapshot>,
    fx: Vec<[Option<Box<FxState>>; MAX_FX]>,
    voices: Vec<Voice>,
    audio: Vec<AudioVoice>,
    audition: AudioVoice,
    age: u64,
    events: Vec<Event>,
    playing: bool,
    song: bool,
    pub looping: bool,
    metronome: bool,
    count_in: f64,
    count_sig: (u32, u32),
    /// Frames until the effects are flushed after a stop; 0 = nothing pending.
    flush_in: usize,
    /// The song reached its end without looping (a render): its tail plays out, with automation
    /// held at its last values.
    ended: bool,
    /// The first block after a song starts also starts the notes already sounding at the playhead.
    resume: bool,
    pattern: usize,
    pos: f64,
    loop_range: Option<(f64, f64)>,
    /// Last note started per channel index, for glides and slides.
    last_key: Vec<Option<u8>>,
    click_left: u32,
    click_freq: f32,
    click_phase: f32,
    /// A click waiting for the delayed audio to catch up: frames left and its pitch.
    click_wait: Option<(usize, f32)>,
    /// Per mixer track, a ring of input frames waiting to be mixed: sources that arrive early are
    /// written ahead of `cursor` by as much as the slowest source into that track is late.
    lines: Vec<Vec<(f32, f32)>>,
    cursor: usize,
    /// Latency (frames) at each track's input and output, recomputed every block.
    lat_in: [usize; MIXER_TRACKS],
    lat_out: [usize; MIXER_TRACKS],
    ch_gain: Vec<(f32, f32)>,
    /// Automation overrides per block; NaN = not automated. Channel: [vol, pan, cutoff, res, bend].
    ch_auto: Vec<[f32; 5]>,
    /// Each channel's pitch-bend ratio this block, from the wheel or a bend clip.
    ch_bend: Vec<f32>,
    /// The bend clip position last handed to each channel's plugin and MIDI out (NaN: none is).
    bend_sent: Vec<f32>,
    /// Blocks rendered, for pacing messages.
    blocks: u32,
    track_auto: [[f32; 2]; MIXER_TRACKS],
    fx_auto: [[[f32; 6]; MAX_FX]; MIXER_TRACKS],
    track_gain: [(f32, f32); MIXER_TRACKS],
    peaks: [f32; MIXER_TRACKS * 2],
    /// Finished samples waiting to be handed back to the UI thread for freeing.
    pub to_free: Vec<Arc<Sample>>,
    shared: Option<Arc<Shared>>,
    /// Plugin instruments by channel id, each with its rendered block and channel index for this block.
    plugins: Vec<(u32, Box<Au>)>,
    plugin_out: Vec<[(f32, f32); BLOCK]>,
    plugin_ch: Vec<Option<usize>>,
    /// (channel id, key, frames until note-off) for plugin notes still sounding.
    plugin_offs: Vec<(u32, u8, i64)>,
    /// Plugin parameters automation is holding (fixed capacity).
    plugin_auto: Vec<PluginAuto>,
    /// The channel under the pitch wheel and its frequency ratio.
    bend: (u32, f32),
    /// The channel whose sustain pedal is down.
    sustain: Option<u32>,
    midi: Option<std::sync::mpsc::SyncSender<MidiOut>>,
    /// When frame 0 of the next render reaches the speakers.
    midi_at: std::time::Instant,
    midi_clock: bool,
    /// Frames rendered since `midi_at`.
    midi_frames: usize,
    weighting: crate::meter::Weighting,
    /// The master of the block being mixed, before the metronome.
    master: [(f32, f32); BLOCK],
    /// (MIDI channel 0–15, key, frames until note-off) for notes sent out.
    midi_offs: Vec<(u8, u8, i64)>,
}

const MAX_PLUGIN_AUTO: usize = 64;

/// A plugin parameter under automation: the value it had before (restored when automation lets
/// go), the value wanted and last sent, and whether a clip set it this block.
#[derive(Clone, Copy)]
struct PluginAuto {
    slot: crate::au::Slot,
    param: u32,
    value: f32,
    sent: f32,
    base: f32,
    live: bool,
}

fn hold_plugin(held: &mut Vec<PluginAuto>, slot: crate::au::Slot, param: u32, value: f32) {
    if let Some(a) = held.iter_mut().find(|a| a.slot == slot && a.param == param) {
        a.value = value;
        a.live = true;
    } else if held.len() < held.capacity() {
        held.push(PluginAuto {
            slot,
            param,
            value,
            sent: f32::NAN,
            base: f32::NAN,
            live: true,
        });
    }
}

/// Opens the plugin instruments of `p`'s channels. Call off the audio thread.
pub fn open_plugins(p: &Project, sr: f32) -> Vec<(u32, Box<Au>)> {
    let mut out = Vec::with_capacity(MAX_CHANNELS);
    for c in &p.channels {
        if let Some(pp) = c.inst.plugin() {
            match pp.open(sr, BLOCK as u32, crate::au::Slot::Chan(c.id)) {
                Ok(au) => out.push((c.id, Box::new(au))),
                Err(e) => crate::logfile::line(format!("plugin {}: {e}", pp.name)),
            }
        }
    }
    out
}

impl Engine {
    /// Allocates effect state for `snap`. Call off the audio thread.
    pub fn new(sr: f32, snap: Arc<Snapshot>, shared: Option<Arc<Shared>>) -> Self {
        crate::synth::wavetables(); // built here, off the audio thread
        let plugins = open_plugins(&snap.project, sr);
        let fx = snap
            .project
            .mixer
            .iter()
            .enumerate()
            .map(|(ti, t)| {
                std::array::from_fn(|i| {
                    t.fx.get(i)
                        .map(|e| FxState::for_effect(e, sr, crate::au::Slot::Fx(ti, i)))
                })
            })
            .collect();
        Engine {
            sr,
            snap,
            fx,
            voices: vec![Voice::default(); MAX_VOICES],
            audio: vec![AudioVoice::default(); MAX_AUDIO_VOICES],
            audition: AudioVoice::default(),
            age: 0,
            events: Vec::with_capacity(MAX_EVENTS),
            playing: false,
            song: false,
            looping: true,
            metronome: false,
            count_in: 0.0,
            count_sig: (4, 4),
            resume: false,
            flush_in: 0,
            ended: false,
            pattern: 0,
            pos: 0.0,
            loop_range: None,
            last_key: vec![None; MAX_CHANNELS],
            click_left: 0,
            click_freq: 0.0,
            click_phase: 0.0,
            click_wait: None,
            lines: vec![vec![(0.0, 0.0); MAX_LATENCY]; MIXER_TRACKS],
            cursor: 0,
            lat_in: [0; MIXER_TRACKS],
            lat_out: [0; MIXER_TRACKS],
            ch_gain: Vec::with_capacity(MAX_CHANNELS),
            ch_auto: Vec::with_capacity(MAX_CHANNELS),
            ch_bend: Vec::with_capacity(MAX_CHANNELS),
            bend_sent: Vec::with_capacity(MAX_CHANNELS),
            blocks: 0,
            track_auto: [[f32::NAN; 2]; MIXER_TRACKS],
            fx_auto: [[[f32::NAN; 6]; MAX_FX]; MIXER_TRACKS],
            track_gain: [(1.0, 1.0); MIXER_TRACKS],
            peaks: [0.0; MIXER_TRACKS * 2],
            to_free: Vec::with_capacity(MAX_AUDIO_VOICES * 2),
            shared,
            plugins,
            plugin_out: vec![[(0.0, 0.0); BLOCK]; MAX_CHANNELS],
            plugin_ch: vec![None; MAX_CHANNELS],
            plugin_offs: Vec::with_capacity(MAX_PLUGIN_NOTES),
            plugin_auto: Vec::with_capacity(MAX_PLUGIN_AUTO),
            bend: (0, 1.0),
            sustain: None,
            midi: None,
            midi_at: std::time::Instant::now(),
            midi_clock: false,
            midi_frames: 0,
            weighting: crate::meter::Weighting::new(sr as f64),
            master: [(0.0, 0.0); BLOCK],
            midi_offs: Vec::with_capacity(MAX_MIDI_NOTES),
        }
    }

    pub fn set_midi_out(&mut self, tx: std::sync::mpsc::SyncSender<MidiOut>) {
        self.midi = Some(tx);
    }

    /// Call before rendering a buffer whose first frame is heard at `at`.
    pub fn set_midi_time(&mut self, at: std::time::Instant) {
        self.midi_at = at;
        self.midi_frames = 0;
    }

    /// Queues a message to go out `frame` frames into the buffer being rendered.
    fn midi_send(&self, frame: usize, bytes: [u8; 3], len: u8) {
        if let Some(tx) = &self.midi {
            let late = (frame + self.latency()) as f64 / self.sr as f64;
            _ = tx.try_send(MidiOut {
                at: self.midi_at + std::time::Duration::from_secs_f64(late),
                bytes,
                len,
            });
        }
    }

    /// The MIDI channel (0-15) that channel index `ch` plays out on, if it sends MIDI.
    fn midi_channel(&self, ch: usize) -> Option<u8> {
        let out = self.snap.project.channels.get(ch)?.midi_out;
        (out > 0).then(|| (out - 1) & 15)
    }

    /// `midi_channel` for the channel with id `id`.
    fn midi_channel_of(&self, id: u32) -> Option<u8> {
        self.midi_channel(self.snap.project.channel_index(id)?)
    }

    /// Sends a channel's note to its MIDI output, if it has one; it ends after `gate` frames.
    /// `base` + `frame` is where it starts in the buffer; the off counts down from the block start.
    fn midi_note(&mut self, ch: usize, key: u8, vel: f32, base: usize, frame: usize, gate: i64) {
        let Some(m) = self.midi_channel(ch).filter(|_| self.midi.is_some()) else {
            return;
        };
        if self.midi_offs.len() >= MAX_MIDI_NOTES {
            return; // never send a note-on that can't be ended
        }
        self.midi_send(
            base + frame,
            [
                0x90 | m,
                key.min(127),
                ((vel * 127.0).round() as u8).clamp(1, 127),
            ],
            3,
        );
        self.midi_offs.push((
            m,
            key.min(127),
            if gate == LIVE_GATE {
                LIVE_GATE
            } else {
                frame as i64 + gate.max(1)
            },
        ));
    }

    /// Ends the sent notes picked by `which`.
    fn midi_off(&mut self, frame: usize, which: impl Fn(&(u8, u8, i64)) -> bool) {
        let mut i = 0;
        while i < self.midi_offs.len() {
            if which(&self.midi_offs[i]) {
                let (m, key, _) = self.midi_offs.swap_remove(i);
                self.midi_send(frame, [0x80 | m, key, 0], 3);
            } else {
                i += 1;
            }
        }
    }

    /// Sends this block's notes, due note-offs and clock ticks, `base` frames into the buffer.
    fn emit_midi(&mut self, base: usize, frames: usize) {
        if self.midi.is_none() {
            return;
        }
        // Offs due before each note-on go first, so a re-struck note isn't cut by its predecessor.
        for i in 0..self.events.len() {
            let e = self.events[i];
            if let Kind::Note {
                ch, key, vel, len, ..
            } = e.kind
            {
                self.midi_off(base + e.frame, |o| {
                    o.1 == key && o.2 != LIVE_GATE && o.2 <= e.frame as i64
                });
                self.midi_note(ch, key, vel, base, e.frame, len.round() as i64);
            } else if let Kind::Tick = e.kind {
                self.midi_send(base + e.frame, [0xF8, 0, 0], 1);
            }
        }
        let mut i = 0;
        while i < self.midi_offs.len() {
            let (m, key, left) = self.midi_offs[i];
            if left != LIVE_GATE && left < frames as i64 {
                self.midi_send(base + left.max(0) as usize, [0x80 | m, key, 0], 3);
                self.midi_offs.swap_remove(i);
            } else {
                if left != LIVE_GATE {
                    self.midi_offs[i].2 -= frames as i64;
                }
                i += 1;
            }
        }
    }

    /// Song position (steps) and whether the song is rolling (playing, past any count-in).
    pub fn position(&self) -> (f64, bool) {
        (self.pos, self.playing && self.count_in == 0.0)
    }

    /// At the current position: song mode follows tempo clips, sampled once per block.
    pub fn samples_per_step(&self) -> f64 {
        let p = &self.snap.project;
        let bpm = if self.song {
            p.bpm_at(self.pos)
        } else {
            p.bpm.max(1.0)
        };
        self.sr as f64 * 60.0 / bpm as f64 / 4.0
    }

    /// Length of what is looping, in steps.
    pub fn loop_len(&self) -> f64 {
        let p = &self.snap.project;
        if self.song {
            p.loop_len()
        } else {
            p.patterns
                .get(self.pattern)
                .map_or(p.bar(), |pat| pat.len.max(1) as f64)
        }
    }

    pub fn play(&mut self, song: bool, pattern: usize, from: f64) {
        self.release_all();
        self.flush_fx();
        self.flush_in = 0;
        self.playing = true;
        self.song = song;
        self.resume = song;
        self.pattern = pattern;
        let from = match self.loop_range {
            Some((a, b)) if song && (from < a || from >= b) => a,
            _ => from,
        };
        self.pos = from;
        if song {
            self.resume_audio(from);
        }
    }

    /// Starts the audio clips already under step `from` part-way through.
    fn resume_audio(&mut self, from: f64) {
        for i in 0..self.snap.project.playlist.len() {
            let c = &self.snap.project.playlist[i];
            let (cs, ce) = self.snap.project.span(c);
            let muted =
                self.snap.project.row_silent(c.row) || c.audio.as_ref().is_some_and(|a| a.muted);
            if c.audio.is_some() && !muted && cs < from - EPS && from < ce {
                self.start_audio(i, self.snap.project.secs_between(cs, from) * self.sr as f64);
            }
        }
    }

    fn free_later(&mut self, s: Option<Arc<Sample>>) {
        // shortcut: if the queue is full the Arc drops here; the UI cache still holds a reference,
        // so nothing is freed.
        if let Some(s) = s
            && self.to_free.len() < self.to_free.capacity()
        {
            self.to_free.push(s);
        }
    }

    fn stop_audio(&mut self) {
        for i in 0..self.audio.len() {
            let s = self.audio[i].sample.take();
            self.free_later(s);
        }
    }

    fn release_all(&mut self) {
        for v in &mut self.voices {
            v.pedaled = false;
            v.release();
            v.choke();
        }
        self.midi_off(0, |_| true);
        for (_, au) in &mut self.plugins {
            au.all_notes_off();
        }
        self.plugin_offs.clear();
        self.stop_audio();
        let s = self.audition.sample.take();
        self.free_later(s);
        self.ended = false;
        // The notes are still fading out (a few ms): clear the effects once they have, or the
        // fade would fill the echoes and reverbs up again.
        self.flush_in = (self.sr * 0.03) as usize;
    }

    /// Empties every effect's echoes and reverb tail.
    fn flush_fx(&mut self) {
        for slot in self.fx.iter_mut().flat_map(|t| t.iter_mut().flatten()) {
            slot.flush();
        }
    }

    /// Sends pitch-wheel position `x` (-1 to 1) to channel `id`'s plugin and MIDI out, `frame`
    /// frames into the buffer.
    fn send_bend(&mut self, id: u32, x: f32, frame: usize) {
        let wheel = ((x * 8192.0) as i32 + 8192).clamp(0, 16383) as u16;
        let (low, high) = ((wheel & 127) as u8, (wheel >> 7) as u8);
        if let Some(au) = self.plugin_mut(id) {
            au.midi(0xE0, low, high, 0);
        }
        if let Some(m) = self.midi_channel_of(id) {
            self.midi_send(frame, [0xE0 | m, low, high], 3);
        }
    }

    /// Hands bend clips to plugin instruments and MIDI outs: when they move, at most every 8
    /// blocks (about 5 ms, which a MIDI cable keeps up with), then the centre once a clip ends.
    /// A wheel held off centre wins, as it does for the built-in instruments.
    fn send_auto_bends(&mut self, frame: usize) {
        self.blocks = self.blocks.wrapping_add(1);
        if !self.blocks.is_multiple_of(8) {
            return;
        }
        let channels = self.snap.project.channels.len();
        self.bend_sent.resize(channels, f32::NAN);
        for i in 0..channels {
            let id = self.snap.project.channels[i].id;
            let wheel = id == self.bend.0 && held(self.bend.1);
            let want = if wheel { f32::NAN } else { self.ch_auto[i][4] };
            let sent = self.bend_sent[i];
            if want == sent || (want.is_nan() && sent.is_nan()) {
                continue;
            }
            self.bend_sent[i] = want;
            // A held wheel has sent its own position.
            if !wheel {
                self.send_bend(id, if want.is_nan() { 0.0 } else { want }, frame);
            }
        }
    }

    fn plugin_mut(&mut self, id: u32) -> Option<&mut Au> {
        self.plugins
            .iter_mut()
            .find(|p| p.0 == id)
            .map(|p| &mut *p.1)
    }

    /// Starts a note on a plugin channel `offset` frames into the next render; it ends after `gate` frames.
    fn plugin_note(&mut self, id: u32, key: u8, vel: f32, offset: usize, gate: i64) {
        if gate != LIVE_GATE && self.plugin_offs.len() >= MAX_PLUGIN_NOTES {
            return; // never start a note that can't be ended
        }
        let Some(au) = self.plugin_mut(id) else {
            return;
        };
        au.midi(
            0x90,
            key.min(127),
            ((vel * 127.0).round() as u8).clamp(1, 127),
            offset as u32,
        );
        if gate != LIVE_GATE {
            self.plugin_offs
                .push((id, key, offset as i64 + gate.max(1)));
        }
    }

    /// Sends the note-offs (from index `from` on) that fall inside this block; counts the rest down.
    fn plugin_offs_due(&mut self, from: usize, frames: usize) {
        let mut i = from;
        while i < self.plugin_offs.len() {
            let (id, key, left) = self.plugin_offs[i];
            if left < frames as i64 {
                if let Some(au) = self.plugin_mut(id) {
                    au.midi(0x80, key, 0, left.max(0) as u32);
                }
                self.plugin_offs.swap_remove(i);
            } else {
                self.plugin_offs[i].2 -= frames as i64;
                i += 1;
            }
        }
    }

    fn is_plugin(&self, ch: usize) -> bool {
        matches!(
            self.snap.project.channels.get(ch).map(|c| &c.inst),
            Some(Instrument::Plugin(_))
        )
    }

    /// Sends this block's plugin note-ons and due note-offs, then renders every plugin for `frames`.
    fn render_plugins(&mut self, frames: usize) {
        if self.plugins.is_empty() {
            return;
        }
        // Earlier notes' offs go first, so a note re-struck on the same frame isn't cut by its predecessor.
        self.plugin_offs_due(0, frames);
        let fresh = self.plugin_offs.len();
        for i in 0..self.events.len() {
            if let Kind::Note {
                ch, key, vel, len, ..
            } = self.events[i].kind
                && self.is_plugin(ch)
            {
                let id = self.snap.project.channels[ch].id;
                self.plugin_note(id, key, vel, self.events[i].frame, len.round() as i64);
            }
        }
        self.plugin_offs_due(fresh, frames);
        for (i, (id, au)) in self.plugins.iter_mut().enumerate() {
            let (l, r) = au.render(frames);
            for (o, (a, b)) in self.plugin_out[i].iter_mut().zip(l.iter().zip(r)) {
                *o = (*a, *b);
            }
            self.plugin_ch[i] = self.snap.project.channel_index(*id);
        }
    }

    /// Applies a command; returns anything that must be freed on the UI thread. Real-time safe.
    pub fn handle(&mut self, cmd: Cmd) -> Option<Garbage> {
        match cmd {
            Cmd::Snapshot(s) => {
                // Channels may have been added, removed or reordered: re-point voices by id.
                for v in &mut self.voices {
                    match s.project.channel_index(v.ch_id) {
                        Some(i) if v.on => v.ch = i,
                        _ => v.on = false,
                    }
                }
                return Some(Garbage::Snapshot(std::mem::replace(&mut self.snap, s)));
            }
            Cmd::DropFx(t, slot) => {
                self.plugin_auto
                    .retain(|a| a.slot != crate::au::Slot::Fx(t, slot));
                return self.fx[t][slot].take().map(Garbage::Fx);
            }
            Cmd::Fx(t, slot, st) => {
                // A new instance starts from its own values, not the old one's.
                self.plugin_auto
                    .retain(|a| a.slot != crate::au::Slot::Fx(t, slot));
                if let Some(old) = self
                    .fx
                    .get_mut(t)
                    .and_then(|slots| slots.get_mut(slot))
                    .and_then(|s| s.replace(st))
                {
                    return Some(Garbage::Fx(old));
                }
            }
            Cmd::Play {
                song,
                pattern,
                from,
                count_in,
            } => {
                self.play(song, pattern, from);
                let p = &self.snap.project;
                self.count_sig = if song {
                    p.sig_at(p.bar_at(self.pos).max(0.0) as u32)
                } else {
                    p.time_sig
                };
                self.count_in = if count_in {
                    bar_steps(self.count_sig)
                } else {
                    0.0
                };
                if self.midi_clock {
                    self.midi_send(0, [0xFA, 0, 0], 1);
                }
            }
            Cmd::Stop => {
                if self.midi_clock && self.playing {
                    self.midi_send(0, [0xFC, 0, 0], 1);
                }
                self.playing = false;
                self.count_in = 0.0;
                self.release_all();
            }
            Cmd::Pattern(p) => self.pattern = p,
            Cmd::NoteOn(id, key, vel) => self.note_on(id, key, vel, LIVE_GATE),
            Cmd::LoopRange(r) => self.loop_range = r.filter(|(a, b)| b > a),
            Cmd::Preview(id, key, vel) => self.note_on(id, key, vel, (self.sr * 0.3) as i64),
            Cmd::NoteOff(id, key) => {
                if let Some(au) = self.plugin_mut(id) {
                    au.midi(0x80, key, 0, 0);
                }
                let held = self.sustain == Some(id);
                for v in &mut self.voices {
                    if v.on && v.ch_id == id && v.key == key && v.gate == LIVE_GATE {
                        if held { v.pedaled = true } else { v.release() }
                    }
                }
                if let Some(m) = self.midi_channel_of(id) {
                    self.midi_off(0, |o| o.0 == m && o.1 == key && o.2 == LIVE_GATE);
                }
            }
            Cmd::Bend(id, x) => {
                let x = x.clamp(-1.0, 1.0);
                self.bend = (id, 2f32.powf(x * BEND_SEMIS / 12.0));
                self.send_bend(id, x, 0);
            }
            Cmd::Sustain(id, down) => {
                self.sustain = down.then_some(id);
                if !down {
                    for v in self.voices.iter_mut().filter(|v| v.on && v.pedaled) {
                        v.pedaled = false;
                        v.release();
                    }
                }
                let value = if down { 127 } else { 0 };
                if let Some(au) = self.plugin_mut(id) {
                    au.midi(0xB0, 64, value, 0);
                }
                if let Some(m) = self.midi_channel_of(id) {
                    self.midi_send(0, [0xB0 | m, 64, value], 3);
                }
            }
            Cmd::MidiClock(on) => self.midi_clock = on,
            Cmd::Metronome(on) => self.metronome = on,
            Cmd::Plugin(id, au) => {
                self.plugin_auto
                    .retain(|a| a.slot != crate::au::Slot::Chan(id));
                let old = self
                    .plugins
                    .iter()
                    .position(|p| p.0 == id)
                    .map(|i| self.plugins.swap_remove(i).1);
                if let Some(au) = au {
                    // Capacity is MAX_CHANNELS, so this push never allocates.
                    if self.plugins.len() < self.plugins.capacity() {
                        self.plugins.push((id, au));
                    } else {
                        return Some(Garbage::Plugin(au));
                    }
                }
                return old.map(Garbage::Plugin);
            }
            Cmd::FxParam(t, slot, param, v) => {
                if let Some(Some(st)) = self.fx.get_mut(t).and_then(|s| s.get_mut(slot))
                    && let FxState::Plugin(fx) = &mut **st
                {
                    fx.au.set_param(param, v);
                }
                self.rebase_plugin_auto(crate::au::Slot::Fx(t, slot), param, v);
            }
            Cmd::PluginParam(id, param, v) => {
                if let Some(au) = self.plugin_mut(id) {
                    au.set_param(param, v);
                }
                self.rebase_plugin_auto(crate::au::Slot::Chan(id), param, v);
            }
            Cmd::Audition(s) => {
                let inc = s.as_ref().map_or(1.0, |s| s.rate as f64 / self.sr as f64);
                let old = std::mem::replace(
                    &mut self.audition,
                    AudioVoice {
                        sample: s,
                        pos: 0.0,
                        inc,
                        left: i64::MAX,
                        gain: 0.8,
                        track: 0,
                        ..Default::default()
                    },
                );
                return old.sample.map(Garbage::Sample);
            }
        }
        None
    }

    fn note_on(&mut self, id: u32, key: u8, vel: f32, gate: i64) {
        if let Some(ch) = self.snap.project.channel_index(id) {
            // A pedaled voice of the same key gives way to the new one.
            for v in self
                .voices
                .iter_mut()
                .filter(|v| v.on && v.pedaled && v.ch_id == id && v.key == key)
            {
                v.pedaled = false;
                v.release();
            }
            self.midi_note(ch, key, vel, 0, 0, gate);
            if self.is_plugin(ch) {
                self.plugin_note(id, key, vel, 0, gate);
            } else {
                self.start_note(ch, key, vel, gate, false);
            }
        }
    }

    /// Starts a note. A slide note (or any note on a synth with glide) bends up from the
    /// channel's previous note; a slide also cuts that note, like an 808 slide.
    /// Returns the voice it started.
    fn start_note(&mut self, ch: usize, key: u8, vel: f32, gate: i64, slide: bool) -> usize {
        const SLIDE_SECS: f32 = 0.07;
        let glide_secs = match &self.snap.project.channels[ch].inst {
            Instrument::Synth(p) if p.glide > 0.0 => p.glide,
            Instrument::Slicer(_) => 0.0,
            _ if slide => SLIDE_SECS,
            _ => 0.0,
        };
        let glide = self
            .last_key
            .get(ch)
            .copied()
            .flatten()
            .map(|from_key| Glide {
                from_key,
                secs: glide_secs,
            });
        if slide {
            for v in self.voices.iter_mut().filter(|v| v.on && v.ch == ch) {
                v.release();
            }
        }
        if let Some(k) = self.last_key.get_mut(ch) {
            *k = Some(key);
        }
        self.start_voice(ch, key, vel, gate, glide)
    }

    fn start_voice(
        &mut self,
        ch: usize,
        key: u8,
        vel: f32,
        gate: i64,
        glide: Option<Glide>,
    ) -> usize {
        let slot = match self.voices.iter().position(|v| !v.on) {
            Some(i) => i,
            None => (0..self.voices.len())
                .min_by_key(|&i| self.voices[i].age)
                .unwrap_or(0), // steal the oldest
        };
        self.age += 1;
        let c = &self.snap.project.channels[ch];
        self.voices[slot].start(
            ch,
            c.id,
            key,
            vel,
            gate,
            self.age,
            &c.inst,
            &self.snap.samples[ch],
            self.sr,
            glide,
        );
        slot
    }

    /// Starts audio clip `clip`, `into` output frames past the clip's start on the playlist.
    fn start_audio(&mut self, clip: usize, into: f64) {
        let (Some(c), Some(Some(s))) = (
            self.snap.project.playlist.get(clip),
            self.snap.clip_samples.get(clip),
        ) else {
            return;
        };
        let Some(a) = &c.audio else { return };
        let Some(slot) = self.audio.iter().position(|v| v.sample.is_none()) else {
            return;
        };
        let p = &self.snap.project;
        let inc = s.rate as f64 / self.sr as f64;
        let sr = self.sr as f64;
        let (cs, ce) = p.span(c);
        let left = (p.secs_between(cs, ce) * sr - into) as i64;
        // A split clip starts part-way into the audio.
        let skip = into + p.secs_between(p.origin(c), cs) * sr;
        let (gain, track, sample) = (a.gain, a.track.min(MIXER_TRACKS - 1), s.clone());
        let (fade_in, fade_out) = (a.fade_in * self.sr, a.fade_out * self.sr);
        self.audio[slot] = AudioVoice {
            sample: Some(sample),
            pos: skip * inc,
            inc,
            left,
            gain,
            track,
            elapsed: into as f32,
            fade_in,
            fade_out,
        };
    }

    fn schedule(&mut self, frames: usize) {
        let sps = self.samples_per_step();
        let span = frames as f64 / sps;
        if self.count_in > 0.0 {
            let bar = bar_steps(self.count_sig);
            let r0 = bar - self.count_in;
            let w = Window {
                r0,
                r1: (r0 + span).min(bar),
                base: 0.0,
                sps,
                frames,
            };
            clicks(
                &self.snap.project,
                Some(self.count_sig),
                w,
                &mut self.events,
            );
            // shortcut: playback starts on the next block after the count-in ends (up to 32 frames late).
            self.count_in = (self.count_in - span).max(0.0);
            return;
        }
        // In song mode a loop region replaces the whole-song loop [0, len).
        let (lo, total) = match self.loop_range {
            Some((a, b)) if self.song => (a, b),
            _ => (0.0, self.loop_len()),
        };
        if self.pos >= total || self.pos < lo {
            self.pos = lo + (self.pos - lo).rem_euclid(total - lo);
            if self.song {
                let kind = Kind::Jump { to: self.pos };
                self.events.push(Event { frame: 0, kind });
            }
        }
        let (p0, p1) = (self.pos, self.pos + span);
        let p = &self.snap.project;
        let grid = (!self.song).then_some(p.time_sig);
        let main = Window {
            r0: p0,
            r1: p1.min(total),
            base: 0.0,
            sps,
            frames,
        };
        // A block that reaches the loop end carries on from the loop start.
        let wrapped = (p1 >= total && self.looping).then_some(Window {
            r0: lo,
            r1: lo + p1 - total,
            base: (total - p0) * sps,
            ..main
        });
        if let Some(w) = wrapped.filter(|_| self.song) {
            w.push(&mut self.events, lo, Kind::Jump { to: lo });
        }
        for w in std::iter::once(main).chain(wrapped) {
            collect(p, self.song, self.pattern, w, &mut self.events);
            if self.midi_clock {
                ticks(w, &mut self.events);
            }
            if self.metronome {
                clicks(p, grid, w, &mut self.events);
            }
        }
        if std::mem::take(&mut self.resume) {
            sustaining(p, p0, sps, &mut self.events);
        }
        // A jump ends the running clips, so it goes before any that start on its frame.
        self.events
            .sort_unstable_by_key(|e| (e.frame, !matches!(e.kind, Kind::Jump { .. })));
        self.pos = p1;
        if self.pos >= total {
            if self.looping {
                self.pos = lo + (self.pos - total);
            } else {
                self.playing = false;
                self.ended = true;
                self.pos = total;
            }
        }
    }

    /// Evaluates automation clips under `pos` (song mode only) into the override tables.
    fn automate(&mut self, pos: f64) {
        if self.ended {
            return;
        }
        for a in &mut self.plugin_auto {
            a.live = false;
        }
        let p = &self.snap.project;
        self.ch_auto.clear();
        self.ch_auto.resize(p.channels.len(), [f32::NAN; 5]);
        self.track_auto = [[f32::NAN; 2]; MIXER_TRACKS];
        self.fx_auto = [[[f32::NAN; 6]; MAX_FX]; MIXER_TRACKS];
        if !(self.playing && self.song && self.count_in == 0.0) {
            return;
        }
        for c in &p.playlist {
            let Some(a) = &c.auto else { continue };
            if p.rows.get(c.row as usize).is_some_and(|r| r.mute) {
                continue;
            }
            let (cs, ce) = p.span(c);
            if pos < cs || pos >= ce {
                continue;
            }
            let v = a.target.denorm(a.value_at(pos - p.origin(c)));
            let mut ch = |id: u32, k: usize| {
                if let Some(i) = p.channel_index(id) {
                    self.ch_auto[i][k] = v;
                }
            };
            match a.target {
                AutoTarget::ChannelVol(id) => ch(id, 0),
                AutoTarget::ChannelPan(id) => ch(id, 1),
                AutoTarget::Cutoff(id) => ch(id, 2),
                AutoTarget::Resonance(id) => ch(id, 3),
                AutoTarget::Bend(id) => ch(id, 4),
                AutoTarget::TrackVol(t) if t < MIXER_TRACKS => self.track_auto[t][0] = v,
                AutoTarget::TrackPan(t) if t < MIXER_TRACKS => self.track_auto[t][1] = v,
                AutoTarget::Fx {
                    track,
                    slot,
                    param,
                    kind,
                } => {
                    if p.mixer
                        .get(track)
                        .and_then(|t| t.fx.get(slot))
                        .is_some_and(|e| e.kind == kind)
                        && param < 6
                    {
                        self.fx_auto[track][slot][param] = v;
                    }
                }
                AutoTarget::Plugin { ch, sub, param, .. }
                    if crate::project::plugin_on(p, ch).is_some_and(|pp| pp.sub == sub) =>
                {
                    hold_plugin(&mut self.plugin_auto, crate::au::Slot::Chan(ch), param, v)
                }
                AutoTarget::PluginFx {
                    track,
                    slot,
                    sub,
                    param,
                    ..
                } if crate::project::plugin_fx(p, track, slot).is_some_and(|pp| pp.sub == sub) => {
                    hold_plugin(
                        &mut self.plugin_auto,
                        crate::au::Slot::Fx(track, slot),
                        param,
                        v,
                    )
                }
                _ => {}
            }
        }
    }

    /// A slider moved while automation holds the parameter: restore to that value later, and
    /// re-apply the automation (the slider just overwrote it).
    fn rebase_plugin_auto(&mut self, slot: crate::au::Slot, param: u32, v: f32) {
        if let Some(a) = self
            .plugin_auto
            .iter_mut()
            .find(|a| a.slot == slot && a.param == param)
        {
            a.base = v;
            a.sent = f32::NAN;
        }
    }

    /// Sends automated plugin parameters to their instances, and restores the ones let go.
    fn apply_plugin_auto(&mut self) {
        let (plugins, fx) = (&mut self.plugins, &mut self.fx);
        self.plugin_auto.retain_mut(|a| {
            let au = match a.slot {
                crate::au::Slot::Chan(id) => {
                    plugins.iter_mut().find(|p| p.0 == id).map(|p| &mut *p.1)
                }
                crate::au::Slot::Fx(t, s) => match fx
                    .get_mut(t)
                    .and_then(|x| x.get_mut(s))
                    .and_then(|x| x.as_deref_mut())
                {
                    Some(FxState::Plugin(f)) => Some(&mut f.au),
                    _ => None,
                },
            };
            let Some(au) = au else { return false };
            if !a.live {
                au.set_param(a.param, a.base);
                return false;
            }
            if a.base.is_nan() {
                a.base = au.get_param(a.param);
            }
            if a.value != a.sent {
                au.set_param(a.param, a.value);
                a.sent = a.value;
            }
            true
        });
    }

    fn prepare_block(&mut self, pos: f64) {
        self.automate(pos);
        self.apply_plugin_auto();
        let or = |auto: f32, base: f32| if auto.is_nan() { base } else { auto };
        let p = &self.snap.project;
        let (wheel_id, wheel) = self.bend;
        self.ch_gain.clear();
        self.ch_bend.clear();
        for (c, a) in p.channels.iter().zip(&self.ch_auto) {
            self.ch_gain
                .push(pan_gains(or(a[0], c.vol), or(a[1], c.pan)));
            let live = if c.id == wheel_id { wheel } else { 1.0 };
            self.ch_bend.push(if a[4].is_nan() || held(live) {
                live
            } else {
                2f32.powf(a[4] * BEND_SEMIS / 12.0)
            });
        }
        let any_solo = p.mixer[1..].iter().any(|t| t.solo);
        for (i, t) in p.mixer.iter().enumerate() {
            let audible = !t.mute && (i == 0 || !any_solo || t.solo);
            let a = self.track_auto[i];
            self.track_gain[i] = if audible {
                pan_gains(or(a[0], t.vol), or(a[1], t.pan))
            } else {
                (0.0, 0.0)
            };
            for (slot, e) in t.fx.iter().enumerate() {
                if let Some(st) = &mut self.fx[i][slot]
                    && st.kind() == e.kind
                {
                    let mut params = e.p;
                    for (v, a) in params.iter_mut().zip(self.fx_auto[i][slot]) {
                        *v = or(a, *v);
                    }
                    st.prepare(&params, self.sr, p.bpm);
                }
            }
        }
    }

    /// Frames between a note being scheduled and being heard, from latent plugins and limiters.
    pub fn latency(&self) -> usize {
        self.lat_out[0]
    }

    /// Where a signal leaving each track goes: its route (or master) and its sends.
    fn destinations(p: &Project, t: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let route = p.mixer[t].route;
        let main = if route > t && route < MIXER_TRACKS {
            route
        } else {
            0
        };
        std::iter::once((main, 1.0)).chain(
            p.mixer[t]
                .sends
                .iter()
                .copied()
                .filter(move |&(d, _)| d > t && d < MIXER_TRACKS),
        )
    }

    /// Plugin delay compensation: how late each mixer input's latest source is.
    fn align(&mut self) {
        let p = &self.snap.project;
        self.lat_in = [0; MIXER_TRACKS];
        for (i, (_, au)) in self.plugins.iter().enumerate() {
            if let Some(ch) = self.plugin_ch[i] {
                let t = p.channels[ch].track;
                self.lat_in[t] = self.lat_in[t].max(au.latency.min(MAX_LATENCY - 1));
            }
        }
        for t in (1..MIXER_TRACKS).chain([0]) {
            let own: usize = p.mixer[t]
                .fx
                .iter()
                .zip(&self.fx[t])
                .filter_map(|(e, st)| {
                    st.as_ref()
                        .filter(|st| e.on && st.kind() == e.kind)
                        .map(|st| st.latency())
                })
                .sum();
            self.lat_out[t] = (self.lat_in[t] + own).min(MAX_LATENCY - 1);
            if t > 0 {
                for (d, _) in Self::destinations(p, t) {
                    self.lat_in[d] = self.lat_in[d].max(self.lat_out[t]);
                }
            }
        }
        // Master was processed last, after every source into it was known.
    }

    /// Fills interleaved stereo frames. Real-time safe: no allocation, no locks.
    pub fn render(&mut self, out: &mut [f32]) {
        for (n, block) in out.chunks_mut(BLOCK * 2).enumerate() {
            let frames = block.len() / 2;
            self.events.clear();
            let was_playing = self.playing;
            let block_pos = self.pos;
            if self.playing {
                self.schedule(frames);
            }
            self.prepare_block(block_pos);
            self.send_auto_bends(self.midi_frames + n * BLOCK);
            self.render_plugins(frames);
            self.align();
            self.emit_midi(self.midi_frames + n * BLOCK, frames);
            let mut ev = 0;
            for f in 0..frames {
                while ev < self.events.len() && self.events[ev].frame <= f {
                    match self.events[ev].kind {
                        Kind::Note {
                            ch,
                            key,
                            vel,
                            len,
                            slide,
                            pan,
                            fine,
                            skip,
                        } => {
                            let slot = self.start_note(ch, key, vel, len.round() as i64, slide);
                            if skip > 0.0 {
                                self.voices[slot].fast_forward(skip);
                            }
                            self.voices[slot].pan = pan;
                            self.voices[slot].tune = 2f32.powf(fine / 1200.0);
                        }
                        Kind::Audio { clip } => self.start_audio(clip, 0.0),
                        Kind::Jump { to } => {
                            self.stop_audio();
                            self.resume_audio(to);
                        }
                        Kind::Tick => {}
                        Kind::Click { accent } => {
                            self.click_wait =
                                Some((self.latency(), if accent { 1760.0 } else { 1320.0 }))
                        }
                    }
                    ev += 1;
                }
                let (l, r) = self.mix_frame(f);
                block[f * 2] = l;
                block[f * 2 + 1] = r;
            }
            if let Some(sh) = &self.shared {
                let mut mono = [0.0; BLOCK];
                for (m, &(l, r)) in mono.iter_mut().zip(&self.master[..frames]) {
                    *m = (l + r) * 0.5;
                    if let Some(power) = self.weighting.push(l, r) {
                        sh.loudness.push(&[power]);
                    }
                }
                sh.scope.push(&mono[..frames]);
            }
            if was_playing && !self.playing {
                // The tail plays out in full: only notes still held are let go.
                for v in &mut self.voices {
                    v.release();
                }
                for off in &mut self.plugin_offs {
                    off.2 = 0;
                }
            }
            if self.flush_in > 0 {
                self.flush_in = self.flush_in.saturating_sub(frames);
                if self.flush_in == 0 {
                    self.flush_fx();
                }
            }
            for i in 0..self.audio.len() {
                if self.audio[i].sample.is_some() && self.audio[i].left <= 0 {
                    let s = self.audio[i].sample.take();
                    self.free_later(s);
                }
            }
            if self.audition.sample.is_some() && self.audition.left <= 0 {
                let s = self.audition.sample.take();
                self.free_later(s);
            }
        }
        self.midi_frames += out.len() / 2;
        if let Some(sh) = &self.shared {
            sh.pos.store(self.pos.to_bits(), Ordering::Relaxed);
            sh.playing.store(self.playing, Ordering::Relaxed);
            sh.counting_in.store(self.count_in > 0.0, Ordering::Relaxed);
            for (m, p) in sh.meters.iter().zip(&mut self.peaks) {
                let prev = f32::from_bits(m.load(Ordering::Relaxed));
                m.store(prev.max(*p).to_bits(), Ordering::Relaxed);
                *p = 0.0;
            }
        }
    }

    fn mix_frame(&mut self, f: usize) -> (f32, f32) {
        let p = &self.snap.project;
        let (lines, cursor, lat_in) = (&mut self.lines, self.cursor, &self.lat_in);
        // Adds into track `t`'s input a signal that is already `late` frames behind.
        let feed = |lines: &mut Vec<Vec<(f32, f32)>>, t: usize, late: usize, l: f32, r: f32| {
            let x = &mut lines[t][(cursor + lat_in[t].saturating_sub(late)) % MAX_LATENCY];
            x.0 += l;
            x.1 += r;
        };
        for v in self.voices.iter_mut().filter(|v| v.on) {
            let c = &p.channels[v.ch];
            let a = self.ch_auto[v.ch];
            let bend = v.tune * self.ch_bend[v.ch];
            let s = match &c.inst {
                Instrument::Synth(sp) if !(a[2].is_nan() && a[3].is_nan()) => {
                    let mut sp = *sp;
                    sp.cutoff = if a[2].is_nan() { sp.cutoff } else { a[2] };
                    sp.res = if a[3].is_nan() { sp.res } else { a[3] };
                    v.next(
                        &Instrument::Synth(sp),
                        &self.snap.samples[v.ch],
                        self.sr,
                        bend,
                    )
                }
                inst => v.next(inst, &self.snap.samples[v.ch], self.sr, bend),
            };
            let (mut gl, mut gr) = self.ch_gain[v.ch];
            if v.pan != 0.0 {
                // shortcut: per-note pan and pitch don't reach Audio Unit instruments.
                let (nl, nr) = pan_gains(1.0, v.pan);
                (gl, gr) = (gl * nl, gr * nr);
            }
            feed(lines, c.track, 0, s.0 * gl, s.1 * gr);
        }
        for i in 0..self.plugins.len() {
            if let Some(ch) = self.plugin_ch[i] {
                let (l, r) = self.plugin_out[i][f];
                let (gl, gr) = self.ch_gain[ch];
                feed(
                    lines,
                    p.channels[ch].track,
                    self.plugins[i].1.latency,
                    l * gl,
                    r * gr,
                );
            }
        }
        for v in self.audio.iter_mut().chain([&mut self.audition]) {
            if v.sample.is_some() {
                let (l, r) = v.next();
                feed(lines, v.track, 0, l, r);
            }
        }
        let mut inputs = [(0.0f32, 0.0f32); MIXER_TRACKS];
        for t in (1..MIXER_TRACKS).chain([0]) {
            inputs[t] = std::mem::take(&mut lines[t][cursor]);
            let (mut l, mut r) = inputs[t];
            for (slot, e) in p.mixer[t].fx.iter().enumerate() {
                if let Some(st) = &mut self.fx[t][slot]
                    && e.on
                    && st.kind() == e.kind
                {
                    let src = e.p[5].round() as usize;
                    // A track not mixed yet still has this frame in its delay line.
                    // shortcut: the sidechain isn't delay-compensated; it is off by the latency difference when plugins sit before either track.
                    // A track set as its own sidechain is a plain compressor.
                    let keyed = e.kind == FxKind::Compressor && src != t;
                    let key = (keyed && (1..MIXER_TRACKS).contains(&src)).then(|| {
                        if src < t || t == 0 {
                            inputs[src]
                        } else {
                            lines[src][cursor]
                        }
                    });
                    (l, r) = st.process(l, r, key);
                }
            }
            let (gl, gr) = self.track_gain[t];
            (l, r) = (l * gl, r * gr);
            self.peaks[t * 2] = self.peaks[t * 2].max(l.abs());
            self.peaks[t * 2 + 1] = self.peaks[t * 2 + 1].max(r.abs());
            if t == 0 {
                self.cursor = (cursor + 1) % MAX_LATENCY;
                // A NaN from a misbehaving plugin would pass through clamp and reach the speakers.
                let safe = |x: f32| {
                    if x.is_finite() {
                        x.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                };
                (l, r) = (safe(l), safe(r));
                self.master[f] = (l, r);
                // The metronome rides on top of the master output and never reaches meters or effects.
                if let Some((wait, freq)) = self.click_wait {
                    self.click_wait = wait.checked_sub(1).map(|w| (w, freq));
                    if wait == 0 {
                        self.click_left = (self.sr * 0.03) as u32;
                        self.click_freq = freq;
                        self.click_phase = 0.0;
                    }
                }
                let mut click = 0.0;
                if self.click_left > 0 {
                    self.click_left -= 1;
                    self.click_phase = (self.click_phase + self.click_freq / self.sr).fract();
                    click = (self.click_phase * std::f32::consts::TAU).sin()
                        * 0.35
                        * (self.click_left as f32 / (self.sr * 0.03));
                }
                return ((l + click).clamp(-1.0, 1.0), (r + click).clamp(-1.0, 1.0));
            }
            // Inserts feed master or a later insert, plus any post-fader sends to later inserts.
            for (d, amt) in Self::destinations(p, t) {
                feed(lines, d, self.lat_out[t], l * amt, r * amt);
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{
        AudioClip, Automation, BAR, Clip, Note, Pattern, STRETCH_TAG, SamplerParams, Stretch, Tempo,
    };

    fn impulse() -> Arc<Sample> {
        Arc::new(Sample {
            data: vec![1.0, 0.0, 0.0],
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        })
    }

    #[test]
    fn stereo_audio_keeps_its_sides() {
        let sample = Arc::new(Sample {
            data: vec![1.0, 0.0, 0.0],
            right: vec![0.0, 0.0, 0.0],
            rate: 48_000.0,
            zones: vec![],
        });
        let mut p = impulse_project();
        p.mixer.iter_mut().for_each(|t| t.fx.clear());
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![Note::new(4.0, 1.0, 60, 1.0)]);
        p.playlist = vec![Clip {
            audio: Some(AudioClip {
                source: "x".into(),
                gain: 1.0,
                ..Default::default()
            }),
            ..Clip::pattern(0, 1, 1, 1)
        }];
        p.playlist.push(Clip::pattern(0, 0, 0, 1));
        let clips = vec![Some(sample.clone()), None];
        let mut e = Engine::new(
            48_000.0,
            Arc::new(Snapshot {
                project: p,
                samples: vec![sample],
                clip_samples: clips,
            }),
            None,
        );
        e.play(true, 0, 0.0);
        let mut out = vec![0.0f32; 110_000 * 2];
        e.render(&mut out);
        let heard = |side: usize| {
            (0..110_000)
                .filter(|f| out[f * 2 + side].abs() > 0.1)
                .collect::<Vec<_>>()
        };
        // The note at step 4 and the audio clip at bar 2, both only on the left.
        assert_eq!(heard(0), [24_000, 96_000]);
        assert!(heard(1).is_empty(), "{:?}", heard(1));
    }

    #[test]
    fn latent_tracks_stay_aligned() {
        // One note straight to master and one through a limiter on insert 1: both land together,
        // later by exactly the limiter's lookahead.
        let mut p = impulse_project();
        p.mixer.iter_mut().for_each(|t| t.fx.clear());
        p.add_channel("B", Instrument::Sampler(SamplerParams::new("test")), 1);
        p.channels[1].vol = 1.0;
        let (a, b) = (p.channels[0].id, p.channels[1].id);
        let note = Note::new(4.0, 1.0, 60, 0.25);
        p.patterns[0].notes.insert(a, vec![note]);
        p.patterns[0].notes.insert(b, vec![note]);
        p.mixer[1]
            .fx
            .push(crate::project::Effect::new(FxKind::Limiter));
        p.mixer[1].vol = 1.0;
        let mut e = engine_with(p, vec![impulse(), impulse()]);
        e.metronome = false;
        e.play(false, 0, 0.0);
        let mut out = vec![0.0f32; 30_000 * 2];
        e.render(&mut out);
        let late = (0.0015 * 48_000.0) as usize;
        assert_eq!(e.latency(), late);
        let hits: Vec<usize> = (0..30_000).filter(|f| out[f * 2].abs() > 0.01).collect();
        assert_eq!(hits, [24_000 + late]);
        assert!(
            (out[(24_000 + late) * 2] - 0.5).abs() < 1e-3,
            "both summed: {}",
            out[(24_000 + late) * 2]
        );
    }

    #[test]
    fn clips_land_between_bars_across_signature_changes() {
        // 4/4 for one bar, then 3/4: bar 2 starts at step 28, and half of it is step 34.
        let mut p = impulse_project();
        p.set_sig(1, Some((3, 4)));
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![Note::new(0.0, 1.0, 60, 1.0)]);
        p.playlist = vec![
            Clip::pattern(0, 0, 0.25, 0.25),
            Clip::pattern(0, 1, 2.5, 0.25),
            Clip::pattern(0, 2, 3.0, 1.0),
        ];
        p.rows[2].mute = true;
        assert_eq!(
            (p.at(2.0), p.at(2.5), p.bar_at(34.0), p.song_len()),
            (28.0, 34.0, 2.5, 52.0)
        );
        let run = |p: Project| {
            let mut e = engine_with(p, vec![impulse()]);
            e.play(true, 0, 0.0);
            let mut out = vec![0.0f32; 300_000 * 2];
            e.looping = false;
            e.render(&mut out);
            (0..300_000)
                .filter(|f| out[f * 2].abs() > 0.01)
                .collect::<Vec<_>>()
        };
        assert_eq!(run(p.clone()), [4 * 6000, 34 * 6000]);
        // Soloing a row silences the others.
        p.rows[1].solo = true;
        assert_eq!(run(p.clone()), [34 * 6000]);
        // The metronome counts the new signature: accents on steps 0, 16, 28 and 40.
        let mut out = vec![];
        let w = Window {
            r0: 0.0,
            r1: 52.0,
            base: 0.0,
            sps: 10.0,
            frames: 1000,
        };
        clicks(&p, None, w, &mut out);
        let accents: Vec<usize> = out
            .iter()
            .filter(|e| matches!(e.kind, Kind::Click { accent: true }))
            .map(|e| e.frame)
            .collect();
        assert_eq!((out.len(), accents), (13, vec![0, 160, 280, 400]));
        // Old files with whole-number bars still load.
        let old: Clip =
            serde_json::from_str(r#"{"pattern":0,"row":1,"start":3,"len":2,"offset":1}"#).unwrap();
        assert_eq!((old.start, old.len, old.offset), (3.0, 2.0, 1.0));
    }

    #[test]
    fn stretched_audio_follows_tempo_clips() {
        // A 120 BPM loop with a hit on its step 20, under a tempo clip holding 60 BPM up to that
        // step: the hit still plays on step 20, now 5 s in. (The tempo change pins it exactly.)
        for stretch in [Stretch::KeepPitch, Stretch::Tape] {
            let mut data = vec![0.0f32; 48_000 * 4];
            data[120_000..120_064].fill(0.8);
            let source = Sample {
                data,
                right: vec![],
                rate: 48_000.0,
                zones: vec![],
            };
            let mut p = impulse_project();
            let clip = AudioClip {
                source: "x".into(),
                gain: 1.0,
                stretch,
                source_bpm: 120.0,
                ..Default::default()
            };
            let tempo = Automation {
                target: AutoTarget::Tempo,
                points: vec![(0.0, AutoTarget::Tempo.norm(60.0))],
                curves: vec![],
            };
            p.playlist = vec![
                Clip {
                    audio: Some(clip.clone()),
                    ..Clip::pattern(0, 0, 0, 4)
                },
                Clip {
                    auto: Some(tempo),
                    ..Clip::pattern(0, 1, 0, 1.25)
                },
            ];
            let key = clip.play_source(&p.clip_tempo(&p.playlist[0]));
            let fitted =
                crate::stretch::fit(&source, key.split_once(STRETCH_TAG).expect("fitted").1);
            let mut e = Engine::new(
                48_000.0,
                Arc::new(Snapshot {
                    project: p,
                    samples: vec![impulse()],
                    clip_samples: vec![Some(fitted), None],
                }),
                None,
            );
            e.play(true, 0, 0.0);
            let mut out = vec![0.0f32; 300_000 * 2];
            e.render(&mut out);
            let first = (0..300_000)
                .find(|f| out[f * 2].abs() > 0.1)
                .expect("heard");
            assert!((first as i64 - 240_000).abs() <= 2, "{stretch:?}: {first}");
        }
    }

    #[test]
    fn midi_out_sends_notes_and_clock_on_time() {
        let mut p = impulse_project();
        p.channels[0].midi_out = 3;
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![Note::new(4.0, 2.0, 64, 1.0)]);
        let mut e = engine_with(p, vec![impulse()]);
        let (tx, rx) = std::sync::mpsc::sync_channel(4096);
        e.set_midi_out(tx);
        e.handle(Cmd::MidiClock(true));
        e.play(false, 0, 0.0);
        let at = std::time::Instant::now();
        e.set_midi_time(at);
        // Two buffers, to check times stay relative to the buffer's start.
        e.render(&mut vec![0.0f32; 48_000 * 2]);
        let got: Vec<(usize, [u8; 3])> = rx
            .try_iter()
            .map(|m| {
                (
                    ((m.at - at).as_secs_f64() * 48_000.0).round() as usize,
                    m.bytes,
                )
            })
            .collect();
        let notes: Vec<_> = got.iter().filter(|m| m.1[0] != 0xF8).copied().collect();
        assert_eq!(notes, [(24_000, [0x92, 64, 127]), (36_000, [0x82, 64, 0])]);
        let clock: Vec<usize> = got.iter().filter(|m| m.1[0] == 0xF8).map(|m| m.0).collect();
        // 24 per quarter note at 120 BPM: one every 1000 frames.
        assert_eq!(clock, (0..48).map(|k| k * 1000).collect::<Vec<_>>());
    }

    #[test]
    fn bend_clips_bend_the_channel_unless_the_wheel_is_held() {
        let mut p = impulse_project();
        p.channels[0].inst = Instrument::Sampler(SamplerParams {
            one_shot: false,
            ..SamplerParams::new("x")
        });
        p.channels[0].midi_out = 3;
        let id = p.channels[0].id;
        p.patterns = vec![Pattern::new("P", 32)];
        let held_note = Note::new(0.0, 32.0, 60, 1.0);
        p.patterns[0].notes.insert(id, vec![held_note]);
        let target = AutoTarget::Bend(id);
        // A semitone up through the first bar; the second bar has no bend.
        let up = Automation {
            target,
            points: vec![(0.0, target.norm(0.5)), (BAR, target.norm(0.5))],
            curves: vec![],
        };
        p.playlist = vec![
            Clip::pattern(0, 0, 0, 2),
            Clip {
                auto: Some(up),
                ..Clip::pattern(0, 1, 0, 1)
            },
        ];
        let hold = Arc::new(Sample {
            data: vec![0.25; 240_000],
            right: vec![],
            rate: 48_000.0,
            zones: vec![],
        });
        let mut e = engine_with(p, vec![hold]);
        let (tx, rx) = std::sync::mpsc::sync_channel(4096);
        e.set_midi_out(tx);
        e.play(true, 0, 0.0);
        let at = std::time::Instant::now();
        e.set_midi_time(at);
        // How fast the held note moves through its sample over the next `frames`.
        let speed = |e: &mut Engine, frames: usize| {
            let before = e.voices[0].pos_frames();
            e.render(&mut vec![0.0f32; frames * 2]);
            (e.voices[0].pos_frames() - before) / frames as f64
        };
        let semis = |s: f64| 2f64.powf(s / 12.0);
        e.render(&mut vec![0.0f32; 4800 * 2]);
        assert!(
            (speed(&mut e, 4800) - semis(1.0)).abs() < 1e-3,
            "the clip bends"
        );
        e.handle(Cmd::Bend(id, -1.0));
        assert!(
            (speed(&mut e, 4800) - semis(-2.0)).abs() < 1e-3,
            "a held wheel wins"
        );
        e.handle(Cmd::Bend(id, 0.0));
        assert!(
            (speed(&mut e, 4800) - semis(1.0)).abs() < 1e-3,
            "the clip again"
        );
        e.render(&mut vec![0.0f32; (120_000 - 19_200) * 2]);
        assert!(
            (speed(&mut e, 4800) - 1.0).abs() < 1e-3,
            "no bend past the clip"
        );

        let got: Vec<(f64, [u8; 3])> = rx
            .try_iter()
            .filter(|m| m.bytes[0] == 0xE2)
            .map(|m| ((m.at - at).as_secs_f64() * 48_000.0, m.bytes))
            .collect();
        let bytes: Vec<[u8; 3]> = got.iter().map(|m| m.1).collect();
        // The clip, the wheel down and back, the clip again, then the centre once the clip ends.
        let (half_up, down, centre) = ([0xE2, 0, 96], [0xE2, 0, 0], [0xE2, 0, 64]);
        assert_eq!(bytes, [half_up, down, centre, half_up, centre]);
        let paced = (8 * BLOCK) as f64;
        assert!(got[0].0 < paced, "the clip goes out at once: {}", got[0].0);
        assert!(
            (96_000.0..96_000.0 + paced).contains(&got[4].0),
            "the centre goes out as the clip ends: {}",
            got[4].0
        );
    }

    #[test]
    fn sustain_pedal_holds_notes_and_the_wheel_bends_them() {
        let mut p = impulse_project();
        p.channels[0].inst = Instrument::Sampler(SamplerParams {
            one_shot: false,
            release: 0.001,
            ..SamplerParams::new("x")
        });
        let id = p.channels[0].id;
        let hold = Arc::new(Sample {
            data: vec![0.25; 96_000],
            right: vec![],
            rate: 48_000.0,
            zones: vec![],
        });
        let mut e = engine_with(p, vec![hold]);
        let run = |e: &mut Engine| {
            let mut out = vec![0.0f32; 4800 * 2];
            e.render(&mut out);
            out[4799 * 2].abs()
        };
        e.handle(Cmd::Sustain(id, true));
        e.handle(Cmd::NoteOn(id, 60, 1.0));
        e.handle(Cmd::NoteOff(id, 60));
        assert!(run(&mut e) > 0.1, "held by the pedal");
        let before = e.voices[0].pos_frames();
        e.handle(Cmd::Bend(id, 1.0));
        run(&mut e);
        let moved = e.voices[0].pos_frames() - before;
        assert!(
            (moved / 4800.0 - 2f64.powf(2.0 / 12.0)).abs() < 1e-3,
            "two semitones up: {moved}"
        );
        e.handle(Cmd::Sustain(id, false));
        assert!(run(&mut e) == 0.0, "released with the pedal");
    }

    #[test]
    fn notes_carry_their_own_pan_and_pitch() {
        let mut data = vec![0.0f32; 4800];
        data[1000] = 1.0;
        let sample = Arc::new(Sample {
            data,
            right: vec![],
            rate: 48_000.0,
            zones: vec![],
        });
        let mut p = impulse_project();
        // An octave up, hard left: the click arrives twice as soon, on one side.
        p.patterns[0].notes.insert(
            p.channels[0].id,
            vec![Note {
                pan: -1.0,
                fine: 1200.0,
                ..note(0.0)
            }],
        );
        let mut e = engine_with(p, vec![sample]);
        e.play(false, 0, 0.0);
        let mut out = vec![0.0f32; 2000 * 2];
        e.render(&mut out);
        let heard = |side: usize| {
            (0..2000)
                .filter(|f| out[f * 2 + side].abs() > 0.1)
                .collect::<Vec<_>>()
        };
        assert_eq!((heard(0), heard(1)), (vec![500], vec![]));
    }

    #[test]
    fn sampler_loops_until_released_and_pitch_envelope_settles() {
        // 1000 frames with a click at 500, looped: it repeats every 999 frames while held.
        let mut data = vec![0.0f32; 1000];
        data[500] = 1.0;
        let sample = Arc::new(Sample {
            data,
            right: vec![],
            rate: 48_000.0,
            zones: vec![],
        });
        let mut p = impulse_project();
        p.channels[0].inst = Instrument::Sampler(SamplerParams {
            one_shot: false,
            looping: true,
            release: 0.001,
            ..SamplerParams::new("x")
        });
        let id = p.channels[0].id;
        let hits = |e: &mut Engine, n: usize| {
            let mut out = vec![0.0f32; n * 2];
            e.render(&mut out);
            (0..n)
                .filter(|f| out[f * 2].abs() > 0.1)
                .collect::<Vec<_>>()
        };
        let mut e = engine_with(p.clone(), vec![sample.clone()]);
        e.handle(Cmd::NoteOn(id, 60, 1.0));
        assert_eq!(hits(&mut e, 3000), [500, 1499, 2498]);
        e.handle(Cmd::NoteOff(id, 60));
        assert!(
            hits(&mut e, 3000).is_empty(),
            "released notes leave the loop and fade"
        );
        // Starting an octave up and falling: the click comes early, but later than at a steady octave.
        p.channels[0].inst = Instrument::Sampler(SamplerParams {
            pitch_env: 12.0,
            pitch_decay: 0.02,
            ..SamplerParams::new("x")
        });
        let mut e = engine_with(p, vec![sample]);
        e.handle(Cmd::NoteOn(id, 60, 1.0));
        let h = hits(&mut e, 1000);
        assert!(!h.is_empty() && h[0] > 250 && h[0] < 500, "{h:?}");
    }

    fn impulse_project() -> Project {
        let mut p = Project::empty();
        p.bpm = 120.0;
        let ch = p.add_channel("Click", Instrument::Sampler(SamplerParams::new("test")), 0);
        p.channels[ch].vol = 1.0;
        p.patterns = vec![Pattern::new("P", 16)];
        p
    }

    fn engine(p: Project) -> Engine {
        let samples = vec![impulse(); p.channels.len()];
        let clip_samples = p
            .playlist
            .iter()
            .map(|c| c.audio.as_ref().map(|_| impulse()))
            .collect();
        Engine::new(
            48_000.0,
            Arc::new(Snapshot {
                project: p,
                samples,
                clip_samples,
            }),
            None,
        )
    }

    fn render(e: &mut Engine, frames: usize) -> Vec<usize> {
        let mut out = vec![0.0; frames * 2];
        e.render(&mut out);
        (0..frames).filter(|&f| out[f * 2] > 0.5).collect()
    }

    fn hits(p: Project, song: bool, frames: usize) -> Vec<usize> {
        let mut e = engine(p);
        e.play(song, 0, 0.0);
        render(&mut e, frames)
    }

    fn note(start: f64) -> Note {
        Note::new(start, 1.0, 60, 1.0)
    }

    // 120 BPM at 48 kHz = 6000 samples per step.
    #[test]
    fn pattern_hits_are_sample_accurate_and_loop() {
        let mut p = impulse_project();
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(0.0), note(5.0)]);
        assert_eq!(hits(p, false, 16 * 6000 + 10), vec![0, 30_000, 96_000]);
    }

    #[test]
    fn swing_delays_offbeat_sixteenths() {
        let mut p = impulse_project();
        p.swing = 0.5;
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(1.0), note(2.0)]);
        assert_eq!(hits(p, false, 16_000), vec![7_500, 12_000]);
    }

    #[test]
    fn song_mode_places_clips_by_bar() {
        let mut p = impulse_project();
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(0.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 1, 2)];
        // Song is 3 bars; the clip loops its 1-bar pattern twice from bar 1.
        assert_eq!(hits(p, true, 3 * 96_000), vec![96_000, 192_000]);
    }

    #[test]
    fn tempo_clips_change_step_length_and_export_length() {
        let mut p = impulse_project();
        p.patterns[0].notes.insert(
            p.channels[0].id,
            (0..4).map(|b| note(b as f64 * 4.0)).collect(),
        );
        let sixty = AutoTarget::Tempo.norm(60.0);
        let tempo = Automation {
            target: AutoTarget::Tempo,
            points: vec![(0.0, sixty), (BAR, sixty)],
            curves: vec![],
        };
        p.playlist = vec![
            Clip::pattern(0, 0, 0, 3),
            Clip {
                auto: Some(tempo),
                ..Clip::pattern(0, 1, 1, 1)
            },
        ];
        // Beats 24000 frames apart at 120 BPM, 48000 inside the 60 BPM bar, then back to 24000.
        let want = [
            0, 24_000, 48_000, 72_000, 96_000, 144_000, 192_000, 240_000, 288_000, 312_000,
            336_000, 360_000,
        ];
        let got = hits(p.clone(), true, 380_000); // the song loops at 384000
        assert_eq!(got.len(), want.len(), "{got:?}");
        // Tempo is read once per 32-frame block; the block straddling a jump runs at the old tempo,
        // shifting later hits by up to a block × the tempo ratio (here 2).
        assert!(
            got.iter()
                .zip(want)
                .all(|(&g, w)| g.abs_diff(w) <= 2 * BLOCK),
            "{got:?}"
        );
        assert!((p.secs_between(0.0, 3.0 * BAR) - 8.0).abs() < 1e-3);
        assert!((p.step_after(0.0, 8.0) - 3.0 * BAR).abs() < 1e-3);
        let path = std::env::temp_dir().join("beat-rack-tempo-test.wav");
        let snap = Arc::new(Snapshot {
            samples: vec![impulse()],
            clip_samples: vec![None, None],
            project: p,
        });
        let secs = crate::render::export_wav(&path, snap, true, 0, 16, Default::default()).unwrap();
        _ = std::fs::remove_file(&path);
        assert!(
            (secs - 10.5).abs() < 0.01,
            "export is the 8 s song plus the 2.5 s tail, got {secs}"
        );
    }

    #[test]
    fn time_signature_sets_bar_length_and_count_in() {
        let mut p = impulse_project();
        p.time_sig = (3, 4);
        p.patterns[0].len = 12;
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(0.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 1, 2)];
        // A 3/4 bar is 12 steps = 72000 frames: the clip starts at bar 2 and loops its bar twice.
        assert_eq!(hits(p.clone(), true, 3 * 72_000), vec![72_000, 144_000]);
        // The count-in is one 3/4 bar; playback starts at the clip after it.
        let mut e = engine(p);
        e.handle(Cmd::Play {
            song: true,
            pattern: 0,
            from: 12.0,
            count_in: true,
        });
        let got = render(&mut e, 80_000);
        assert!(
            got.len() == 1 && got[0].abs_diff(72_000) <= BLOCK,
            "{got:?}"
        );
    }

    #[test]
    fn muted_channels_are_silent() {
        let mut p = impulse_project();
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(0.0)]);
        p.channels[0].mute = true;
        assert!(hits(p, false, 1000).is_empty());
    }

    #[test]
    fn audio_clips_start_on_their_bar_and_mid_clip() {
        let mut p = impulse_project();
        p.playlist = vec![Clip {
            audio: Some(AudioClip {
                source: "x".into(),
                gain: 1.0,
                ..Default::default()
            }),
            ..Clip::pattern(0, 0, 1, 1)
        }];
        assert_eq!(hits(p.clone(), true, 2 * 96_000), vec![96_000]);
        // Starting at the clip start plays it immediately.
        let mut e = engine(p.clone());
        e.play(true, 0, BAR);
        assert_eq!(render(&mut e, 100), vec![0]);
        // A muted clip (an unpicked take) stays silent, in a full pass and when playback starts on it.
        // (Mid-clip starts can't be heard with this impulse source, so that branch isn't asserted.)
        p.playlist[0].audio.as_mut().unwrap().muted = true;
        assert!(hits(p.clone(), true, 2 * 96_000).is_empty());
        let mut e = engine(p);
        e.play(true, 0, BAR);
        assert!(render(&mut e, 100).is_empty());
    }

    #[test]
    fn warp_markers_land_audio_on_their_step() {
        // A click 0.3 s into the audio, pinned to step 4 (and shifted up a fifth, which must not move it).
        let mut data = vec![0.0; 48_000];
        data[14_400] = 1.0;
        let source = Sample {
            data,
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        };
        for pitch in [0.0, 7.0] {
            let a = AudioClip {
                source: "x".into(),
                gain: 1.0,
                stretch: Stretch::KeepPitch,
                warp: vec![(0.3, 4.0)],
                pitch,
                ..Default::default()
            };
            let key = a.play_source(&Tempo::steady(120.0));
            let fitted = crate::stretch::fit(&source, key.split_once(STRETCH_TAG).unwrap().1);
            let mut p = impulse_project();
            p.playlist = vec![Clip {
                audio: Some(a),
                ..Clip::pattern(0, 0, 0, 1)
            }];
            let samples = vec![impulse(); p.channels.len()];
            let mut e = Engine::new(
                48_000.0,
                Arc::new(Snapshot {
                    project: p,
                    samples,
                    clip_samples: vec![Some(fitted)],
                }),
                None,
            );
            e.play(true, 0, 0.0);
            let mut out = vec![0.0; 96_000 * 2];
            e.render(&mut out);
            // Heard once, on the step: no early or late copy of the hit.
            let heard: Vec<usize> = (0..96_000).filter(|&f| out[f * 2].abs() > 0.1).collect();
            assert!(
                !heard.is_empty() && heard.iter().all(|f| f.abs_diff(24_000) <= 1),
                "at pitch {pitch} the click is at {heard:?}, want 24000"
            );
        }
    }

    #[test]
    fn automation_overrides_channel_volume_in_song_mode() {
        let mut p = impulse_project();
        let id = p.channels[0].id;
        p.patterns[0].notes.insert(id, vec![note(0.0), note(8.0)]);
        let target = AutoTarget::ChannelVol(id);
        // Full volume for the first half of the bar, silent for the second.
        let auto = Automation {
            target,
            points: vec![(0.0, target.norm(1.0)), (7.9, target.norm(1.0)), (8.0, 0.0)],
            curves: vec![],
        };
        p.playlist = vec![
            Clip::pattern(0, 0, 0, 1),
            Clip {
                auto: Some(auto),
                ..Clip::pattern(0, 1, 0, 1)
            },
        ];
        assert_eq!(hits(p, true, 96_000), vec![0]);
    }

    #[test]
    fn metronome_and_count_in_click_on_beats() {
        let mut e = engine(impulse_project());
        e.handle(Cmd::Metronome(true));
        e.handle(Cmd::Play {
            song: false,
            pattern: 0,
            from: 0.0,
            count_in: true,
        });
        let mut out = vec![0.0; (2 * 96_000) * 2];
        e.render(&mut out);
        // 4 count-in clicks then 4 metronome clicks: sound right after each beat, silence mid-beat.
        let energy =
            |from: usize, to: usize| out[from * 2..to * 2].iter().map(|s| s.abs()).sum::<f32>();
        for beat in 0..8 {
            let at = beat * 24_000;
            assert!(energy(at, at + 1400) > 50.0, "no click at beat {beat}");
            assert!(
                energy(at + 10_000, at + 11_000) < 1e-3,
                "noise mid-beat {beat}"
            );
        }
    }

    #[test]
    fn sidechain_ducks_the_keyed_track() {
        let render_peak = |sidechain: bool| {
            let mut p = impulse_project();
            p.channels[0].track = 2; // the key: loud hits on track 2
            let pad = p.add_channel("Pad", Instrument::Sampler(SamplerParams::new("pad")), 1);
            p.channels[pad].vol = 0.3;
            p.mixer[2].vol = 0.0; // keep the key out of the mix
            let mut comp = crate::project::Effect::new(FxKind::Compressor);
            comp.p = [
                -40.0,
                20.0,
                0.1,
                500.0,
                0.0,
                if sidechain { 2.0 } else { 0.0 },
            ];
            p.mixer[1].fx.push(comp);
            let id = p.channels[0].id;
            p.patterns[0].notes.insert(id, vec![note(0.0)]);
            p.patterns[0]
                .notes
                .insert(p.channels[pad].id, vec![Note::new(0.0, 4.0, 60, 1.0)]);
            let loud = Arc::new(Sample {
                data: vec![1.0; 48_000],
                rate: 48_000.0,
                zones: vec![],
                right: vec![],
            });
            let samples = vec![loud.clone(), loud];
            let mut e = Engine::new(
                48_000.0,
                Arc::new(Snapshot {
                    project: p,
                    samples,
                    clip_samples: vec![],
                }),
                None,
            );
            e.play(false, 0, 0.0);
            let mut out = vec![0.0; 4800 * 2];
            e.render(&mut out);
            out[4000 * 2..].iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        assert!(render_peak(true) < render_peak(false) * 0.5);
    }

    #[test]
    fn demo_songs_render_audible_and_finite() {
        for (title, make) in crate::demos::SONGS {
            println!("{title}");
            render_demo(make());
        }
    }

    fn render_demo(p: Project) {
        let samples = p
            .channels
            .iter()
            .map(|c| match &c.inst {
                Instrument::Sampler(s) => {
                    crate::sounds::builtin(s.source.trim_start_matches("builtin:")).unwrap()
                }
                Instrument::Synth(_) | Instrument::Slicer(_) | Instrument::Plugin(_) => {
                    Arc::new(Sample {
                        data: vec![0.0; 2],
                        rate: 44_100.0,
                        zones: vec![],
                        right: vec![],
                    })
                }
            })
            .collect();
        let clip_samples = vec![None; p.playlist.len()];
        let mut e = Engine::new(
            44_100.0,
            Arc::new(Snapshot {
                project: p,
                samples,
                clip_samples,
            }),
            None,
        );
        e.looping = false;
        e.play(true, 0, 0.0);
        let frames = (e.loop_len() * e.samples_per_step()) as usize;
        let mut out = vec![0.0; frames * 2];
        e.render(&mut out);
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
        assert!(out.iter().all(|s| s.is_finite()));
        assert!(peak > 0.3 && peak <= 1.0, "peak {peak}");
        assert!(rms > 0.03, "rms {rms}");
    }

    fn engine_with(p: Project, samples: Vec<Arc<Sample>>) -> Engine {
        let clip_samples = vec![None; p.playlist.len()];
        Engine::new(
            48_000.0,
            Arc::new(Snapshot {
                project: p,
                samples,
                clip_samples,
            }),
            None,
        )
    }

    #[test]
    fn stress_768_clips_across_12_tracks() {
        let mut p = Project::empty();
        let sample = Arc::new(Sample {
            data: vec![0.2; 1000],
            right: vec![],
            rate: 48000.,
            zones: vec![],
        });
        for t in 0..12 {
            let i = p.add_channel("Hit", Instrument::Sampler(SamplerParams::new("hit")), t + 1);
            if t != 0 {
                p.patterns.push(crate::project::Pattern::new("Hit", 16));
            }
            p.patterns[t]
                .notes
                .insert(p.channels[i].id, vec![Note::new(0., 1., 60, 0.5)]);
            for bar in 0..64 {
                p.playlist.push(Clip::pattern(t, t as u32, bar, 1));
            }
        }
        let mut e = engine_with(p, vec![sample; 12]);
        let mut out = vec![0.; 2048];
        for bar in [0, 16, 32, 48, 63] {
            e.play(true, 0, bar as f64 * 16.);
            e.render(&mut out);
            assert!(out.iter().all(|v| v.is_finite()) && out.iter().any(|v| v.abs() > 0.001));
        }
    }

    #[test]
    fn stop_cuts_held_notes_and_one_shots_within_a_blink() {
        let mut p = Project::empty();
        let keys = Instrument::Synth(crate::project::SynthParams::preset("Keys"));
        let a = p.add_channel("Keys", keys, 0);
        let hit = Instrument::Sampler(SamplerParams::new("long"));
        let b = p.add_channel("Hit", hit, 0);
        let (ida, idb) = (p.channels[a].id, p.channels[b].id);
        let long = Arc::new(Sample {
            data: vec![0.5; 48_000],
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        let mut e = engine_with(p, vec![long.clone(), long]);
        e.handle(Cmd::NoteOn(ida, 60, 1.0));
        e.handle(Cmd::NoteOn(idb, 60, 1.0));
        let mut out = vec![0.0f32; 2048];
        e.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.05), "the notes sound first");
        e.handle(Cmd::Stop);
        let mut out = vec![0.0f32; 8192];
        e.render(&mut out);
        let tail = out[4096..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(tail < 1e-3, "still sounding {tail} 45 ms after Stop");
    }

    /// The stop protocol: whatever is sounding, `Stop` leaves silence within a few blinks.
    #[test]
    fn stop_silences_every_kind_of_sound() {
        use crate::project::{AudioClip, Effect, SlicerParams, SynthParams};
        let long = Arc::new(Sample {
            data: vec![0.5; 96_000],
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        let mut p = Project::empty();
        let synth = Instrument::Synth(SynthParams::preset("Pad"));
        let one_shot = Instrument::Sampler(SamplerParams::new("long"));
        let held = Instrument::Sampler(SamplerParams::piano("long"));
        let slicer = Instrument::Slicer(SlicerParams {
            source: "long".into(),
            slices: vec![0],
            tune: 0.0,
        });
        p.patterns = vec![Pattern::new("P", 64)];
        for (i, inst) in [synth, one_shot, held, slicer].into_iter().enumerate() {
            let ch = p.add_channel("c", inst, 1 + i % 2);
            let id = p.channels[ch].id;
            p.patterns[0]
                .notes
                .insert(id, vec![Note::new(0.0, 32.0, 60, 1.0)]);
        }
        // Echoes and a reverb on both tracks, and a send between them.
        for t in [1, 2] {
            p.mixer[t].fx = vec![Effect::new(FxKind::Delay), Effect::new(FxKind::Reverb)];
            for e in &mut p.mixer[t].fx {
                e.p[if e.kind == FxKind::Delay { 2 } else { 3 }] = 1.0;
            }
        }
        p.mixer[1].sends.push((2, 1.0));
        p.playlist = vec![Clip::pattern(0, 0, 0, 4)];
        p.playlist.push(Clip {
            audio: Some(AudioClip {
                source: "long".into(),
                gain: 1.0,
                track: 3,
                ..Default::default()
            }),
            ..Clip::pattern(0, 1, 0, 4)
        });
        let samples = vec![long.clone(); 4];
        let clip_samples = vec![None, Some(long.clone())];
        let snap = Snapshot {
            project: p,
            samples,
            clip_samples,
        };
        let mut e = Engine::new(48_000.0, Arc::new(snap), None);
        for t in [1, 2] {
            for (slot, kind) in [FxKind::Delay, FxKind::Reverb].into_iter().enumerate() {
                e.handle(Cmd::Fx(t, slot, FxState::new(kind, 48_000.0)));
            }
        }
        e.play(true, 0, 0.0);
        e.handle(Cmd::Audition(Some(long.clone())));
        let mut out = vec![0.0f32; 24_000 * 2];
        e.render(&mut out);
        assert!(out.iter().any(|s| s.abs() > 0.1), "everything sounds first");
        e.handle(Cmd::Stop);
        let mut out = vec![0.0f32; 24_000 * 2];
        e.render(&mut out);
        let tail = out[12_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(tail < 1e-3, "still sounding {tail} 125 ms after Stop");
    }

    #[test]
    fn resuming_inside_a_note_does_not_fade_it_in_again() {
        let mut p = Project::empty();
        let pad = Instrument::Synth(crate::project::SynthParams::preset("Pad"));
        let ch = p.add_channel("Pad", pad, 0);
        p.patterns = vec![Pattern::new("P", 64)];
        let id = p.channels[ch].id;
        p.patterns[0]
            .notes
            .insert(id, vec![Note::new(0.0, 64.0, 60, 1.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 0, 4)];
        let peak_after = |from: f64, lead: usize| {
            let mut e = engine(p.clone());
            e.play(true, 0, from);
            let mut out = vec![0.0f32; lead * 2];
            e.render(&mut out); // run up to the point we want to hear
            let mut out = vec![0.0f32; 4096];
            e.render(&mut out);
            out.iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        // Four seconds in (the pad's 0.6 s fade-in is long over): played straight through, and
        // resumed there from a standing start.
        let (straight, resumed) = (peak_after(0.0, 192_000), peak_after(32.0, 0));
        assert!(straight > 0.05, "the pad sounds: {straight}");
        assert!(
            resumed > straight * 0.8,
            "resumed {resumed} vs straight {straight}"
        );
    }

    #[test]
    fn a_held_note_sounds_when_the_song_starts_inside_it() {
        let mut p = Project::empty();
        let keys = Instrument::Synth(crate::project::SynthParams::preset("Keys"));
        let ch = p.add_channel("Keys", keys, 0);
        p.patterns = vec![Pattern::new("P", 64)];
        let id = p.channels[ch].id;
        p.patterns[0]
            .notes
            .insert(id, vec![Note::new(0.0, 64.0, 60, 1.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 0, 4)];
        let mut e = engine(p);
        e.play(true, 0, 24.0);
        let mut out = vec![0.0f32; 2048];
        e.render(&mut out);
        assert!(
            out.iter().any(|s| s.abs() > 0.05),
            "silent until the next note"
        );
    }

    #[test]
    fn nan_never_reaches_the_output() {
        // A NaN anywhere in the mix (here a corrupt channel volume) comes out as silence.
        let mut p = impulse_project();
        p.channels[0].vol = f32::NAN;
        let id = p.channels[0].id;
        let mut e = engine(p);
        e.handle(Cmd::Preview(id, 60, 1.0));
        let mut out = vec![0.0f32; 2048];
        e.render(&mut out);
        assert!(out.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn slicer_keys_play_their_slice() {
        // Impulses at frames 100 (in slice 1) and 300 (30 frames into slice 2, past its anti-click fade).
        let mut data = vec![0.0; 1000];
        data[100] = 1.0;
        data[300] = 1.0;
        let sample = Arc::new(Sample {
            data,
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        let mut p = impulse_project();
        p.channels[0].inst = Instrument::Slicer(crate::project::SlicerParams {
            source: "x".into(),
            slices: vec![0, 270],
            tune: 0.0,
        });
        let id = p.channels[0].id;
        for (key, want) in [(60u8, 100usize), (61, 30)] {
            let mut q = p.clone();
            q.patterns[0]
                .notes
                .insert(id, vec![Note { key, ..note(0.0) }]);
            let mut e = engine_with(q, vec![sample.clone()]);
            e.play(false, 0, 0.0);
            assert_eq!(render(&mut e, 900), vec![want], "key {key}");
        }
    }

    #[test]
    fn multisample_plays_only_the_chosen_zone() {
        use crate::sounds::Zone;
        // Three recordings, each with its impulse at a different offset into its own zone.
        let mut data = vec![0.0; 600];
        data[50] = 10.0; // C3 soft
        data[200 + 70] = 10.0; // C4 soft
        data[400 + 20] = 10.0; // C4 loud
        let z = |key, loud: bool, start| Zone {
            key,
            vel: if loud { (81, 127) } else { (0, 80) },
            start,
            end: start + 200,
            ..Default::default()
        };
        let sample = Arc::new(Sample {
            data,
            rate: 48_000.0,
            zones: vec![z(48, false, 0), z(60, false, 200), z(60, true, 400)],
            right: vec![],
        });
        let p = impulse_project();
        let id = p.channels[0].id;
        // D3 soft is nearest C3, pitched up 2 st (x1.1225): its impulse arrives at frame 44, not 50.
        for (key, vel, want) in [
            (48u8, 0.6, 50usize),
            (60, 0.6, 70),
            (60, 1.0, 20),
            (50, 0.6, 44),
        ] {
            let mut q = p.clone();
            q.patterns[0].notes.insert(
                id,
                vec![Note {
                    key,
                    vel,
                    ..note(0.0)
                }],
            );
            let mut e = engine_with(q, vec![sample.clone()]);
            e.play(false, 0, 0.0);
            let got = render(&mut e, 900);
            assert_eq!(got.first(), Some(&want), "key {key} vel {vel}: {got:?}");
        }
    }

    #[test]
    fn plugin_notes_start_on_their_step_and_stop() {
        let mut p = impulse_project();
        // Apple's General MIDI synth, on every Mac.
        let dls = crate::project::PluginParams {
            name: "DLS".into(),
            kind: crate::au::INSTRUMENT,
            sub: u32::from_be_bytes(*b"dls "),
            maker: u32::from_be_bytes(*b"appl"),
            params: vec![],
            state: None,
        };
        p.channels[0].inst = Instrument::Plugin(dls);
        p.patterns[0].notes.insert(
            p.channels[0].id,
            vec![Note {
                start: 2.0,
                len: 2.0,
                ..note(0.0)
            }],
        );
        let mut e = engine(p);
        assert_eq!(e.plugins.len(), 1, "engine opened the plugin");
        e.play(false, 0, 0.0);
        let mut out = vec![0.0; 6000 * 16 * 2]; // one 16-step pattern at 120 BPM / 48 kHz
        e.render(&mut out);
        let energy = |a: usize, b: usize| out[a * 2..b * 2].iter().map(|x| x * x).sum::<f32>();
        assert!(energy(0, 12_000) < 1e-9, "silent before step 2");
        let first = (12_000..24_000)
            .find(|&f| out[f * 2].abs() > 1e-4)
            .expect("note sounds");
        assert!(first < 12_000 + 64, "starts on its step (frame {first})");
        assert!(energy(12_000, 24_000) > 0.01);
        // Released at step 4; a GM piano rings a while, so compare the end of the pattern to the attack.
        assert!(
            energy(90_000, 96_000) < energy(12_000, 18_000) * 0.05,
            "note-off reached the plugin"
        );
    }

    #[test]
    fn plugin_effects_process_or_bypass() {
        let hold = Arc::new(Sample {
            data: vec![0.25; 48_000],
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        let level = |maker: &[u8; 4]| {
            let mut p = impulse_project();
            p.channels[0].track = 1;
            p.mixer[1].vol = 1.0;
            p.patterns[0]
                .notes
                .insert(p.channels[0].id, vec![note(0.0)]);
            // Apple's peak limiter (or, with a bogus maker code, a plugin that isn't installed).
            let lim = crate::project::PluginParams {
                name: "Limiter".into(),
                kind: crate::au::EFFECT,
                sub: u32::from_be_bytes(*b"lmtr"),
                maker: u32::from_be_bytes(*maker),
                params: vec![],
                state: None,
            };
            p.mixer[1].fx.push(crate::project::Effect::plugin(lim));
            let mut e = engine_with(p, vec![hold.clone()]);
            let bypass = matches!(e.fx[1][0].as_deref(), Some(FxState::Bypass));
            e.play(false, 0, 0.0);
            let mut out = vec![0.0; 4000 * 2];
            e.render(&mut out);
            (out[3000 * 2], bypass)
        };
        let (wet, bypass) = level(b"appl");
        assert!(
            !bypass && wet > 0.1 && wet < 0.4,
            "limiter passes the held level through: {wet}"
        );
        let (dry, bypass) = level(b"nope");
        assert!(
            bypass && (dry - 0.25).abs() < 0.05,
            "missing plugin bypasses: {dry}"
        );
    }

    #[test]
    fn automation_drives_plugin_parameters_and_lets_go() {
        let code = |s: &[u8; 4]| u32::from_be_bytes(*s);
        let lim = crate::au::Plugin {
            kind: crate::au::EFFECT,
            sub: code(b"lmtr"),
            maker: code(b"appl"),
        };
        let dls = crate::au::Plugin {
            kind: crate::au::INSTRUMENT,
            sub: code(b"dls "),
            maker: code(b"appl"),
        };
        let (fxp, chp) = (
            crate::au::params_of(lim)[0].clone(),
            crate::au::params_of(dls)[0].clone(),
        );
        let mut p = impulse_project();
        p.mixer[1].fx.push(crate::project::Effect::plugin(
            crate::project::PluginParams::new("Limiter", lim),
        ));
        let ch = p.add_channel(
            "GM",
            Instrument::Plugin(crate::project::PluginParams::new("DLS", dls)),
            0,
        );
        let id = p.channels[ch].id;
        let fx_t = AutoTarget::PluginFx {
            track: 1,
            slot: 0,
            sub: lim.sub,
            param: fxp.id,
            min: fxp.min,
            max: fxp.max,
        };
        let ch_t = AutoTarget::Plugin {
            ch: id,
            sub: dls.sub,
            param: chp.id,
            min: chp.min,
            max: chp.max,
        };
        let clip = |t: AutoTarget, row| Clip {
            auto: Some(Automation {
                target: t,
                points: vec![(0.0, 0.25), (BAR, 0.25)],
                curves: vec![],
            }),
            ..Clip::pattern(0, row, 0, 1)
        };
        p.playlist = vec![Clip::pattern(0, 0, 0, 1), clip(fx_t, 1), clip(ch_t, 2)];
        // The same clips aimed at a plugin that isn't in those places do nothing.
        let mut other = p.clone();
        for c in &mut other.playlist {
            if let Some(Automation {
                target: AutoTarget::Plugin { sub, .. } | AutoTarget::PluginFx { sub, .. },
                ..
            }) = &mut c.auto
            {
                *sub = code(b"xxxx");
            }
        }
        let mut e = engine(p);
        let fx_val = |e: &Engine| match e.fx[1][0].as_deref() {
            Some(FxState::Plugin(f)) => f.au.get_param(fxp.id),
            _ => panic!("limiter didn't open"),
        };
        let ch_val = |e: &Engine| {
            e.plugins
                .iter()
                .find(|x| x.0 == id)
                .unwrap()
                .1
                .get_param(chp.id)
        };
        let (fx_base, ch_base) = (fx_val(&e), ch_val(&e));
        e.play(true, 0, 0.0);
        render(&mut e, 64);
        assert!(
            (fx_val(&e) - fx_t.denorm(0.25)).abs() < 1e-3,
            "effect param follows the clip: {}",
            fx_val(&e)
        );
        assert!(
            (ch_val(&e) - ch_t.denorm(0.25)).abs() < 1e-3,
            "instrument param follows the clip: {}",
            ch_val(&e)
        );
        // Moving the slider mid-clip: automation keeps control, and the slider value is what comes back.
        let moved = fx_t.denorm(0.75);
        e.handle(Cmd::FxParam(1, 0, fxp.id, moved));
        render(&mut e, 64);
        assert!(
            (fx_val(&e) - fx_t.denorm(0.25)).abs() < 1e-3,
            "automation re-applied after the slider move"
        );
        e.handle(Cmd::Stop);
        render(&mut e, 64);
        assert!(
            (fx_val(&e) - moved).abs() < 1e-4 && (ch_val(&e) - ch_base).abs() < 1e-4,
            "stopping hands the params back"
        );
        let mut e = engine(other);
        e.play(true, 0, 0.0);
        render(&mut e, 64);
        assert!(
            (fx_val(&e) - fx_base).abs() < 1e-4 && (ch_val(&e) - ch_base).abs() < 1e-4,
            "clips for another plugin are ignored"
        );
    }

    #[test]
    fn monitor_ring_passes_audio_and_caps_latency() {
        let ring = Ring::new(8);
        ring.push(&[1.0, 2.0, 3.0]);
        let mut out = [9.0; 5];
        assert!(ring.pop(&mut out, 100));
        assert_eq!(
            out,
            [1.0, 2.0, 3.0, 0.0, 0.0],
            "in order, silence when empty"
        );
        ring.push(&[1.0; 20]); // only 8 fit
        ring.push(&[]);
        let mut out = [0.0; 3];
        assert!(ring.pop(&mut out, 2)); // more than 2 waiting: skip to the newest 2
        assert_eq!(out, [1.0, 1.0, 0.0]);
    }

    #[test]
    fn input_lands_where_it_was_heard() {
        let sh = Shared::new();
        assert!(sh.heard_at(5) < 0.0, "nothing heard yet");
        // The buffer starting at step 32 reaches the speakers at t = 1 s; 8 steps per second (120 BPM).
        sh.mark_heard(32.0, 1_000_000_000, 8.0, true);
        assert!(
            (sh.heard_at(1_250_000_000) - 34.0).abs() < 1e-9,
            "captured 0.25 s later = 2 steps later"
        );
        assert!((sh.heard_at(1_000_000_000) - 32.0).abs() < 1e-9);
        sh.mark_heard(32.0, 1_000_000_000, 8.0, false);
        assert!(
            sh.heard_at(1_250_000_000) < 0.0,
            "not rolling during count-in"
        );
    }

    #[test]
    fn routing_and_sends_reach_later_inserts() {
        let mut p = impulse_project();
        p.channels[0].track = 1;
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(0.0)]);
        p.mixer[1].vol = 1.0;
        p.mixer[2].vol = 0.0; // the bus insert 1 feeds is silent…
        p.mixer[1].route = 2;
        assert!(
            hits(p.clone(), false, 100).is_empty(),
            "routed into a muted bus"
        );
        p.mixer[1].sends = vec![(3, 1.0)]; // …but a send to insert 3 gets through
        p.mixer[3].vol = 1.0;
        assert_eq!(hits(p, false, 100), vec![0]);
    }

    #[test]
    fn loop_region_starts_and_wraps_inside_it() {
        let mut p = impulse_project();
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(0.0)]);
        p.playlist = vec![Clip::pattern(0, 0, 0, 4)]; // a hit at the top of bars 0..4
        let mut e = engine(p);
        e.handle(Cmd::LoopRange(Some((2.0 * BAR, 3.0 * BAR))));
        e.play(true, 0, 0.0);
        // Starts at bar 2 and loops that one bar: hits at 0 and 96000 only.
        assert_eq!(render(&mut e, 2 * 96_000 + 10), vec![0, 96_000, 192_000]);
    }

    #[test]
    fn audio_clips_restart_cleanly_when_the_loop_wraps() {
        use crate::project::AudioClip;
        let ramp = Arc::new(Sample {
            data: (0..480_000).map(|i| i as f32 / 480_000.0).collect(),
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        // Bar 1 loops. The clip starts `start` bars in and runs past the loop's end.
        for start in [0.5, 1.0, 1.5] {
            let mut p = Project::empty();
            p.bpm = 120.0;
            p.playlist = vec![Clip {
                audio: Some(AudioClip {
                    source: "ramp".into(),
                    gain: 1.0,
                    track: 0,
                    ..Default::default()
                }),
                ..Clip::pattern(0, 0, start, 3)
            }];
            let snap = Snapshot {
                project: p,
                samples: vec![],
                clip_samples: vec![Some(ramp.clone())],
            };
            let mut e = Engine::new(48_000.0, Arc::new(snap), None);
            e.handle(Cmd::LoopRange(Some((BAR, 2.0 * BAR))));
            e.play(true, 0, BAR);
            let mut out = vec![0.0f32; 192_000 * 2]; // twice round: a bar is 96 000 frames
            e.render(&mut out);
            let (first, second) = out.split_at(96_000 * 2);
            assert!(first.iter().any(|x| *x > 0.05), "clip at {start} plays");
            for f in [100, 30_000, 60_000, 95_000] {
                let (a, b) = (first[f * 2], second[f * 2]);
                assert!(
                    (a - b).abs() < 1e-3,
                    "clip at {start}, frame {f}: {a} then {b}"
                );
            }
        }
    }

    #[test]
    fn split_clip_offset_starts_mid_pattern() {
        let mut p = impulse_project();
        p.patterns[0].len = 32;
        p.patterns[0]
            .notes
            .insert(p.channels[0].id, vec![note(16.0)]); // only in the pattern's 2nd bar
        p.playlist = vec![Clip {
            offset: 1.0,
            ..Clip::pattern(0, 0, 0, 1)
        }];
        assert_eq!(hits(p, true, 96_000), vec![0]);
    }

    #[test]
    fn slide_note_cuts_the_previous_note() {
        let hold = Arc::new(Sample {
            data: vec![1.0; 48_000],
            rate: 48_000.0,
            zones: vec![],
            right: vec![],
        });
        let level = |slide: bool| {
            let mut p = impulse_project();
            p.channels[0].vol = 0.4;
            if let Instrument::Sampler(s) = &mut p.channels[0].inst {
                s.one_shot = false;
                s.release = 0.005;
            }
            p.patterns[0].notes.insert(
                p.channels[0].id,
                vec![
                    Note {
                        len: 8.0,
                        ..note(0.0)
                    },
                    Note {
                        len: 8.0,
                        slide,
                        ..note(1.0)
                    },
                ],
            );
            let mut e = engine_with(p, vec![hold.clone()]);
            e.play(false, 0, 0.0);
            let mut out = vec![0.0; 9000 * 2];
            e.render(&mut out);
            out[8999 * 2]
        };
        assert!(
            (level(false) - 0.8).abs() < 0.05,
            "two voices overlap: {}",
            level(false)
        );
        assert!(
            (level(true) - 0.4).abs() < 0.05,
            "slide leaves one voice: {}",
            level(true)
        );
    }

    #[test]
    fn mp3_export_writes_a_valid_stream() {
        let p = impulse_project();
        let samples = vec![impulse(); p.channels.len()];
        let snap = Arc::new(Snapshot {
            project: p,
            samples,
            clip_samples: vec![],
        });
        let path = std::env::temp_dir().join(format!("beat-rack-test-{}.mp3", std::process::id()));
        let secs = crate::render::export_mp3(&path, snap, false, 0, Default::default()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        _ = std::fs::remove_file(&path);
        // One bar at 120 BPM plus the 2.5 s tail at 320 kbps ≈ 180 KB; frames start with an 11-bit sync word.
        assert!((secs - 4.5).abs() < 0.01, "{secs}");
        assert!(bytes.len() > 100_000, "{} bytes", bytes.len());
        assert!(
            bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0,
            "no MPEG frame sync"
        );
        assert_eq!(
            (bytes[2] >> 4, (bytes[2] >> 2) & 0b11),
            (0b1110, 0b00),
            "expected 320 kbps at 44.1 kHz"
        );
    }

    #[test]
    fn project_json_round_trips() {
        let mut p = Project::demo();
        p.time_sig = (7, 8);
        let back: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p, back);
    }
}
