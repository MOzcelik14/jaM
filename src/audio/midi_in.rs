#[cfg(any(target_os = "linux", test))]
use crossbeam_channel::Sender;
use crossbeam_channel::{bounded, Receiver};
#[cfg(target_os = "linux")]
use std::fs::{self, File};
#[cfg(target_os = "linux")]
use std::io::Read;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(target_os = "linux")]
use std::thread;
#[cfg(target_os = "linux")]
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiInEvent {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
}

/// Zero-dependency Linux raw-MIDI (`/dev/snd/midiC*D*`) background reader.
/// Never touches the audio callback thread — sends discrete events over a bounded channel.
pub struct MidiInputMonitor {
    pub rx: Receiver<MidiInEvent>,
    connected: Arc<AtomicBool>,
    #[allow(dead_code)]
    device_name: Arc<Mutex<Option<String>>>,
}

impl MidiInputMonitor {
    pub fn spawn() -> Self {
        let (tx, rx) = bounded(128);
        let connected = Arc::new(AtomicBool::new(false));
        let device_name = Arc::new(Mutex::new(None));

        #[cfg(target_os = "linux")]
        {
            let c_flag = connected.clone();
            let d_name = device_name.clone();
            thread::spawn(move || midi_worker_loop(tx, c_flag, d_name));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = tx;
        }

        Self {
            rx,
            connected,
            device_name,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    #[allow(dead_code)]
    pub fn device_name(&self) -> Option<String> {
        self.device_name.lock().ok().and_then(|g| g.clone())
    }
}

#[cfg(target_os = "linux")]
fn find_linux_raw_midi() -> Option<(PathBuf, String)> {
    let entries = fs::read_dir("/dev/snd").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("midiC") {
            return Some((entry.path(), name));
        }
    }
    None
}

#[cfg(any(target_os = "linux", test))]
fn parse_midi_byte(
    b: u8,
    status: &mut u8,
    data1: &mut Option<u8>,
    tx: &Sender<MidiInEvent>,
) {
    // Ignore real-time system bytes (0xF8..=0xFF)
    if b >= 0xF8 {
        return;
    }
    if b & 0x80 != 0 {
        *status = b;
        *data1 = None;
        return;
    }
    let msg_type = *status & 0xF0;
    match msg_type {
        0x90 | 0x80 => {
            if let Some(note) = data1.take() {
                let vel = b;
                if msg_type == 0x90 && vel > 0 {
                    let _ = tx.try_send(MidiInEvent::NoteOn { note, velocity: vel });
                } else {
                    let _ = tx.try_send(MidiInEvent::NoteOff { note });
                }
            } else {
                *data1 = Some(b);
            }
        }
        _ => {}
    }
}

#[cfg(target_os = "linux")]
fn midi_worker_loop(
    tx: Sender<MidiInEvent>,
    connected: Arc<AtomicBool>,
    device_name: Arc<Mutex<Option<String>>>,
) {
    let mut buf = [0u8; 64];
    loop {
        let Some((path, name)) = find_linux_raw_midi() else {
            connected.store(false, Ordering::Relaxed);
            if let Ok(mut g) = device_name.lock() {
                *g = None;
            }
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        let Ok(mut file) = File::open(&path) else {
            connected.store(false, Ordering::Relaxed);
            thread::sleep(Duration::from_secs(2));
            continue;
        };

        connected.store(true, Ordering::Relaxed);
        if let Ok(mut g) = device_name.lock() {
            *g = Some(name);
        }

        let mut status = 0u8;
        let mut data1 = None;
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    for &byte in &buf[..n] {
                        parse_midi_byte(byte, &mut status, &mut data1, &tx);
                    }
                }
                Err(_) => break,
            }
        }
        connected.store(false, Ordering::Relaxed);
        if let Ok(mut g) = device_name.lock() {
            *g = None;
        }
        thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_parser_handles_note_on_off_and_running_status() {
        let (tx, rx) = bounded(16);
        let mut st = 0u8;
        let mut d1 = None;
        for b in [0x90, 60, 100, 64, 90, 60, 0, 0x80, 64, 0] {
            parse_midi_byte(b, &mut st, &mut d1, &tx);
        }
        assert_eq!(rx.try_recv().unwrap(), MidiInEvent::NoteOn { note: 60, velocity: 100 });
        assert_eq!(rx.try_recv().unwrap(), MidiInEvent::NoteOn { note: 64, velocity: 90 });
        assert_eq!(rx.try_recv().unwrap(), MidiInEvent::NoteOff { note: 60 });
        assert_eq!(rx.try_recv().unwrap(), MidiInEvent::NoteOff { note: 64 });
    }
}
