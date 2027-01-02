use crate::dsp::FxProcessor;
use crate::model::{
    AutomationPoint, AutomationTarget, BiquadFilterParams, BitcrusherParams, Channel,
    ChorusParams, CompressorParams, Eq3BandParams, InstrumentKind, KickParams, Note, Pattern,
    PlayMode, Playlist, PlaylistClipKind, ReverbParams, SaturationParams, StereoDelayParams,
    StretchMode, SynthWaveform, WidenerParams, NoiseGateParams, TransientShaperParams, GrossBeatParams, PhaserParams, FlangerParams, AutoPanParams, RingModParams, FxSlotConfig, TOTAL_MIXER_TRACKS,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

/// Pre-decoded stereo sample buffer shared between UI and Audio thread.
/// Dropped only on the UI thread via the GC ring buffer.
#[derive(Debug)]
pub struct SampleData {
    pub name: String,
    pub sample_rate: u32,
    pub samples_l: Vec<f32>,
    pub samples_r: Vec<f32>,
}

impl SampleData {
    pub fn frame_count(&self) -> usize {
        self.samples_l.len().min(self.samples_r.len())
    }

    pub fn duration_seconds(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frame_count() as f32 / self.sample_rate as f32
        }
    }
}

/// Lock-free copyable snapshot of a channel's DSP parameters for the audio thread.
#[derive(Clone, Copy, Debug)]
pub enum AudioInstrumentConfig {
    Kick {
        base_freq: f32,
        punch_freq: f32,
        pitch_decay: f32,
        amp_decay: f32,
        drive: f32,
    },
    Snare {
        tone_freq: f32,
        snappy: f32,
        decay: f32,
        noise_hp: f32,
    },
    HiHat {
        cutoff: f32,
        decay: f32,
        metallic: f32,
    },
    PolySynth {
        waveform: SynthWaveform,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        filter_cutoff: f32,
        filter_res: f32,
        filter_env_amt: f32,
        unison_voices: u8,
        detune_cents: f32,
        sub_level: f32,
        lfo_rate_hz: f32,
        lfo_filter_amt: f32,
        lfo_pitch_amt: f32,
    },
    Bass808 {
        base_freq: f32,
        punch_freq: f32,
        pitch_decay: f32,
        amp_decay: f32,
        drive: f32,
        tone_cutoff: f32,
        glide_ms: f32,
    },
    FmSynth {
        mod_ratio: f32,
        mod_index: f32,
        feedback: f32,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
    },
    Clap {
        tone_hz: f32,
        spread_ms: f32,
        decay: f32,
        snappy: f32,
    },
    Pluck {
        damping: f32,
        brightness: f32,
        decay: f32,
    },
    Organ {
        drawbar_8: f32,
        drawbar_4: f32,
        drawbar_2: f32,
        tremolo_rate: f32,
        tremolo_depth: f32,
        release: f32,
    },
    Cowbell {
        freq_a: f32,
        freq_b: f32,
        decay: f32,
        tone_hz: f32,
    },
    Shaker {
        cutoff: f32,
        attack: f32,
        decay: f32,
    },
    Tom {
        base_freq: f32,
        sweep_hz: f32,
        decay: f32,
        drive: f32,
    },
    Brass {
        detune_cents: f32,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        cutoff: f32,
    },
    Extra {
        kind: crate::model::channel::ExtraInstrumentKind,
        tone_hz: f32,
        decay: f32,
        param: f32,
        drive: f32,
    },
    Sampler {
        sample_id: Option<usize>,
        pitch_semitones: f32,
        trim_start: f32,
        trim_end: f32,
        reverse: bool,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        loop_enabled: bool,
        loop_start: f32,
        loop_end: f32,
    },
}

impl Default for AudioInstrumentConfig {
    fn default() -> Self {
        let p = KickParams::default();
        AudioInstrumentConfig::Kick {
            base_freq: p.base_freq,
            punch_freq: p.punch_freq,
            pitch_decay: p.pitch_decay,
            amp_decay: p.amp_decay,
            drive: p.drive,
        }
    }
}

impl AudioInstrumentConfig {
    pub fn from_instrument(inst: &InstrumentKind) -> Self {
        match inst {
            InstrumentKind::Kick(p) => AudioInstrumentConfig::Kick {
                base_freq: p.base_freq,
                punch_freq: p.punch_freq,
                pitch_decay: p.pitch_decay,
                amp_decay: p.amp_decay,
                drive: p.drive,
            },
            InstrumentKind::Snare(p) => AudioInstrumentConfig::Snare {
                tone_freq: p.tone_freq,
                snappy: p.snappy,
                decay: p.decay,
                noise_hp: p.noise_hp,
            },
            InstrumentKind::HiHat(p) => AudioInstrumentConfig::HiHat {
                cutoff: p.cutoff,
                decay: p.decay,
                metallic: p.metallic,
            },
            InstrumentKind::PolySynth(p) => AudioInstrumentConfig::PolySynth {
                waveform: p.waveform,
                attack: p.attack,
                decay: p.decay,
                sustain: p.sustain,
                release: p.release,
                filter_cutoff: p.filter_cutoff,
                filter_res: p.filter_res,
                filter_env_amt: p.filter_env_amt,
                unison_voices: p.unison_voices,
                detune_cents: p.detune_cents,
                sub_level: p.sub_level,
                lfo_rate_hz: p.lfo_rate_hz,
                lfo_filter_amt: p.lfo_filter_amt,
                lfo_pitch_amt: p.lfo_pitch_amt,
            },
            InstrumentKind::Bass808(p) => AudioInstrumentConfig::Bass808 {
                base_freq: p.base_freq,
                punch_freq: p.punch_freq,
                pitch_decay: p.pitch_decay,
                amp_decay: p.amp_decay,
                drive: p.drive,
                tone_cutoff: p.tone_cutoff,
                glide_ms: p.glide_ms,
            },
            InstrumentKind::FmSynth(p) => AudioInstrumentConfig::FmSynth {
                mod_ratio: p.mod_ratio,
                mod_index: p.mod_index,
                feedback: p.feedback,
                attack: p.attack,
                decay: p.decay,
                sustain: p.sustain,
                release: p.release,
            },
            InstrumentKind::Clap(p) => AudioInstrumentConfig::Clap {
                tone_hz: p.tone_hz,
                spread_ms: p.spread_ms,
                decay: p.decay,
                snappy: p.snappy,
            },
            InstrumentKind::Pluck(p) => AudioInstrumentConfig::Pluck {
                damping: p.damping,
                brightness: p.brightness,
                decay: p.decay,
            },
            InstrumentKind::Organ(p) => AudioInstrumentConfig::Organ {
                drawbar_8: p.drawbar_8,
                drawbar_4: p.drawbar_4,
                drawbar_2: p.drawbar_2,
                tremolo_rate: p.tremolo_rate,
                tremolo_depth: p.tremolo_depth,
                release: p.release,
            },
            InstrumentKind::Cowbell(p) => AudioInstrumentConfig::Cowbell {
                freq_a: p.freq_a,
                freq_b: p.freq_b,
                decay: p.decay,
                tone_hz: p.tone_hz,
            },
            InstrumentKind::Shaker(p) => AudioInstrumentConfig::Shaker {
                cutoff: p.cutoff,
                attack: p.attack,
                decay: p.decay,
            },
            InstrumentKind::Tom(p) => AudioInstrumentConfig::Tom {
                base_freq: p.base_freq,
                sweep_hz: p.sweep_hz,
                decay: p.decay,
                drive: p.drive,
            },
            InstrumentKind::Brass(p) => AudioInstrumentConfig::Brass {
                detune_cents: p.detune_cents,
                attack: p.attack,
                decay: p.decay,
                sustain: p.sustain,
                release: p.release,
                cutoff: p.cutoff,
            },
            InstrumentKind::Extra(p) => AudioInstrumentConfig::Extra {
                kind: p.kind,
                tone_hz: p.tone_hz,
                decay: p.decay,
                param: p.param,
                drive: p.drive,
            },
            InstrumentKind::Sampler(p) => AudioInstrumentConfig::Sampler {
                sample_id: p.sample_id,
                pitch_semitones: p.pitch_semitones,
                trim_start: p.trim_start,
                trim_end: p.trim_end,
                reverse: p.reverse,
                attack: p.attack,
                decay: p.decay,
                sustain: p.sustain,
                release: p.release,
                loop_enabled: p.loop_enabled,
                loop_start: p.loop_start,
                loop_end: p.loop_end,
            },
        }
    }

    #[cfg(test)]
    pub fn default_kick() -> Self {
        Self::from_instrument(&InstrumentKind::Kick(KickParams::default()))
    }
    #[cfg(test)]
    pub fn default_snare() -> Self {
        Self::from_instrument(&InstrumentKind::Snare(
            crate::model::channel::SnareParams::default(),
        ))
    }
    #[cfg(test)]
    pub fn default_hihat() -> Self {
        Self::from_instrument(&InstrumentKind::HiHat(
            crate::model::channel::HiHatParams::default(),
        ))
    }
    #[cfg(test)]
    pub fn default_synth() -> Self {
        Self::from_instrument(&InstrumentKind::PolySynth(
            crate::model::channel::PolySynthParams::default(),
        ))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AudioChannelConfig {
    pub active: bool,
    pub instrument: AudioInstrumentConfig,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub mixer_track: usize,
    pub cut_group: u8,
    pub cut_by: u8,
}

impl Default for AudioChannelConfig {
    fn default() -> Self {
        Self {
            active: false,
            instrument: AudioInstrumentConfig::default(),
            volume: 0.8,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track: 0,
            cut_group: 0,
            cut_by: 0,
        }
    }
}

impl AudioChannelConfig {
    pub fn from_channel(ch: &Channel) -> Self {
        Self {
            active: true,
            instrument: AudioInstrumentConfig::from_instrument(&ch.instrument),
            volume: ch.volume,
            pan: ch.pan,
            mute: ch.mute,
            solo: ch.solo,
            mixer_track: ch.mixer_track.min(TOTAL_MIXER_TRACKS - 1),
            cut_group: ch.cut_group.min(8),
            cut_by: ch.cut_by.min(8),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AudioPatternChannel {
    pub steps: Vec<bool>,
    pub velocities: Vec<f32>,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug)]
pub struct AudioPatternData {
    pub step_count: usize,
    pub length_ticks: u32,
    pub channels: Vec<AudioPatternChannel>,
}

impl AudioPatternData {
    pub fn from_pattern(pattern: &Pattern) -> Self {
        let channels = pattern
            .step_lanes
            .iter()
            .enumerate()
            .map(|(idx, lane)| {
                let mut notes = pattern.piano_roll.get(idx).cloned().unwrap_or_default();
                notes.sort_by_key(|n| (n.start_tick, n.midi_note));
                AudioPatternChannel {
                    steps: lane.steps.clone(),
                    velocities: lane.velocities.clone(),
                    notes,
                }
            })
            .collect();
        Self {
            step_count: pattern.step_count,
            length_ticks: pattern.length_ticks(),
            channels,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum AudioPlaylistClipKind {
    Pattern {
        pattern_idx: usize,
    },
    Audio {
        sample_id: usize,
        mixer_track: usize,
        gain: f32,
        fade_in_ticks: u32,
        fade_out_ticks: u32,
        pitch_semitones: f32,
        reverse: bool,
        stretch_rate: f32,
        stretch_mode: StretchMode,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct AudioPlaylistClip {
    pub id: u64,
    pub start_tick: u32,
    pub length_ticks: u32,
    pub content_offset_ticks: u32,
    pub kind: AudioPlaylistClipKind,
}

#[derive(Clone, Copy, Debug)]
pub struct AudioAutomationClip {
    pub start_tick: u32,
    pub length_ticks: u32,
    pub content_offset_ticks: u32,
    pub target: AutomationTarget,
    pub point_start: usize,
    pub point_len: usize,
}

#[derive(Clone, Debug)]
pub struct AudioPlaylistData {
    pub clips: Vec<AudioPlaylistClip>,
    pub automations: Vec<AudioAutomationClip>,
    pub auto_points: Vec<AutomationPoint>,
    pub loop_enabled: bool,
    pub loop_start_tick: u32,
    pub loop_end_tick: u32,
    pub song_end_tick: u32,
}

impl AudioPlaylistData {
    pub fn from_playlist(playlist: &Playlist) -> Self {
        let mut clips = Vec::new();
        let mut automations = Vec::new();
        let mut auto_points = Vec::new();

        for c in &playlist.clips {
            if c.muted || !playlist.is_track_audible(c.track_idx) {
                continue;
            }
            match &c.kind {
                PlaylistClipKind::Pattern { pattern_idx } => {
                    clips.push(AudioPlaylistClip {
                        id: c.id,
                        start_tick: c.start_tick,
                        length_ticks: c.length_ticks,
                        content_offset_ticks: c.content_offset_ticks,
                        kind: AudioPlaylistClipKind::Pattern {
                            pattern_idx: *pattern_idx,
                        },
                    });
                }
                PlaylistClipKind::Audio {
                    sample_id,
                    mixer_track,
                    gain,
                    pitch_semitones,
                    reverse,
                    stretch_rate,
                    stretch_mode,
                    ..
                } => {
                    let Some(sid) = *sample_id else {
                        continue;
                    };
                    let effective_track = playlist
                        .tracks
                        .get(c.track_idx)
                        .and_then(|t| t.mixer_track)
                        .unwrap_or(*mixer_track)
                        .min(TOTAL_MIXER_TRACKS - 1);
                    let (fade_in_ticks, fade_out_ticks) = playlist.compute_clip_fades(c);
                    clips.push(AudioPlaylistClip {
                        id: c.id,
                        start_tick: c.start_tick,
                        length_ticks: c.length_ticks,
                        content_offset_ticks: c.content_offset_ticks,
                        kind: AudioPlaylistClipKind::Audio {
                            sample_id: sid,
                            mixer_track: effective_track,
                            gain: *gain,
                            fade_in_ticks,
                            fade_out_ticks,
                            pitch_semitones: *pitch_semitones,
                            reverse: *reverse,
                            stretch_rate: *stretch_rate,
                            stretch_mode: *stretch_mode,
                        },
                    });
                }
                PlaylistClipKind::Automation { target, points, .. } => {
                    if points.is_empty() {
                        continue;
                    }
                    let point_start = auto_points.len();
                    auto_points.extend_from_slice(points);
                    automations.push(AudioAutomationClip {
                        start_tick: c.start_tick,
                        length_ticks: c.length_ticks,
                        content_offset_ticks: c.content_offset_ticks,
                        target: *target,
                        point_start,
                        point_len: points.len(),
                    });
                }
            }
        }
        Self {
            clips,
            automations,
            auto_points,
            loop_enabled: playlist.loop_enabled,
            loop_start_tick: playlist.loop_start_tick,
            loop_end_tick: playlist.loop_end_tick,
            song_end_tick: playlist.song_end_tick(),
        }
    }
}

/// Discrete lock-free commands sent from the UI thread to the Audio thread.
#[allow(dead_code)]
pub enum AudioCommand {
    Play,
    Stop,
    SetPlayMode(PlayMode),
    SetBpm(f32),
    SetSwing(f32),
    SetActivePattern(usize),
    SeekTick(f64),
    SetChannelCount(usize),
    SetChannelConfig {
        channel_idx: usize,
        config: AudioChannelConfig,
    },
    TriggerNote {
        channel_idx: usize,
        midi_note: u8,
        velocity: f32,
        duration_ticks: Option<u32>,
    },
    StopChannelNotes {
        channel_idx: usize,
    },
    UpdatePatternSnapshot {
        pattern_idx: usize,
        data: Box<AudioPatternData>,
    },
    UpdatePlaylistSnapshot {
        data: Box<AudioPlaylistData>,
    },
    SetMixerTrack {
        track_idx: usize,
        volume: f32,
        pan: f32,
        mute: bool,
        solo: bool,
    },
    SetMasterVolume(f32),
    SetMetronome(bool),
    PlayWithCountIn {
        bars: u8,
    },
    SetMasterLimiter {
        enabled: bool,
        ceiling_db: f32,
    },
    SetFxSlotEnabled {
        track_idx: usize,
        slot_idx: usize,
        enabled: bool,
    },
    SetFxProcessor {
        track_idx: usize,
        slot_idx: usize,
        enabled: bool,
        processor: Box<FxProcessor>,
    },
    UpdateFxEq {
        track_idx: usize,
        slot_idx: usize,
        params: Eq3BandParams,
    },
    UpdateFxFilter {
        track_idx: usize,
        slot_idx: usize,
        params: BiquadFilterParams,
    },
    UpdateFxDelay {
        track_idx: usize,
        slot_idx: usize,
        params: StereoDelayParams,
    },
    UpdateFxReverb {
        track_idx: usize,
        slot_idx: usize,
        params: ReverbParams,
    },
    UpdateFxCompressor {
        track_idx: usize,
        slot_idx: usize,
        params: CompressorParams,
    },
    UpdateFxSaturation {
        track_idx: usize,
        slot_idx: usize,
        params: SaturationParams,
    },
    UpdateFxBitcrusher {
        track_idx: usize,
        slot_idx: usize,
        params: BitcrusherParams,
    },
    UpdateFxChorus {
        track_idx: usize,
        slot_idx: usize,
        params: ChorusParams,
    },
    UpdateFxWidener {
        track_idx: usize,
        slot_idx: usize,
        params: WidenerParams,
    },
    UpdateFxGate {
        track_idx: usize,
        slot_idx: usize,
        params: NoiseGateParams,
    },
    UpdateFxTransient {
        track_idx: usize,
        slot_idx: usize,
        params: TransientShaperParams,
    },
    UpdateFxGrossBeat {
        track_idx: usize,
        slot_idx: usize,
        params: GrossBeatParams,
    },
    UpdateFxPhaser {
        track_idx: usize,
        slot_idx: usize,
        params: PhaserParams,
    },
    UpdateFxFlanger {
        track_idx: usize,
        slot_idx: usize,
        params: FlangerParams,
    },
    UpdateFxAutoPan {
        track_idx: usize,
        slot_idx: usize,
        params: AutoPanParams,
    },
    UpdateFxRingMod {
        track_idx: usize,
        slot_idx: usize,
        params: RingModParams,
    },
    UpdateFxConfig {
        track_idx: usize,
        slot_idx: usize,
        config: Box<FxSlotConfig>,
    },
    SetMixerRouting {
        track_idx: usize,
        sidechain_source: Option<usize>,
        sidechain_amount: f32,
        send_target: Option<usize>,
        send_amount: f32,
        send2_target: Option<usize>,
        send2_amount: f32,
    },
    LoadSampleSlot {
        sample_id: usize,
        data: Arc<SampleData>,
    },
    RemoveSampleSlot {
        sample_id: usize,
    },
    PreviewSample {
        data: Arc<SampleData>,
    },
    StopPreview,
    ClearAllPatterns,
    ClearAllSamples,
}

/// Retired heap objects returned from the Audio thread to the UI thread for safe deallocation.
#[allow(dead_code)]
pub enum RetiredAudioData {
    Pattern(Box<AudioPatternData>),
    Playlist(Box<AudioPlaylistData>),
    Sample(Arc<SampleData>),
    Fx(Box<FxProcessor>),
    FxConfig(Box<FxSlotConfig>),
}

pub const SPECTRUM_BANDS: usize = 16;
pub const SCOPE_SAMPLES: usize = 48;

/// Atomic telemetry written by the Audio thread and read by the UI thread without locks.
pub struct AudioTelemetry {
    pub is_playing: AtomicBool,
    pub song_mode: AtomicBool,
    pub playhead_tick_bits: AtomicU32,
    pub current_step: AtomicUsize,
    pub cpu_load_bits: AtomicU32,
    pub preview_active: AtomicBool,
    pub track_peak_l_bits: [AtomicU32; TOTAL_MIXER_TRACKS],
    pub track_peak_r_bits: [AtomicU32; TOTAL_MIXER_TRACKS],
    pub spectrum_bits: [AtomicU32; SPECTRUM_BANDS],
    pub scope_bits: [AtomicU32; SCOPE_SAMPLES],
    pub lufs_bits: AtomicU32,
    pub count_in_active: AtomicBool,
    pub count_in_beat: AtomicU32,
    pub actual_sample_rate: AtomicU32,
    pub actual_channels: AtomicU32,
    pub audio_running: AtomicBool,
    pub audio_error: AtomicBool,
}

impl AudioTelemetry {
    pub fn new() -> Self {
        Self {
            is_playing: AtomicBool::new(false),
            song_mode: AtomicBool::new(false),
            playhead_tick_bits: AtomicU32::new(0.0_f32.to_bits()),
            current_step: AtomicUsize::new(0),
            cpu_load_bits: AtomicU32::new(0.0_f32.to_bits()),
            preview_active: AtomicBool::new(false),
            track_peak_l_bits: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            track_peak_r_bits: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            spectrum_bits: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            scope_bits: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            lufs_bits: AtomicU32::new((-60.0_f32).to_bits()),
            count_in_active: AtomicBool::new(false),
            count_in_beat: AtomicU32::new(0),
            actual_sample_rate: AtomicU32::new(48000),
            actual_channels: AtomicU32::new(2),
            audio_running: AtomicBool::new(false),
            audio_error: AtomicBool::new(false),
        }
    }

    #[inline(always)]
    pub fn set_spectrum_band(&self, band: usize, val: f32) {
        if band < SPECTRUM_BANDS {
            self.spectrum_bits[band].store(val.to_bits(), Ordering::Relaxed);
        }
    }

    #[inline(always)]
    pub fn spectrum_band(&self, band: usize) -> f32 {
        if band < SPECTRUM_BANDS {
            f32::from_bits(self.spectrum_bits[band].load(Ordering::Relaxed))
        } else {
            0.0
        }
    }

    #[inline(always)]
    pub fn set_scope_sample(&self, idx: usize, val: f32) {
        if idx < SCOPE_SAMPLES {
            self.scope_bits[idx].store(val.to_bits(), Ordering::Relaxed);
        }
    }

    #[inline(always)]
    pub fn scope_sample(&self, idx: usize) -> f32 {
        if idx < SCOPE_SAMPLES {
            f32::from_bits(self.scope_bits[idx].load(Ordering::Relaxed))
        } else {
            0.0
        }
    }

    #[inline(always)]
    pub fn set_lufs_db(&self, db: f32) {
        self.lufs_bits.store(db.to_bits(), Ordering::Relaxed);
    }

    #[inline(always)]
    pub fn lufs_db(&self) -> f32 {
        f32::from_bits(self.lufs_bits.load(Ordering::Relaxed))
    }

    #[inline(always)]
    pub fn set_playhead_tick(&self, tick: f32) {
        self.playhead_tick_bits
            .store(tick.to_bits(), Ordering::Relaxed);
    }

    #[inline(always)]
    pub fn playhead_tick(&self) -> f32 {
        f32::from_bits(self.playhead_tick_bits.load(Ordering::Relaxed))
    }

    #[inline(always)]
    pub fn set_cpu_load(&self, load: f32) {
        self.cpu_load_bits.store(load.to_bits(), Ordering::Relaxed);
    }

    #[inline(always)]
    pub fn cpu_load(&self) -> f32 {
        f32::from_bits(self.cpu_load_bits.load(Ordering::Relaxed))
    }

    #[inline(always)]
    pub fn set_track_peak(&self, track_idx: usize, left: f32, right: f32) {
        if track_idx < TOTAL_MIXER_TRACKS {
            self.track_peak_l_bits[track_idx].store(left.to_bits(), Ordering::Relaxed);
            self.track_peak_r_bits[track_idx].store(right.to_bits(), Ordering::Relaxed);
        }
    }

    #[inline(always)]
    pub fn track_peak(&self, track_idx: usize) -> (f32, f32) {
        if track_idx < TOTAL_MIXER_TRACKS {
            (
                f32::from_bits(self.track_peak_l_bits[track_idx].load(Ordering::Relaxed)),
                f32::from_bits(self.track_peak_r_bits[track_idx].load(Ordering::Relaxed)),
            )
        } else {
            (0.0, 0.0)
        }
    }
}

impl Default for AudioTelemetry {
    fn default() -> Self {
        Self::new()
    }
}
