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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bass808Params {
    pub base_freq: f32,
    pub punch_freq: f32,
    pub pitch_decay: f32,
    pub amp_decay: f32,
    pub drive: f32,
    pub tone_cutoff: f32,
    pub glide_ms: f32,
}

impl Default for Bass808Params {
    fn default() -> Self {
        Self {
            base_freq: 41.2, // E1
            punch_freq: 145.0,
            pitch_decay: 0.055,
            amp_decay: 0.95,
            drive: 1.8,
            tone_cutoff: 900.0,
            glide_ms: 45.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FmSynthParams {
    pub mod_ratio: f32,
    pub mod_index: f32,
    pub feedback: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
}

impl Default for FmSynthParams {
    fn default() -> Self {
        Self {
            mod_ratio: 2.0,
            mod_index: 2.4,
            feedback: 0.15,
            attack: 0.005,
            decay: 0.35,
            sustain: 0.45,
            release: 0.25,
        }
    }
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_sampler_attack() -> f32 {
    0.002
}

fn default_sampler_decay() -> f32 {
    0.05
}

fn default_sampler_release() -> f32 {
    0.02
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
    #[serde(default = "default_sampler_attack")]
    pub attack: f32,
    #[serde(default = "default_sampler_decay")]
    pub decay: f32,
    #[serde(default = "default_one_f32")]
    pub sustain: f32,
    #[serde(default = "default_sampler_release")]
    pub release: f32,
    #[serde(default)]
    pub loop_enabled: bool,
    #[serde(default)]
    pub loop_start: f32,
    #[serde(default = "default_one_f32")]
    pub loop_end: f32,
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
            attack: default_sampler_attack(),
            decay: default_sampler_decay(),
            sustain: 1.0,
            release: default_sampler_release(),
            loop_enabled: false,
            loop_start: 0.0,
            loop_end: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClapParams {
    pub tone_hz: f32,
    pub spread_ms: f32,
    pub decay: f32,
    pub snappy: f32,
}

impl Default for ClapParams {
    fn default() -> Self {
        Self {
            tone_hz: 1150.0,
            spread_ms: 11.0,
            decay: 0.22,
            snappy: 0.85,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluckParams {
    pub damping: f32,
    pub brightness: f32,
    pub decay: f32,
}

impl Default for PluckParams {
    fn default() -> Self {
        Self {
            damping: 0.45,
            brightness: 0.75,
            decay: 0.992,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrganParams {
    pub drawbar_8: f32,
    pub drawbar_4: f32,
    pub drawbar_2: f32,
    pub tremolo_rate: f32,
    pub tremolo_depth: f32,
    pub release: f32,
}

impl Default for OrganParams {
    fn default() -> Self {
        Self {
            drawbar_8: 0.85,
            drawbar_4: 0.55,
            drawbar_2: 0.28,
            tremolo_rate: 4.5,
            tremolo_depth: 0.22,
            release: 0.18,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CowbellParams {
    pub freq_a: f32,
    pub freq_b: f32,
    pub decay: f32,
    pub tone_hz: f32,
}

impl Default for CowbellParams {
    fn default() -> Self {
        Self {
            freq_a: 540.0,
            freq_b: 800.0,
            decay: 0.28,
            tone_hz: 1100.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShakerParams {
    pub cutoff: f32,
    pub attack: f32,
    pub decay: f32,
}

impl Default for ShakerParams {
    fn default() -> Self {
        Self {
            cutoff: 4500.0,
            attack: 0.018,
            decay: 0.085,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TomParams {
    pub base_freq: f32,
    pub sweep_hz: f32,
    pub decay: f32,
    pub drive: f32,
}

impl Default for TomParams {
    fn default() -> Self {
        Self {
            base_freq: 110.0,
            sweep_hz: 90.0,
            decay: 0.26,
            drive: 1.15,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrassParams {
    pub detune_cents: f32,
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub cutoff: f32,
}

impl Default for BrassParams {
    fn default() -> Self {
        Self {
            detune_cents: 14.0,
            attack: 0.065,
            decay: 0.28,
            sustain: 0.72,
            release: 0.35,
            cutoff: 2400.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtraInstrumentKind {
    Rimshot,
    RideCymbal,
    CrashCymbal,
    Woodblock,
    Conga,
    Bongo,
    TrianglePerc,
    Acid303,
    Chip8Bit,
    SubSine,
    StringPad,
    ChoirPad,
    BellChime,
    Mallet,
    NoiseRiser,
    LaserZap,
    GranularPad,
    ElectricBass,
    AdditiveSynth,
}

impl ExtraInstrumentKind {
    pub const ALL: [ExtraInstrumentKind; 19] = [
        Self::Rimshot,
        Self::RideCymbal,
        Self::CrashCymbal,
        Self::Woodblock,
        Self::Conga,
        Self::Bongo,
        Self::TrianglePerc,
        Self::Acid303,
        Self::Chip8Bit,
        Self::SubSine,
        Self::StringPad,
        Self::ChoirPad,
        Self::BellChime,
        Self::Mallet,
        Self::NoiseRiser,
        Self::LaserZap,
        Self::GranularPad,
        Self::ElectricBass,
        Self::AdditiveSynth,
    ];

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Rimshot => "RIM",
            Self::RideCymbal => "RID",
            Self::CrashCymbal => "CRS",
            Self::Woodblock => "WDB",
            Self::Conga => "CNG",
            Self::Bongo => "BNG",
            Self::TrianglePerc => "TRI",
            Self::Acid303 => "303",
            Self::Chip8Bit => "CHP",
            Self::SubSine => "SUB",
            Self::StringPad => "STR",
            Self::ChoirPad => "CHR",
            Self::BellChime => "BEL",
            Self::Mallet => "MLT",
            Self::NoiseRiser => "RSR",
            Self::LaserZap => "ZAP",
            Self::GranularPad => "GRN",
            Self::ElectricBass => "EBS",
            Self::AdditiveSynth => "ADD",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Rimshot => "Rimshot",
            Self::RideCymbal => "Ride Cymbal",
            Self::CrashCymbal => "Crash Cymbal",
            Self::Woodblock => "Woodblock",
            Self::Conga => "Conga",
            Self::Bongo => "Bongo",
            Self::TrianglePerc => "Triangle Perc",
            Self::Acid303 => "Acid 303 Bass",
            Self::Chip8Bit => "8-Bit Chiptune",
            Self::SubSine => "Sub Sine Bass",
            Self::StringPad => "String Pad",
            Self::ChoirPad => "Choir Pad",
            Self::BellChime => "Bell / Celesta",
            Self::Mallet => "Marimba / Mallet",
            Self::NoiseRiser => "Noise Riser FX",
            Self::LaserZap => "Laser Zap FX",
            Self::GranularPad => "Granular Pad (Granulizer)",
            Self::ElectricBass => "Electric Bass (BooBass)",
            Self::AdditiveSynth => "Additive Synth (Harmor)",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Self::Rimshot | Self::Woodblock => [251, 191, 36],
            Self::RideCymbal | Self::CrashCymbal | Self::TrianglePerc => [148, 163, 184],
            Self::Conga | Self::Bongo => [249, 115, 22],
            Self::Acid303 | Self::SubSine | Self::ElectricBass => [244, 63, 94],
            Self::Chip8Bit | Self::AdditiveSynth => [163, 230, 53],
            Self::StringPad | Self::ChoirPad | Self::GranularPad => [192, 132, 252],
            Self::BellChime | Self::Mallet => [56, 189, 248],
            Self::NoiseRiser | Self::LaserZap => [45, 212, 191],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtraSynthParams {
    pub kind: ExtraInstrumentKind,
    pub tone_hz: f32,
    pub decay: f32,
    pub param: f32,
    pub drive: f32,
}

impl ExtraSynthParams {
    pub fn default_for(kind: ExtraInstrumentKind) -> Self {
        let (tone_hz, decay, param, drive) = match kind {
            ExtraInstrumentKind::Rimshot => (1600.0, 0.08, 0.5, 1.3),
            ExtraInstrumentKind::RideCymbal => (5500.0, 0.85, 0.5, 1.0),
            ExtraInstrumentKind::CrashCymbal => (4200.0, 1.45, 0.5, 1.0),
            ExtraInstrumentKind::Woodblock => (950.0, 0.14, 0.5, 1.0),
            ExtraInstrumentKind::Conga => (1200.0, 0.34, 0.5, 1.25),
            ExtraInstrumentKind::Bongo => (1500.0, 0.22, 0.5, 1.2),
            ExtraInstrumentKind::TrianglePerc => (4200.0, 0.95, 0.5, 1.0),
            ExtraInstrumentKind::Acid303 => (950.0, 0.38, 0.65, 2.2),
            ExtraInstrumentKind::Chip8Bit => (3000.0, 0.32, 0.35, 1.0),
            ExtraInstrumentKind::SubSine => (400.0, 0.72, 0.5, 1.3),
            ExtraInstrumentKind::StringPad => (2200.0, 1.3, 0.5, 1.0),
            ExtraInstrumentKind::ChoirPad => (1800.0, 1.3, 0.3, 1.0),
            ExtraInstrumentKind::BellChime => (3600.0, 1.2, 0.5, 1.0),
            ExtraInstrumentKind::Mallet => (2600.0, 0.48, 0.5, 1.0),
            ExtraInstrumentKind::NoiseRiser => (3200.0, 1.1, 0.5, 1.0),
            ExtraInstrumentKind::LaserZap => (2400.0, 0.22, 0.5, 1.6),
            ExtraInstrumentKind::GranularPad => (2800.0, 1.6, 0.6, 1.0),
            ExtraInstrumentKind::ElectricBass => (800.0, 0.45, 0.4, 1.5),
            ExtraInstrumentKind::AdditiveSynth => (3200.0, 0.8, 0.55, 1.0),
        };
        Self { kind, tone_hz, decay, param, drive }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum InstrumentKind {
    Kick(KickParams),
    Snare(SnareParams),
    HiHat(HiHatParams),
    Clap(ClapParams),
    Cowbell(CowbellParams),
    Shaker(ShakerParams),
    Tom(TomParams),
    PolySynth(PolySynthParams),
    Bass808(Bass808Params),
    FmSynth(FmSynthParams),
    Pluck(PluckParams),
    Organ(OrganParams),
    Brass(BrassParams),
    Extra(ExtraSynthParams),
    Sampler(SamplerParams),
}

impl InstrumentKind {
    pub fn short_tag(&self) -> &'static str {
        match self {
            InstrumentKind::Kick(_) => "KCK",
            InstrumentKind::Snare(_) => "SNR",
            InstrumentKind::HiHat(_) => "HAT",
            InstrumentKind::Clap(_) => "CLP",
            InstrumentKind::Cowbell(_) => "CWB",
            InstrumentKind::Shaker(_) => "SHK",
            InstrumentKind::Tom(_) => "TOM",
            InstrumentKind::PolySynth(_) => "SYN",
            InstrumentKind::Bass808(_) => "808",
            InstrumentKind::FmSynth(_) => "FM",
            InstrumentKind::Pluck(_) => "PLK",
            InstrumentKind::Organ(_) => "KEY",
            InstrumentKind::Brass(_) => "BRS",
            InstrumentKind::Extra(p) => p.kind.short_tag(),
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

    pub fn new_bass808(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [244, 63, 94],
            instrument: InstrumentKind::Bass808(Bass808Params::default()),
            volume: 0.85,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 1,
            cut_by: 1,
        }
    }

    pub fn new_fm_synth(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [56, 189, 248],
            instrument: InstrumentKind::FmSynth(FmSynthParams::default()),
            volume: 0.66,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_clap(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [251, 146, 60],
            instrument: InstrumentKind::Clap(ClapParams::default()),
            volume: 0.78,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_pluck(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [52, 211, 153],
            instrument: InstrumentKind::Pluck(PluckParams::default()),
            volume: 0.76,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_organ(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [250, 204, 21],
            instrument: InstrumentKind::Organ(OrganParams::default()),
            volume: 0.68,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_cowbell(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [232, 121, 249],
            instrument: InstrumentKind::Cowbell(CowbellParams::default()),
            volume: 0.72,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_shaker(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [103, 232, 249],
            instrument: InstrumentKind::Shaker(ShakerParams::default()),
            volume: 0.62,
            pan: 0.08,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_tom(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [249, 115, 22],
            instrument: InstrumentKind::Tom(TomParams::default()),
            volume: 0.80,
            pan: -0.08,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_brass(name: &str, mixer_track: usize) -> Self {
        Self {
            name: name.to_string(),
            color: [245, 158, 11],
            instrument: InstrumentKind::Brass(BrassParams::default()),
            volume: 0.65,
            pan: 0.0,
            mute: false,
            solo: false,
            mixer_track,
            cut_group: 0,
            cut_by: 0,
        }
    }

    pub fn new_extra(kind: ExtraInstrumentKind, mixer_track: usize) -> Self {
        Self {
            name: kind.display_name().to_string(),
            color: kind.color(),
            instrument: InstrumentKind::Extra(ExtraSynthParams::default_for(kind)),
            volume: 0.72,
            pan: 0.0,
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
