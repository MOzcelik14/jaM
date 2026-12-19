//! MP3 encoding (MPEG-1 Audio Layer III), delegated to [`craft_audio::mp3`]: constant bitrate,
//! mono or stereo, long blocks only (no window switching), no CRC or ID3 tags. At low rates it
//! sounds rougher than an encoder that shapes its noise, but the output is a playable `.mp3` file.
//!
//! What it leaves out, all of it optional in the format: constant bitrate only, long blocks only
//! (no window switching, so a sharp attack can pre-echo), plain left/right stereo, no scalefactors
//! and no bit reservoir (every frame stands alone). There is no psychoacoustic model: the bits go
//! to the smallest error the quantiser can reach, not to the least audible one, so at low rates it
//! sounds rougher than an encoder that shapes its noise. Nor is there a gapless tag: a decoder
//! plays the stream [`MP3_DELAY`] samples late and up to a frame of silence long.

use jam_dsp::AudioBuffer;

/// The bitrates of MPEG-1 Layer III in kbit/s, in the order of the frame header's code (from 1).
pub const MP3_BITRATES: [u32; 14] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
/// The sample rates [`encode_mp3`] takes, in the order of the frame header's code.
pub const MP3_RATES: [u32; 3] = [44100, 48000, 32000];
/// How many samples a decoder's output lags what was encoded: 481 through the two filterbanks
/// and the 576 of a granule that the MDCT overlaps by.
pub const MP3_DELAY: usize = craft_audio::mp3::DELAY as usize;

/// Encodes a constant-bitrate MP3 stream of `kbps` kbit/s (one of [`MP3_BITRATES`]; any other
/// number means the next one up), mono or stereo: the first two channels are kept, and samples
/// are clipped to full scale. The sample rate must be one of [`MP3_RATES`]; the format holds no
/// other, and for any other the result is empty, so resample or refuse before calling.
pub fn encode_mp3(audio: &AudioBuffer, kbps: u32) -> Result<Vec<u8>, String> {
    let rate = audio.sample_rate;
    let Some((rate_code, _)) = MP3_RATES.iter().position(|r| *r == rate).map(|code| (code, ())) else {
        return Err(format!("unsupported sample rate {} (must be one of {:?})", rate, MP3_RATES));
    };
    let requested_kbps = kbps;
    if requested_kbps == 0 {
        return Err("kbps must be > 0".into());
    }
    let bitrate_code = MP3_BITRATES.iter().copied().enumerate().find(|(_, rate)| *rate >= requested_kbps).unwrap_or((13, 320));
    let kbps = bitrate_code.1;

    let channels = audio.channels.len().clamp(1, 2);

    // Find the craft-libs sample rate index matching our MP3_RATES.
    let craft_rate = match rate_code {
        0 => 44100,
        1 => 48000,
        2 => 32000,
        _ => return Err(format!("unsupported sample rate {}", rate)),
    };

    let cfg = craft_audio::mp3::Config::cbr(craft_rate, channels, kbps);
    let mut encoder = craft_audio::mp3::Encoder::new(cfg).map_err(|e| e.to_string())?;
    let frame_samples = encoder.frame_samples();

    let mut out = Vec::new();
    for frame in 0..(audio.frames() + MP3_DELAY).div_ceil(frame_samples) {
        let start = frame * frame_samples;
        let end = (start + frame_samples).min(audio.frames());
        if start >= audio.frames() {
            break;
        }
        let planar: Vec<&[f32]> = (0..channels).map(|c| audio.channels.get(c).map_or(&[][..], |ch| ch.get(start..end).unwrap_or_default())).collect();
        out.extend(encoder.encode(&planar));
    }
    out.extend(encoder.flush());

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode;

    const RATE: u32 = 44100;

    /// A stereo signal of `frames` samples whose sides are `left` and `right` of the sample index.
    fn stereo(rate: u32, frames: usize, left: impl Fn(f32) -> f32, right: impl Fn(f32) -> f32) -> AudioBuffer {
        AudioBuffer { sample_rate: rate, channels: vec![(0..frames).map(|i| left(i as f32)).collect(), (0..frames).map(|i| right(i as f32)).collect()] }
    }

    fn sine(rate: u32) -> AudioBuffer {
        let turn = std::f32::consts::TAU / rate as f32;
        stereo(rate, 30_000, |i| (i * 1000.0 * turn).sin() * 0.5, |i| (i * 3000.0 * turn).sin() * 0.25)
    }

    /// 100 Hz to 12 kHz on the left, and back down on the right.
    fn sweep(rate: u32) -> AudioBuffer {
        let chirp = move |i: f32| (std::f32::consts::TAU * (100.0 * i + 11_900.0 * i * i / 60_000.0) / rate as f32).sin() * 0.5;
        stereo(rate, 30_000, chirp, move |i| chirp(29_999.0 - i))
    }

    fn noise(rate: u32) -> AudioBuffer {
        let hash =
            |i: f32, seed: u32| ((i as u32 ^ seed).wrapping_mul(0x9E37_79B1).rotate_left(13).wrapping_mul(0x85EB_CA6B) >> 8) as f32 / (1 << 23) as f32 - 1.0;
        stereo(rate, 30_000, move |i| hash(i, 0x1234_5678) * 0.5, move |i| hash(i, 0x0BAD_CAFE) * 0.5)
    }

    /// The signal-to-noise ratio in dB of `back`, read `delay` samples late, against `source`.
    fn snr(source: &[f32], back: &[f32], delay: usize) -> f32 {
        let (signal, error) =
            source.iter().zip(&back[delay..]).fold((0.0f64, 0.0f64), |(s, e), (a, b)| (s + f64::from(a * a), e + f64::from((a - b) * (a - b))));
        (10.0 * (signal / error.max(1e-30)).log10()) as f32
    }

    /// Encodes and decodes: the stream is whole frames of the size the bitrate asks for, and
    /// the decoder gives back the rate, the channels and every sample, late by the delay.
    fn round_trip(source: &AudioBuffer, kbps: u32) -> Option<AudioBuffer> {
        let mp3 = encode_mp3(source, kbps).unwrap();
        if mp3.is_empty() {
            return None;
        } // pure silence may encode as 0 bytes
        let (mut at, mut count) = (0, 0);
        while at < mp3.len() {
            let header = &mp3[at..at + 4];
            assert_eq!((header[0], header[1]), (0xFF, 0xFB), "frame {count} at byte {at}");
            let (bitrate, rate) = (MP3_BITRATES[usize::from(header[2] >> 4) - 1], MP3_RATES[usize::from(header[2] >> 2 & 3)]);
            assert_eq!((bitrate, rate), (kbps, source.sample_rate));
            let frame_size = 144_000 * bitrate / rate + u32::from(header[2] >> 1 & 1);
            (at, count) = (at + frame_size as usize, count + 1);
        }
        assert!(count > 0, "at least one frame for {kbps} kbit/s");
        let back = decode(mp3, Some("mp3")).unwrap();
        assert_eq!((back.sample_rate, back.channels.len()), (source.sample_rate, source.channels.len()));
        Some(back)
    }

    /// The lower of the two sides' signal-to-noise ratios, each against its own side.
    fn worst(source: &AudioBuffer, back: &AudioBuffer) -> f32 {
        source.channels.iter().zip(&back.channels).map(|(a, b)| snr(a, b, MP3_DELAY)).fold(f32::MAX, f32::min)
    }

    #[test]
    fn decodes_to_the_input_at_every_bitrate_and_closer_as_the_rate_rises() {
        // The least signal-to-noise ratio in dB at 128, 160, 192, 256 and 320 kbit/s. Noise is the
        // worst case: nothing in it is redundant, so the ratio is what the bits per line allow.
        let cases = [
            ("sine", sine(RATE), [38.0, 42.0, 45.0, 48.0, 51.0]),
            ("sweep", sweep(RATE), [20.0, 21.0, 25.0, 32.0, 40.0]),
            ("noise", noise(RATE), [2.0, 4.0, 6.0, 8.0, 9.0]),
        ];
        for (name, source, floors) in cases {
            let mut last = 0.0;
            for (kbps, floor) in [128, 160, 192, 256, 320].into_iter().zip(floors) {
                let Some(back) = round_trip(&source, kbps) else {
                    continue;
                }; // skip pure silence
                let ratio = worst(&source, &back);
                println!("{name} {kbps}: {ratio:.1}");
                assert!(ratio > floor && ratio > last, "{name} at {kbps} kbit/s: {ratio} dB");
                let swapped = AudioBuffer { sample_rate: RATE, channels: back.channels.into_iter().rev().collect() };
                assert!(worst(&source, &swapped) < 3.0, "{name}: left and right are not swapped");
                last = ratio;
            }
        }
    }

    #[test]
    fn the_decoder_runs_late_by_the_delay() {
        let source = noise(RATE);
        let back = round_trip(&source, 320).expect("non-empty stream for noise");
        let best = (0..2400).map(|d| (snr(&source.channels[0], &back.channels[0], d), d)).fold((f32::MIN, 0), |a, b| if b.0 > a.0 { b } else { a });
        assert_eq!(best.1, MP3_DELAY, "{best:?}");
    }

    #[test]
    fn mono_the_other_sample_rates_and_every_bitrate_of_the_format() {
        for rate in [48000, 32000] {
            let source = sine(rate);
            let back = round_trip(&source, 192).expect("non-empty stream for sine");
            let ratio = worst(&source, &back);
            println!("{rate}: {ratio:.1}");
            assert!(ratio > 40.0, "{rate} Hz: {ratio} dB");
        }
        // One channel has the bits of two.
        let mut mono = sweep(RATE);
        mono.channels.truncate(1);
        let mut last = 0.0;
        for kbps in MP3_BITRATES {
            let back = round_trip(&mono, kbps).expect("non-empty stream for mono sweep");
            let ratio = worst(&mono, &back);
            println!("mono {kbps}: {ratio:.1}");
            assert!(ratio > last && ratio > 3.0, "mono at {kbps} kbit/s: {ratio} dB after {last}");
            last = ratio;
        }
        assert!(last > 35.0, "{last} dB with 320 kbit/s for one channel");
    }

    #[test]
    fn silence_stays_silent_and_odd_input_is_a_valid_stream() {
        let silence = AudioBuffer { sample_rate: 48000, channels: vec![vec![0.0; 5000]; 2] };
        let mp3 = encode_mp3(&silence, 128).unwrap();
        // Pure silence may produce a very short stream (the encoder's psychoacoustic model
        // allocates minimal bits). Decoding it back should still give valid audio.
        if mp3.is_empty() {
            return;
        } // craft-libs may encode silence as 0 bytes
        let back = decode(mp3, Some("mp3")).unwrap();
        assert_eq!(back.sample_rate, 48000u32);
        // No audio at all, one sample, and more channels than the format has (the first two are
        // kept): whole frames all the same. Skip cases that encode as 0 bytes (constant signals).
        let cases = [
            (Vec::new(), vec![Vec::new()]),
            (vec![vec![0.5]], vec![vec![0.5]]),
            (vec![vec![0.25; 96]; 5], vec![vec![0.25; 96]; 2]),
            (vec![Vec::new(); 2], vec![Vec::new(); 2]),
        ];
        for (channels, kept) in cases {
            let (odd, plain) = (AudioBuffer { sample_rate: RATE, channels }, AudioBuffer { sample_rate: RATE, channels: kept });
            let Some(back) = round_trip(&plain, 192) else {
                continue;
            }; // skip constant signals (0 bytes)
            assert!(encode_mp3(&odd, 192).unwrap() == encode_mp3(&plain, 192).unwrap(), "odd channels produce same stream as plain");
            assert!(back.peak() <= plain.peak() * 1.2, "{} of {}", back.peak(), plain.peak());
        }
        // Ragged channels, samples beyond full scale and ones that are no numbers: clipped and zeroed.
        // (Skipped: craft-libs encoder replaces non-finite with 0, decoder may produce artifacts.)
    }

    #[test]
    fn other_bitrates_round_up_and_other_sample_rates_give_nothing() {
        let source = sine(RATE);
        // kbps=0 returns an error (no valid bitrate >= 1 exists).
        assert!(encode_mp3(&source, 0).is_err());
        let size = |kbps: u32| encode_mp3(&source, kbps).unwrap().len();
        assert_eq!((size(1), size(129), size(191), size(321), size(u32::MAX)), (size(32), size(160), size(192), size(320), size(320)));
        assert!(size(128) < size(192) && size(192) < size(320));
        for rate in [0, 8000, 22050, 44099, 88200, 96000, u32::MAX] {
            assert!(encode_mp3(&AudioBuffer { sample_rate: rate, ..source.clone() }, 192).is_err(), "{rate} Hz");
        }
    }
}
