use crate::engine::{Cmd, Engine, Garbage, Shared, Snapshot};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};

const BLOCK: usize = 4096;

/// Starts the output stream. Returns the stream (keep it alive) and the device sample rate.
pub fn start(snap: Arc<Snapshot>, cmds: Receiver<Cmd>, garbage: SyncSender<Garbage>, shared: Arc<Shared>) -> Result<(cpal::Stream, f32), String> {
    let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    // shortcut: f32 output only (the CoreAudio default); add a sample-format match if a device needs it.
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("unsupported sample format {:?}", supported.sample_format()));
    }
    let config: cpal::StreamConfig = supported.into();
    let out_ch = config.channels as usize;
    let sr = config.sample_rate as f32;
    let mut engine = Engine::new(sr, snap, Some(shared));
    let mut scratch = vec![0.0f32; BLOCK * 2];

    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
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
            },
            |e| eprintln!("audio error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, sr))
}

pub struct MidiNote {
    pub key: u8,
    pub vel: f32,
    pub on: bool,
}

/// Connects every MIDI input. Notes go straight to the audio thread (for low latency) and to the UI (for recording).
pub fn start_midi(
    audio: SyncSender<Cmd>,
    ui: Sender<MidiNote>,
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
                    _ => return,
                };
                let id = channel.load(Ordering::Relaxed);
                let v = vel as f32 / 127.0;
                _ = audio.try_send(if on { Cmd::NoteOn(id, key, v) } else { Cmd::NoteOff(id, key) });
                _ = ui.send(MidiNote { key, vel: v, on });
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
