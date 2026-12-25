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
    if ppq.as_int() == 0 {
        return Err("Invalid MIDI time division".into());
    }
    let ticks_per_step = ppq.as_int() as f64 / 4.0;
    let note = |key: u8, (on, vel): (u64, f32), off: u64| {
        let len = ((off - on) as f64 / ticks_per_step).max(0.1);
        Note::new(on as f64 / ticks_per_step, len, key, vel)
    };
    let mut tempo = None;
    let mut out = vec![];
    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut name = format!("MIDI {}", ti + 1);
        let (mut tick, mut open, mut notes) =
            (0u64, HashMap::<(u8, u8), (u64, f32)>::new(), vec![]);
        for ev in track {
            tick += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) if !n.is_empty() => {
                    name = String::from_utf8_lossy(n).trim().to_string()
                }
                TrackEventKind::Meta(MetaMessage::Tempo(us))
                    if tempo.is_none() && us.as_int() > 0 =>
                {
                    tempo = Some(60_000_000.0 / us.as_int() as f32)
                }
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { key, vel },
                    channel,
                } if vel.as_int() > 0 => {
                    let id = (channel.as_int(), key.as_int());
                    // Struck again before it was let go: the first note ends here.
                    if let Some(from) = open.insert(id, (tick, vel.as_int() as f32 / 127.0)) {
                        notes.push(note(id.1, from, tick));
                    }
                }
                TrackEventKind::Midi {
                    message: MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. },
                    channel,
                } => {
                    if let Some(from) = open.remove(&(channel.as_int(), key.as_int())) {
                        notes.push(note(key.as_int(), from, tick));
                    }
                }
                _ => {}
            }
        }
        // Notes the file never ends last until the track does.
        let mut left: Vec<_> = open.into_iter().collect();
        left.sort_unstable_by_key(|&((ch, key), (on, _))| (on, ch, key));
        notes.extend(
            left.into_iter()
                .map(|((_, key), from)| note(key, from, tick)),
        );
        if !notes.is_empty() {
            out.push((name, notes));
        }
    }
    Ok((out, tempo))
}

/// MIDI ticks per 16th step (960 per quarter note).
const TPS: f64 = 240.0;

/// A type-1 MIDI file of one pattern: a tempo track, then one track per channel with notes.
pub fn pattern_midi(project: &Project, pattern: usize) -> Vec<u8> {
    let tracks = project.patterns[pattern]
        .notes
        .iter()
        .filter_map(|(id, notes)| Some((project.channel_index(*id)?, notes.clone())))
        .collect();
    write(
        project,
        tracks,
        &[(0.0, project.bpm)],
        &[(0.0, project.time_sig)],
    )
}

/// The song as a type-1 MIDI file: its tempo and time-signature changes, then one track per
/// channel with every note that channel plays in the arrangement.
pub fn song_midi(project: &Project) -> Vec<u8> {
    let mut tracks: Vec<(usize, Vec<Note>)> = vec![];
    for (ch, note) in crate::engine::song_notes(project, TPS) {
        match tracks.iter_mut().find(|t| t.0 == ch) {
            Some(t) => t.1.push(note),
            None => tracks.push((ch, vec![note])),
        }
    }
    tracks.sort_by_key(|t| t.0);
    let steps = project.song_len().ceil().max(1.0) as u32;
    // Playback takes each step at the tempo in its middle (`Project::secs_between`).
    let mut tempos: Vec<(f64, f32)> = vec![];
    for step in 0..steps {
        let bpm = project.bpm_at(step as f64 + 0.5);
        if tempos.last().is_none_or(|t| (t.1 - bpm).abs() > 0.01) {
            tempos.push((step as f64, bpm));
        }
    }
    let mut sigs: Vec<(f64, (u32, u32))> = vec![];
    for bar in 0..=project.bar_at(steps as f64) as u32 {
        let sig = project.sig_at(bar);
        if sigs.last().is_none_or(|s| s.1 != sig) {
            sigs.push((project.at(bar as f64), sig));
        }
    }
    write(project, tracks, &tempos, &sigs)
}

/// A type-1 MIDI file: tempo and time-signature changes (at song steps) in the first track,
/// then a track of notes for each channel.
fn write(
    project: &Project,
    tracks: Vec<(usize, Vec<Note>)>,
    tempos: &[(f64, f32)],
    sigs: &[(f64, (u32, u32))],
) -> Vec<u8> {
    use midly::num::{u4, u7, u15, u24};
    use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
    let tick = |step: f64| (step * TPS).round().max(0.0) as u32;
    let mut meta = vec![];
    for &(at, bpm) in tempos {
        // The file stores microseconds per quarter note in 24 bits.
        let us = (60_000_000.0 / bpm.max(1.0))
            .round()
            .clamp(1.0, 16_777_215.0) as u32;
        meta.push((
            tick(at),
            TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us))),
        ));
    }
    for &(at, (num, den)) in sigs {
        let sig = MetaMessage::TimeSignature(num as u8, den.trailing_zeros() as u8, 24, 8);
        meta.push((tick(at), TrackEventKind::Meta(sig)));
    }
    let mut out_tracks = vec![delta_times(meta)];
    for (ch, notes) in &tracks {
        let mut evs: Vec<(u32, bool, u8, u8)> = vec![]; // tick, is note-on, key, velocity
        for n in notes {
            let (on, key) = (tick(n.start), n.key.min(127));
            let off = tick(n.start + n.len).max(on + 1);
            evs.push((
                on,
                true,
                key,
                (n.vel * 127.0).round().clamp(1.0, 127.0) as u8,
            ));
            evs.push((off, false, key, 0));
        }
        evs.sort_by_key(|e| (e.0, e.1)); // note-offs before note-ons at the same tick
        let name = MetaMessage::TrackName(project.channels[*ch].name.as_bytes());
        let mut track = vec![(0, TrackEventKind::Meta(name))];
        for (at, on, key, vel) in evs {
            let (key, vel) = (u7::new(key), u7::new(vel));
            let message = if on {
                MidiMessage::NoteOn { key, vel }
            } else {
                MidiMessage::NoteOff { key, vel }
            };
            let channel = u4::new(0);
            track.push((at, TrackEventKind::Midi { channel, message }));
        }
        out_tracks.push(delta_times(track));
    }
    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(u15::new(960))),
        tracks: out_tracks,
    };
    let mut out = vec![];
    smf.write_std(&mut out).expect("writing to memory");
    out
}

/// A track from events at absolute ticks, which keep their order where the ticks tie.
fn delta_times(mut evs: Vec<(u32, midly::TrackEventKind)>) -> Vec<midly::TrackEvent> {
    use midly::{MetaMessage, TrackEvent, TrackEventKind, num::u28};
    evs.sort_by_key(|e| e.0);
    let mut last = 0;
    let mut track: Vec<TrackEvent> = evs
        .into_iter()
        .map(|(at, kind)| {
            let delta = u28::new(at - last);
            last = at;
            TrackEvent { delta, kind }
        })
        .collect();
    let end = TrackEventKind::Meta(MetaMessage::EndOfTrack);
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: end,
    });
    track
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_round_trips_a_pattern() {
        let p = Project::demo();
        let bytes = pattern_midi(&p, 3); // the arp pattern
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

    #[test]
    fn overlapping_and_unended_notes_are_imported() {
        // 96 ticks per quarter = 24 per step. Key 60 is struck twice before any note-off (which
        // ends the second), and key 64 is never ended.
        let track = [
            &[0, 0x90, 60, 100, 0, 0x90, 64, 100, 24, 0x90, 60, 100][..],
            &[24, 0x80, 60, 0, 48, 0xFF, 0x2F, 0][..],
        ]
        .concat();
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0".to_vec();
        bytes.push(track.len() as u8);
        bytes.extend(track);
        let (tracks, _) = parse_midi(&bytes).unwrap();
        let mut got: Vec<_> = tracks[0]
            .1
            .iter()
            .map(|n| (n.key, n.start, n.len))
            .collect();
        got.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(got, [(60, 0.0, 1.0), (60, 1.0, 1.0), (64, 0.0, 4.0)]);
    }

    #[test]
    fn midi_exports_the_song_as_it_plays() {
        use crate::project::{AutoTarget, Automation, Clip, Instrument, SamplerParams};
        let mut p = Project::empty();
        p.bpm = 120.0;
        let inst = || Instrument::Sampler(SamplerParams::new("x"));
        let lead = p.add_channel("Lead", inst(), 0);
        let muted = p.add_channel("Muted", inst(), 0);
        p.channels[muted].mute = true;
        for ch in [lead, muted] {
            let notes = vec![Note::new(0.0, 1.0, 60, 0.8), Note::new(8.0, 2.0, 64, 0.5)];
            p.patterns[0].notes.insert(p.channels[ch].id, notes);
        }
        // From bar 2 on the song is in 3/4. The first clip loops the one-bar pattern twice. The
        // second, at bar 4 (step 56), was split half a bar (6 steps) into the pattern, so its 6
        // steps hold only the note at pattern step 8, which plays at song step 58.
        p.set_sig(2, Some((3, 4)));
        let tempo = Automation {
            target: AutoTarget::Tempo,
            points: vec![(0.0, AutoTarget::Tempo.norm(90.0))],
            curves: vec![],
        };
        p.playlist = vec![
            Clip::pattern(0, 0, 0.0, 2.0),
            Clip {
                offset: 0.5,
                ..Clip::pattern(0, 1, 4.0, 0.5)
            },
            Clip {
                auto: Some(tempo),
                ..Clip::pattern(0, 2, 1.0, 1.0)
            },
        ];
        let bytes = song_midi(&p);
        let (tracks, first_tempo) = parse_midi(&bytes).unwrap();
        assert_eq!(first_tempo, Some(120.0));
        assert_eq!(tracks.len(), 1, "muted channels stay out");
        assert_eq!(tracks[0].0, "Lead");
        let got: Vec<(f64, u8)> = tracks[0].1.iter().map(|n| (n.start, n.key)).collect();
        assert_eq!(
            got,
            [(0.0, 60), (8.0, 64), (16.0, 60), (24.0, 64), (58.0, 64)]
        );

        // The tempo clip covers bar 1 (steps 16 to 32); bar 2 turns to 3/4.
        let smf = midly::Smf::parse(&bytes).unwrap();
        let (mut at, mut changes) = (0, vec![]);
        for ev in &smf.tracks[0] {
            at += ev.delta.as_int();
            match ev.kind {
                midly::TrackEventKind::Meta(midly::MetaMessage::Tempo(us)) => {
                    let bpm = 60_000_000.0 / us.as_int() as f64;
                    changes.push((at, "bpm", bpm.round() as u32))
                }
                midly::TrackEventKind::Meta(midly::MetaMessage::TimeSignature(n, ..)) => {
                    changes.push((at, "beats", n as u32))
                }
                _ => {}
            }
        }
        let tick = |step: u32| step * TPS as u32;
        let want = [
            (0, "bpm", 120),
            (0, "beats", 4),
            (tick(16), "bpm", 90),
            (tick(32), "bpm", 120),
            (tick(32), "beats", 3),
        ];
        assert_eq!(changes, want);
    }
}
