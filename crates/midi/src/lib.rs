//! Source-timed SMF reading, recovery and writing through craft-midi.
//! jaM. retains its public API while all file-format implementation lives in craft-libs.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub use craft_midi::source_timed::*;
pub mod sync;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn shared_compatibility_api_retains_source_ticks_and_smpte() {
        let bytes = b"MThd\0\0\0\x06\0\0\0\x01\xe7\x28MTrk\0\0\0\x04\0\xff\x2f\0";
        let smf = read(bytes).unwrap();
        assert_eq!(smf.ppq, 1000);
        assert!(smf.warnings.iter().any(|w| w.contains("SMPTE")));
        assert!(matches!(read_legacy(b"bad"), Err(Error::NotMidi)));
    }
}
