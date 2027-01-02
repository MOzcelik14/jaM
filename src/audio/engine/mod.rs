mod sequencer;

use crate::audio::command::{
    AudioChannelConfig, AudioCommand, AudioInstrumentConfig, AudioPatternData,
    AudioPlaylistClipKind, AudioPlaylistData, AudioTelemetry, RetiredAudioData, SampleData,
};
use crate::audio::sampler::SamplerVoice;
use crate::audio::synth::{Voice, VoiceSlot};
use crate::dsp::{pan_gains, sanitize, soft_clip, FxProcessor, OnePoleSmoother};
use crate::model::{
    eval_automation_curve, AutomationTarget, PlayMode, DEFAULT_BPM, FX_SLOTS_PER_TRACK,
    MAX_BLOCK_SIZE, MAX_BPM, MAX_CHANNELS, MAX_PATTERNS, MAX_SAMPLES, MAX_VOICES, MIN_BPM, PPQ,
    TICKS_PER_BAR, TICKS_PER_STEP, TOTAL_MIXER_TRACKS,
};
use ringbuf::traits::{Consumer, Producer};
use ringbuf::{HeapCons, HeapProd};
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
struct AudioClipTrigger {
    clip_id: u64,
    sample_id: usize,
    mixer_track: usize,
    gain: f32,
    pitch_semitones: f32,
    reverse: bool,
    stretch_rate: f32,
    stretch_mode: crate::model::StretchMode,
    offset_secs: f64,
    elapsed_samples: u64,
    total_samples: u64,
    fade_in_samples: u64,
    fade_out_samples: u64,
    duration_samples: Option<u64>,
}

impl AudioClipTrigger {
    const EMPTY: Self = Self {
        clip_id: 0,
        sample_id: 0,
        mixer_track: 0,
        gain: 1.0,
        pitch_semitones: 0.0,
        reverse: false,
        stretch_rate: 1.0,
        stretch_mode: crate::model::StretchMode::Resample,
        offset_secs: 0.0,
        elapsed_samples: 0,
        total_samples: 0,
        fade_in_samples: 0,
        fade_out_samples: 0,
        duration_samples: None,
    };
}

struct MixerTrackState {
    base_volume: f32,
    base_pan: f32,
    vol_smoother: OnePoleSmoother,
    pan_smoother: OnePoleSmoother,
    mute: bool,
    solo: bool,
    fx_enabled: [bool; FX_SLOTS_PER_TRACK],
    fx_processors: [Box<FxProcessor>; FX_SLOTS_PER_TRACK],
    sidechain_source: Option<usize>,
    sidechain_amount: f32,
    send_target: Option<usize>,
    send_amount: f32,
    send2_target: Option<usize>,
    send2_amount: f32,
    env: f32,
}

impl MixerTrackState {
    fn new(volume: f32, sample_rate: f32) -> Self {
        Self {
            base_volume: volume,
            base_pan: 0.0,
            vol_smoother: OnePoleSmoother::new(volume, 0.01, sample_rate),
            pan_smoother: OnePoleSmoother::new(0.0, 0.01, sample_rate),
            mute: false,
            solo: false,
            fx_enabled: [false; FX_SLOTS_PER_TRACK],
            fx_processors: std::array::from_fn(|_| Box::new(FxProcessor::Bypass)),
            sidechain_source: None,
            sidechain_amount: 0.0,
            send_target: None,
            send_amount: 0.0,
            send2_target: None,
            send2_amount: 0.0,
            env: 0.0,
        }
    }
}

/// Self-contained audio synthesis & mixing state owned exclusively by the audio thread
/// (or by an offline renderer thread during WAV export).
///
/// Hard real-time invariants inside `process_block` / `drain_commands`:
/// - Zero heap allocations.
/// - Zero heap deallocations (retired objects pushed to `gc_tx`).
/// - Zero mutex/rwlock acquisitions, file I/O, or logging.
pub struct AudioEngineState {
    pub sample_rate: f32,
    inv_sr: f32,
    cmd_rx: Option<HeapCons<AudioCommand>>,
    gc_tx: Option<HeapProd<RetiredAudioData>>,
    pub telemetry: Arc<AudioTelemetry>,

    // Transport
    pub is_playing: bool,
    pub play_mode: PlayMode,
    pub bpm: f32,
    pub swing: f32,
    pub active_pattern: usize,
    pub playhead_tick: f64,
    last_step_triggered: Option<usize>,

    // Channel config & smoothers
    channel_count: usize,
    channels: [AudioChannelConfig; MAX_CHANNELS],
    channel_vol_smoothers: [OnePoleSmoother; MAX_CHANNELS],
    channel_pan_smoothers: [OnePoleSmoother; MAX_CHANNELS],

    // Pre-allocated pattern, playlist, and sample tables
    patterns: [Option<Box<AudioPatternData>>; MAX_PATTERNS],
    playlist: Option<Box<AudioPlaylistData>>,
    samples: [Option<Arc<SampleData>>; MAX_SAMPLES],

    // Pre-allocated polyphonic voice pool (heap-backed to avoid stack bloat in debug builds)
    voices: Vec<VoiceSlot>,

    // Dedicated browser preview voice routed directly to Master
    preview_sample: Option<Arc<SampleData>>,
    preview_voice: Option<SamplerVoice>,

    // Mixer tracks (0 = Master, 1..=16 = Insert 1..16)
    mixer: [MixerTrackState; TOTAL_MIXER_TRACKS],

    // Pre-allocated stereo scratch buses (size MAX_BLOCK_SIZE each)
    bus_l: Vec<Vec<f32>>,
    bus_r: Vec<Vec<f32>>,

    // Zero-alloc 16-band logarithmic master spectrum analyzer
    spectrum_alpha: [f32; crate::audio::command::SPECTRUM_BANDS],
    spectrum_lp: [f32; crate::audio::command::SPECTRUM_BANDS],
    spectrum_env: [f32; crate::audio::command::SPECTRUM_BANDS],

    // Zero-alloc real-time Metronome & Count-In click synth
    metronome_enabled: bool,
    count_in_beats_remaining: u32,
    count_in_total_beats: u32,
    count_in_samples_accum: f64,
    metro_phase: f32,
    metro_freq: f32,
    metro_env: f32,
    last_metro_beat: Option<u32>,

    // Master safety limiter & smoothed momentary loudness (LUFS approx)
    limiter_enabled: bool,
    limiter_ceiling: f32,
    lufs_mean_sq: f32,
}

impl AudioEngineState {
    pub fn new(
        sample_rate: f32,
        cmd_rx: HeapCons<AudioCommand>,
        gc_tx: HeapProd<RetiredAudioData>,
        telemetry: Arc<AudioTelemetry>,
    ) -> Self {
        let s = Self::build_core(sample_rate, Some(cmd_rx), Some(gc_tx), telemetry);
        s.telemetry
            .actual_sample_rate
            .store(sample_rate as u32, Ordering::Relaxed);
        s
    }

    pub fn new_offline(sample_rate: f32) -> Self {
        let telemetry = Arc::new(AudioTelemetry::new());
        Self::build_core(sample_rate, None, None, telemetry)
    }

    fn build_core(
        sample_rate: f32,
        cmd_rx: Option<HeapCons<AudioCommand>>,
        gc_tx: Option<HeapProd<RetiredAudioData>>,
        telemetry: Arc<AudioTelemetry>,
    ) -> Self {
        let sr = sample_rate.max(8000.0);
        let bus_l = (0..TOTAL_MIXER_TRACKS)
            .map(|_| vec![0.0_f32; MAX_BLOCK_SIZE])
            .collect();
        let bus_r = (0..TOTAL_MIXER_TRACKS)
            .map(|_| vec![0.0_f32; MAX_BLOCK_SIZE])
            .collect();
        let spectrum_alpha = std::array::from_fn(|b| {
            let fc = 45.0 * 340.0_f32.powf(b as f32 / (crate::audio::command::SPECTRUM_BANDS - 1) as f32);
            let fc_clamped = fc.min(sr * 0.44);
            1.0 - (-std::f32::consts::TAU * fc_clamped / sr).exp()
        });

        Self {
            sample_rate: sr,
            inv_sr: 1.0 / sr,
            cmd_rx,
            gc_tx,
            telemetry,
            is_playing: false,
            play_mode: PlayMode::Pattern,
            bpm: DEFAULT_BPM,
            swing: 0.0,
            active_pattern: 0,
            playhead_tick: 0.0,
            last_step_triggered: None,
            channel_count: 0,
            channels: [AudioChannelConfig::default(); MAX_CHANNELS],
            channel_vol_smoothers: std::array::from_fn(|_| OnePoleSmoother::new(0.8, 0.01, sr)),
            channel_pan_smoothers: std::array::from_fn(|_| OnePoleSmoother::new(0.0, 0.01, sr)),
            patterns: std::array::from_fn(|_| None),
            playlist: None,
            samples: std::array::from_fn(|_| None),
            voices: (0..MAX_VOICES).map(VoiceSlot::new).collect(),
            preview_sample: None,
            preview_voice: None,
            mixer: std::array::from_fn(|i| MixerTrackState::new(if i == 0 { 0.9 } else { 1.0 }, sr)),
            bus_l,
            bus_r,
            spectrum_alpha,
            spectrum_lp: [0.0; crate::audio::command::SPECTRUM_BANDS],
            spectrum_env: [0.0; crate::audio::command::SPECTRUM_BANDS],
            metronome_enabled: false,
            count_in_beats_remaining: 0,
            count_in_total_beats: 0,
            count_in_samples_accum: 0.0,
            metro_phase: 0.0,
            metro_freq: 1040.0,
            metro_env: 0.0,
            last_metro_beat: None,
            limiter_enabled: true,
            limiter_ceiling: 0.96,
            lufs_mean_sq: 0.0,
        }
    }

    #[inline(always)]
    fn retire(&mut self, item: RetiredAudioData) {
        if let Some(gc) = self.gc_tx.as_mut() {
            // If GC ring buffer were somehow full, we still avoid blocking; UI drains every frame.
            let _ = gc.try_push(item);
        }
    }

    /// Processes a discrete command immediately (used by offline renderer / tests).
    pub fn apply_command(&mut self, cmd: AudioCommand) {
        match cmd {
            AudioCommand::Play => {
                self.is_playing = true;
                self.count_in_beats_remaining = 0;
                self.telemetry.count_in_active.store(false, Ordering::Relaxed);
                self.last_step_triggered = None;
                self.last_metro_beat = None;
                self.telemetry.is_playing.store(true, Ordering::Relaxed);
                if self.play_mode == PlayMode::Song {
                    self.apply_song_automation(self.playhead_tick);
                    self.sync_active_song_audio_clips();
                }
            }
            AudioCommand::PlayWithCountIn { bars } => {
                let total_beats = (bars.clamp(1, 2) as u32) * 4;
                self.count_in_total_beats = total_beats;
                self.count_in_beats_remaining = total_beats;
                self.count_in_samples_accum = 0.0;
                self.is_playing = false;
                self.last_metro_beat = None;
                self.telemetry.count_in_active.store(true, Ordering::Relaxed);
                self.telemetry.count_in_beat.store(1, Ordering::Relaxed);
                // Immediately fire beat 1 accented click!
                self.metro_freq = 1520.0;
                self.metro_phase = 0.0;
                self.metro_env = 1.0;
            }
            AudioCommand::SetMetronome(enabled) => {
                self.metronome_enabled = enabled;
                if !enabled {
                    self.last_metro_beat = None;
                }
            }
            AudioCommand::SetMasterLimiter { enabled, ceiling_db } => {
                self.limiter_enabled = enabled;
                self.limiter_ceiling = 10.0_f32.powf(ceiling_db.clamp(-12.0, 0.0) / 20.0);
            }
            AudioCommand::Stop => {
                self.is_playing = false;
                self.count_in_beats_remaining = 0;
                self.telemetry.count_in_active.store(false, Ordering::Relaxed);
                self.playhead_tick = 0.0;
                self.last_step_triggered = None;
                self.last_metro_beat = None;
                self.release_all_voices();
                self.restore_base_parameters();
                self.telemetry.is_playing.store(false, Ordering::Relaxed);
                self.telemetry.set_playhead_tick(0.0);
                self.telemetry.current_step.store(0, Ordering::Relaxed);
            }
            AudioCommand::SetPlayMode(mode) => {
                self.play_mode = mode;
                self.playhead_tick = 0.0;
                self.last_step_triggered = None;
                self.release_all_voices();
                if mode == PlayMode::Pattern {
                    self.restore_base_parameters();
                }
                self.telemetry
                    .song_mode
                    .store(mode == PlayMode::Song, Ordering::Relaxed);
                if self.is_playing && mode == PlayMode::Song {
                    self.apply_song_automation(self.playhead_tick);
                    self.sync_active_song_audio_clips();
                }
            }
            AudioCommand::SetBpm(bpm) => {
                self.bpm = if bpm.is_finite() {
                    bpm.clamp(MIN_BPM, MAX_BPM)
                } else {
                    DEFAULT_BPM
                };
            }
            AudioCommand::SetSwing(swing) => {
                self.swing = if swing.is_finite() {
                    swing.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
            AudioCommand::SetActivePattern(idx) => {
                if idx < MAX_PATTERNS {
                    self.active_pattern = idx;
                    self.last_step_triggered = None;
                }
            }
            AudioCommand::SeekTick(tick) => {
                self.playhead_tick = tick.max(0.0);
                self.last_step_triggered = None;
                self.release_all_voices();
                self.telemetry.set_playhead_tick(self.playhead_tick as f32);
                if self.is_playing && self.play_mode == PlayMode::Song {
                    self.apply_song_automation(self.playhead_tick);
                    self.sync_active_song_audio_clips();
                }
            }
            AudioCommand::SetChannelCount(count) => {
                let c = count.min(MAX_CHANNELS);
                for i in c..MAX_CHANNELS {
                    self.channels[i].active = false;
                }
                self.channel_count = c;
            }
            AudioCommand::SetChannelConfig {
                channel_idx,
                config,
            } => {
                if channel_idx < MAX_CHANNELS {
                    let was_active = self.channels[channel_idx].active;
                    self.channels[channel_idx] = config;
                    if !was_active {
                        self.channel_vol_smoothers[channel_idx].snap(config.volume);
                        self.channel_pan_smoothers[channel_idx].snap(config.pan);
                    } else {
                        self.channel_vol_smoothers[channel_idx].set_target(config.volume);
                        self.channel_pan_smoothers[channel_idx].set_target(config.pan);
                    }
                    // Keep active PolySynth voices responsive to live knob tweaks
                    if let AudioInstrumentConfig::PolySynth {
                        waveform,
                        sustain,
                        filter_cutoff,
                        filter_res,
                        filter_env_amt,
                        unison_voices,
                        detune_cents,
                        sub_level,
                        lfo_rate_hz,
                        lfo_filter_amt,
                        lfo_pitch_amt,
                        ..
                    } = config.instrument
                    {
                        for slot in &mut self.voices {
                            if slot.channel_idx == channel_idx {
                                slot.mixer_track = config.mixer_track;
                                if let Voice::PolySynth(v) = &mut slot.voice {
                                    v.update_params(
                                        waveform,
                                        sustain,
                                        filter_cutoff,
                                        filter_res,
                                        filter_env_amt,
                                        unison_voices,
                                        detune_cents,
                                        sub_level,
                                        lfo_rate_hz,
                                        lfo_filter_amt,
                                        lfo_pitch_amt,
                                    );
                                }
                            }
                        }
                    } else {
                        for slot in &mut self.voices {
                            if slot.channel_idx == channel_idx {
                                slot.mixer_track = config.mixer_track;
                            }
                        }
                    }
                }
            }
            AudioCommand::TriggerNote {
                channel_idx,
                midi_note,
                velocity,
                duration_ticks,
            } => {
                let dur_samples = duration_ticks.map(|t| self.ticks_to_samples(t as f64));
                self.trigger_channel(channel_idx, midi_note, velocity, dur_samples);
            }
            AudioCommand::StopChannelNotes { channel_idx } => {
                for slot in &mut self.voices {
                    if slot.is_active() && slot.channel_idx == channel_idx {
                        slot.voice.note_off();
                    }
                }
            }
            AudioCommand::UpdatePatternSnapshot { pattern_idx, data } => {
                if pattern_idx < MAX_PATTERNS {
                    let old = self.patterns[pattern_idx].replace(data);
                    if let Some(prev) = old {
                        self.retire(RetiredAudioData::Pattern(prev));
                    }
                } else {
                    self.retire(RetiredAudioData::Pattern(data));
                }
            }
            AudioCommand::UpdatePlaylistSnapshot { data } => {
                let old = self.playlist.replace(data);
                if let Some(prev) = old {
                    self.retire(RetiredAudioData::Playlist(prev));
                }
                if self.is_playing && self.play_mode == PlayMode::Song {
                    self.apply_song_automation(self.playhead_tick);
                    self.reconcile_pattern_clip_voices();
                    self.sync_active_song_audio_clips();
                }
            }
            AudioCommand::SetMixerTrack {
                track_idx,
                volume,
                pan,
                mute,
                solo,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS {
                    let t = &mut self.mixer[track_idx];
                    let v = volume.clamp(0.0, 1.5);
                    let p = pan.clamp(-1.0, 1.0);
                    t.base_volume = v;
                    t.base_pan = p;
                    t.vol_smoother.set_target(v);
                    t.pan_smoother.set_target(p);
                    t.mute = mute;
                    t.solo = solo;
                }
            }
            AudioCommand::SetMasterVolume(volume) => {
                let v = volume.clamp(0.0, 1.5);
                self.mixer[0].base_volume = v;
                self.mixer[0].vol_smoother.set_target(v);
            }
            AudioCommand::SetFxSlotEnabled {
                track_idx,
                slot_idx,
                enabled,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_enabled[slot_idx] = enabled;
                }
            }
            AudioCommand::SetFxProcessor {
                track_idx,
                slot_idx,
                enabled,
                processor,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_enabled[slot_idx] = enabled;
                    let old = std::mem::replace(
                        &mut self.mixer[track_idx].fx_processors[slot_idx],
                        processor,
                    );
                    self.retire(RetiredAudioData::Fx(old));
                } else {
                    self.retire(RetiredAudioData::Fx(processor));
                }
            }
            AudioCommand::UpdateFxEq {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_eq(params);
                }
            }
            AudioCommand::UpdateFxFilter {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_filter(params);
                }
            }
            AudioCommand::UpdateFxDelay {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_delay(params);
                }
            }
            AudioCommand::UpdateFxReverb {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_reverb(params);
                }
            }
            AudioCommand::UpdateFxCompressor {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_compressor(params);
                }
            }
            AudioCommand::UpdateFxSaturation {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_saturation(params);
                }
            }
            AudioCommand::UpdateFxBitcrusher {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_bitcrusher(params);
                }
            }
            AudioCommand::UpdateFxChorus {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_chorus(params);
                }
            }
            AudioCommand::UpdateFxWidener {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx].update_widener(params);
                }
            }
            AudioCommand::UpdateFxGate {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_gate(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxTransient {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_transient(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxGrossBeat {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_gross_beat(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxPhaser {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_phaser(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxFlanger {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_flanger(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxAutoPan {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_auto_pan(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxRingMod {
                track_idx,
                slot_idx,
                params,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_ring_mod(params, self.sample_rate);
                }
            }
            AudioCommand::UpdateFxConfig {
                track_idx,
                slot_idx,
                config,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                    self.mixer[track_idx].fx_processors[slot_idx]
                        .update_from_config(&config, self.sample_rate);
                }
                self.retire(RetiredAudioData::FxConfig(config));
            }
            AudioCommand::SetMixerRouting {
                track_idx,
                sidechain_source,
                sidechain_amount,
                send_target,
                send_amount,
                send2_target,
                send2_amount,
            } => {
                if track_idx < TOTAL_MIXER_TRACKS {
                    let t = &mut self.mixer[track_idx];
                    t.sidechain_source = sidechain_source.filter(|&s| s >= 1 && s < TOTAL_MIXER_TRACKS && s != track_idx);
                    t.sidechain_amount = sidechain_amount.clamp(0.0, 1.0);
                    t.send_target = send_target.filter(|&d| d >= 1 && d < TOTAL_MIXER_TRACKS && d != track_idx);
                    t.send_amount = send_amount.clamp(0.0, 1.0);
                    t.send2_target = send2_target.filter(|&d| d >= 1 && d < TOTAL_MIXER_TRACKS && d != track_idx);
                    t.send2_amount = send2_amount.clamp(0.0, 1.0);
                }
            }
            AudioCommand::LoadSampleSlot { sample_id, data } => {
                if sample_id < MAX_SAMPLES {
                    let old = self.samples[sample_id].replace(data);
                    if let Some(prev) = old {
                        self.retire(RetiredAudioData::Sample(prev));
                    }
                    if self.is_playing && self.play_mode == PlayMode::Song {
                        self.sync_active_song_audio_clips();
                    }
                } else {
                    self.retire(RetiredAudioData::Sample(data));
                }
            }
            AudioCommand::RemoveSampleSlot { sample_id } => {
                if sample_id < MAX_SAMPLES {
                    if let Some(prev) = self.samples[sample_id].take() {
                        self.retire(RetiredAudioData::Sample(prev));
                    }
                }
            }
            AudioCommand::PreviewSample { data } => {
                let sv = SamplerVoice::trigger(
                    0, &data, 0.0, 60, 0.0, 1.0, false, 0.9, self.sample_rate,
                );
                let old = self.preview_sample.replace(data);
                if let Some(prev) = old {
                    self.retire(RetiredAudioData::Sample(prev));
                }
                self.preview_voice = sv;
                self.telemetry
                    .preview_active
                    .store(sv.is_some(), Ordering::Relaxed);
            }
            AudioCommand::StopPreview => {
                self.preview_voice = None;
                if let Some(prev) = self.preview_sample.take() {
                    self.retire(RetiredAudioData::Sample(prev));
                }
                self.telemetry.preview_active.store(false, Ordering::Relaxed);
            }
            AudioCommand::ClearAllPatterns => {
                for idx in 0..MAX_PATTERNS {
                    if let Some(prev) = self.patterns[idx].take() {
                        self.retire(RetiredAudioData::Pattern(prev));
                    }
                }
            }
            AudioCommand::ClearAllSamples => {
                for idx in 0..MAX_SAMPLES {
                    if let Some(prev) = self.samples[idx].take() {
                        self.retire(RetiredAudioData::Sample(prev));
                    }
                }
            }
        }
    }

    pub fn drain_commands(&mut self) {
        while let Some(cmd) = self.cmd_rx.as_mut().and_then(|rx| rx.try_pop()) {
            self.apply_command(cmd);
        }
    }

    #[inline(always)]
    fn ticks_per_sample(&self) -> f64 {
        (self.bpm as f64 / 60.0) * (PPQ as f64) * (self.inv_sr as f64)
    }

    #[inline(always)]
    fn ticks_to_samples(&self, ticks: f64) -> u64 {
        let tps = self.ticks_per_sample();
        if tps <= 0.0 {
            0
        } else {
            (ticks / tps).round().max(1.0) as u64
        }
    }

    #[inline(always)]
    fn ticks_to_samples_opt(&self, ticks: f64) -> u64 {
        if ticks <= 0.0 {
            return 0;
        }
        let tps = self.ticks_per_sample();
        if tps <= 0.0 {
            0
        } else {
            (ticks / tps).round().max(0.0) as u64
        }
    }

    fn release_all_voices(&mut self) {
        for slot in &mut self.voices {
            slot.remaining_samples = None;
            slot.audio_clip_id = None;
            slot.pattern_clip_id = None;
            slot.voice.note_off();
        }
    }

    fn restore_base_parameters(&mut self) {
        for t in &mut self.mixer {
            t.vol_smoother.set_target(t.base_volume);
            t.pan_smoother.set_target(t.base_pan);
        }
        for ch in 0..self.channel_count.min(MAX_CHANNELS) {
            if self.channels[ch].active {
                self.channel_vol_smoothers[ch].set_target(self.channels[ch].volume);
                self.channel_pan_smoothers[ch].set_target(self.channels[ch].pan);
            }
        }
    }

    /// Renders a stereo block into `out_l` and `out_r`.
    /// Splits large buffers into chunks of at most `MAX_BLOCK_SIZE` with zero allocations.
    pub fn process_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        self.drain_commands();

        let total_frames = out_l.len().min(out_r.len());
        let mut offset = 0;
        while offset < total_frames {
            let chunk = (total_frames - offset).min(MAX_BLOCK_SIZE);
            self.process_chunk(
                &mut out_l[offset..offset + chunk],
                &mut out_r[offset..offset + chunk],
            );
            offset += chunk;
        }

        self.telemetry.set_playhead_tick(self.playhead_tick as f32);
        let step_count = self
            .patterns
            .get(self.active_pattern)
            .and_then(|p| p.as_ref())
            .map(|p| p.step_count.max(16))
            .unwrap_or(16);
        let step = ((self.playhead_tick / TICKS_PER_STEP as f64) as usize) % step_count;
        self.telemetry.current_step.store(step, Ordering::Relaxed);
    }

    fn process_chunk(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let frames = out_l.len();
        if frames == 0 {
            return;
        }

        // Clear stereo mixer buses
        for t in 0..TOTAL_MIXER_TRACKS {
            self.bus_l[t][..frames].fill(0.0);
            self.bus_r[t][..frames].fill(0.0);
        }

        // Determine channel solo state once per chunk
        let mut any_ch_solo = false;
        for i in 0..self.channel_count.min(MAX_CHANNELS) {
            if self.channels[i].active && self.channels[i].solo {
                any_ch_solo = true;
                break;
            }
        }

        let tps = self.ticks_per_sample();
        let inv_sr = self.inv_sr;

        // Per-sample sequencer advance + voice rendering into insert/master buses
        for i in 0..frames {
            if self.is_playing {
                match self.play_mode {
                    PlayMode::Pattern => self.advance_pattern_sequencer(tps),
                    PlayMode::Song => {
                        self.advance_song_sequencer(tps);
                        if (i & 31) == 0 {
                            self.apply_song_automation(self.playhead_tick);
                        }
                    }
                }
            }

            // Smooth channel parameters once per sample
            for ch in 0..self.channel_count.min(MAX_CHANNELS) {
                self.channel_vol_smoothers[ch].next();
                self.channel_pan_smoothers[ch].next();
            }

            // Render active voices
            for slot in &mut self.voices {
                if !slot.is_active() {
                    continue;
                }
                if let Some(rem) = slot.remaining_samples.as_mut() {
                    if *rem == 0 {
                        slot.voice.note_off();
                        slot.remaining_samples = None;
                    } else {
                        *rem -= 1;
                    }
                }
                let (vl, vr) = slot.voice.render_with_samples(inv_sr, &self.samples);
                let voice_gain = slot.gain_smoother.next();
                slot.age += 1;

                let ch_idx = slot.channel_idx;
                let track = slot.mixer_track.min(TOTAL_MIXER_TRACKS - 1);
                if ch_idx == MAX_CHANNELS {
                    // Audio clip on Playlist timeline: bypasses Channel Rack mute/solo/vol/pan.
                    self.bus_l[track][i] = sanitize(self.bus_l[track][i] + vl * voice_gain);
                    self.bus_r[track][i] = sanitize(self.bus_r[track][i] + vr * voice_gain);
                    continue;
                }
                if ch_idx > MAX_CHANNELS {
                    continue;
                }
                let ch_cfg = self.channels[ch_idx];
                let muted = ch_cfg.mute || (any_ch_solo && !ch_cfg.solo);
                if muted {
                    continue;
                }

                let vol = self.channel_vol_smoothers[ch_idx].current();
                let pan = self.channel_pan_smoothers[ch_idx].current();
                let (gl, gr) = pan_gains(pan);
                self.bus_l[track][i] = sanitize(self.bus_l[track][i] + vl * vol * gl * voice_gain);
                self.bus_r[track][i] = sanitize(self.bus_r[track][i] + vr * vol * gr * voice_gain);
            }

            // Mix browser preview voice directly to Master bus 0
            if let (Some(pv), Some(ps)) = (self.preview_voice.as_mut(), self.preview_sample.as_deref()) {
                let (pl, pr) = pv.render(ps);
                self.bus_l[0][i] = sanitize(self.bus_l[0][i] + pl);
                self.bus_r[0][i] = sanitize(self.bus_r[0][i] + pr);
                if !pv.active {
                    self.preview_voice = None;
                    if let Some(prev) = self.preview_sample.take() {
                        self.retire(RetiredAudioData::Sample(prev));
                    }
                    self.telemetry.preview_active.store(false, Ordering::Relaxed);
                }
            }
        }

        // Determine insert track solo state
        let mut any_mix_solo = false;
        for t in 1..TOTAL_MIXER_TRACKS {
            if self.mixer[t].solo {
                any_mix_solo = true;
                break;
            }
        }

        // Process Insert tracks 1..=16 FX chains, sidechain ducking, sends, fader/pan/mute/solo, sum to Master bus 0
        let prev_envs: [f32; TOTAL_MIXER_TRACKS] = std::array::from_fn(|i| self.mixer[i].env);
        for t in 1..TOTAL_MIXER_TRACKS {
            let muted = self.mixer[t].mute || (any_mix_solo && !self.mixer[t].solo);
            let sc_gain = match self.mixer[t].sidechain_source {
                Some(src) if src < TOTAL_MIXER_TRACKS && self.mixer[t].sidechain_amount > 0.001 => {
                    let src_env = prev_envs[src];
                    (1.0 - src_env * self.mixer[t].sidechain_amount * 2.2).clamp(0.05, 1.0)
                }
                _ => 1.0,
            };
            let send_dst = self.mixer[t].send_target;
            let send_amt = self.mixer[t].send_amount;
            let send2_dst = self.mixer[t].send2_target;
            let send2_amt = self.mixer[t].send2_amount;
            let mut peak_l = 0.0_f32;
            let mut peak_r = 0.0_f32;

            {
                let track = &mut self.mixer[t];
                for slot in 0..FX_SLOTS_PER_TRACK {
                    if track.fx_enabled[slot] {
                        track.fx_processors[slot].process_block(
                            &mut self.bus_l[t][..frames],
                            &mut self.bus_r[t][..frames],
                            self.bpm,
                        );
                    }
                }
                for i in 0..frames {
                    let vol = track.vol_smoother.next();
                    let pan = track.pan_smoother.next();
                    let (gl, gr) = pan_gains(pan);
                    let sl = if muted {
                        0.0
                    } else {
                        sanitize(self.bus_l[t][i] * vol * gl * sc_gain)
                    };
                    let sr = if muted {
                        0.0
                    } else {
                        sanitize(self.bus_r[t][i] * vol * gr * sc_gain)
                    };
                    self.bus_l[t][i] = sl;
                    self.bus_r[t][i] = sr;
                    let al = sl.abs();
                    let ar = sr.abs();
                    if al > peak_l {
                        peak_l = al;
                    }
                    if ar > peak_r {
                        peak_r = ar;
                    }
                }
                let blk_peak = peak_l.max(peak_r);
                track.env = if blk_peak > track.env {
                    blk_peak
                } else {
                    track.env * 0.90
                };
            }

            self.telemetry.set_track_peak(t, peak_l, peak_r);

            if !muted {
                if let Some(dst) = send_dst {
                    if dst >= 1 && dst < TOTAL_MIXER_TRACKS && dst != t && send_amt > 0.001 {
                        for i in 0..frames {
                            let sl = self.bus_l[t][i] * send_amt;
                            let sr = self.bus_r[t][i] * send_amt;
                            self.bus_l[dst][i] += sl;
                            self.bus_r[dst][i] += sr;
                        }
                    }
                }
                if let Some(dst2) = send2_dst {
                    if dst2 >= 1 && dst2 < TOTAL_MIXER_TRACKS && dst2 != t && send2_amt > 0.001 {
                        for i in 0..frames {
                            let sl = self.bus_l[t][i] * send2_amt;
                            let sr = self.bus_r[t][i] * send2_amt;
                            self.bus_l[dst2][i] += sl;
                            self.bus_r[dst2][i] += sr;
                        }
                    }
                }
                for i in 0..frames {
                    self.bus_l[0][i] += self.bus_l[t][i];
                    self.bus_r[0][i] += self.bus_r[t][i];
                }
            }
        }

        // Process Master bus 0 FX, fader, pan, mute, soft clip
        let mut master_peak_l = 0.0_f32;
        let mut master_peak_r = 0.0_f32;
        let mut block_sq_sum = 0.0_f32;
        {
            let master = &mut self.mixer[0];
            for slot in 0..FX_SLOTS_PER_TRACK {
                if master.fx_enabled[slot] {
                    master.fx_processors[slot].process_block(
                        &mut self.bus_l[0][..frames],
                        &mut self.bus_r[0][..frames],
                        self.bpm,
                    );
                }
            }
            let muted = master.mute;
            let lim_en = self.limiter_enabled;
            let lim_ceil = self.limiter_ceiling;
            let beats_per_sec = self.bpm.max(1.0) as f64 / 60.0;
            let samples_per_beat = self.sample_rate as f64 / beats_per_sec;
            let metro_decay = (-1.0_f32 / (0.022 * self.sample_rate)).exp();
            for i in 0..frames {
                // Count-in click scheduling (blocks playback until beats hit 0)
                if self.count_in_beats_remaining > 0 {
                    self.count_in_samples_accum += 1.0;
                    if self.count_in_samples_accum >= samples_per_beat {
                        self.count_in_samples_accum -= samples_per_beat;
                        self.count_in_beats_remaining -= 1;
                        if self.count_in_beats_remaining == 0 {
                            self.telemetry.count_in_active.store(false, Ordering::Relaxed);
                            self.is_playing = true;
                            self.last_step_triggered = None;
                            self.last_metro_beat = Some(0);
                            self.telemetry.is_playing.store(true, Ordering::Relaxed);
                            if self.metronome_enabled {
                                self.metro_freq = 1520.0;
                                self.metro_phase = 0.0;
                                self.metro_env = 1.0;
                            }
                        } else {
                            let elapsed = self.count_in_total_beats - self.count_in_beats_remaining;
                            self.telemetry
                                .count_in_beat
                                .store((elapsed % 4) + 1, Ordering::Relaxed);
                            self.metro_freq = if elapsed % 4 == 0 { 1520.0 } else { 1040.0 };
                            self.metro_phase = 0.0;
                            self.metro_env = 1.0;
                        }
                    }
                } else if self.is_playing && self.metronome_enabled {
                    let cur_beat = (self.playhead_tick.max(0.0) as u32) / PPQ;
                    if self.last_metro_beat != Some(cur_beat) {
                        self.last_metro_beat = Some(cur_beat);
                        self.metro_freq = if cur_beat % 4 == 0 { 1520.0 } else { 1040.0 };
                        self.metro_phase = 0.0;
                        self.metro_env = 1.0;
                    }
                }

                let mut metro_s = 0.0_f32;
                if self.metro_env > 1e-4 {
                    metro_s = (self.metro_phase * std::f32::consts::TAU).sin() * self.metro_env * 0.24;
                    self.metro_phase += self.metro_freq * self.inv_sr;
                    if self.metro_phase >= 1.0 {
                        self.metro_phase -= 1.0;
                    }
                    self.metro_env *= metro_decay;
                }

                let vol = master.vol_smoother.next();
                let pan = master.pan_smoother.next();
                let (gl, gr) = pan_gains(pan);
                let mut sl = if muted {
                    0.0
                } else {
                    soft_clip(self.bus_l[0][i] * vol * gl)
                } + metro_s;
                let mut sr = if muted {
                    0.0
                } else {
                    soft_clip(self.bus_r[0][i] * vol * gr)
                } + metro_s;
                if lim_en {
                    sl = sl.clamp(-lim_ceil, lim_ceil);
                    sr = sr.clamp(-lim_ceil, lim_ceil);
                }
                sl = sanitize(sl);
                sr = sanitize(sr);
                out_l[i] = sl;
                out_r[i] = sr;
                let al = sl.abs();
                let ar = sr.abs();
                block_sq_sum += 0.5 * (sl * sl + sr * sr);
                if al > master_peak_l {
                    master_peak_l = al;
                }
                if ar > master_peak_r {
                    master_peak_r = ar;
                }
                // Update 16-band logarithmic spectrum analyzer (zero-alloc).
                let mono = (sl + sr) * 0.5;
                let mut prev_lp = 0.0_f32;
                for b in 0..crate::audio::command::SPECTRUM_BANDS {
                    let lp = sanitize(self.spectrum_lp[b] + self.spectrum_alpha[b] * (mono - self.spectrum_lp[b]));
                    self.spectrum_lp[b] = lp;
                    let band = if b + 1 == crate::audio::command::SPECTRUM_BANDS {
                        mono - prev_lp
                    } else {
                        lp - prev_lp
                    };
                    prev_lp = lp;
                    let mag = band.abs();
                    let cur = self.spectrum_env[b];
                    self.spectrum_env[b] = if mag > cur { mag } else { cur * 0.9985 };
                }
            }
        }
        self.telemetry
            .set_track_peak(0, master_peak_l, master_peak_r);
        if frames > 0 {
            let block_ms = block_sq_sum / frames as f32;
            self.lufs_mean_sq = sanitize(self.lufs_mean_sq * 0.90 + block_ms * 0.10);
            let lufs_db = if self.lufs_mean_sq > 1e-8 {
                (10.0 * self.lufs_mean_sq.log10() - 0.691).clamp(-60.0, 6.0)
            } else {
                -60.0
            };
            self.telemetry.set_lufs_db(lufs_db);
        }
        for b in 0..crate::audio::command::SPECTRUM_BANDS {
            self.telemetry.set_spectrum_band(b, self.spectrum_env[b]);
        }
        // Downsample current master block into the lock-free oscilloscope snapshot.
        let scope_n = crate::audio::command::SCOPE_SAMPLES;
        if frames > 0 {
            for s in 0..scope_n {
                let idx = (s * frames) / scope_n;
                self.telemetry
                    .set_scope_sample(s, (out_l[idx] + out_r[idx]) * 0.5);
            }
        }
    }
}


#[cfg(test)]
mod tests;
