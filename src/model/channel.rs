use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SynthWaveform {
    Saw,
    Square,
    Sine,
    Triangle,
}

impl SynthWaveform {
    pub const ALL: [SynthWaveform; 4] = [
        SynthWaveform::Saw,
        SynthWaveform::Square,
        SynthWaveform::Sine,
        SynthWaveform::Triangle,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KickParams {
    pub base_freq: f32,
    pub punch_freq: f32,
    pub pitch_decay: f32,
    pub amp_decay: f32,
    pub drive: f32,
}

impl Default for KickParams {
    fn default() -> Self {
        Self {
            base_freq: 48.0,
            punch_freq: 175.0,
            pitch_decay: 0.045,
            amp_decay: 0.36,
            drive: 1.35,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnareParams {
    pub tone_freq: f32,
    pub snappy: f32,
    pub decay: f32,
    pub noise_hp: f32,
}

impl Default for SnareParams {
    fn default() -> Self {
        Self {
            tone_freq: 185.0,
            snappy: 0.72,
            decay: 0.18,
            noise_hp: 1400.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HiHatParams {
    pub cutoff: f32,
    pub decay: f32,
    pub metallic: f32,
}

impl Default for HiHatParams {
    fn default() -> Self {
        Self {
            cutoff: 7200.0,
            decay: 0.065,
            metallic: 0.35,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthPreset {
    ClassicSaw,
    NeonSupersaw,
    WarmJunoPad,
    PunchyPluck,
    DeepSub808,
    DreamBell,
    AcidBass,
    RetroBrass,
}

impl SynthPreset {
    pub const ALL: [SynthPreset; 8] = [
        SynthPreset::ClassicSaw,
        SynthPreset::NeonSupersaw,
        SynthPreset::WarmJunoPad,
        SynthPreset::PunchyPluck,
        SynthPreset::DeepSub808,
        SynthPreset::DreamBell,
        SynthPreset::AcidBass,
        SynthPreset::RetroBrass,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SynthPreset::ClassicSaw => "Classic Saw",
            SynthPreset::NeonSupersaw => "Neon Supersaw",
            SynthPreset::WarmJunoPad => "Warm Juno Pad",
            SynthPreset::PunchyPluck => "Punchy Pluck",
            SynthPreset::DeepSub808 => "Deep Sub 808",
            SynthPreset::DreamBell => "Dream Bell",
            SynthPreset::AcidBass => "Acid Bass",
            SynthPreset::RetroBrass => "Retro Brass",
        }
    }

    pub fn params(self) -> PolySynthParams {
        match self {
            SynthPreset::ClassicSaw => PolySynthParams::default(),
            SynthPreset::NeonSupersaw => PolySynthParams {
                waveform: SynthWaveform::Saw,
                attack: 0.012,
                decay: 0.24,
                sustain: 0.72,
                release: 0.34,
                filter_cutoff: 5200.0,
                filter_res: 0.24,
                filter_env_amt: 0.36,
                unison_voices: 3,
                detune_cents: 18.0,
                sub_level: 0.28,
                lfo_rate_hz: 5.2,
                lfo_filter_amt: 0.08,
                lfo_pitch_amt: 0.06,
            },
            SynthPreset::WarmJunoPad => PolySynthParams {
                waveform: SynthWaveform::Saw,
                attack: 0.22,
                decay: 0.55,
                sustain: 0.78,
                release: 0.65,
                filter_cutoff: 1650.0,
                filter_res: 0.16,
                filter_env_amt: 0.22,
                unison_voices: 3,
                detune_cents: 14.0,
                sub_level: 0.20,
                lfo_rate_hz: 0.9,
                lfo_filter_amt: 0.18,
                lfo_pitch_amt: 0.05,
            },
            SynthPreset::PunchyPluck => PolySynthParams {
                waveform: SynthWaveform::Square,
                attack: 0.002,
                decay: 0.16,
                sustain: 0.06,
                release: 0.16,
                filter_cutoff: 3200.0,
                filter_res: 0.32,
                filter_env_amt: 0.68,
                unison_voices: 3,
                detune_cents: 9.0,
                sub_level: 0.12,
                lfo_rate_hz: 4.0,
                lfo_filter_amt: 0.0,
                lfo_pitch_amt: 0.0,
            },
            SynthPreset::DeepSub808 => PolySynthParams {
                waveform: SynthWaveform::Sine,
                attack: 0.004,
                decay: 0.45,
                sustain: 0.80,
                release: 0.24,
                filter_cutoff: 480.0,
                filter_res: 0.12,
                filter_env_amt: 0.18,
                unison_voices: 1,
                detune_cents: 0.0,
                sub_level: 0.65,
                lfo_rate_hz: 4.0,
                lfo_filter_amt: 0.0,
                lfo_pitch_amt: 0.0,
            },
            SynthPreset::DreamBell => PolySynthParams {
                waveform: SynthWaveform::Triangle,
                attack: 0.004,
                decay: 0.38,
                sustain: 0.14,
                release: 0.48,
                filter_cutoff: 5600.0,
                filter_res: 0.18,
                filter_env_amt: 0.28,
                unison_voices: 3,
                detune_cents: 7.0,
                sub_level: 0.0,
                lfo_rate_hz: 5.5,
                lfo_filter_amt: 0.04,
                lfo_pitch_amt: 0.08,
            },
            SynthPreset::AcidBass => PolySynthParams {
                waveform: SynthWaveform::Saw,
                attack: 0.002,
                decay: 0.14,
                sustain: 0.25,
                release: 0.08,
                filter_cutoff: 620.0,
                filter_res: 0.72,
                filter_env_amt: 0.82,
                unison_voices: 1,
                detune_cents: 0.0,
                sub_level: 0.30,
                lfo_rate_hz: 3.5,
                lfo_filter_amt: 0.06,
                lfo_pitch_amt: 0.0,
            },
            SynthPreset::RetroBrass => PolySynthParams {
                waveform: SynthWaveform::Saw,
                attack: 0.032,
                decay: 0.28,
                sustain: 0.64,
                release: 0.26,
                filter_cutoff: 2100.0,
                filter_res: 0.26,
                filter_env_amt: 0.65,
                unison_voices: 3,
                detune_cents: 16.0,
                sub_level: 0.22,
                lfo_rate_hz: 4.8,
                lfo_filter_amt: 0.05,
                lfo_pitch_amt: 0.04,
            },
        }
    }
}

fn default_unison_voices() -> u8 {
    1
}
fn default_detune_cents() -> f32 {
    12.0
}
fn default_lfo_rate_hz() -> f32 {
    4.5
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PolySynthParams {
    pub waveform: SynthWaveform,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub filter_cutoff: f32,
    pub filter_res: f32,
    pub filter_env_amt: f32,
    #[serde(default = "default_unison_voices")]
    pub unison_voices: u8,
    #[serde(default = "default_detune_cents")]
    pub detune_cents: f32,
    #[serde(default)]
    pub sub_level: f32,
    #[serde(default = "default_lfo_rate_hz")]
    pub lfo_rate_hz: f32,
    #[serde(default)]
    pub lfo_filter_amt: f32,
    #[serde(default)]
    pub lfo_pitch_amt: f32,
}

impl Default for PolySynthParams {
    fn default() -> Self {
        Self {
            waveform: SynthWaveform::Saw,
            attack: 0.008,
            decay: 0.18,
            sustain: 0.45,
            release: 0.22,
            filter_cutoff: 2200.0,
            filter_res: 0.28,
            filter_env_amt: 0.45,
            unison_voices: 1,
            detune_cents: 12.0,
            sub_level: 0.0,
            lfo_rate_hz: 4.5,
            lfo_filter_amt: 0.0,
            lfo_pitch_amt: 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SamplerParams {
    pub sample_path: Option<PathBuf>,
    pub relative_path: Option<PathBuf>,
    #[serde(skip)]
    pub sample_id: Option<usize>,
    pub sample_name: String,
    pub pitch_semitones: f32,
    pub trim_start: f32,
    pub trim_end: f32,
    pub reverse: bool,
}

impl Default for SamplerParams {
    fn default() -> Self {
        Self {
            sample_path: None,
            relative_path: None,
            sample_id: None,
            sample_name: "Empty".to_string(),
            pitch_semitones: 0.0,
            trim_start: 0.0,
            trim_end: 1.0,
            reverse: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum InstrumentKind {
    Kick(KickParams),
    Snare(SnareParams),
    HiHat(HiHatParams),
    PolySynth(PolySynthParams),
    Sampler(SamplerParams),
}

impl InstrumentKind {
    pub fn short_tag(&self) -> &'static str {
        match self {
            InstrumentKind::Kick(_) => "KCK",
            InstrumentKind::Snare(_) => "SNR",
            InstrumentKind::HiHat(_) => "HAT",
            InstrumentKind::PolySynth(_) => "SYN",
            InstrumentKind::Sampler(_) => "SMP",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Channel {
    pub name: String,
    pub color: [u8; 3],
    pub instrument: InstrumentKind,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    /// Mixer track routing: 0 = Master, 1..=16 = Insert 1..16.
    pub mixer_track: usize,
    /// FL Studio-style choke groups (0 = off, 1..=8 = group number).
    #[serde(default)]
    pub cut_group: u8,
    #[serde(default)]
    pub cut_by: u8,
}

impl Channel {
    pub fn new_kick(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [255, 132, 46],
            instrument: InstrumentKind::Kick(KickParams::default()),
            volume: 0.92,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_snare(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [238, 96, 85],
            instrument: InstrumentKind::Snare(SnareParams::default()),
            volume: 0.78,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_hihat(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [45, 212, 191],
            instrument: InstrumentKind::HiHat(HiHatParams::default()),
            volume: 0.62,
            pan: 0.12,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_poly_synth(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [96, 165, 250],
            instrument: InstrumentKind::PolySynth(PolySynthParams::default()),
            volume: 0.68,
            pan: -0.05,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_sampler(name: &str, path: PathBuf, sample_id: Option<usize>, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [167, 139, 250],
            instrument: InstrumentKind::Sampler(SamplerParams {
                sample_name: name.to_string(),
                sample_path: Some(path),
                relative_path: None,
                sample_id,
                ..Default::default()
            }),
            volume: 0.85,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }
}
