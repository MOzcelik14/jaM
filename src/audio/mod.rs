pub mod analysis;
pub mod command;
pub mod engine;
pub mod export;
pub mod extra_instruments;
pub mod input_rec;
pub mod midi_in;
pub mod sampler;
pub mod synth;

use crate::audio::command::{
    AudioChannelConfig, AudioCommand, AudioPatternData, AudioPlaylistData, AudioTelemetry,
    RetiredAudioData,
};
use crate::audio::engine::AudioEngineState;
use crate::dsp::FxProcessor;
use crate::model::{ProjectState, FX_SLOTS_PER_TRACK, MAX_BLOCK_SIZE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const CMD_QUEUE_CAP: usize = 2048;
const GC_QUEUE_CAP: usize = 2048;

/// High-level audio engine handle owned by the UI thread.
pub struct AudioEngine {
    stream: Option<Stream>,
    cmd_tx: HeapProd<AudioCommand>,
    gc_rx: HeapCons<RetiredAudioData>,
    pub telemetry: Arc<AudioTelemetry>,
    pub status_message: String,
    pub sample_rate: f32,
}

impl AudioEngine {
    pub fn start(project: &ProjectState) -> Self {
        let telemetry = Arc::new(AudioTelemetry::new());
        let (cmd_tx, cmd_rx) = HeapRb::<AudioCommand>::new(CMD_QUEUE_CAP).split();
        let (gc_tx, gc_rx) = HeapRb::<RetiredAudioData>::new(GC_QUEUE_CAP).split();

        let mut engine = Self {
            stream: None,
            cmd_tx,
            gc_rx,
            telemetry,
            status_message: "Initializing audio...".to_string(),
            sample_rate: 48000.0,
        };

        engine.open_stream(cmd_rx, gc_tx, project);
        engine
    }

    pub fn list_output_devices() -> Vec<String> {
        let host = cpal::default_host();
        let Ok(devs) = host.output_devices() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for d in devs {
            if let Ok(name) = d.name() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub fn reconnect(&mut self, project: &ProjectState) {
        self.reconnect_with_prefs(project, None, None);
    }

    pub fn reconnect_with_prefs(
        &mut self,
        project: &ProjectState,
        preferred_device: Option<&str>,
        preferred_buffer_size: Option<u32>,
    ) {
        // Drop previous stream cleanly before creating a fresh one.
        self.stream = None;
        self.drain_gc();
        let (cmd_tx, cmd_rx) = HeapRb::<AudioCommand>::new(CMD_QUEUE_CAP).split();
        let (gc_tx, gc_rx) = HeapRb::<RetiredAudioData>::new(GC_QUEUE_CAP).split();
        self.cmd_tx = cmd_tx;
        self.gc_rx = gc_rx;
        self.telemetry.audio_error.store(false, Ordering::Relaxed);
        self.telemetry.audio_running.store(false, Ordering::Relaxed);
        self.open_stream_with_prefs(cmd_rx, gc_tx, project, preferred_device, preferred_buffer_size);
    }

    fn open_stream(
        &mut self,
        cmd_rx: HeapCons<AudioCommand>,
        gc_tx: HeapProd<RetiredAudioData>,
        project: &ProjectState,
    ) {
        self.open_stream_with_prefs(cmd_rx, gc_tx, project, None, None);
    }

    fn open_stream_with_prefs(
        &mut self,
        cmd_rx: HeapCons<AudioCommand>,
        gc_tx: HeapProd<RetiredAudioData>,
        project: &ProjectState,
        preferred_device: Option<&str>,
        preferred_buffer_size: Option<u32>,
    ) {
        let host = cpal::default_host();
        let picked = preferred_device.and_then(|target| {
            host.output_devices()
                .ok()?
                .find(|d| d.name().ok().as_deref() == Some(target))
        });
        let Some(device) = picked.or_else(|| host.default_output_device()) else {
            self.telemetry.audio_running.store(false, Ordering::Relaxed);
            self.telemetry.audio_error.store(true, Ordering::Relaxed);
            self.status_message = "No audio output device found".to_string();
            return;
        };

        let device_name = device
            .name()
            .unwrap_or_else(|_| "Default Output".to_string());

        let supported = match device.default_output_config() {
            Ok(cfg) => cfg,
            Err(err) => {
                self.telemetry.audio_running.store(false, Ordering::Relaxed);
                self.telemetry.audio_error.store(true, Ordering::Relaxed);
                self.status_message = format!("Audio config error: {err}");
                return;
            }
        };

        let sample_format = supported.sample_format();
        let mut config: StreamConfig = supported.into();
        if let Some(buf_frames) = preferred_buffer_size.filter(|&b| b >= 64 && b <= 4096) {
            config.buffer_size = cpal::BufferSize::Fixed(buf_frames);
        }
        let sample_rate = config.sample_rate.0.max(8000) as f32;
        let channels = (config.channels as usize).max(1);

        self.sample_rate = sample_rate;
        self.telemetry
            .actual_sample_rate
            .store(config.sample_rate.0, Ordering::Relaxed);
        self.telemetry
            .actual_channels
            .store(channels as u32, Ordering::Relaxed);

        let mut state = AudioEngineState::new(sample_rate, cmd_rx, gc_tx, self.telemetry.clone());
        // Pre-allocate scratch output buffers outside the real-time callback.
        let mut scratch_l = vec![0.0_f32; MAX_BLOCK_SIZE];
        let mut scratch_r = vec![0.0_f32; MAX_BLOCK_SIZE];

        let err_tel = self.telemetry.clone();
        let err_fn = move |_err| {
            err_tel.audio_running.store(false, Ordering::Relaxed);
            err_tel.audio_error.store(true, Ordering::Relaxed);
        };

        let build_res = match sample_format {
            SampleFormat::F32 => device.build_output_stream(
                &config,
                move |data: &mut [f32], _| {
                    render_interleaved(
                        &mut state,
                        &mut scratch_l,
                        &mut scratch_r,
                        data,
                        channels,
                        |s| s,
                    );
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                &config,
                move |data: &mut [i16], _| {
                    render_interleaved(
                        &mut state,
                        &mut scratch_l,
                        &mut scratch_r,
                        data,
                        channels,
                        |s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16,
                    );
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_output_stream(
                &config,
                move |data: &mut [u16], _| {
                    render_interleaved(
                        &mut state,
                        &mut scratch_l,
                        &mut scratch_r,
                        data,
                        channels,
                        |s| ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16,
                    );
                },
                err_fn,
                None,
            ),
            other => {
                self.telemetry.audio_running.store(false, Ordering::Relaxed);
                self.telemetry.audio_error.store(true, Ordering::Relaxed);
                self.status_message = format!("Unsupported sample format: {other:?}");
                return;
            }
        };

        let stream = match build_res {
            Ok(s) => s,
            Err(err) => {
                self.telemetry.audio_running.store(false, Ordering::Relaxed);
                self.telemetry.audio_error.store(true, Ordering::Relaxed);
                self.status_message = format!("Stream init failed: {err}");
                return;
            }
        };

        if let Err(err) = stream.play() {
            self.telemetry.audio_running.store(false, Ordering::Relaxed);
            self.telemetry.audio_error.store(true, Ordering::Relaxed);
            self.status_message = format!("Audio play failed: {err}");
            return;
        }

        self.stream = Some(stream);
        self.telemetry.audio_running.store(true, Ordering::Relaxed);
        self.telemetry.audio_error.store(false, Ordering::Relaxed);
        self.status_message = format!("{device_name} ({} Hz, {} ch)", config.sample_rate.0, channels);

        self.sync_full_project(project);
    }

    pub fn send(&mut self, cmd: AudioCommand) -> bool {
        self.cmd_tx.try_push(cmd).is_ok()
    }

    /// Reclaims retired heap objects pushed by the audio thread so deallocation happens on UI thread.
    pub fn drain_gc(&mut self) {
        while let Some(retired) = self.gc_rx.try_pop() {
            drop(retired);
        }
    }

    pub fn sync_full_project(&mut self, project: &ProjectState) {
        self.send(AudioCommand::SetBpm(project.bpm));
        self.send(AudioCommand::SetSwing(project.swing));
        self.send(AudioCommand::SetPlayMode(project.play_mode));
        self.send(AudioCommand::SetActivePattern(project.active_pattern));
        self.send(AudioCommand::SetChannelCount(project.channels.len()));
        for (idx, ch) in project.channels.iter().enumerate() {
            self.send(AudioCommand::SetChannelConfig {
                channel_idx: idx,
                config: AudioChannelConfig::from_channel(ch),
            });
        }
        self.send(AudioCommand::ClearAllPatterns);
        for (idx, pat) in project.patterns.iter().enumerate() {
            self.send(AudioCommand::UpdatePatternSnapshot {
                pattern_idx: idx,
                data: Box::new(AudioPatternData::from_pattern(pat)),
            });
        }
        self.send(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&project.playlist)),
        });
        for (t_idx, track) in project.mixer.tracks.iter().enumerate() {
            self.send(AudioCommand::SetMixerTrack {
                track_idx: t_idx,
                volume: track.volume,
                pan: track.pan,
                mute: track.mute,
                solo: track.solo,
            });
            self.send(AudioCommand::SetMixerRouting {
                track_idx: t_idx,
                sidechain_source: track.sidechain_source,
                sidechain_amount: track.sidechain_amount,
                send_target: track.send_target,
                send_amount: track.send_amount,
                send2_target: track.send2_target,
                send2_amount: track.send2_amount,
            });
            for slot_idx in 0..FX_SLOTS_PER_TRACK {
                let cfg = &track.fx_slots[slot_idx];
                self.send(AudioCommand::SetFxProcessor {
                    track_idx: t_idx,
                    slot_idx,
                    enabled: cfg.enabled,
                    processor: Box::new(FxProcessor::from_config(cfg, self.sample_rate)),
                });
            }
        }
    }

    pub fn sync_pattern(&mut self, pattern_idx: usize, project: &ProjectState) {
        if let Some(pat) = project.patterns.get(pattern_idx) {
            self.send(AudioCommand::UpdatePatternSnapshot {
                pattern_idx,
                data: Box::new(AudioPatternData::from_pattern(pat)),
            });
        }
    }

    pub fn sync_channel(&mut self, channel_idx: usize, project: &ProjectState) {
        if let Some(ch) = project.channels.get(channel_idx) {
            self.send(AudioCommand::SetChannelConfig {
                channel_idx,
                config: AudioChannelConfig::from_channel(ch),
            });
        }
    }

    pub fn sync_playlist(&mut self, project: &ProjectState) {
        self.send(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&project.playlist)),
        });
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stream = None;
        self.drain_gc();
    }
}

/// Hard real-time callback helper: renders stereo chunks into interleaved host output buffer.
fn render_interleaved<T: Copy>(
    state: &mut AudioEngineState,
    scratch_l: &mut [f32],
    scratch_r: &mut [f32],
    out: &mut [T],
    channels: usize,
    convert: impl Fn(f32) -> T,
) {
    let start = Instant::now();
    let total_frames = out.len() / channels.max(1);
    let mut frame_offset = 0;

    while frame_offset < total_frames {
        let chunk = (total_frames - frame_offset).min(scratch_l.len());
        let l = &mut scratch_l[..chunk];
        let r = &mut scratch_r[..chunk];
        state.process_block(l, r);

        for i in 0..chunk {
            let base = (frame_offset + i) * channels;
            match channels {
                1 => {
                    out[base] = convert((l[i] + r[i]) * 0.5);
                }
                2 => {
                    out[base] = convert(l[i]);
                    out[base + 1] = convert(r[i]);
                }
                n => {
                    out[base] = convert(l[i]);
                    out[base + 1] = convert(r[i]);
                    for ch in 2..n {
                        out[base + ch] = convert(0.0);
                    }
                }
            }
        }
        frame_offset += chunk;
    }

    let elapsed = start.elapsed().as_secs_f32();
    let budget = (total_frames as f32) / state.sample_rate.max(8000.0);
    if budget > 0.0 {
        let load = (elapsed / budget).clamp(0.0, 2.0);
        let prev = state.telemetry.cpu_load();
        state.telemetry.set_cpu_load(prev * 0.85 + load * 0.15);
    }
}
