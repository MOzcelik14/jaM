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

    // Pre-allocated polyphonic voice pool
    voices: [VoiceSlot; MAX_VOICES],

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
            voices: std::array::from_fn(VoiceSlot::new),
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

    /// Evaluates active Playlist Automation Clips at `tick` and updates RT smoothers/DSP targets.
    /// Strictly zero heap allocations, zero deallocations, zero locks.
    fn apply_song_automation(&mut self, tick: f64) {
        let Some(pl) = self.playlist.as_ref() else {
            return;
        };
        if pl.automations.is_empty() {
            return;
        }
        for ac in &pl.automations {
            let c_start = ac.start_tick as f64;
            let c_end = c_start + ac.length_ticks.max(1) as f64;
            if tick < c_start || tick >= c_end {
                continue;
            }
            let p_end = ac.point_start.saturating_add(ac.point_len);
            if p_end > pl.auto_points.len() || ac.point_len == 0 {
                continue;
            }
            let pts = &pl.auto_points[ac.point_start..p_end];
            let local_tick = (tick - c_start) + ac.content_offset_ticks as f64;
            let norm = eval_automation_curve(pts, local_tick);
            let val = ac.target.norm_to_param(norm);

            match ac.target {
                AutomationTarget::MixerVolume { track_idx } => {
                    if track_idx < TOTAL_MIXER_TRACKS {
                        self.mixer[track_idx]
                            .vol_smoother
                            .set_target(val.clamp(0.0, 1.5));
                    }
                }
                AutomationTarget::MixerPan { track_idx } => {
                    if track_idx < TOTAL_MIXER_TRACKS {
                        self.mixer[track_idx]
                            .pan_smoother
                            .set_target(val.clamp(-1.0, 1.0));
                    }
                }
                AutomationTarget::ChannelVolume { channel_idx } => {
                    if channel_idx < MAX_CHANNELS {
                        self.channel_vol_smoothers[channel_idx]
                            .set_target(val.clamp(0.0, 1.5));
                    }
                }
                AutomationTarget::ChannelPan { channel_idx } => {
                    if channel_idx < MAX_CHANNELS {
                        self.channel_pan_smoothers[channel_idx]
                            .set_target(val.clamp(-1.0, 1.0));
                    }
                }
                AutomationTarget::FxFilterCutoff { track_idx, slot_idx }
                | AutomationTarget::FxFilterRes { track_idx, slot_idx }
                | AutomationTarget::FxDelayMix { track_idx, slot_idx }
                | AutomationTarget::FxDelayFeedback { track_idx, slot_idx }
                | AutomationTarget::FxReverbMix { track_idx, slot_idx }
                | AutomationTarget::FxReverbRoom { track_idx, slot_idx }
                | AutomationTarget::FxReverbDamp { track_idx, slot_idx }
                | AutomationTarget::FxEqLow { track_idx, slot_idx }
                | AutomationTarget::FxEqLowMid { track_idx, slot_idx }
                | AutomationTarget::FxEqMid { track_idx, slot_idx }
                | AutomationTarget::FxEqHighMid { track_idx, slot_idx }
                | AutomationTarget::FxEqHigh { track_idx, slot_idx }
                | AutomationTarget::FxCompThreshold { track_idx, slot_idx }
                | AutomationTarget::FxCompRatio { track_idx, slot_idx }
                | AutomationTarget::FxCompMakeup { track_idx, slot_idx }
                | AutomationTarget::FxSatDrive { track_idx, slot_idx }
                | AutomationTarget::FxSatMix { track_idx, slot_idx }
                | AutomationTarget::FxCrushBits { track_idx, slot_idx }
                | AutomationTarget::FxCrushMix { track_idx, slot_idx }
                | AutomationTarget::FxChorusRate { track_idx, slot_idx }
                | AutomationTarget::FxChorusDepth { track_idx, slot_idx }
                | AutomationTarget::FxChorusMix { track_idx, slot_idx }
                | AutomationTarget::FxWidenerWidth { track_idx, slot_idx } => {
                    if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                        self.mixer[track_idx].fx_processors[slot_idx]
                            .apply_automation(ac.target, val);
                    }
                }
            }
        }
    }

    fn find_voice_slot(&mut self) -> usize {
        for (i, slot) in self.voices.iter().enumerate() {
            if !slot.is_active() {
                return i;
            }
        }
        // Voice steal: oldest active voice
        let mut oldest_idx = 0;
        let mut oldest_age = 0;
        for (i, slot) in self.voices.iter().enumerate() {
            if slot.age >= oldest_age {
                oldest_age = slot.age;
                oldest_idx = i;
            }
        }
        oldest_idx
    }

    fn trigger_channel(
        &mut self,
        channel_idx: usize,
        midi_note: u8,
        velocity: f32,
        duration_samples: Option<u64>,
    ) {
        self.trigger_channel_for_clip(channel_idx, midi_note, velocity, duration_samples, None);
    }

    fn slide_channel_voices(&mut self, channel_idx: usize, target_midi: u8, duration_samples: u64) {
        if channel_idx >= MAX_CHANNELS {
            return;
        }
        let sr = self.sample_rate.max(8000.0) as f64;
        for slot in &mut self.voices {
            if !slot.is_active() || slot.channel_idx != channel_idx {
                continue;
            }
            match &mut slot.voice {
                Voice::PolySynth(v) => v.slide_to(target_midi, duration_samples),
                Voice::Sampler(v) => {
                    let s_sr = self
                        .samples
                        .get(v.sample_id)
                        .and_then(|o| o.as_ref())
                        .map(|s| s.sample_rate.max(1) as f64)
                        .unwrap_or(sr);
                    v.slide_to(target_midi, s_sr / sr, duration_samples);
                }
                _ => {}
            }
        }
    }

    fn trigger_channel_for_clip(
        &mut self,
        channel_idx: usize,
        midi_note: u8,
        velocity: f32,
        duration_samples: Option<u64>,
        pattern_clip_id: Option<u64>,
    ) {
        if channel_idx >= MAX_CHANNELS || !self.channels[channel_idx].active {
            return;
        }
        let cfg = self.channels[channel_idx];
        // FL Studio-style Cut / Cut By choke group: silence active voices in matching cut_group.
        if cfg.cut_by > 0 {
            let target_group = cfg.cut_by;
            for v in &mut self.voices {
                if v.is_active()
                    && v.audio_clip_id.is_none()
                    && v.channel_idx < MAX_CHANNELS
                    && self.channels[v.channel_idx].cut_group == target_group
                {
                    v.voice.note_off();
                }
            }
        }
        let slot_idx = self.find_voice_slot();
        self.voices[slot_idx].trigger_instrument(
            channel_idx,
            cfg.mixer_track.min(TOTAL_MIXER_TRACKS - 1),
            &cfg.instrument,
            midi_note,
            velocity,
            duration_samples,
            self.sample_rate,
            &self.samples,
        );
        self.voices[slot_idx].pattern_clip_id = pattern_clip_id;
    }

    fn trigger_audio_clip(&mut self, trig: AudioClipTrigger) {
        if trig.sample_id >= MAX_SAMPLES {
            return;
        }
        let sv = {
            let Some(sample) = self.samples[trig.sample_id].as_deref() else {
                return;
            };
            SamplerVoice::trigger_at_offset(
                trig.sample_id,
                sample,
                trig.pitch_semitones,
                60,
                0.0,
                1.0,
                trig.reverse,
                1.0,
                self.sample_rate,
                trig.offset_secs,
            )
        };
        if let Some(mut voice) = sv {
            voice.set_clip_envelope(
                trig.elapsed_samples,
                trig.total_samples,
                trig.fade_in_samples,
                trig.fade_out_samples,
            );
            voice.set_stretch_rate(trig.stretch_rate);
            voice.set_preserve_pitch(trig.stretch_mode == crate::model::StretchMode::Wsola);
            let slot_idx = self.find_voice_slot();
            let slot = &mut self.voices[slot_idx];
            slot.voice = Voice::Sampler(voice);
            // Sentinel channel_idx == MAX_CHANNELS bypasses Channel Rack mute/solo/vol/pan.
            slot.channel_idx = MAX_CHANNELS;
            slot.mixer_track = trig.mixer_track.min(TOTAL_MIXER_TRACKS - 1);
            slot.midi_note = 60;
            slot.gain_smoother = OnePoleSmoother::new(trig.gain.clamp(0.0, 4.0), 0.008, self.sample_rate);
            slot.remaining_samples = trig.duration_samples;
            slot.audio_clip_id = Some(trig.clip_id);
            slot.pattern_clip_id = None;
            slot.age = 0;
        }
    }

    /// Reconciles active Pattern-clip voices when the Playlist changes mid-playback.
    /// Zero allocations, zero locks.
    fn reconcile_pattern_clip_voices(&mut self) {
        let tick = self.playhead_tick;
        let Some(pl) = self.playlist.as_ref() else {
            for slot in &mut self.voices {
                if slot.pattern_clip_id.is_some() {
                    slot.pattern_clip_id = None;
                    slot.remaining_samples = None;
                    slot.voice.note_off();
                }
            }
            return;
        };
        for slot in &mut self.voices {
            let Some(cid) = slot.pattern_clip_id else {
                continue;
            };
            if !slot.is_active() {
                slot.pattern_clip_id = None;
                continue;
            }
            let still_covering = pl.clips.iter().any(|c| {
                c.id == cid
                    && matches!(c.kind, AudioPlaylistClipKind::Pattern { .. })
                    && tick >= c.start_tick as f64
                    && tick < (c.start_tick as f64 + c.length_ticks.max(1) as f64)
            });
            if !still_covering {
                slot.pattern_clip_id = None;
                slot.remaining_samples = None;
                slot.voice.note_off();
            }
        }
    }

    /// Starts, stops, updates, or phase-resyncs Playlist audio clips against `self.playhead_tick`.
    /// Called on Play, SeekTick, SetPlayMode(Song), UpdatePlaylistSnapshot, LoadSampleSlot, and loop wrap.
    /// Strictly zero heap allocations / deallocations / locks.
    fn sync_active_song_audio_clips(&mut self) {
        let tick = self.playhead_tick;
        let ticks_per_sec = (self.bpm.max(1.0) as f64 / 60.0) * PPQ as f64;
        let tps = self.ticks_per_sample();
        if ticks_per_sec <= 0.0 {
            return;
        }

        // Fixed stack buffer — strictly zero heap allocation.
        let mut to_trigger: [AudioClipTrigger; 16] = [AudioClipTrigger::EMPTY; 16];
        let mut trigger_count = 0usize;

        if let Some(pl) = self.playlist.as_ref() {
            // Pass 1: reconcile existing non-releasing audio-clip voices
            for slot in &mut self.voices {
                let Some(cid) = slot.audio_clip_id else {
                    continue;
                };
                if !slot.is_active() {
                    slot.audio_clip_id = None;
                    continue;
                }
                let is_releasing = matches!(slot.voice, Voice::Sampler(sv) if sv.is_releasing());
                if is_releasing {
                    continue;
                }

                let found = pl.clips.iter().find(|c| c.id == cid).and_then(|c| {
                    if let AudioPlaylistClipKind::Audio {
                        sample_id,
                        mixer_track,
                        gain,
                        fade_in_ticks,
                        fade_out_ticks,
                        pitch_semitones,
                        reverse,
                        stretch_rate,
                        stretch_mode,
                    } = c.kind
                    {
                        Some((
                            c.start_tick as f64,
                            c.length_ticks.max(1) as f64,
                            c.content_offset_ticks as f64,
                            sample_id,
                            mixer_track,
                            gain,
                            fade_in_ticks as f64,
                            fade_out_ticks as f64,
                            pitch_semitones,
                            reverse,
                            stretch_rate,
                            stretch_mode,
                        ))
                    } else {
                        None
                    }
                });

                let Some((
                    c_start,
                    c_len,
                    c_offset,
                    sample_id,
                    mixer_track,
                    gain,
                    fade_in_ticks,
                    fade_out_ticks,
                    pitch_semitones,
                    reverse,
                    stretch_rate,
                    stretch_mode,
                )) = found
                else {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    continue;
                };

                let c_end = c_start + c_len;
                if tick < c_start || tick >= c_end {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    continue;
                }

                let (cur_sid, cur_frame, cur_reverse, cur_pitch) = match slot.voice {
                    Voice::Sampler(sv) => (
                        sv.sample_id,
                        sv.current_frame(),
                        sv.is_reverse(),
                        sv.pitch_semitones(),
                    ),
                    _ => {
                        slot.voice.note_off();
                        slot.audio_clip_id = None;
                        slot.remaining_samples = None;
                        continue;
                    }
                };

                if cur_sid != sample_id {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    continue;
                }

                let offset_secs =
                    ((tick - c_start) + c_offset) / ticks_per_sec * stretch_rate.clamp(0.25, 4.0) as f64;
                let (sample_sr, sample_end_frame) = self
                    .samples
                    .get(sample_id)
                    .and_then(|s| s.as_ref())
                    .map(|s| (s.sample_rate.max(1) as f64, s.frame_count().saturating_sub(1) as f64))
                    .unwrap_or((self.sample_rate as f64, 0.0));
                let pitch_ratio = 2.0_f64.powf((pitch_semitones.clamp(-24.0, 24.0) as f64) / 12.0);
                let offset_frames = offset_secs * sample_sr * pitch_ratio;
                let expected_frame = if reverse {
                    sample_end_frame - offset_frames
                } else {
                    offset_frames
                };
                let drift_secs = if (stretch_rate - 1.0).abs() > 0.01 { 0.060 } else { 0.025 };
                let drift_limit =
                    sample_sr * pitch_ratio * stretch_rate.clamp(0.25, 4.0) as f64 * drift_secs;
                let param_retrigger =
                    cur_reverse != reverse || (cur_pitch - pitch_semitones).abs() > 0.001;

                let rem_ticks = (c_end - tick).max(1.0);
                let dur_samples = if tps > 0.0 {
                    Some((rem_ticks / tps).round().max(1.0) as u64)
                } else {
                    None
                };
                let total_samples = if tps > 0.0 {
                    (c_len / tps).round().max(1.0) as u64
                } else {
                    0
                };
                let elapsed_samples = if tps > 0.0 && tick > c_start {
                    ((tick - c_start) / tps).round().max(0.0) as u64
                } else {
                    0
                };
                let fade_in_samples = if tps > 0.0 && fade_in_ticks > 0.0 {
                    (fade_in_ticks / tps).round().max(0.0) as u64
                } else {
                    0
                };
                let fade_out_samples = if tps > 0.0 && fade_out_ticks > 0.0 {
                    (fade_out_ticks / tps).round().max(0.0) as u64
                } else {
                    0
                };

                if param_retrigger || (cur_frame - expected_frame).abs() > drift_limit {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    if trigger_count < to_trigger.len() {
                        to_trigger[trigger_count] = AudioClipTrigger {
                            clip_id: cid,
                            sample_id,
                            mixer_track,
                            gain,
                            pitch_semitones,
                            reverse,
                            stretch_rate,
                            stretch_mode,
                            offset_secs,
                            elapsed_samples,
                            total_samples,
                            fade_in_samples,
                            fade_out_samples,
                            duration_samples: dur_samples,
                        };
                        trigger_count += 1;
                    }
                } else {
                    slot.mixer_track = mixer_track.min(TOTAL_MIXER_TRACKS - 1);
                    slot.gain_smoother.set_target(gain.clamp(0.0, 4.0));
                    slot.remaining_samples = dur_samples;
                    if let Voice::Sampler(sv) = &mut slot.voice {
                        sv.update_clip_fades(total_samples, fade_in_samples, fade_out_samples);
                        sv.set_stretch_rate(stretch_rate);
                        sv.set_preserve_pitch(stretch_mode == crate::model::StretchMode::Wsola);
                    }
                }
            }

            // Pass 2: start newly-covering audio clips that have no active voice
            for clip in &pl.clips {
                let AudioPlaylistClipKind::Audio {
                    sample_id,
                    mixer_track,
                    gain,
                    fade_in_ticks,
                    fade_out_ticks,
                    pitch_semitones,
                    reverse,
                    stretch_rate,
                    stretch_mode,
                } = clip.kind
                else {
                    continue;
                };
                let c_start = clip.start_tick as f64;
                let c_len = clip.length_ticks.max(1) as f64;
                let c_end = c_start + c_len;
                if tick < c_start || tick >= c_end {
                    continue;
                }
                let already_playing = self.voices.iter().any(|slot| {
                    slot.is_active()
                        && slot.audio_clip_id == Some(clip.id)
                        && !matches!(slot.voice, Voice::Sampler(sv) if sv.is_releasing())
                });
                let already_queued = to_trigger[..trigger_count]
                    .iter()
                    .any(|entry| entry.clip_id == clip.id);
                if !already_playing && !already_queued && trigger_count < to_trigger.len() {
                    let offset_secs = ((tick - c_start) + clip.content_offset_ticks as f64)
                        / ticks_per_sec
                        * stretch_rate.clamp(0.25, 4.0) as f64;
                    let rem_ticks = (c_end - tick).max(1.0);
                    let dur_samples = if tps > 0.0 {
                        Some((rem_ticks / tps).round().max(1.0) as u64)
                    } else {
                        None
                    };
                    let total_samples = if tps > 0.0 {
                        (c_len / tps).round().max(1.0) as u64
                    } else {
                        0
                    };
                    let elapsed_samples = if tps > 0.0 && tick > c_start {
                        ((tick - c_start) / tps).round().max(0.0) as u64
                    } else {
                        0
                    };
                    let fade_in_samples = if tps > 0.0 && fade_in_ticks > 0 {
                        (fade_in_ticks as f64 / tps).round().max(0.0) as u64
                    } else {
                        0
                    };
                    let fade_out_samples = if tps > 0.0 && fade_out_ticks > 0 {
                        (fade_out_ticks as f64 / tps).round().max(0.0) as u64
                    } else {
                        0
                    };
                    to_trigger[trigger_count] = AudioClipTrigger {
                        clip_id: clip.id,
                        sample_id,
                        mixer_track,
                        gain,
                        pitch_semitones,
                        reverse,
                        stretch_rate,
                        stretch_mode,
                        offset_secs,
                        elapsed_samples,
                        total_samples,
                        fade_in_samples,
                        fade_out_samples,
                        duration_samples: dur_samples,
                    };
                    trigger_count += 1;
                }
            }
        } else {
            for slot in &mut self.voices {
                if slot.audio_clip_id.is_some() {
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    slot.voice.note_off();
                }
            }
        }

        for i in 0..trigger_count {
            self.trigger_audio_clip(to_trigger[i]);
        }
    }

    /// Advances the Song-Mode arrangement timeline for a single sample frame.
    fn advance_song_sequencer(&mut self, tps: f64) {
        let (loop_start, loop_end, clips_len) = match self.playlist.as_ref() {
            Some(pl) => {
                if pl.loop_enabled && pl.loop_end_tick > pl.loop_start_tick {
                    (
                        pl.loop_start_tick as f64,
                        pl.loop_end_tick as f64,
                        pl.clips.len(),
                    )
                } else {
                    (0.0, pl.song_end_tick.max(TICKS_PER_BAR) as f64, pl.clips.len())
                }
            }
            None => return,
        };
        if clips_len == 0 || loop_end <= loop_start {
            self.playhead_tick += tps;
            if self.playhead_tick >= loop_end {
                self.playhead_tick = loop_start;
            }
            return;
        }

        let prev_tick = self.playhead_tick;
        let mut curr_tick = prev_tick + tps;
        let mut wrapped = false;
        if curr_tick >= loop_end || prev_tick < loop_start {
            if curr_tick >= loop_end {
                curr_tick = loop_start + (curr_tick - loop_end).max(0.0);
                if curr_tick >= loop_end {
                    curr_tick = loop_start;
                }
                wrapped = true;
            }
        }

        // Fixed stack buffers guarantee zero heap allocation in the audio thread.
        // pat_triggers: (channel_idx, midi_note, velocity, duration_samples, clip_id, slide)
        let mut pat_triggers: [(usize, u8, f32, Option<u64>, u64, bool); 32] =
            [(0, 60, 0.8, None, 0, false); 32];
        let mut pat_trigger_count = 0usize;
        let mut audio_triggers: [AudioClipTrigger; 16] = [AudioClipTrigger::EMPTY; 16];
        let mut audio_trigger_count = 0usize;
        let ticks_per_sec = (self.bpm.max(1.0) as f64 / 60.0) * PPQ as f64;

        if let Some(pl) = self.playlist.as_ref() {
            for clip in &pl.clips {
                let c_start = clip.start_tick as f64;
                let c_len = clip.length_ticks.max(1) as f64;
                let c_end = c_start + c_len;
                let c_offset = clip.content_offset_ticks as f64;

                match clip.kind {
                    AudioPlaylistClipKind::Audio {
                        sample_id,
                        mixer_track,
                        gain,
                        fade_in_ticks,
                        fade_out_ticks,
                        pitch_semitones,
                        reverse,
                        stretch_rate,
                        stretch_mode,
                    } => {
                        let crossed = if !wrapped {
                            c_start >= prev_tick && c_start < curr_tick
                        } else {
                            (c_start >= prev_tick && c_start < loop_end)
                                || (c_start >= loop_start && c_start < curr_tick)
                        };
                        let already_playing = self.voices.iter().any(|slot| {
                            slot.is_active()
                                && slot.audio_clip_id == Some(clip.id)
                                && !matches!(slot.voice, Voice::Sampler(sv) if sv.is_releasing())
                        });
                        if crossed
                            && !already_playing
                            && audio_trigger_count < audio_triggers.len()
                        {
                            let total_samples = if tps > 0.0 {
                                (c_len / tps).round().max(1.0) as u64
                            } else {
                                0
                            };
                            let dur_samples = if total_samples > 0 {
                                Some(total_samples)
                            } else {
                                None
                            };
                            let offset_secs = if ticks_per_sec > 0.0 {
                                c_offset / ticks_per_sec * stretch_rate.clamp(0.25, 4.0) as f64
                            } else {
                                0.0
                            };
                            let fade_in_samples = self.ticks_to_samples_opt(fade_in_ticks as f64);
                            let fade_out_samples = self.ticks_to_samples_opt(fade_out_ticks as f64);
                            audio_triggers[audio_trigger_count] = AudioClipTrigger {
                                clip_id: clip.id,
                                sample_id,
                                mixer_track,
                                gain,
                                pitch_semitones,
                                reverse,
                                stretch_rate,
                                stretch_mode,
                                offset_secs,
                                elapsed_samples: 0,
                                total_samples,
                                fade_in_samples,
                                fade_out_samples,
                                duration_samples: dur_samples,
                            };
                            audio_trigger_count += 1;
                        }
                    }
                    AudioPlaylistClipKind::Pattern { pattern_idx } => {
                        if curr_tick < c_start || curr_tick >= c_end {
                            continue;
                        }
                        let Some(pat) = self.patterns.get(pattern_idx).and_then(|p| p.as_ref())
                        else {
                            continue;
                        };
                        let pat_len = pat.length_ticks.max(TICKS_PER_STEP) as f64;
                        let step_count = pat.step_count.max(16);
                        let local_curr = (curr_tick - c_start + c_offset) % pat_len;
                        let (local_prev, local_wrapped) = if prev_tick < c_start {
                            (c_offset % pat_len, false)
                        } else if wrapped {
                            let lp = ((loop_start - c_start).max(0.0) + c_offset) % pat_len;
                            (lp, local_curr < lp)
                        } else {
                            let lp = (prev_tick - c_start + c_offset) % pat_len;
                            (lp, local_curr < lp)
                        };
                        let remaining_in_clip = (c_end - curr_tick).max(1.0);
                        let max_ch = pat.channels.len().min(self.channel_count).min(MAX_CHANNELS);

                        for ch_idx in 0..max_ch {
                            let ch_pat = &pat.channels[ch_idx];
                            if !ch_pat.notes.is_empty() {
                                for note in &ch_pat.notes {
                                    let nt = note.start_tick as f64;
                                    if nt < pat_len
                                        && Self::tick_in_range(
                                            nt,
                                            local_prev,
                                            local_curr,
                                            local_wrapped,
                                            pat_len,
                                        )
                                        && pat_trigger_count < pat_triggers.len()
                                    {
                                        let dur_t =
                                            (note.duration_ticks.max(1) as f64).min(remaining_in_clip);
                                        let dur_s = if tps > 0.0 {
                                            Some((dur_t / tps).round().max(1.0) as u64)
                                        } else {
                                            None
                                        };
                                        pat_triggers[pat_trigger_count] =
                                            (ch_idx, note.midi_note, note.velocity, dur_s, clip.id, note.slide);
                                        pat_trigger_count += 1;
                                    }
                                }
                            } else {
                                let max_steps = ch_pat.steps.len().min(step_count);
                                for step in 0..max_steps {
                                    if !ch_pat.steps[step] {
                                        continue;
                                    }
                                    let st = Self::swing_step_tick(step, self.swing);
                                    if st < pat_len
                                        && Self::tick_in_range(
                                            st,
                                            local_prev,
                                            local_curr,
                                            local_wrapped,
                                            pat_len,
                                        )
                                        && pat_trigger_count < pat_triggers.len()
                                    {
                                        let vel =
                                            ch_pat.velocities.get(step).copied().unwrap_or(0.82);
                                        let dur_s = if matches!(
                                            self.channels[ch_idx].instrument,
                                            AudioInstrumentConfig::PolySynth { .. }
                                        ) && tps > 0.0
                                        {
                                            let dt = (TICKS_PER_STEP as f64 * 0.85)
                                                .min(remaining_in_clip);
                                            Some((dt / tps).round().max(1.0) as u64)
                                        } else {
                                            None
                                        };
                                        pat_triggers[pat_trigger_count] =
                                            (ch_idx, 60, vel, dur_s, clip.id, false);
                                        pat_trigger_count += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        self.playhead_tick = curr_tick;

        if wrapped {
            self.release_all_voices();
            self.apply_song_automation(self.playhead_tick);
            self.sync_active_song_audio_clips();
        }
        for &(ch_idx, midi, vel, dur, cid, is_slide) in &pat_triggers[..pat_trigger_count] {
            if is_slide {
                self.slide_channel_voices(ch_idx, midi, dur.unwrap_or(2048));
            } else {
                self.trigger_channel_for_clip(ch_idx, midi, vel, dur, Some(cid));
            }
        }
        for i in 0..audio_trigger_count {
            if !wrapped {
                self.trigger_audio_clip(audio_triggers[i]);
            }
        }
    }

    /// Computes swing-adjusted start tick for a given step inside a pattern.
    #[inline(always)]
    fn swing_step_tick(step: usize, swing: f32) -> f64 {
        let base = (step as u32 * TICKS_PER_STEP) as f64;
        if step % 2 == 1 {
            // Delay odd 16th steps up to 40% of a step (~triplets at high swing).
            base + (swing.clamp(0.0, 1.0) as f64) * 0.4 * (TICKS_PER_STEP as f64)
        } else {
            base
        }
    }

    #[inline(always)]
    fn tick_in_range(tick: f64, prev: f64, curr: f64, wrapped: bool, loop_len: f64) -> bool {
        if !wrapped {
            tick >= prev && tick < curr
        } else {
            (tick >= prev && tick < loop_len) || (tick >= 0.0 && tick < curr)
        }
    }

    /// Advances the Pattern-mode sequencer for a single sample frame and triggers events.
    fn advance_pattern_sequencer(&mut self, tps: f64) {
        let pat_idx = self.active_pattern;
        let (step_count, length_ticks) = match self.patterns.get(pat_idx).and_then(|p| p.as_ref()) {
            Some(p) => (p.step_count.max(16), p.length_ticks.max(TICKS_PER_STEP) as f64),
            None => return,
        };

        let prev_tick = self.playhead_tick;
        let mut curr_tick = prev_tick + tps;
        let wrapped = curr_tick >= length_ticks;
        if wrapped {
            curr_tick -= length_ticks;
            if curr_tick >= length_ticks {
                curr_tick = 0.0;
            }
            self.last_step_triggered = None;
        }

        // First collect step/note triggers using a tiny fixed stack buffer (no heap allocation).
        let mut triggers: [(usize, u8, f32, Option<u64>); 32] = [(0, 60, 0.8, None); 32];
        let mut trigger_count = 0usize;

        if let Some(pat) = self.patterns[pat_idx].as_ref() {
            let max_ch = pat.channels.len().min(self.channel_count).min(MAX_CHANNELS);
            for ch_idx in 0..max_ch {
                let ch_pat = &pat.channels[ch_idx];
                if !ch_pat.notes.is_empty() {
                    // Piano Roll overrides step lane for this channel.
                    for note in &ch_pat.notes {
                        let nt = note.start_tick as f64;
                        if nt < length_ticks
                            && Self::tick_in_range(nt, prev_tick, curr_tick, wrapped, length_ticks)
                            && trigger_count < triggers.len()
                        {
                            let dur_samples = if tps > 0.0 {
                                Some(((note.duration_ticks.max(1) as f64) / tps).round().max(1.0) as u64)
                            } else {
                                None
                            };
                            triggers[trigger_count] =
                                (ch_idx, note.midi_note, note.velocity, dur_samples);
                            trigger_count += 1;
                        }
                    }
                } else {
                    // Step sequencer lane with swing offset on odd 16th steps.
                    let max_steps = ch_pat.steps.len().min(step_count);
                    for step in 0..max_steps {
                        if !ch_pat.steps[step] {
                            continue;
                        }
                        let st = Self::swing_step_tick(step, self.swing);
                        if st < length_ticks
                            && Self::tick_in_range(st, prev_tick, curr_tick, wrapped, length_ticks)
                            && trigger_count < triggers.len()
                        {
                            let vel = ch_pat.velocities.get(step).copied().unwrap_or(0.82);
                            let dur_samples = if matches!(
                                self.channels[ch_idx].instrument,
                                AudioInstrumentConfig::PolySynth { .. }
                            ) && tps > 0.0
                            {
                                Some(((TICKS_PER_STEP as f64 * 0.85) / tps).round().max(1.0) as u64)
                            } else {
                                None
                            };
                            triggers[trigger_count] = (ch_idx, 60, vel, dur_samples);
                            trigger_count += 1;
                        }
                    }
                }
            }
        }

        // Fire collected triggers
        for &(ch_idx, midi_note, vel, dur) in &triggers[..trigger_count] {
            self.trigger_channel(ch_idx, midi_note, vel, dur);
        }

        let current_step = ((curr_tick / TICKS_PER_STEP as f64) as usize) % step_count;
        self.last_step_triggered = Some(current_step);
        self.playhead_tick = curr_tick;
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
mod tests {
    use super::*;
    use crate::model::ProjectState;

    #[test]
    fn starter_project_renders_finite_nonzero_audio_at_44100_and_48000() {
        for sr in [44100.0_f32, 48000.0_f32] {
            let project = ProjectState::default_starter();
            let mut engine = AudioEngineState::new_offline(sr);
            engine.apply_command(AudioCommand::SetBpm(project.bpm));
            engine.apply_command(AudioCommand::SetChannelCount(project.channels.len()));
            for (i, ch) in project.channels.iter().enumerate() {
                engine.apply_command(AudioCommand::SetChannelConfig {
                    channel_idx: i,
                    config: AudioChannelConfig::from_channel(ch),
                });
            }
            engine.apply_command(AudioCommand::UpdatePatternSnapshot {
                pattern_idx: 0,
                data: Box::new(AudioPatternData::from_pattern(&project.patterns[0])),
            });
            engine.apply_command(AudioCommand::Play);

            let mut max_abs = 0.0_f32;
            let mut l = vec![0.0_f32; 512];
            let mut r = vec![0.0_f32; 512];
            let total_blocks = (sr / 512.0) as usize;
            for _ in 0..total_blocks {
                engine.process_block(&mut l, &mut r);
                for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                    assert!(sl.is_finite() && sr_s.is_finite());
                    assert!(sl.abs() <= 1.0 && sr_s.abs() <= 1.0);
                    max_abs = max_abs.max(sl.abs()).max(sr_s.abs());
                }
            }
            assert!(
                max_abs > 0.05,
                "Expected audible signal at {sr} Hz, got peak {max_abs}"
            );
        }
    }

    #[test]
    fn all_builtin_synths_render_audio() {
        let configs = [
            AudioInstrumentConfig::default_kick(),
            AudioInstrumentConfig::default_snare(),
            AudioInstrumentConfig::default_hihat(),
            AudioInstrumentConfig::default_synth(),
        ];
        for (i, inst) in configs.iter().enumerate() {
            let mut engine = AudioEngineState::new_offline(48000.0);
            engine.apply_command(AudioCommand::SetChannelCount(1));
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: 0,
                config: AudioChannelConfig {
                    active: true,
                    instrument: *inst,
                    volume: 1.0,
                    pan: 0.0,
                    mute: false,
                    solo: false,
                    mixer_track: 1,
                    cut_group: 0,
                    cut_by: 0,
                },
            });
            engine.apply_command(AudioCommand::TriggerNote {
                channel_idx: 0,
                midi_note: 60,
                velocity: 0.9,
                duration_ticks: Some(48),
            });
            let mut l = vec![0.0_f32; 512];
            let mut r = vec![0.0_f32; 512];
            let mut peak = 0.0_f32;
            for _ in 0..10 {
                engine.process_block(&mut l, &mut r);
                for &s in &l {
                    assert!(s.is_finite());
                    peak = peak.max(s.abs());
                }
            }
            assert!(peak > 0.02, "Synth {i} was silent (peak={peak})");
        }
    }

    #[test]
    fn channel_mute_and_solo_behave_correctly() {
        let mut engine = AudioEngineState::new_offline(48000.0);
        engine.apply_command(AudioCommand::SetChannelCount(2));
        for ch in 0..2 {
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: ch,
                config: AudioChannelConfig {
                    active: true,
                    instrument: AudioInstrumentConfig::default_kick(),
                    volume: 1.0,
                    pan: 0.0,
                    mute: ch == 0,
                    solo: false,
                    mixer_track: 1,
                    cut_group: 0,
                    cut_by: 0,
                },
            });
        }
        // Only trigger muted channel 0
        engine.apply_command(AudioCommand::TriggerNote {
            channel_idx: 0,
            midi_note: 60,
            velocity: 1.0,
            duration_ticks: None,
        });
        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        let peak_muted = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(peak_muted < 1e-6, "Muted channel leaked audio: {peak_muted}");
    }

    #[test]
    fn swing_delays_odd_steps() {
        let s0_no = AudioEngineState::swing_step_tick(1, 0.0);
        let s1_sw = AudioEngineState::swing_step_tick(1, 0.5);
        let s2_sw = AudioEngineState::swing_step_tick(2, 0.5);
        assert_eq!(s0_no, 24.0);
        assert!(s1_sw > s0_no);
        assert_eq!(s2_sw, 48.0);
    }

    #[test]
    fn song_mode_plays_pattern_clip_at_bar_two_only() {
        let sr = 48000.0_f32;
        let bpm = 120.0_f32; // 1 bar = 2.0s = 96000 samples
        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(bpm));
        engine.apply_command(AudioCommand::SetChannelCount(1));
        engine.apply_command(AudioCommand::SetChannelConfig {
            channel_idx: 0,
            config: AudioChannelConfig {
                active: true,
                instrument: AudioInstrumentConfig::default_kick(),
                volume: 1.0,
                pan: 0.0,
                mute: false,
                solo: false,
                mixer_track: 1,
                cut_group: 0,
                cut_by: 0,
            },
        });
        let mut pat = crate::model::Pattern::new("Kick", 1, 16);
        pat.step_lanes[0].set_step(0, true);
        engine.apply_command(AudioCommand::UpdatePatternSnapshot {
            pattern_idx: 0,
            data: Box::new(AudioPatternData::from_pattern(&pat)),
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_pattern_clip(0, TICKS_PER_BAR, TICKS_PER_BAR, 0);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut bar1_peak = 0.0_f32;
        let mut bar2_peak = 0.0_f32;
        let bar1_blocks = ((sr * 2.0) / 512.0) as usize - 1;
        for _ in 0..bar1_blocks {
            engine.process_block(&mut l, &mut r);
            bar1_peak = l.iter().fold(bar1_peak, |a, &b| a.max(b.abs()));
        }
        for _ in 0..100 {
            engine.process_block(&mut l, &mut r);
            bar2_peak = l.iter().fold(bar2_peak, |a, &b| a.max(b.abs()));
        }
        assert!(bar1_peak < 1e-5, "Bar 1 should be silent, got {bar1_peak}");
        assert!(bar2_peak > 0.1, "Bar 2 should play kick, got {bar2_peak}");
    }

    #[test]
    fn song_mode_plays_audio_clip_and_wraps_loop_region() {
        let sr = 48000.0_f32;
        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        let dc = Arc::new(SampleData {
            name: "tone".to_string(),
            sample_rate: 48000,
            samples_l: (0..4000).map(|i| (i as f32 * 0.08).sin() * 0.6).collect(),
            samples_r: (0..4000).map(|i| (i as f32 * 0.08).sin() * 0.6).collect(),
        });
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });
        let mut playlist = crate::model::Playlist::default();
        playlist.loop_enabled = true;
        playlist.loop_start_tick = 0;
        playlist.loop_end_tick = TICKS_PER_BAR;
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR / 2, None, Some(0), "tone".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        // Run ~2.5s so loop wraps cleanly at 2.0s
        let blocks = ((sr * 2.5) / 512.0) as usize;
        for _ in 0..blocks {
            engine.process_block(&mut l, &mut r);
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                assert!(sl.is_finite() && sr_s.is_finite());
                peak = peak.max(sl.abs()).max(sr_s.abs());
            }
        }
        assert!(peak > 0.1, "Audio clip should play in Song Mode, peak={peak}");
        assert!(
            engine.playhead_tick < TICKS_PER_BAR as f64,
            "Playhead should wrap inside loop region, got {}",
            engine.playhead_tick
        );
    }

    #[test]
    fn song_mode_seek_into_middle_of_audio_clip_plays_from_offset() {
        let sr = 48000.0_f32;
        let len = (sr * 2.0) as usize; // 2.0s ramp from 0.0 to 1.0 (at 120 BPM = 1 bar)
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let sample = Arc::new(SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "ramp".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);
        // Seek right into the middle (1.0s = 2 beats = PPQ * 2)
        engine.apply_command(AudioCommand::SeekTick((PPQ * 2) as f64));

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        // After 2ms fade-in (96 frames), equal-power pan on Insert + Master yields 0.707*0.707=0.5:
        // master(0.9) * gain(1.0) * 0.5 * ramp(0.503) ≈ 0.226.
        let mid_val = l[256];
        assert!(
            mid_val > 0.17 && mid_val < 0.25,
            "Expected sought audio around ~0.226 (0.5 offset with equal-power pan), got {mid_val}"
        );
    }

    #[test]
    fn song_mode_live_playlist_edits_apply_immediately_while_playing() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let tone_a = Arc::new(SampleData {
            name: "stem_a".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.05).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.05).sin() * 0.7).collect(),
        });
        let tone_b = Arc::new(SampleData {
            name: "stem_b".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.11).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.11).sin() * 0.7).collect(),
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: tone_a,
        });
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 1,
            data: tone_b,
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "stem_a".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        for _ in 0..8 {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |a, &b| a.max(b.abs()));
        }
        assert!(peak > 0.2, "Clip A should be audible, got {peak}");

        // Delete Clip A LIVE while playing
        playlist.clips.clear();
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        // Render ~40ms so 15ms anti-click release finishes
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let after_delete_peak = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(
            after_delete_peak < 0.005,
            "Deleted clip should fade out live without stopping, got {after_delete_peak}"
        );

        // Add Clip B starting at Bar 1 while still playing mid-bar
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(1), "stem_b".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        let mut after_add_peak = 0.0_f32;
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            after_add_peak = l.iter().fold(after_add_peak, |a, &b| a.max(b.abs()));
        }
        assert!(
            after_add_peak > 0.2,
            "Newly added clip should start playing immediately from offset, got {after_add_peak}"
        );
    }

    #[test]
    fn song_mode_sliced_audio_clip_plays_from_content_offset() {
        let sr = 48000.0_f32;
        let len = (sr * 2.0) as usize; // 2.0s ramp 0.0 -> 1.0 (1 bar at 120 BPM)
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let sample = Arc::new(SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid = playlist.add_audio_clip(0, 0, TICKS_PER_BAR / 2, None, Some(0), "ramp".to_string(), 1);
        playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().content_offset_ticks = PPQ * 2;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        let mid_val = l[256];
        assert!(
            mid_val > 0.17 && mid_val < 0.25,
            "Expected sliced clip offset audio near ~0.226, got {mid_val}"
        );
    }

    #[test]
    fn song_mode_playlist_track_mute_and_clip_mute_apply_live() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let tone = Arc::new(SampleData {
            name: "tone".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: tone,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid = playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "tone".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        for _ in 0..6 {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |a, &b| a.max(b.abs()));
        }
        assert!(peak > 0.15, "Unmuted track should play, peak={peak}");

        // Mute Track 0 live
        playlist.tracks[0].mute = true;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let muted_track_peak = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(muted_track_peak < 0.005, "Muted track leaked audio: {muted_track_peak}");

        // Unmute Track 0, mute the clip itself -> stays silent
        playlist.tracks[0].mute = false;
        playlist.toggle_mute_clip(cid);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let muted_clip_peak = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(muted_clip_peak < 0.005, "Muted clip leaked audio: {muted_clip_peak}");

        // Unmute clip -> immediately audible again
        playlist.toggle_mute_clip(cid);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        let mut restored_peak = 0.0_f32;
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            restored_peak = l.iter().fold(restored_peak, |a, &b| a.max(b.abs()));
        }
        assert!(restored_peak > 0.15, "Unmuted clip should resume immediately, got {restored_peak}");
    }

    #[test]
    fn song_mode_audio_clip_fade_in_and_fade_out_ramp_smoothly() {
        let sr = 48000.0_f32;
        let len = (sr * 2.5) as usize;
        let dc = Arc::new(SampleData {
            name: "dc".to_string(),
            sample_rate: 48000,
            samples_l: vec![0.8_f32; len],
            samples_r: vec![0.8_f32; len],
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0)); // 1 bar = 2.0s = 96000 samples
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid = playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "dc".to_string(), 1);
        if let crate::model::PlaylistClipKind::Audio {
            fade_in_ticks,
            fade_out_ticks,
            ..
        } = &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *fade_in_ticks = PPQ; // 0.5s fade-in = 24000 samples
            *fade_out_ticks = PPQ; // 0.5s fade-out = 24000 samples
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 2.0) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let chunk = 512;
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(chunk);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }

        let start_val = l[100].abs();
        let mid_val = l[48000].abs();
        let end_val = l[95800].abs();
        assert!(start_val < 0.02, "Expected fade-in start near 0, got {start_val}");
        assert!(mid_val > 0.30, "Expected full amplitude in middle, got {mid_val}");
        assert!(end_val < 0.02, "Expected fade-out end near 0, got {end_val}");
    }

    #[test]
    fn song_mode_audio_clip_reverse_pitch_and_live_gain_work() {
        let sr = 48000.0_f32;
        let len = (sr * 2.0) as usize;
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let sample = Arc::new(SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid =
            playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "ramp".to_string(), 1);
        if let crate::model::PlaylistClipKind::Audio {
            reverse,
            pitch_semitones,
            gain,
            ..
        } = &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *reverse = true;
            *pitch_semitones = 0.0;
            *gain = 1.0;
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        let early_rev = l[300];
        for _ in 0..40 {
            engine.process_block(&mut l, &mut r);
        }
        let later_rev = l[300];
        assert!(
            early_rev > later_rev + 0.05,
            "Reversed clip should descend over time: early={early_rev}, later={later_rev}"
        );

        // Live gain boost (2.0x)
        if let crate::model::PlaylistClipKind::Audio { gain, .. } =
            &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *gain = 2.0;
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let boosted = l[300];
        assert!(
            boosted > later_rev * 1.4,
            "Live gain boost should increase amplitude: boosted={boosted}, before={later_rev}"
        );

        // Live pitch shift (+12 st) re-triggers cleanly with finite output
        if let crate::model::PlaylistClipKind::Audio {
            pitch_semitones,
            reverse,
            ..
        } = &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *pitch_semitones = 12.0;
            *reverse = false;
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            for &s in &l {
                assert!(s.is_finite());
            }
        }
    }

    #[test]
    fn song_mode_auto_crossfade_blends_overlapping_clips_without_dip_or_nan() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let dc = Arc::new(SampleData {
            name: "dc".to_string(),
            sample_rate: 48000,
            samples_l: vec![0.5_f32; len],
            samples_r: vec![0.5_f32; len],
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0)); // 1 bar = 2.0s
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });
        let mut playlist = crate::model::Playlist::default();
        playlist.auto_crossfade = true;
        // Clip A: 0..384, Clip B: 192..576 (overlap 192..384 = 1.0s..2.0s)
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "a".to_string(), 1);
        playlist.add_audio_clip(
            0,
            TICKS_PER_BAR / 2,
            TICKS_PER_BAR,
            None,
            Some(0),
            "b".to_string(),
            1,
        );
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 2.2) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(512);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }
        for &s in &l {
            assert!(s.is_finite());
        }

        // Before overlap (0.5s), single clip level ~0.225; midpoint of equal-power X-fade (1.5s)
        // sums sin(pi/4)+sin(pi/4)=1.414x so there is NO volume dip.
        let solo_level = l[24000].abs();
        let xfade_mid = l[72000].abs();
        assert!(
            xfade_mid >= solo_level * 1.1,
            "Auto crossfade should not dip in the middle: solo={solo_level}, mid={xfade_mid}"
        );
    }

    #[test]
    fn song_mode_track_mute_lock_and_group_parent_mute_apply_live() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let tone = Arc::new(SampleData {
            name: "tone".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: tone,
        });

        let mut playlist = crate::model::Playlist::default();
        // Track 1 is grouped under Track 0
        playlist.tracks[1].grouped_with_above = true;
        playlist.add_audio_clip(1, 0, TICKS_PER_BAR, None, Some(0), "child".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        for _ in 0..6 {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |a, &b| a.max(b.abs()));
        }
        assert!(peak > 0.15, "Child track should play initially, peak={peak}");

        // Mute group parent (Track 0) -> child (Track 1) silences live
        playlist.tracks[0].mute = true;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let muted_by_parent = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(
            muted_by_parent < 0.005,
            "Parent mute should silence unlocked child track: {muted_by_parent}"
        );

        // Lock child mute state and solo unrelated Track 2 -> locked child stays audible
        playlist.tracks[1].mute_locked = true;
        playlist.tracks[2].solo = true;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        let mut locked_peak = 0.0_f32;
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            locked_peak = l.iter().fold(locked_peak, |a, &b| a.max(b.abs()));
        }
        assert!(
            locked_peak > 0.15,
            "Mute-locked child should stay audible despite parent mute & other solo: {locked_peak}"
        );
    }

    #[test]
    fn song_mode_automation_clip_modulates_mixer_volume_smoothly() {
        let sr = 48000.0_f32;
        let len = (sr * 2.5) as usize;
        let dc = Arc::new(SampleData {
            name: "dc".to_string(),
            sample_rate: 48000,
            samples_l: vec![0.6_f32; len],
            samples_r: vec![0.6_f32; len],
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0)); // 1 bar = 2.0s = 96000 samples
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "dc".to_string(), 1);
        let auto_id = playlist.add_automation_clip(
            1,
            0,
            TICKS_PER_BAR,
            AutomationTarget::MixerVolume { track_idx: 1 },
            "Insert 1 Vol".to_string(),
            0.0,
        );
        if let crate::model::PlaylistClipKind::Automation { points, .. } =
            &mut playlist.clips.iter_mut().find(|c| c.id == auto_id).unwrap().kind
        {
            points[0].value = 0.0;
            points[1].value = 1.0; // ramps 0.0 -> 1.5 linear mixer gain
        }

        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 1.9) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(512);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }
        let early = l[1000].abs();
        let late = l[85000].abs();
        assert!(early < 0.05, "Automated volume should start near zero, got {early}");
        assert!(late > 0.25, "Automated volume should rise significantly, got {late}");
    }

    #[test]
    fn song_mode_automation_clip_modulates_fx_filter_cutoff_in_realtime() {
        let sr = 48000.0_f32;
        let len = (sr * 2.5) as usize;
        let hi_sine: Vec<f32> = (0..len)
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 5000.0 / sr).sin() * 0.6)
            .collect();
        let sample = Arc::new(SampleData {
            name: "hi".to_string(),
            sample_rate: 48000,
            samples_l: hi_sine.clone(),
            samples_r: hi_sine,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let filter_cfg = crate::model::FxSlotConfig {
            fx_type: crate::model::FxType::BiquadFilter,
            enabled: true,
            filter: crate::model::BiquadFilterParams {
                mode: crate::model::FilterMode::LowPass,
                cutoff: 200.0,
                resonance: 0.707,
            },
            ..Default::default()
        };
        engine.apply_command(AudioCommand::SetFxProcessor {
            track_idx: 1,
            slot_idx: 0,
            enabled: true,
            processor: Box::new(FxProcessor::from_config(&filter_cfg, sr)),
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "hi".to_string(), 1);
        let auto_id = playlist.add_automation_clip(
            1,
            0,
            TICKS_PER_BAR,
            AutomationTarget::FxFilterCutoff {
                track_idx: 1,
                slot_idx: 0,
            },
            "LP Cutoff".to_string(),
            0.0,
        );
        if let crate::model::PlaylistClipKind::Automation { points, .. } =
            &mut playlist.clips.iter_mut().find(|c| c.id == auto_id).unwrap().kind
        {
            points[0].value = 0.0; // 40 Hz
            points[1].value = 1.0; // 14000 Hz
        }

        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 1.9) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(512);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }
        let early_peak = l[2000..4000]
            .iter()
            .fold(0.0_f32, |a, &b| a.max(b.abs()));
        let late_peak = l[82000..86000]
            .iter()
            .fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(
            late_peak > early_peak * 4.0 && late_peak > 0.15,
            "Filter cutoff sweep should open up 5kHz signal: early={early_peak}, late={late_peak}"
        );
    }
}
