use super::{FX_SLOTS_PER_TRACK, MAX_MIXER_TRACKS};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FxType {
    None,
    Eq3Band,
    BiquadFilter,
    StereoDelay,
    Reverb,
    Compressor,
    Saturation,
    Bitcrusher,
    Chorus,
    Widener,
}

impl FxType {
    pub const ALL: [FxType; 10] = [
        FxType::None,
        FxType::Eq3Band,
        FxType::BiquadFilter,
        FxType::StereoDelay,
        FxType::Reverb,
        FxType::Compressor,
        FxType::Saturation,
        FxType::Bitcrusher,
        FxType::Chorus,
        FxType::Widener,
    ];
}

fn default_low_mid_freq() -> f32 {
    360.0
}
fn default_high_mid_freq() -> f32 {
    3200.0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eq3BandParams {
    pub low_gain_db: f32,
    #[serde(default)]
    pub low_mid_gain_db: f32,
    pub mid_gain_db: f32,
    #[serde(default)]
    pub high_mid_gain_db: f32,
    pub high_gain_db: f32,
    pub low_freq: f32,
    #[serde(default = "default_low_mid_freq")]
    pub low_mid_freq: f32,
    pub mid_freq: f32,
    #[serde(default = "default_high_mid_freq")]
    pub high_mid_freq: f32,
    pub high_freq: f32,
}

impl Default for Eq3BandParams {
    fn default() -> Self {
        Self {
            low_gain_db: 0.0,
            low_mid_gain_db: 0.0,
            mid_gain_db: 0.0,
            high_mid_gain_db: 0.0,
            high_gain_db: 0.0,
            low_freq: 140.0,
            low_mid_freq: 360.0,
            mid_freq: 1000.0,
            high_mid_freq: 3200.0,
            high_freq: 6500.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterMode {
    LowPass,
    HighPass,
}

impl FilterMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            FilterMode::LowPass => "Low-Pass",
            FilterMode::HighPass => "High-Pass",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BiquadFilterParams {
    pub mode: FilterMode,
    pub cutoff: f32,
    pub resonance: f32,
}

impl Default for BiquadFilterParams {
    fn default() -> Self {
        Self {
            mode: FilterMode::LowPass,
            cutoff: 3200.0,
            resonance: 0.9,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DelaySync {
    Sixteenth,
    Eighth,
    DottedEighth,
    Quarter,
    DottedQuarter,
    Half,
}

impl DelaySync {
    pub fn label(self) -> &'static str {
        match self {
            DelaySync::Sixteenth => "1/16",
            DelaySync::Eighth => "1/8",
            DelaySync::DottedEighth => "1/8D",
            DelaySync::Quarter => "1/4",
            DelaySync::DottedQuarter => "1/4D",
            DelaySync::Half => "1/2",
        }
    }

    pub fn beats(self) -> f32 {
        match self {
            DelaySync::Sixteenth => 0.25,
            DelaySync::Eighth => 0.5,
            DelaySync::DottedEighth => 0.75,
            DelaySync::Quarter => 1.0,
            DelaySync::DottedQuarter => 1.5,
            DelaySync::Half => 2.0,
        }
    }

    pub const ALL: [DelaySync; 6] = [
        DelaySync::Sixteenth,
        DelaySync::Eighth,
        DelaySync::DottedEighth,
        DelaySync::Quarter,
        DelaySync::DottedQuarter,
        DelaySync::Half,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StereoDelayParams {
    pub sync: DelaySync,
    pub feedback: f32,
    pub mix: f32,
    pub ping_pong: bool,
}

impl Default for StereoDelayParams {
    fn default() -> Self {
        Self {
            sync: DelaySync::DottedEighth,
            feedback: 0.38,
            mix: 0.28,
            ping_pong: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReverbParams {
    pub room_size: f32,
    pub damping: f32,
    pub mix: f32,
}

impl Default for ReverbParams {
    fn default() -> Self {
        Self {
            room_size: 0.58,
            damping: 0.42,
            mix: 0.24,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompressorParams {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            threshold_db: -14.0,
            ratio: 4.0,
            attack_ms: 8.0,
            release_ms: 120.0,
            makeup_db: 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaturationParams {
    pub drive: f32,
    pub mix: f32,
    pub output: f32,
}

impl Default for SaturationParams {
    fn default() -> Self {
        Self {
            drive: 2.2,
            mix: 0.65,
            output: 0.92,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BitcrusherParams {
    pub bits: f32,
    pub downsample: u32,
    pub mix: f32,
}

impl Default for BitcrusherParams {
    fn default() -> Self {
        Self {
            bits: 10.0,
            downsample: 3,
            mix: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChorusParams {
    pub rate_hz: f32,
    pub depth: f32,
    pub mix: f32,
}

impl Default for ChorusParams {
    fn default() -> Self {
        Self {
            rate_hz: 1.2,
            depth: 0.45,
            mix: 0.45,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WidenerParams {
    pub width: f32,
}

impl Default for WidenerParams {
    fn default() -> Self {
        Self { width: 1.35 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FxSlotConfig {
    pub enabled: bool,
    pub fx_type: FxType,
    pub eq: Eq3BandParams,
    pub filter: BiquadFilterParams,
    pub delay: StereoDelayParams,
    pub reverb: ReverbParams,
    #[serde(default)]
    pub compressor: CompressorParams,
    #[serde(default)]
    pub saturation: SaturationParams,
    #[serde(default)]
    pub bitcrusher: BitcrusherParams,
    #[serde(default)]
    pub chorus: ChorusParams,
    #[serde(default)]
    pub widener: WidenerParams,
}

impl Default for FxSlotConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            fx_type: FxType::None,
            eq: Eq3BandParams::default(),
            filter: BiquadFilterParams::default(),
            delay: StereoDelayParams::default(),
            reverb: ReverbParams::default(),
            compressor: CompressorParams::default(),
            saturation: SaturationParams::default(),
            bitcrusher: BitcrusherParams::default(),
            chorus: ChorusParams::default(),
            widener: WidenerParams::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MixerTrackConfig {
    pub name: String,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub fx_slots: [FxSlotConfig; FX_SLOTS_PER_TRACK],
    #[serde(default)]
    pub sidechain_source: Option<usize>,
    #[serde(default)]
    pub sidechain_amount: f32,
    #[serde(default)]
    pub send_target: Option<usize>,
    #[serde(default)]
    pub send_amount: f32,
    #[serde(default)]
    pub send2_target: Option<usize>,
    #[serde(default)]
    pub send2_amount: f32,
    #[serde(default)]
    pub color: Option<[u8; 3]>,
}

impl MixerTrackConfig {
    pub fn new(name: impl Into<String>, volume: f32) -> Self {
        Self {
            name: name.into(),
            volume,
            pan: 0.0,
            mute: false,
            solo: false,
            fx_slots: [FxSlotConfig::default(); FX_SLOTS_PER_TRACK],
            sidechain_source: None,
            sidechain_amount: 0.0,
            send_target: None,
            send_amount: 0.0,
            send2_target: None,
            send2_amount: 0.0,
            color: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MixerState {
    /// Index 0 is Master; indices 1..=16 are Insert tracks.
    pub tracks: Vec<MixerTrackConfig>,
}

impl Default for MixerState {
    fn default() -> Self {
        let mut tracks = Vec::with_capacity(MAX_MIXER_TRACKS + 1);
        tracks.push(MixerTrackConfig::new("Master", 0.9));
        for i in 1..=MAX_MIXER_TRACKS {
            tracks.push(MixerTrackConfig::new(format!("Insert {}", i), 1.0));
        }
        Self { tracks }
    }
}

impl MixerState {
    #[allow(dead_code)]
    pub fn master_volume(&self) -> f32 {
        self.tracks.first().map(|t| t.volume).unwrap_or(0.9)
    }

    pub fn ensure_valid(&mut self) {
        if self.tracks.is_empty() {
            *self = Self::default();
            return;
        }
        while self.tracks.len() < MAX_MIXER_TRACKS + 1 {
            let idx = self.tracks.len();
            self.tracks
                .push(MixerTrackConfig::new(format!("Insert {}", idx), 1.0));
        }
        self.tracks.truncate(MAX_MIXER_TRACKS + 1);
    }
}
