use crate::engine::{Cmd, Engine, Garbage, MidiOut, Shared, Snapshot};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const BLOCK: usize = 4096;

fn device_name(d: &cpal::Device) -> String {
    d.description()
        .map_or_else(|_| "Unknown device".into(), |x| x.name().to_string())
}

pub fn output_device_names() -> Vec<String> {
    cpal::default_host()
        .output_devices()
        .map(|ds| ds.map(|d| device_name(&d)).collect())
        .unwrap_or_default()
}

/// Which output to open and with what buffer; None means the system default.
#[derive(Clone, Default)]
pub struct AudioPrefs {
    pub device: Option<String>,
    pub buffer: Option<u32>,
    pub midi_out: Option<String>,
}

pub fn midi_output_names() -> Vec<String> {
    let Ok(out) = midir::MidiOutput::new("Beat Rack") else {
        return vec![];
    };
    out.ports()
        .iter()
        .filter_map(|p| out.port_name(p).ok())
        .collect()
}

/// Opens MIDI output `name` on its own thread, which sends each message at its time. The thread
/// ends, silencing the device, once the sender is dropped.
fn start_midi_out(name: &str) -> Option<SyncSender<MidiOut>> {
    let out = midir::MidiOutput::new("Beat Rack").ok()?;
    let port = out
        .ports()
        .into_iter()
        .find(|p| out.port_name(p).is_ok_and(|n| n == name))?;
    let mut conn = out.connect(&port, "Beat Rack Out").ok()?;
    let (tx, rx) = std::sync::mpsc::sync_channel::<MidiOut>(4096);
    std::thread::spawn(move || {
        // Messages arrive nearly in order; inserting by time puts the stragglers right.
        let mut waiting: Vec<MidiOut> = vec![];
        loop {
            let wait = waiting
                .first()
                .map_or(std::time::Duration::from_millis(100), |m| {
                    m.at.saturating_duration_since(Instant::now())
                });
            match rx.recv_timeout(wait) {
                Ok(m) => {
                    let k = waiting.partition_point(|w| w.at <= m.at);
                    waiting.insert(k, m);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let due = waiting.partition_point(|w| w.at <= Instant::now());
            for m in waiting.drain(..due) {
                _ = conn.send(&m.bytes[..m.len as usize]);
            }
        }
        for ch in 0..16 {
            _ = conn.send(&[0xB0 | ch, 123, 0]); // all notes off
        }
    });
    Some(tx)
}

/// Starts the output stream. Returns the stream (keep it alive), the sample rate and the device name.
pub fn start(
    snap: Arc<Snapshot>,
    cmds: Receiver<Cmd>,
    garbage: SyncSender<Garbage>,
    shared: Arc<Shared>,
    prefs: &AudioPrefs,
) -> Result<(cpal::Stream, f32, String), String> {
    let host = cpal::default_host();
    let chosen = prefs.device.as_ref().and_then(|want| {
        host.output_devices()
            .ok()?
            .find(|d| device_name(d) == *want)
    });
    let device = chosen
        .or_else(|| host.default_output_device())
        .ok_or("no audio output device")?;
    let name = device_name(&device);
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    // shortcut: f32 output only (the CoreAudio default); add a sample-format match if a device needs it.
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!(
            "unsupported sample format {:?}",
            supported.sample_format()
        ));
    }
    let mut config: cpal::StreamConfig = supported.into();
    if let Some(n) = prefs.buffer {
        config.buffer_size = cpal::BufferSize::Fixed(n);
    }
    let out_ch = config.channels as usize;
    let sr = config.sample_rate as f32;
    let lost = shared.clone();
    let load = shared.clone();
    let mut engine = Engine::new(sr, snap, Some(shared));
    if let Some(tx) = prefs.midi_out.as_deref().and_then(start_midi_out) {
        engine.set_midi_out(tx);
    }
    let mut scratch = vec![0.0f32; BLOCK * 2];
    let mut monitor = vec![0.0f32; BLOCK];

    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let t0 = Instant::now();
                let ts = info.timestamp();
                engine.set_midi_time(t0 + ts.playback.duration_since(ts.callback));
                while let Ok(cmd) = cmds.try_recv() {
                    if let Some(g) = engine.handle(cmd) {
                        _ = garbage.try_send(g);
                    }
                }
                while let Some(s) = engine.to_free.pop() {
                    _ = garbage.try_send(Garbage::Sample(s));
                }
                let (pos, rolling) = engine.position();
                let late = (engine.latency() as f64 / sr as f64 * 1e9) as u64;
                load.mark_heard(
                    pos,
                    info.timestamp().playback.as_nanos() as u64 + late,
                    sr as f64 / engine.samples_per_step(),
                    rolling,
                );
                let monitoring = load.monitor_on.load(Ordering::Relaxed);
                for block in data.chunks_mut(BLOCK * out_ch) {
                    let frames = block.len() / out_ch;
                    let st = &mut scratch[..frames * 2];
                    engine.render(st);
                    if monitoring {
                        let mon = &mut monitor[..frames];
                        // Keep at most ~20 ms queued so the monitored signal stays tight.
                        if load.monitor.pop(mon, (sr * 0.02) as usize + frames) {
                            load.monitor_underruns.fetch_add(1, Ordering::Relaxed);
                        }
                        for (s, m) in st.chunks_mut(2).zip(mon.iter()) {
                            s[0] = (s[0] + m).clamp(-1.0, 1.0);
                            s[1] = (s[1] + m).clamp(-1.0, 1.0);
                        }
                    }
                    for (o, s) in block.chunks_mut(out_ch).zip(st.chunks(2)) {
                        if out_ch == 1 {
                            o[0] = (s[0] + s[1]) * 0.5;
                        } else {
                            o[0] = s[0];
                            o[1] = s[1];
                            o[2..].fill(0.0);
                        }
                    }
                }
                // Share of the buffer's real-time budget this callback used.
                let budget = (data.len() / out_ch) as f32 / sr;
                load.report_load(t0.elapsed().as_secs_f32() / budget);
            },
            move |e| {
                if e.kind() == cpal::ErrorKind::Xrun {
                    lost.xruns.fetch_add(1, Ordering::Relaxed);
                }
                if device_lost(e.kind()) {
                    lost.output_lost.store(true, Ordering::Release);
                }
                crate::logfile::line(format!("audio error: {e}"));
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, sr, name))
}

pub fn input_device_names() -> Vec<String> {
    cpal::default_host()
        .input_devices()
        .map(|ds| ds.map(|d| device_name(&d)).collect())
        .unwrap_or_default()
}

pub const IN_CHUNK: usize = 1024;

/// Up to IN_CHUNK input frames, tagged with the song position (steps) the listener was
/// hearing when the first of them was captured; negative while the song isn't rolling.
pub struct InChunk {
    pub frames: usize,
    /// Left, or the whole input mixed to mono when not recording in stereo.
    pub data: [f32; IN_CHUNK],
    pub right: [f32; IN_CHUNK],
    pub pos: f64,
}

/// Opens an audio input (None = system default). Returns the stream (keep it alive; drop it to
/// release the mic), the chunks it captures, its sample rate and device name.
/// `monitor` mirrors the input into the output (only when `out_rate` matches the input's rate).
pub fn start_input(
    device: Option<&str>,
    stereo: bool,
    shared: Arc<Shared>,
    out_rate: f32,
) -> Result<(cpal::Stream, Receiver<InChunk>, f32, String), String> {
    let host = cpal::default_host();
    let chosen =
        device.and_then(|want| host.input_devices().ok()?.find(|d| device_name(d) == want));
    let device = chosen
        .or_else(|| host.default_input_device())
        .ok_or("no audio input device")?;
    let name = device_name(&device);
    let supported = device.default_input_config().map_err(|e| e.to_string())?;
    // shortcut: f32 input only (the CoreAudio default), like the output.
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!(
            "unsupported input format {:?}",
            supported.sample_format()
        ));
    }
    let config: cpal::StreamConfig = supported.into();
    let ch = config.channels.max(1) as usize;
    let sr = config.sample_rate as f32;
    let lost = shared.clone();
    let same_rate = sr == out_rate;
    // A bounded std channel preallocates its slots, so try_send never allocates on the audio thread.
    // 512 chunks ≈ 10 s of slack if the UI stalls.
    let (tx, rx) = std::sync::mpsc::sync_channel(512);
    let stream = device
        .build_input_stream(
            config,
            move |data: &[f32], info: &cpal::InputCallbackInfo| {
                // Latency compensation: place the audio where the performer heard the song when it
                // was captured (cpal's capture and playback instants share one clock).
                let captured = info.timestamp().capture.as_nanos() as u64;
                let per_frame = 1e9 / sr as f64;
                for (b, block) in data.chunks(IN_CHUNK * ch).enumerate() {
                    let at =
                        captured.saturating_add(((b * IN_CHUNK) as f64 * per_frame).round() as u64);
                    let mut c = InChunk {
                        frames: block.len() / ch,
                        data: [0.0; IN_CHUNK],
                        right: [0.0; IN_CHUNK],
                        pos: shared.heard_at(at),
                    };
                    for (i, f) in block.chunks_exact(ch).enumerate() {
                        // Stereo takes inputs 1 and 2; mono averages every channel, so a mic on any input of an interface is heard.
                        let mono = f.iter().sum::<f32>() / ch as f32;
                        (c.data[i], c.right[i]) = if stereo && ch >= 2 {
                            (f[0], f[1])
                        } else {
                            (mono, mono)
                        };
                    }
                    if same_rate && shared.monitor_on.load(Ordering::Relaxed) {
                        // shortcut: monitoring is a mono sum even for stereo input; widen the ring if players need to hear the image.
                        let mut mono = [0.0; IN_CHUNK];
                        for (m, (l, r)) in mono.iter_mut().zip(c.data.iter().zip(&c.right)) {
                            *m = (l + r) * 0.5;
                        }
                        shared.monitor.push(&mono[..c.frames]);
                    }
                    if tx.try_send(c).is_err() {
                        shared.dropped_input.fetch_add(1, Ordering::Relaxed);
                    }
                }
            },
            move |e| {
                if e.kind() == cpal::ErrorKind::Xrun {
                    lost.xruns.fetch_add(1, Ordering::Relaxed);
                }
                if device_lost(e.kind()) {
                    lost.input_lost.store(true, Ordering::Release);
                }
                crate::logfile::line(format!("audio input error: {e}"));
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rx, sr, name))
}

pub enum MidiMsg {
    Note {
        key: u8,
        vel: f32,
        on: bool,
    },
    /// Control change: a knob, fader or pedal.
    Cc {
        cc: u8,
        value: u8,
    },
    /// The pitch wheel, -1 to 1, and the channel it bent.
    Bend {
        ch: u32,
        x: f32,
    },
}

/// Connects every MIDI input. Notes and the pitch wheel go straight to the audio thread (for low
/// latency) and to the UI (for recording); control changes go to the UI (for MIDI learn). `audio`
/// can be re-pointed when the audio engine restarts.
pub fn start_midi(
    audio: Arc<Mutex<SyncSender<Cmd>>>,
    ui: Sender<MidiMsg>,
    channel: Arc<AtomicU32>,
    repaint: impl Fn() + Send + Clone + 'static,
) -> (Vec<midir::MidiInputConnection<()>>, Vec<String>) {
    let mut conns = vec![];
    let mut names = vec![];
    let Ok(probe) = midir::MidiInput::new("Beat Rack") else {
        return (conns, names);
    };
    for port in probe.ports() {
        let Ok(input) = midir::MidiInput::new("Beat Rack") else {
            continue;
        };
        let name = input
            .port_name(&port)
            .unwrap_or_else(|_| "MIDI input".into());
        let (audio, ui, channel, repaint) =
            (audio.clone(), ui.clone(), channel.clone(), repaint.clone());
        let conn = input.connect(
            &port,
            "Beat Rack In",
            move |_, msg, _| {
                let &[status, key, vel] = msg else { return };
                // The pitch wheel and sustain pedal act on the selected channel straight away.
                let id = channel.load(Ordering::Relaxed);
                let wheel =
                    ((((vel as i32) << 7 | key as i32) - 8192) as f32 / 8192.0).clamp(-1.0, 1.0);
                let direct = match status & 0xF0 {
                    0xE0 => Some(Cmd::Bend(id, wheel)),
                    0xB0 if key == 64 => Some(Cmd::Sustain(id, vel >= 64)),
                    _ => None,
                };
                if let (Some(cmd), Ok(a)) = (direct, audio.lock()) {
                    _ = a.try_send(cmd);
                }
                let on = match status & 0xF0 {
                    0x90 if vel > 0 => true,
                    0x80 | 0x90 => false,
                    0xB0 => {
                        _ = ui.send(MidiMsg::Cc {
                            cc: key,
                            value: vel,
                        });
                        repaint();
                        return;
                    }
                    0xE0 => {
                        _ = ui.send(MidiMsg::Bend { ch: id, x: wheel });
                        repaint();
                        return;
                    }
                    _ => return,
                };
                let v = vel as f32 / 127.0;
                if let Ok(a) = audio.lock() {
                    _ = a.try_send(if on {
                        Cmd::NoteOn(id, key, v)
                    } else {
                        Cmd::NoteOff(id, key)
                    });
                }
                _ = ui.send(MidiMsg::Note { key, vel: v, on });
                repaint();
            },
            (),
        );
        if let Ok(c) = conn {
            conns.push(c);
            names.push(name);
        }
    }
    (conns, names)
}

fn device_lost(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::DeviceNotAvailable
            | cpal::ErrorKind::DeviceChanged
            | cpal::ErrorKind::StreamInvalidated
    )
}

#[test]
fn device_loss_requires_reopening() {
    assert!(device_lost(cpal::ErrorKind::DeviceNotAvailable));
    assert!(device_lost(cpal::ErrorKind::StreamInvalidated));
    assert!(!device_lost(cpal::ErrorKind::RealtimeDenied));
}
