//! Standard MIDI files: importing tracks as notes and exporting a pattern.

use crate::project::{Note, Project};
use std::collections::HashMap;

/// The tracks of an imported MIDI file that have notes, as (track name, notes in steps).
pub type MidiTracks = Vec<(String, Vec<Note>)>;

/// Reads a MIDI file into (track name, notes in steps) per track that has notes, plus its first tempo.
pub fn parse_midi(bytes: &[u8]) -> Result<(MidiTracks, Option<f32>), String> {
    use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
    let smf = Smf::parse(bytes).map_err(|e| format!("not a readable MIDI file ({e})"))?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("timecode-based MIDI files aren't supported".into());
    };
    let ticks_per_step = ppq.as_int() as f64 / 4.0;
    let mut tempo = None;
    let mut out = vec![];
    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut name = format!("MIDI {}", ti + 1);
        let (mut tick, mut open, mut notes) = (0u64, HashMap::<u8, (u64, f32)>::new(), vec![]);
        for ev in track {
            tick += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) if !n.is_empty() => {
                    name = String::from_utf8_lossy(n).trim().to_string()
                }
                TrackEventKind::Meta(MetaMessage::Tempo(us)) if tempo.is_none() => {
                    tempo = Some(60_000_000.0 / us.as_int() as f32)
                }
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { key, vel },
                    ..
                } if vel.as_int() > 0 => {
                    open.insert(key.as_int(), (tick, vel.as_int() as f32 / 127.0));
                }
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. },
                    ..
                } => {
                    if let Some((on, vel)) = open.remove(&key.as_int()) {
                        let len = ((tick - on) as f64 / ticks_per_step).max(0.1);
                        notes.push(Note {
                            start: on as f64 / ticks_per_step,
                            len,
                            key: key.as_int(),
                            vel,
                            slide: false,
                            pan: 0.0,
                            fine: 0.0,
                        });
                    }
                }
                _ => {}
            }
        }
        if !notes.is_empty() {
            out.push((name, notes));
        }
    }
    Ok((out, tempo))
}

/// A type-1 MIDI file of one pattern: a tempo track, then one track per channel with notes.
pub fn midi_bytes(project: &Project, pattern: usize) -> Vec<u8> {
    use midly::num::{u4, u7, u15, u24, u28};
    use midly::{
        Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind,
    };
    const TPS: u32 = 24; // ticks per 16th step at 96 PPQ
    let pat = &project.patterns[pattern];
    let tempo = u24::new((60_000_000.0 / project.bpm) as u32);
    let mut tracks = vec![vec![
        TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::Tempo(tempo)),
        },
        TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::TimeSignature(
                project.time_sig.0 as u8,
                project.time_sig.1.trailing_zeros() as u8,
                24,
                8,
            )),
        },
        TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        },
    ]];
    for (id, notes) in &pat.notes {
        let Some(ch) = project.channel_index(*id) else {
            continue;
        };
        let mut evs: Vec<(u32, bool, u8, u8)> = vec![]; // tick, is note-on, key, velocity
        for n in notes {
            let on = (n.start * TPS as f64).round() as u32;
            let off = ((n.start + n.len) * TPS as f64)
                .round()
                .max(on as f64 + 1.0) as u32;
            evs.push((
                on,
                true,
                n.key.min(127),
                (n.vel * 127.0).round().clamp(1.0, 127.0) as u8,
            ));
            evs.push((off, false, n.key.min(127), 0));
        }
        evs.sort_by_key(|e| (e.0, e.1)); // note-offs before note-ons at the same tick
        let mut track = vec![TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::TrackName(
                project.channels[ch].name.as_bytes(),
            )),
        }];
        let mut last = 0;
        for (tick, on, key, vel) in evs {
            let message = if on {
                MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(vel),
                }
            } else {
                MidiMessage::NoteOff {
                    key: u7::new(key),
                    vel: u7::new(0),
                }
            };
            track.push(TrackEvent {
                delta: u28::new(tick - last),
                kind: TrackEventKind::Midi {
                    channel: u4::new(0),
                    message,
                },
            });
            last = tick;
        }
        track.push(TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
        });
        tracks.push(track);
    }
    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(u15::new(96))),
        tracks,
    };
    let mut out = vec![];
    smf.write_std(&mut out).expect("writing to memory");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_round_trips_a_pattern() {
        let p = Project::demo();
        let bytes = midi_bytes(&p, 3); // the arp pattern
        let (tracks, tempo) = parse_midi(&bytes).unwrap();
        assert_eq!(tempo.map(|t| t.round()), Some(p.bpm.round()));
        let (name, notes) = &tracks[0];
        let original = p.patterns[3].notes.values().next().unwrap();
        assert_eq!(name, "Pluck");
        assert_eq!(notes.len(), original.len());
        for (a, b) in notes.iter().zip(original) {
            assert_eq!((a.key, a.start), (b.key, b.start));
            assert!((a.len - b.len).abs() < 0.05);
        }
    }
}
