use crate::engine::{Cmd, Engine, Garbage, Shared, Snapshot};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const BLOCK: usize = 4096;

fn device_name(d: &cpal::Device) -> String {
    d.description().map_or_else(|_| "Unknown device".into(), |x| x.name().to_string())
}

pub fn output_device_names() -> Vec<String> {
    cpal::default_host().output_devices().map(|ds| ds.map(|d| device_name(&d)).collect()).unwrap_or_default()
}

/// Which output to open and with what buffer; None means the system default.
#[derive(Clone, Default)]
pub struct AudioPrefs {
    pub device: Option<String>,
    pub buffer: Option<u32>,
}

/// Starts the output stream. Returns the stream (keep it alive), the sample rate and the device name.
pub fn start(snap: Arc<Snapshot>, cmds: Receiver<Cmd>, garbage: SyncSender<Garbage>, shared: Arc<Shared>, prefs: &AudioPrefs) -> Result<(cpal::Stream, f32, String), String> {
    let host = cpal::default_host();
    let chosen = prefs.device.as_ref().and_then(|want| host.output_devices().ok()?.find(|d| device_name(d) == *want));
    let device = chosen.or_else(|| host.default_output_device()).ok_or("no audio output device")?;
    let name = device_name(&device);
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    // shortcut: f32 output only (the CoreAudio default); add a sample-format match if a device needs it.
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("unsupported sample format {:?}", supported.sample_format()));
    }
    let mut config: cpal::StreamConfig = supported.into();
    if let Some(n) = prefs.buffer {
        config.buffer_size = cpal::BufferSize::Fixed(n);
    }
    let out_ch = config.channels as usize;
    let sr = config.sample_rate as f32;
    let load = shared.clone();
    let mut engine = Engine::new(sr, snap, Some(shared));
    let mut scratch = vec![0.0f32; BLOCK * 2];

    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let t0 = Instant::now();
                while let Ok(cmd) = cmds.try_recv() {
                    if let Some(g) = engine.handle(cmd) {
                        _ = garbage.try_send(g);
                    }
                }
                while let Some(s) = engine.to_free.pop() {
                    _ = garbage.try_send(Garbage::Sample(s));
                }
                for block in data.chunks_mut(BLOCK * out_ch) {
                    let st = &mut scratch[..block.len() / out_ch * 2];
                    engine.render(st);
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
            |e| eprintln!("audio error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, sr, name))
}

pub fn input_device_names() -> Vec<String> {
    cpal::default_host().input_devices().map(|ds| ds.map(|d| device_name(&d)).collect()).unwrap_or_default()
}

pub const IN_CHUNK: usize = 1024;

/// Up to IN_CHUNK mono input frames, tagged with the song position (steps) when they arrived;
/// negative while the song isn't rolling (stopped or counting in).
pub struct InChunk {
    pub frames: usize,
    pub data: [f32; IN_CHUNK],
    pub pos: f64,
}

/// Opens an audio input (None = system default). Returns the stream (keep it alive; drop it to
/// release the mic), the chunks it captures, its sample rate and device name.
pub fn start_input(device: Option<&str>, shared: Arc<Shared>) -> Result<(cpal::Stream, Receiver<InChunk>, f32, String), String> {
    let host = cpal::default_host();
    let chosen = device.and_then(|want| host.input_devices().ok()?.find(|d| device_name(d) == want));
    let device = chosen.or_else(|| host.default_input_device()).ok_or("no audio input device")?;
    let name = device_name(&device);
    let supported = device.default_input_config().map_err(|e| e.to_string())?;
    // shortcut: f32 input only (the CoreAudio default), like the output.
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("unsupported input format {:?}", supported.sample_format()));
    }
    let config: cpal::StreamConfig = supported.into();
    let ch = config.channels.max(1) as usize;
    let sr = config.sample_rate as f32;
    // A bounded std channel preallocates its slots, so try_send never allocates on the audio thread.
    // 512 chunks ≈ 10 s of slack if the UI stalls.
    let (tx, rx) = std::sync::mpsc::sync_channel(512);
    let stream = device
        .build_input_stream(
            config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let rolling = shared.playing.load(Ordering::Relaxed) && !shared.counting_in.load(Ordering::Relaxed);
                let pos = if rolling { shared.pos() } else { -1.0 };
                for block in data.chunks(IN_CHUNK * ch) {
                    let mut c = InChunk { frames: block.len() / ch, data: [0.0; IN_CHUNK], pos };
                    // Average the channels so a mic on any input of an interface is heard.
                    for (o, f) in c.data.iter_mut().zip(block.chunks(ch)) {
                        *o = f.iter().sum::<f32>() / ch as f32;
                    }
                    _ = tx.try_send(c);
                }
            },
            |e| eprintln!("audio input error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rx, sr, name))
}

pub enum MidiMsg {
    Note { key: u8, vel: f32, on: bool },
    /// Control change: a knob, fader or pedal.
    Cc { cc: u8, value: u8 },
}

/// Connects every MIDI input. Notes go straight to the audio thread (for low latency) and to the UI
/// (for recording); control changes go to the UI (for MIDI learn). `audio` can be re-pointed when
/// the audio engine restarts.
pub fn start_midi(
    audio: Arc<Mutex<SyncSender<Cmd>>>,
    ui: Sender<MidiMsg>,
    channel: Arc<AtomicU32>,
    repaint: impl Fn() + Send + Clone + 'static,
) -> (Vec<midir::MidiInputConnection<()>>, Vec<String>) {
    let mut conns = vec![];
    let mut names = vec![];
    let Ok(probe) = midir::MidiInput::new("Beat Rack") else { return (conns, names) };
    for port in probe.ports() {
        let Ok(input) = midir::MidiInput::new("Beat Rack") else { continue };
        let name = input.port_name(&port).unwrap_or_else(|_| "MIDI input".into());
        let (audio, ui, channel, repaint) = (audio.clone(), ui.clone(), channel.clone(), repaint.clone());
        let conn = input.connect(
            &port,
            "beat-rack-in",
            move |_, msg, _| {
                let &[status, key, vel] = msg else { return };
                let on = match status & 0xF0 {
                    0x90 if vel > 0 => true,
                    0x80 | 0x90 => false,
                    0xB0 => {
                        _ = ui.send(MidiMsg::Cc { cc: key, value: vel });
                        repaint();
                        return;
                    }
                    _ => return,
                };
                let id = channel.load(Ordering::Relaxed);
                let v = vel as f32 / 127.0;
                if let Ok(a) = audio.lock() {
                    _ = a.try_send(if on { Cmd::NoteOn(id, key, v) } else { Cmd::NoteOff(id, key) });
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
