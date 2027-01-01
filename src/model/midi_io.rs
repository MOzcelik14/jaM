use crate::model::{Note, PPQ};
use std::path::Path;

fn write_vlq(out: &mut Vec<u8>, mut val: u32) {
    let mut buf = [0u8; 5];
    let mut i = 0;
    buf[i] = (val & 0x7F) as u8;
    val >>= 7;
    while val > 0 {
        i += 1;
        buf[i] = ((val & 0x7F) as u8) | 0x80;
        val >>= 7;
    }
    loop {
        out.push(buf[i]);
        if i == 0 {
            break;
        }
        i -= 1;
    }
}

fn read_vlq(data: &[u8], pos: &mut usize) -> Option<u32> {
    let mut val = 0u32;
    for _ in 0..4 {
        let b = *data.get(*pos)?;
        *pos += 1;
        val = (val << 7) | (b & 0x7F) as u32;
        if (b & 0x80) == 0 {
            return Some(val);
        }
    }
    Some(val)
}

/// Exports a piano-roll note list to a Standard MIDI File (SMF Format 0, PPQ = 96).
pub fn export_notes_to_midi(notes: &[Note], bpm: f32, path: &Path) -> Result<(), String> {
    let mut events: Vec<(u32, u8, u8, u8)> = Vec::with_capacity(notes.len() * 2);
    for n in notes {
        let vel = (n.velocity.clamp(0.05, 1.0) * 127.0).round() as u8;
        let start = n.start_tick;
        let end = n.end_tick();
        events.push((start, 0x90, n.midi_note.min(127), vel.max(1)));
        events.push((end, 0x80, n.midi_note.min(127), 0));
    }
    // Sort by tick, placing Note Off before Note On at identical ticks.
    events.sort_by_key(|&(t, st, _, _)| (t, if st == 0x80 { 0 } else { 1 }));

    let mut track = Vec::new();
    // Tempo meta event at tick 0
    let us_per_beat = (60_000_000.0 / bpm.clamp(40.0, 240.0)).round() as u32;
    track.extend_from_slice(&[
        0x00,
        0xFF,
        0x51,
        0x03,
        ((us_per_beat >> 16) & 0xFF) as u8,
        ((us_per_beat >> 8) & 0xFF) as u8,
        (us_per_beat & 0xFF) as u8,
    ]);

    let mut last_tick = 0u32;
    for (tick, status, note, vel) in events {
        let delta = tick.saturating_sub(last_tick);
        last_tick = tick;
        write_vlq(&mut track, delta);
        track.push(status);
        track.push(note);
        track.push(vel);
    }
    // End of track
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

    let mut file_bytes = Vec::with_capacity(14 + 8 + track.len());
    file_bytes.extend_from_slice(b"MThd");
    file_bytes.extend_from_slice(&6u32.to_be_bytes());
    file_bytes.extend_from_slice(&0u16.to_be_bytes()); // format 0
    file_bytes.extend_from_slice(&1u16.to_be_bytes()); // 1 track
    file_bytes.extend_from_slice(&(PPQ as u16).to_be_bytes());
    file_bytes.extend_from_slice(b"MTrk");
    file_bytes.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file_bytes.extend_from_slice(&track);

    std::fs::write(path, file_bytes).map_err(|e| format!("MIDI write error: {e}"))
}

/// Imports notes from a Standard MIDI File (SMF Format 0 or 1), rescaling ticks to `PPQ`.
pub fn import_notes_from_midi(path: &Path) -> Result<Vec<Note>, String> {
    let data = std::fs::read(path).map_err(|e| format!("MIDI read error: {e}"))?;
    if data.len() < 14 || &data[0..4] != b"MThd" {
        return Err("Invalid MIDI file header".to_string());
    }
    let header_len = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let num_tracks = u16::from_be_bytes([data[10], data[11]]) as usize;
    let division = u16::from_be_bytes([data[12], data[13]]);
    let src_ppq = if (division & 0x8000) == 0 {
        division.max(1) as f64
    } else {
        PPQ as f64
    };
    let tick_scale = PPQ as f64 / src_ppq;

    let mut pos = 8 + header_len;
    let mut notes = Vec::new();

    for _ in 0..num_tracks {
        if pos + 8 > data.len() || &data[pos..pos + 4] != b"MTrk" {
            break;
        }
        let trk_len = u32::from_be_bytes([
            data[pos + 4],
            data[pos + 5],
            data[pos + 6],
            data[pos + 7],
        ]) as usize;
        pos += 8;
        let trk_end = (pos + trk_len).min(data.len());
        let mut tick = 0u32;
        let mut running_status = 0u8;
        let mut active: Vec<(u8, u32, f32)> = Vec::new();

        while pos < trk_end {
            let Some(delta) = read_vlq(&data[..trk_end], &mut pos) else {
                break;
            };
            tick = tick.saturating_add(delta);
            if pos >= trk_end {
                break;
            }
            let b = data[pos];
            let status = if (b & 0x80) != 0 {
                pos += 1;
                if b < 0xF0 {
                    running_status = b;
                }
                b
            } else {
                running_status
            };
            match status & 0xF0 {
                0x90 => {
                    if pos + 2 > trk_end {
                        break;
                    }
                    let note = data[pos] & 0x7F;
                    let vel = data[pos + 1] & 0x7F;
                    pos += 2;
                    if vel > 0 {
                        active.push((note, tick, vel as f32 / 127.0));
                    } else if let Some(idx) = active.iter().rposition(|&(m, _, _)| m == note) {
                        let (_, st, v) = active.remove(idx);
                        let s = (st as f64 * tick_scale).round() as u32;
                        let e = (tick as f64 * tick_scale).round() as u32;
                        notes.push(Note {
                            midi_note: note,
                            start_tick: s,
                            duration_ticks: e.saturating_sub(s).max(12),
                            velocity: v.clamp(0.05, 1.0),
                            slide: false,
                        });
                    }
                }
                0x80 => {
                    if pos + 2 > trk_end {
                        break;
                    }
                    let note = data[pos] & 0x7F;
                    pos += 2;
                    if let Some(idx) = active.iter().rposition(|&(m, _, _)| m == note) {
                        let (_, st, v) = active.remove(idx);
                        let s = (st as f64 * tick_scale).round() as u32;
                        let e = (tick as f64 * tick_scale).round() as u32;
                        notes.push(Note {
                            midi_note: note,
                            start_tick: s,
                            duration_ticks: e.saturating_sub(s).max(12),
                            velocity: v.clamp(0.05, 1.0),
                            slide: false,
                        });
                    }
                }
                0xA0 | 0xB0 | 0xE0 => {
                    pos = (pos + 2).min(trk_end);
                }
                0xC0 | 0xD0 => {
                    pos = (pos + 1).min(trk_end);
                }
                _ => {
                    if status == 0xFF {
                        if pos >= trk_end {
                            break;
                        }
                        let _meta_type = data[pos];
                        pos += 1;
                        let Some(mlen) = read_vlq(&data[..trk_end], &mut pos) else {
                            break;
                        };
                        pos = (pos + mlen as usize).min(trk_end);
                    } else if status == 0xF0 || status == 0xF7 {
                        let Some(slen) = read_vlq(&data[..trk_end], &mut pos) else {
                            break;
                        };
                        pos = (pos + slen as usize).min(trk_end);
                    }
                }
            }
        }
        pos = trk_end;
    }

    notes.sort_by_key(|n| (n.start_tick, n.midi_note));
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_export_and_import_round_trip() {
        let out = std::env::temp_dir().join(format!("jam_midi_rt_{}.mid", std::process::id()));
        let orig = vec![
            Note {
                midi_note: 60,
                start_tick: 0,
                duration_ticks: 96,
                velocity: 0.85,
                slide: false,
            },
            Note {
                midi_note: 64,
                start_tick: 96,
                duration_ticks: 48,
                velocity: 0.72,
                slide: false,
            },
            Note {
                midi_note: 67,
                start_tick: 144,
                duration_ticks: 96,
                velocity: 0.91,
                slide: false,
            },
        ];
        export_notes_to_midi(&orig, 128.0, &out).unwrap();
        let imported = import_notes_from_midi(&out).unwrap();
        let _ = std::fs::remove_file(&out);

        assert_eq!(imported.len(), 3);
        for (a, b) in orig.iter().zip(imported.iter()) {
            assert_eq!(a.midi_note, b.midi_note);
            assert_eq!(a.start_tick, b.start_tick);
            assert_eq!(a.duration_ticks, b.duration_ticks);
            assert!((a.velocity - b.velocity).abs() < 0.02);
        }
    }
}
