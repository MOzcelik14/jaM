use crate::audio::command::SampleData;
use crate::dsp::sanitize;
use crossbeam_channel::{Receiver, Sender};
use hound::{SampleFormat, WavReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

/// Decodes a supported audio file (`.wav`, `.mp3`, `.flac`, `.ogg`) into stereo `f32` buffers normalized to `[-1.0, 1.0]`.
pub fn decode_audio_file(path: &Path) -> Result<SampleData, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp3" | "flac" | "ogg" => decode_with_symphonia(path, &ext),
        _ => decode_wav_file(path),
    }
}

/// Decodes MP3, FLAC, or OGG Vorbis files using pure-Rust `symphonia` into stereo `f32` buffers.
pub fn decode_with_symphonia(path: &Path, ext_hint: &str) -> Result<SampleData, String> {
    use std::fs::File;
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error as SymphoniaError;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let label = ext_hint.to_ascii_uppercase();
    let file = File::open(path).map_err(|e| format!("Failed to open {label}: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if !ext_hint.is_empty() {
        hint.with_extension(ext_hint);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Failed to probe {label}: {e}"))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| format!("{label} file has no supported audio track"))?;
    let track_id = track.id;
    let mut sample_rate = track.codec_params.sample_rate.unwrap_or(44100).max(1);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Failed to create {label} decoder: {e}"))?;

    let mut samples_l = Vec::new();
    let mut samples_r = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        if spec.rate > 0 {
            sample_rate = spec.rate;
        }
        let channels = spec.channels.count().max(1);
        let frames = decoded.frames();
        if frames == 0 {
            continue;
        }
        let buf = sample_buf.get_or_insert_with(|| {
            SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
        });
        if buf.len() < frames * channels {
            *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        let interleaved = buf.samples();
        samples_l.reserve(frames);
        samples_r.reserve(frames);
        for f in 0..frames {
            let base = f * channels;
            let l = sanitize(interleaved.get(base).copied().unwrap_or(0.0));
            let r = if channels >= 2 {
                sanitize(interleaved.get(base + 1).copied().unwrap_or(l))
            } else {
                l
            };
            samples_l.push(l);
            samples_r.push(r);
        }
    }

    if samples_l.is_empty() {
        return Err(format!("{label} file contains no audio frames"));
    }

    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Sample".to_string());

    Ok(SampleData {
        name,
        sample_rate,
        samples_l,
        samples_r,
    })
}

/// Decodes a WAV file (8/16/24/32-bit PCM or 32-bit float; mono, stereo, or multichannel)
/// into stereo `f32` buffers normalized to `[-1.0, 1.0]`.
pub fn decode_wav_file(path: &Path) -> Result<SampleData, String> {
    let reader = WavReader::open(path).map_err(|e| format!("Failed to open WAV: {e}"))?;
    let spec = reader.spec();
    let channels = (spec.channels as usize).max(1);
    let sample_rate = spec.sample_rate.max(1);

    let mut samples_l = Vec::new();
    let mut samples_r = Vec::new();

    match spec.sample_format {
        SampleFormat::Float => {
            let mut it = reader.into_samples::<f32>();
            loop {
                let Some(first) = it.next() else { break };
                let l = sanitize(first.map_err(|e| format!("WAV read error: {e}"))?);
                let r = if channels >= 2 {
                    match it.next() {
                        Some(v) => sanitize(v.map_err(|e| format!("WAV read error: {e}"))?),
                        None => l,
                    }
                } else {
                    l
                };
                for _ in 2..channels {
                    let _ = it.next();
                }
                samples_l.push(l);
                samples_r.push(r);
            }
        }
        SampleFormat::Int => {
            let bits = spec.bits_per_sample.clamp(8, 32);
            let denom = if bits == 8 {
                128.0_f32
            } else {
                (1i64 << (bits - 1)) as f32
            };
            let mut it = reader.into_samples::<i32>();
            loop {
                let Some(first) = it.next() else { break };
                let l_raw = first.map_err(|e| format!("WAV read error: {e}"))?;
                let l = sanitize(l_raw as f32 / denom);
                let r = if channels >= 2 {
                    match it.next() {
                        Some(v) => sanitize(
                            v.map_err(|e| format!("WAV read error: {e}"))? as f32 / denom,
                        ),
                        None => l,
                    }
                } else {
                    l
                };
                for _ in 2..channels {
                    let _ = it.next();
                }
                samples_l.push(l);
                samples_r.push(r);
            }
        }
    }

    if samples_l.is_empty() {
        return Err("WAV file contains no audio frames".to_string());
    }

    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Sample".to_string());

    Ok(SampleData {
        name,
        sample_rate,
        samples_l,
        samples_r,
    })
}

/// Real-time safe Sampler playback voice referencing a pre-loaded `SampleData` slot.
#[derive(Clone, Copy, Debug)]
pub struct SamplerVoice {
    pub active: bool,
    pub sample_id: usize,
    position: f64,
    start_frame: f64,
    end_frame: f64,
    step_frames: f64,
    slide_target_step: f64,
    slide_remaining: u64,
    reverse: bool,
    pitch_semitones: f32,
    velocity: f32,
    releasing: bool,
    release_env: f32,
    release_coeff: f32,
    fade_in_samples: u32,
    age_samples: u32,
    clip_elapsed_samples: u64,
    clip_total_samples: u64,
    clip_fade_in_samples: u64,
    clip_fade_out_samples: u64,
    stretch_rate: f32,
    preserve_pitch: bool,
    grain_phase: f64,
    grain_len: f64,
    head_a_pos: f64,
    head_b_pos: f64,
    loop_enabled: bool,
    loop_start_frame: f64,
    loop_end_frame: f64,
    env_stage: u8, // 0=attack, 1=decay, 2=sustain, 3=release
    env_val: f32,
    attack_step: f32,
    decay_coeff: f32,
    sustain_level: f32,
}

impl SamplerVoice {
    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        sample_id: usize,
        sample: &SampleData,
        pitch_semitones: f32,
        midi_note: u8,
        trim_start: f32,
        trim_end: f32,
        reverse: bool,
        velocity: f32,
        engine_sample_rate: f32,
    ) -> Option<Self> {
        Self::trigger_at_offset(
            sample_id,
            sample,
            pitch_semitones,
            midi_note,
            trim_start,
            trim_end,
            reverse,
            velocity,
            engine_sample_rate,
            0.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger_at_offset(
        sample_id: usize,
        sample: &SampleData,
        pitch_semitones: f32,
        midi_note: u8,
        trim_start: f32,
        trim_end: f32,
        reverse: bool,
        velocity: f32,
        engine_sample_rate: f32,
        offset_seconds: f64,
    ) -> Option<Self> {
        let frames = sample.frame_count();
        if frames < 2 {
            return None;
        }
        let ts = trim_start.clamp(0.0, 0.99);
        let te = trim_end.clamp(ts + 0.005, 1.0);
        let start_frame = (ts * (frames - 1) as f32) as f64;
        let end_frame = (te * (frames - 1) as f32) as f64;
        if end_frame <= start_frame {
            return None;
        }

        let semitones = (pitch_semitones + (midi_note as f32 - 60.0)).clamp(-48.0, 48.0);
        let pitch_ratio = 2.0_f64.powf(semitones as f64 / 12.0);
        let sr_ratio = sample.sample_rate.max(1) as f64 / engine_sample_rate.max(8000.0) as f64;
        let step_frames = (sr_ratio * pitch_ratio).clamp(0.05, 16.0);

        let offset_frames =
            offset_seconds.max(0.0) * sample.sample_rate.max(1) as f64 * pitch_ratio;
        let position = if reverse {
            let p = end_frame - offset_frames;
            if p <= start_frame {
                return None;
            }
            p
        } else {
            let p = start_frame + offset_frames;
            if p >= end_frame {
                return None;
            }
            p
        };
        let fade_in_samples = (engine_sample_rate * 0.002).round().max(8.0) as u32;
        let release_coeff = (-5.5 / (0.015 * engine_sample_rate.max(8000.0))).exp();

        Some(Self {
            active: true,
            sample_id,
            position,
            start_frame,
            end_frame,
            step_frames,
            slide_target_step: step_frames,
            slide_remaining: 0,
            reverse,
            pitch_semitones: pitch_semitones.clamp(-48.0, 48.0),
            velocity: velocity.clamp(0.0, 1.0),
            releasing: false,
            release_env: 1.0,
            release_coeff,
            fade_in_samples,
            age_samples: 0,
            clip_elapsed_samples: 0,
            clip_total_samples: 0,
            clip_fade_in_samples: 0,
            clip_fade_out_samples: 0,
            stretch_rate: 1.0,
            preserve_pitch: false,
            grain_phase: 0.0,
            grain_len: (sample.sample_rate.max(8000) as f64 * 0.065).clamp(1024.0, 4096.0),
            head_a_pos: position,
            head_b_pos: position,
            loop_enabled: false,
            loop_start_frame: start_frame,
            loop_end_frame: end_frame,
            env_stage: 2, // default sustain=1.0 for one-shot/clip compatibility
            env_val: 1.0,
            attack_step: 1.0,
            decay_coeff: 0.99,
            sustain_level: 1.0,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn configure_adsr_loop(
        &mut self,
        sample_frames: usize,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        loop_enabled: bool,
        loop_start: f32,
        loop_end: f32,
        engine_sample_rate: f32,
    ) {
        let sr = engine_sample_rate.max(8000.0);
        let a_sec = attack.clamp(0.001, 4.0);
        let d_sec = decay.clamp(0.005, 4.0);
        let r_sec = release.clamp(0.005, 5.0);
        self.sustain_level = sustain.clamp(0.0, 1.0);
        self.attack_step = 1.0 / (a_sec * sr).max(1.0);
        self.decay_coeff = (-5.5 / (d_sec * sr)).exp();
        self.release_coeff = (-5.5 / (r_sec * sr)).exp();
        if attack > 0.003 || sustain < 0.999 {
            self.env_stage = 0;
            self.env_val = 0.0;
        }
        if loop_enabled && sample_frames >= 4 {
            let max_f = (sample_frames - 1) as f64;
            let ls = (loop_start.clamp(0.0, 0.98) as f64 * max_f)
                .clamp(self.start_frame, self.end_frame);
            let le = (loop_end.clamp(loop_start + 0.01, 1.0) as f64 * max_f)
                .clamp(ls + 1.0, self.end_frame);
            if le > ls + 1.0 {
                self.loop_enabled = true;
                self.loop_start_frame = ls;
                self.loop_end_frame = le;
            }
        }
    }

    #[inline(always)]
    pub fn set_stretch_rate(&mut self, rate: f32) {
        self.stretch_rate = if rate.is_finite() {
            rate.clamp(0.25, 4.0)
        } else {
            1.0
        };
    }

    #[inline(always)]
    pub fn set_preserve_pitch(&mut self, preserve: bool) {
        self.preserve_pitch = preserve;
    }

    #[inline(always)]
    pub fn set_clip_envelope(
        &mut self,
        elapsed_samples: u64,
        total_samples: u64,
        fade_in_samples: u64,
        fade_out_samples: u64,
    ) {
        self.clip_elapsed_samples = elapsed_samples;
        self.clip_total_samples = total_samples;
        self.clip_fade_in_samples = fade_in_samples;
        self.clip_fade_out_samples = fade_out_samples;
    }

    #[inline(always)]
    pub fn update_clip_fades(
        &mut self,
        total_samples: u64,
        fade_in_samples: u64,
        fade_out_samples: u64,
    ) {
        self.clip_total_samples = total_samples;
        self.clip_fade_in_samples = fade_in_samples;
        self.clip_fade_out_samples = fade_out_samples;
    }

    #[inline(always)]
    pub fn is_reverse(&self) -> bool {
        self.reverse
    }

    #[inline(always)]
    pub fn pitch_semitones(&self) -> f32 {
        self.pitch_semitones
    }

    #[inline(always)]
    pub fn current_frame(&self) -> f64 {
        self.position
    }

    #[inline(always)]
    pub fn is_releasing(&self) -> bool {
        self.releasing
    }

    #[inline]
    pub fn slide_to(&mut self, target_midi: u8, base_sr_ratio: f64, duration_samples: u64) {
        if !self.active {
            return;
        }
        let semitones = (self.pitch_semitones + (target_midi as f32 - 60.0)).clamp(-48.0, 48.0);
        let pitch_ratio = 2.0_f64.powf(semitones as f64 / 12.0);
        let target = (base_sr_ratio * pitch_ratio).clamp(0.05, 16.0);
        if duration_samples <= 1 {
            self.step_frames = target;
            self.slide_remaining = 0;
        } else {
            self.slide_target_step = target;
            self.slide_remaining = duration_samples;
        }
    }

    pub fn note_off(&mut self) {
        if self.active {
            self.releasing = true;
        }
    }

    #[inline(always)]
    pub fn render(&mut self, sample: &SampleData) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let max_idx = sample.frame_count().saturating_sub(1);
        if max_idx == 0 {
            self.active = false;
            return (0.0, 0.0);
        }

        let pos = self.position;
        if pos < self.start_frame || pos > self.end_frame {
            self.active = false;
            return (0.0, 0.0);
        }

        let (l, r) = if !self.preserve_pitch || (self.stretch_rate - 1.0).abs() < 0.005 {
            let idx0 = (pos as usize).min(max_idx);
            let idx1 = (idx0 + 1).min(max_idx);
            let frac = (pos - idx0 as f64) as f32;
            (
                sample.samples_l[idx0] + (sample.samples_l[idx1] - sample.samples_l[idx0]) * frac,
                sample.samples_r[idx0] + (sample.samples_r[idx1] - sample.samples_r[idx0]) * frac,
            )
        } else {
            // Zero-allocation dual-head Hann-windowed pitch-preserving granular time-stretch.
            // Each head advances at EXACTLY 1.0x pitch rate (`step_frames`) while it is audible,
            // and silently jumps back to the stretched anchor `self.position` when its Hann
            // window hits zero. This eliminates the pitch-shift bug completely.
            let g_len = self.grain_len.max(128.0);
            let dir = if self.reverse { -1.0 } else { 1.0 };
            let prev_phase = self.grain_phase;
            let phase_a = prev_phase;

            let pos_a = self.head_a_pos.clamp(self.start_frame, self.end_frame);
            let pos_b = self.head_b_pos.clamp(self.start_frame, self.end_frame);

            let win_a = 0.5 - 0.5 * (phase_a as f32 * std::f32::consts::TAU).cos();
            let win_b = 1.0 - win_a;

            let ia0 = (pos_a as usize).min(max_idx);
            let ia1 = (ia0 + 1).min(max_idx);
            let fa = (pos_a - ia0 as f64) as f32;
            let la = sample.samples_l[ia0] + (sample.samples_l[ia1] - sample.samples_l[ia0]) * fa;
            let ra = sample.samples_r[ia0] + (sample.samples_r[ia1] - sample.samples_r[ia0]) * fa;

            let ib0 = (pos_b as usize).min(max_idx);
            let ib1 = (ib0 + 1).min(max_idx);
            let fb = (pos_b - ib0 as f64) as f32;
            let lb = sample.samples_l[ib0] + (sample.samples_l[ib1] - sample.samples_l[ib0]) * fb;
            let rb = sample.samples_r[ib0] + (sample.samples_r[ib1] - sample.samples_r[ib0]) * fb;

            // Advance both heads at exact original pitch speed.
            self.head_a_pos += dir * self.step_frames;
            self.head_b_pos += dir * self.step_frames;

            let next_phase = prev_phase + self.step_frames / g_len;
            if next_phase >= 1.0 {
                // Head A window just hit zero -> WSOLA phase-aligned re-anchor to match Head B.
                self.head_a_pos = wsola_align_anchor(
                    sample,
                    self.position,
                    self.head_b_pos,
                    self.start_frame,
                    self.end_frame,
                );
                self.grain_phase = next_phase - 1.0;
            } else {
                if prev_phase < 0.5 && next_phase >= 0.5 {
                    // Head B window just hit zero -> WSOLA phase-aligned re-anchor to match Head A.
                    self.head_b_pos = wsola_align_anchor(
                        sample,
                        self.position,
                        self.head_a_pos,
                        self.start_frame,
                        self.end_frame,
                    );
                }
                self.grain_phase = next_phase;
            }

            (la * win_a + lb * win_b, ra * win_a + rb * win_b)
        };

        // 2ms anti-click fade in/out at trim edges
        let fade_in = if self.age_samples < self.fade_in_samples {
            self.age_samples as f32 / self.fade_in_samples.max(1) as f32
        } else {
            1.0
        };
        let dist_to_end = if self.reverse {
            pos - self.start_frame
        } else {
            self.end_frame - pos
        };
        let fade_out_frames = (self.step_frames * 32.0).max(1.0);
        let edge_fade = (dist_to_end / fade_out_frames).clamp(0.0, 1.0) as f32;

        let env = if self.releasing {
            self.release_env *= self.release_coeff;
            let out = self.env_val * self.release_env;
            if out < 1e-4 {
                self.active = false;
                return (0.0, 0.0);
            }
            out
        } else {
            match self.env_stage {
                0 => {
                    self.env_val += self.attack_step;
                    if self.env_val >= 1.0 {
                        self.env_val = 1.0;
                        self.env_stage = 1;
                    }
                }
                1 => {
                    self.env_val =
                        self.sustain_level + (self.env_val - self.sustain_level) * self.decay_coeff;
                    if (self.env_val - self.sustain_level).abs() < 1e-4 {
                        self.env_val = self.sustain_level;
                        self.env_stage = 2;
                    }
                }
                _ => {}
            }
            self.env_val
        };

        let mut clip_env = 1.0_f32;
        if self.clip_total_samples > 0 {
            let elapsed = self.clip_elapsed_samples;
            if self.clip_fade_in_samples > 0 && elapsed < self.clip_fade_in_samples {
                let t = (elapsed as f32 / self.clip_fade_in_samples as f32).clamp(0.0, 1.0);
                clip_env *= (t * std::f32::consts::FRAC_PI_2).sin();
            }
            if self.clip_fade_out_samples > 0 {
                let fade_out_start = self
                    .clip_total_samples
                    .saturating_sub(self.clip_fade_out_samples);
                if elapsed >= fade_out_start {
                    let rem = self.clip_total_samples.saturating_sub(elapsed);
                    let t = (rem as f32 / self.clip_fade_out_samples as f32).clamp(0.0, 1.0);
                    clip_env *= (t * std::f32::consts::FRAC_PI_2).sin();
                }
            }
            self.clip_elapsed_samples = self.clip_elapsed_samples.saturating_add(1);
        }

        let gain = self.velocity * fade_in * edge_fade * env * clip_env;
        self.age_samples = self.age_samples.saturating_add(1);

        if self.slide_remaining > 0 {
            let step = (self.slide_target_step - self.step_frames) / self.slide_remaining as f64;
            self.step_frames = (self.step_frames + step).clamp(0.05, 16.0);
            self.slide_remaining -= 1;
        }

        let adv = self.step_frames * self.stretch_rate as f64;
        if self.reverse {
            self.position -= adv;
            if self.loop_enabled && !self.releasing && self.position < self.loop_start_frame {
                let loop_len = (self.loop_end_frame - self.loop_start_frame).max(1.0);
                while self.position < self.loop_start_frame {
                    self.position += loop_len;
                }
            } else if self.position < self.start_frame {
                self.active = false;
            }
        } else {
            self.position += adv;
            if self.loop_enabled && !self.releasing && self.position > self.loop_end_frame {
                let loop_len = (self.loop_end_frame - self.loop_start_frame).max(1.0);
                while self.position > self.loop_end_frame {
                    self.position -= loop_len;
                }
            } else if self.position > self.end_frame {
                self.active = false;
            }
        }

        (sanitize(l * gain), sanitize(r * gain))
    }
}

/// Zero-allocation coarse-to-fine WSOLA micro-alignment: searches a ±768-sample window
/// (~16 ms at 48 kHz, covering down to ~62 Hz fundamentals) around `target_pos` using a
/// fast coarse NCC pass (step 4) followed by a 1-sample fine refinement pass (±4 samples).
/// Runs only once per half-grain (~35 ms), drastically reducing choppy phase-cancellation
/// on vocals, bass, and melodic loops.
#[inline]
fn wsola_align_anchor(
    sample: &SampleData,
    target_pos: f64,
    ref_pos: f64,
    start_frame: f64,
    end_frame: f64,
) -> f64 {
    const SEARCH_RADIUS: isize = 768;
    const COARSE_STEP: isize = 4;
    const CORR_LEN: usize = 64;
    const CORR_STEP: usize = 2;

    let frames = sample.frame_count();
    let span = CORR_LEN * CORR_STEP;
    if frames <= span + 4 {
        return target_pos.clamp(start_frame, end_frame);
    }
    let max_idx = frames - 1;
    let ref_i = (ref_pos as usize).min(max_idx.saturating_sub(span));
    let tgt_i = (target_pos as isize).clamp(0, max_idx as isize);
    let min_i = (start_frame as isize).max(0);
    let max_valid = ((end_frame as isize).min(max_idx as isize) - span as isize).max(min_i);

    let lo = (tgt_i - SEARCH_RADIUS).max(min_i);
    let hi = (tgt_i + SEARCH_RADIUS).min(max_valid);
    if lo >= hi {
        return target_pos.clamp(start_frame, end_frame);
    }

    // Precompute reference window energy once for true Normalized Cross-Correlation (NCC).
    let mut ref_energy = 0.0_f32;
    let mut k = 0usize;
    while k < span {
        let a = (sample.samples_l[ref_i + k] + sample.samples_r[ref_i + k]) * 0.5;
        ref_energy += a * a;
        k += CORR_STEP;
    }
    let ref_norm = ref_energy.sqrt();
    if ref_norm < 1e-4 {
        return target_pos.clamp(start_frame, end_frame);
    }

    let score_at = |ci: usize, cand: isize| -> f32 {
        let mut dot = 0.0_f32;
        let mut cand_energy = 0.0_f32;
        let mut k = 0usize;
        while k < span {
            let a = (sample.samples_l[ref_i + k] + sample.samples_r[ref_i + k]) * 0.5;
            let b = (sample.samples_l[ci + k] + sample.samples_r[ci + k]) * 0.5;
            dot += a * b;
            cand_energy += b * b;
            k += CORR_STEP;
        }
        let ncc = dot / (ref_norm * cand_energy.sqrt() + 1e-5);
        let dist = (cand - tgt_i).unsigned_abs() as f32 / SEARCH_RADIUS as f32;
        ncc - dist * 0.06
    };

    // Pass 1: coarse search (step 4)
    let mut best_idx = tgt_i.clamp(lo, hi);
    let mut best_score = f32::NEG_INFINITY;
    let mut cand = lo;
    while cand <= hi {
        let s = score_at(cand as usize, cand);
        if s > best_score {
            best_score = s;
            best_idx = cand;
        }
        cand += COARSE_STEP;
    }

    // Pass 2: 1-sample fine refinement around best coarse match
    let fine_lo = (best_idx - COARSE_STEP).max(lo);
    let fine_hi = (best_idx + COARSE_STEP).min(hi);
    let mut f_cand = fine_lo;
    while f_cand <= fine_hi {
        let s = score_at(f_cand as usize, f_cand);
        if s > best_score {
            best_score = s;
            best_idx = f_cand;
        }
        f_cand += 1;
    }

    (best_idx as f64).clamp(start_frame, end_frame)
}

#[derive(Clone, Debug)]
pub enum SampleLoadPurpose {
    Preview,
    AddChannel,
    AddPlaylistAudioClip { track_idx: usize, start_tick: u32 },
    ReloadChannel { channel_idx: usize },
    ReloadAudioClip { clip_id: u64 },
}

pub struct SampleLoadRequest {
    pub path: PathBuf,
    pub purpose: SampleLoadPurpose,
}

pub struct SampleLoadResult {
    pub path: PathBuf,
    pub purpose: SampleLoadPurpose,
    pub data: Result<Arc<SampleData>, String>,
}

/// Dedicated background worker thread for WAV decoding so neither the UI nor audio thread blocks.
pub struct SampleLoader {
    tx: Sender<SampleLoadRequest>,
    rx: Receiver<SampleLoadResult>,
}

impl SampleLoader {
    pub fn spawn() -> Self {
        let (req_tx, req_rx) = crossbeam_channel::unbounded::<SampleLoadRequest>();
        let (res_tx, res_rx) = crossbeam_channel::unbounded::<SampleLoadResult>();

        let _ = thread::Builder::new()
            .name("jam-sample-loader".to_string())
            .spawn(move || {
                while let Ok(req) = req_rx.recv() {
                    let result = decode_audio_file(&req.path).map(Arc::new);
                    let _ = res_tx.send(SampleLoadResult {
                        path: req.path,
                        purpose: req.purpose,
                        data: result,
                    });
                }
            });

        Self {
            tx: req_tx,
            rx: res_rx,
        }
    }

    pub fn request(&self, path: PathBuf, purpose: SampleLoadPurpose) {
        let _ = self.tx.send(SampleLoadRequest { path, purpose });
    }

    pub fn try_recv(&self) -> Option<SampleLoadResult> {
        self.rx.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::WavWriter;
    use std::f32::consts::TAU;

    fn temp_wav_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("jam_test_{name}_{}.wav", std::process::id()))
    }

    #[test]
    fn decode_wav_16bit_mono_24bit_stereo_and_32bit_float() {
        // 16-bit mono
        let p16 = temp_wav_path("16m");
        {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: 44100,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            };
            let mut w = WavWriter::create(&p16, spec).unwrap();
            for i in 0..512 {
                let s = ((i as f32 / 44100.0) * 440.0 * TAU).sin();
                w.write_sample((s * i16::MAX as f32) as i16).unwrap();
            }
            w.finalize().unwrap();
        }
        let d16 = decode_wav_file(&p16).unwrap();
        assert_eq!(d16.frame_count(), 512);
        assert_eq!(d16.sample_rate, 44100);
        assert!((d16.samples_l[10] - d16.samples_r[10]).abs() < 1e-6);
        let _ = std::fs::remove_file(&p16);

        // 24-bit stereo
        let p24 = temp_wav_path("24s");
        {
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 24,
                sample_format: SampleFormat::Int,
            };
            let mut w = WavWriter::create(&p24, spec).unwrap();
            for i in 0..256 {
                let l = ((i as f32 / 256.0) * 2.0 - 1.0) * 0.5;
                let r = -l;
                w.write_sample((l * 8_388_607.0) as i32).unwrap();
                w.write_sample((r * 8_388_607.0) as i32).unwrap();
            }
            w.finalize().unwrap();
        }
        let d24 = decode_wav_file(&p24).unwrap();
        assert_eq!(d24.frame_count(), 256);
        assert_eq!(d24.sample_rate, 48000);
        assert!((d24.samples_l[0] + 0.5).abs() < 0.01);
        assert!((d24.samples_r[0] - 0.5).abs() < 0.01);
        let _ = std::fs::remove_file(&p24);

        // 32-bit float stereo
        let p32 = temp_wav_path("32f");
        {
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 32,
                sample_format: SampleFormat::Float,
            };
            let mut w = WavWriter::create(&p32, spec).unwrap();
            for i in 0..128 {
                let v = (i as f32 / 128.0) * 0.8;
                w.write_sample(v).unwrap();
                w.write_sample(-v).unwrap();
            }
            w.finalize().unwrap();
        }
        let d32 = decode_wav_file(&p32).unwrap();
        assert_eq!(d32.frame_count(), 128);
        assert!((d32.samples_l[64] - 0.4).abs() < 1e-4);
        let _ = std::fs::remove_file(&p32);
    }

    #[test]
    fn sampler_voice_supports_pitch_trim_and_reverse() {
        let len = 4000;
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let data = SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        };

        // Forward normal
        let mut v_fwd =
            SamplerVoice::trigger(0, &data, 0.0, 60, 0.25, 0.75, false, 1.0, 48000.0).unwrap();
        let mut fwd_out = Vec::new();
        while v_fwd.active {
            fwd_out.push(v_fwd.render(&data).0);
        }
        assert!(fwd_out.len() > 1900 && fwd_out.len() < 2100);
        // After fade-in ramp rises from ~0.25 toward ~0.75
        assert!(fwd_out[200] < fwd_out[1600]);

        // Pitch +12 semitones -> half length
        let mut v_hi =
            SamplerVoice::trigger(0, &data, 12.0, 60, 0.25, 0.75, false, 1.0, 48000.0).unwrap();
        let mut hi_count = 0usize;
        while v_hi.active {
            v_hi.render(&data);
            hi_count += 1;
        }
        assert!(
            (hi_count as f32 - fwd_out.len() as f32 * 0.5).abs() < 30.0,
            "Expected half length for +12st, got {hi_count} vs {}",
            fwd_out.len()
        );

        // Reverse -> falls from ~0.75 toward ~0.25
        let mut v_rev =
            SamplerVoice::trigger(0, &data, 0.0, 60, 0.25, 0.75, true, 1.0, 48000.0).unwrap();
        let mut rev_out = Vec::new();
        while v_rev.active {
            rev_out.push(v_rev.render(&data).0);
        }
        assert!(rev_out[200] > rev_out[1600]);
    }

    #[test]
    fn sampler_voice_time_stretch_changes_duration_preserving_bounds() {
        let len = 8000usize;
        let sr = 48000.0_f32;
        let sine: Vec<f32> = (0..len)
            .map(|i| ((i as f32 / sr) * 220.0 * TAU).sin() * 0.7)
            .collect();
        let data = SampleData {
            name: "sine".to_string(),
            sample_rate: 48000,
            samples_l: sine.clone(),
            samples_r: sine,
        };

        let run_with_stretch = |rate: f32| -> (usize, bool) {
            let mut v =
                SamplerVoice::trigger(0, &data, 0.0, 60, 0.0, 1.0, false, 1.0, sr).unwrap();
            v.set_stretch_rate(rate);
            v.set_preserve_pitch(true);
            let mut count = 0usize;
            let mut all_finite = true;
            while v.active && count < 40_000 {
                let (l, r) = v.render(&data);
                if !l.is_finite() || !r.is_finite() || l.abs() > 1.5 || r.abs() > 1.5 {
                    all_finite = false;
                }
                count += 1;
            }
            (count, all_finite)
        };

        let (n_norm, ok_norm) = run_with_stretch(1.0);
        let (n_slow, ok_slow) = run_with_stretch(0.5);
        let (n_fast, ok_fast) = run_with_stretch(2.0);
        assert!(ok_norm && ok_slow && ok_fast);
        assert!(
            (n_slow as f32 / n_norm as f32 - 2.0).abs() < 0.08,
            "Expected ~2x duration at 0.5x stretch, got {n_slow} vs {n_norm}"
        );
        assert!(
            (n_fast as f32 / n_norm as f32 - 0.5).abs() < 0.08,
            "Expected ~0.5x duration at 2.0x stretch, got {n_fast} vs {n_norm}"
        );
    }

    #[test]
    fn sampler_voice_time_stretch_preserves_pitch() {
        let sr = 48000.0_f32;
        let len = 48000usize; // 1.0 sec of 220 Hz sine
        let sine: Vec<f32> = (0..len)
            .map(|i| ((i as f32 / sr) * 220.0 * TAU).sin() * 0.7)
            .collect();
        let data = SampleData {
            name: "sine220".to_string(),
            sample_rate: 48000,
            samples_l: sine.clone(),
            samples_r: sine,
        };

        let measure_freq = |rate: f32| -> f32 {
            let mut v =
                SamplerVoice::trigger(0, &data, 0.0, 60, 0.0, 1.0, false, 1.0, sr).unwrap();
            v.set_stretch_rate(rate);
            v.set_preserve_pitch(true);
            let mut prev = 0.0_f32;
            let mut crossings = 0usize;
            let total = 12000usize; // 0.25 sec window
            for _ in 0..total {
                let s = v.render(&data).0;
                if prev <= 0.0 && s > 0.0 {
                    crossings += 1;
                }
                prev = s;
            }
            crossings as f32 / (total as f32 / sr)
        };

        for rate in [0.5_f32, 1.0, 1.5, 2.0] {
            let hz = measure_freq(rate);
            assert!(
                (hz - 220.0).abs() < 18.0,
                "Expected ~220 Hz at stretch_rate={rate}, got {hz} Hz"
            );
        }
    }

    #[test]
    fn sampler_voice_sustain_loop_wraps_and_releases() {
        let sr = 48000.0_f32;
        let frames = 1000usize;
        let samples: Vec<f32> = (0..frames).map(|i| (i as f32 * 0.1).sin()).collect();
        let data = SampleData {
            name: "loop_test".to_string(),
            samples_l: samples.clone(),
            samples_r: samples,
            sample_rate: sr as u32,
        };
        let mut v =
            SamplerVoice::trigger(0, &data, 0.0, 60, 0.0, 1.0, false, 1.0, sr).unwrap();
        v.configure_adsr_loop(frames, 0.002, 0.02, 0.8, 0.01, true, 0.2, 0.6, sr);
        // Advance far beyond sample length while held
        for _ in 0..3000 {
            let (l, r) = v.render(&data);
            assert!(l.is_finite() && r.is_finite());
        }
        assert!(v.active, "Looped sampler voice should remain active while held");
        v.note_off();
        for _ in 0..4000 {
            v.render(&data);
        }
        assert!(!v.active, "Looped sampler voice should deactivate after release");
    }
}
