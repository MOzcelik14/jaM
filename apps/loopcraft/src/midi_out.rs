//! MIDI output through midir: the port chosen in the settings window.
//!
//! Notes go out from the app's own thread, a frame's worth at a time (see `LoopcraftApp::midi_output`
//! in the UI crate for what that means for timing). The sync has a thread of its own: told where
//! the transport is once a frame, it times the clock and time code itself
//! (`loopcraft_midi::sync::Master`), so they leave evenly spaced. Nothing here is called from the
//! audio callback.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use loopcraft_midi::sync::{Cue, Master};
use loopcraft_project::PPQ;
use loopcraft_ui_egui::midi::MidiOutputHost;
use midir::{MidiOutput, MidiOutputConnection};

/// The open port, shared with the sync thread; dropping the connection closes it.
type Port = Arc<Mutex<Option<MidiOutputConnection>>>;

pub struct MidirOut {
    port: Port,
    /// To the sync thread: each cue and when it was given; `None` when the thread would not start.
    sync: Option<Sender<(Cue, Instant)>>,
    /// Whether the last cue had anything to send: while nothing is, the thread is not woken.
    syncing: bool,
}

impl Default for MidirOut {
    fn default() -> Self {
        let port = Port::default();
        let (tx, rx) = mpsc::channel();
        let (shared, epoch) = (port.clone(), Instant::now());
        let started = std::thread::Builder::new().name("midi-sync".into()).spawn(move || sync(&shared, &rx, epoch));
        MidirOut { port, sync: started.is_ok().then_some(tx), syncing: false }
    }
}

/// A fresh client: midir gives one away with every connection it makes.
fn client() -> Result<MidiOutput, String> {
    MidiOutput::new("LoopCraft").map_err(|e| e.to_string())
}

fn send(port: &Port, message: &[u8]) {
    // A port that was unplugged mid-song drops what is sent to it: the song plays on.
    if let Some(port) = port.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        let _ = port.send(message);
    }
}

/// The sync thread: asleep until a cue says there is something to time, then awake every
/// millisecond for what is due, until the app lets go of it.
fn sync(port: &Port, cues: &Receiver<(Cue, Instant)>, epoch: Instant) {
    let secs = |at: Instant| at.saturating_duration_since(epoch).as_secs_f64();
    let mut master = Master::new(PPQ);
    let mut out = |message: &[u8]| send(port, message);
    loop {
        let next = if master.next_due().is_some() { cues.try_recv() } else { cues.recv().map_err(|_| TryRecvError::Disconnected) };
        match next {
            Ok((cue, at)) => master.cue(cue, secs(at), &mut out),
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {
                let now = secs(Instant::now());
                master.due(now, &mut out);
                // A millisecond at most, so a cue that comes meanwhile waits no longer.
                let wait = master.next_due().map_or(0.0, |next| next - now).clamp(0.0, 0.001);
                std::thread::sleep(Duration::try_from_secs_f64(wait).unwrap_or(Duration::ZERO));
            }
        }
    }
}

fn send_patch(name: &str, messages: &[Vec<u8>], mut send: impl FnMut(&[u8]) -> Result<(), midir::SendError>) -> Result<(), String> {
    for message in messages {
        send(message).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

impl MidiOutputHost for MidirOut {
    fn ports(&self) -> Vec<String> {
        client().map(|c| c.ports().iter().filter_map(|port| c.port_name(port).ok()).collect()).unwrap_or_default()
    }

    fn open(&mut self, name: &str) -> Result<(), String> {
        let mut open = self.port.lock().unwrap_or_else(PoisonError::into_inner);
        *open = None;
        if name.is_empty() {
            return Ok(());
        }
        let client = client()?;
        let Some(port) = client.ports().into_iter().find(|port| client.port_name(port).is_ok_and(|n| n == name)) else { return Ok(()) };
        *open = Some(client.connect(&port, "loopcraft-out").map_err(|e| format!("{name}: {e}"))?);
        Ok(())
    }

    fn send(&mut self, message: &[u8]) {
        send(&self.port, message);
    }

    fn send_to(&mut self, name: &str, messages: &[Vec<u8>]) -> Result<(), String> {
        let client = client()?;
        let Some(port) = client.ports().into_iter().find(|port| client.port_name(port).is_ok_and(|n| n == name)) else { return Ok(()) };
        // A connection of its own, closed when dropped: the sync thread keeps the playback port.
        let mut out = client.connect(&port, "loopcraft-out").map_err(|e| format!("{name}: {e}"))?;
        send_patch(name, messages, |message| out.send(message))
    }

    fn cue(&mut self, cue: Cue) {
        // The last cue with nothing to send still goes: it is what stops the devices that follow.
        let syncing = cue.clock || cue.timecode.is_some();
        if let Some(tx) = self.sync.as_ref().filter(|_| syncing || self.syncing) {
            let _ = tx.send((cue, Instant::now()));
        }
        self.syncing = syncing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_bank_select_stops_the_patch_and_names_the_port() {
        let patch = [vec![0xB0, 0, 4], vec![0xB0, 32, 3], vec![0xC0, 19]];
        let mut attempted = Vec::new();
        let error = send_patch("Synth B", &patch, |message| {
            attempted.push(message.to_vec());
            if message == patch[1] { Err(midir::SendError::Other("disconnected")) } else { Ok(()) }
        })
        .unwrap_err();
        assert_eq!(attempted, patch[..2]);
        assert!(error.contains("Synth B") && error.contains("disconnected"), "{error}");
    }
}
