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
    NoiseGate,
    TransientShaper,
    GrossBeat,
    Phaser,
    Flanger,
    AutoPan,
    RingMod,
    SoftClipper,
    HardDistortion,
    SubHarmonic,
    Exciter,
    AutoFilter,
    FormantFilter,
    StereoPan,
    HaasDelay,
    FreqShifter,
    LoFiVinyl,
    DeEsser,
    CombFilter,
    Waveshaper,
    TiltEq,
    MultibandComp,
    PitchShifter,
    AmpSim,
    Vocoder,
}

impl FxType {
    pub const ALL: [FxType; 35] = [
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
        FxType::NoiseGate,
        FxType::TransientShaper,
        FxType::GrossBeat,
        FxType::Phaser,
        FxType::Flanger,
        FxType::AutoPan,
        FxType::RingMod,
        FxType::SoftClipper,
        FxType::HardDistortion,
        FxType::SubHarmonic,
        FxType::Exciter,
        FxType::AutoFilter,
        FxType::FormantFilter,
        FxType::StereoPan,
        FxType::HaasDelay,
        FxType::FreqShifter,
        FxType::LoFiVinyl,
        FxType::DeEsser,
        FxType::CombFilter,
        FxType::Waveshaper,
        FxType::TiltEq,
        FxType::MultibandComp,
        FxType::PitchShifter,
        FxType::AmpSim,
        FxType::Vocoder,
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
pub struct NoiseGateParams {
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

impl Default for NoiseGateParams {
    fn default() -> Self {
        Self {
            threshold_db: -40.0,
            attack_ms: 2.0,
            hold_ms: 25.0,
            release_ms: 120.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransientShaperParams {
    pub attack: f32,
    pub sustain: f32,
    pub output_gain: f32,
}

impl Default for TransientShaperParams {
    fn default() -> Self {
        Self {
            attack: 0.0,
            sustain: 0.0,
            output_gain: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrossBeatParams {
    /// 0 = Half-Time (0.5x), 1 = Trance Gate (1/16), 2 = Beat Stutter (1/8)
    pub mode: u8,
    pub mix: f32,
}

impl Default for GrossBeatParams {
    fn default() -> Self {
        Self { mode: 0, mix: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaserParams {
    pub rate_hz: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            rate_hz: 0.5,
            depth: 0.75,
            feedback: 0.5,
            mix: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlangerParams {
    pub rate_hz: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl Default for FlangerParams {
    fn default() -> Self {
        Self {
            rate_hz: 0.35,
            depth: 0.7,
            feedback: 0.45,
            mix: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoPanParams {
    pub rate_hz: f32,
    pub depth: f32,
    pub pan_mode: bool,
}

impl Default for AutoPanParams {
    fn default() -> Self {
        Self {
            rate_hz: 2.0,
            depth: 0.7,
            pan_mode: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RingModParams {
    pub freq_hz: f32,
    pub mix: f32,
}

impl Default for RingModParams {
    fn default() -> Self {
        Self {
            freq_hz: 180.0,
            mix: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoftClipperParams { pub drive: f32, pub ceiling: f32, pub mix: f32 }
impl Default for SoftClipperParams { fn default() -> Self { Self { drive: 1.5, ceiling: 0.9, mix: 1.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HardDistortionParams { pub drive: f32, pub tone_hz: f32, pub mix: f32 }
impl Default for HardDistortionParams { fn default() -> Self { Self { drive: 3.5, tone_hz: 3200.0, mix: 0.8 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubHarmonicParams { pub amount: f32, pub cutoff_hz: f32, pub mix: f32 }
impl Default for SubHarmonicParams { fn default() -> Self { Self { amount: 0.6, cutoff_hz: 110.0, mix: 0.5 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExciterParams { pub freq_hz: f32, pub amount: f32, pub mix: f32 }
impl Default for ExciterParams { fn default() -> Self { Self { freq_hz: 3800.0, amount: 0.6, mix: 0.5 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoFilterParams { pub sensitivity: f32, pub freq_hz: f32, pub res: f32, pub mix: f32 }
impl Default for AutoFilterParams { fn default() -> Self { Self { sensitivity: 0.8, freq_hz: 350.0, res: 2.2, mix: 0.85 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormantFilterParams { pub vowel: f32, pub mix: f32 }
impl Default for FormantFilterParams { fn default() -> Self { Self { vowel: 0.0, mix: 0.75 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StereoPanParams { pub pan: f32, pub mono_bass_hz: f32 }
impl Default for StereoPanParams { fn default() -> Self { Self { pan: 0.0, mono_bass_hz: 120.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaasDelayParams { pub delay_ms: f32, pub mix: f32 }
impl Default for HaasDelayParams { fn default() -> Self { Self { delay_ms: 14.0, mix: 0.8 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FreqShifterParams { pub shift_hz: f32, pub mix: f32 }
impl Default for FreqShifterParams { fn default() -> Self { Self { shift_hz: 18.0, mix: 0.5 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoFiVinylParams { pub wobble: f32, pub crackle: f32, pub tone_hz: f32, pub mix: f32 }
impl Default for LoFiVinylParams { fn default() -> Self { Self { wobble: 0.35, crackle: 0.25, tone_hz: 4200.0, mix: 0.8 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeEsserParams { pub freq_hz: f32, pub threshold_db: f32, pub ratio: f32 }
impl Default for DeEsserParams { fn default() -> Self { Self { freq_hz: 5800.0, threshold_db: -18.0, ratio: 4.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CombFilterParams { pub freq_hz: f32, pub feedback: f32, pub mix: f32 }
impl Default for CombFilterParams { fn default() -> Self { Self { freq_hz: 220.0, feedback: 0.65, mix: 0.5 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveshaperParams { pub drive: f32, pub mode: u8, pub mix: f32 }
impl Default for WaveshaperParams { fn default() -> Self { Self { drive: 2.5, mode: 0, mix: 0.7 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TiltEqParams { pub tilt_db: f32, pub pivot_hz: f32 }
impl Default for TiltEqParams { fn default() -> Self { Self { tilt_db: 0.0, pivot_hz: 900.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultibandCompParams { pub low_thresh_db: f32, pub mid_thresh_db: f32, pub high_thresh_db: f32, pub ratio: f32, pub mix: f32 }
impl Default for MultibandCompParams { fn default() -> Self { Self { low_thresh_db: -14.0, mid_thresh_db: -14.0, high_thresh_db: -16.0, ratio: 4.0, mix: 1.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PitchShifterParams { pub semitones: f32, pub mix: f32 }
impl Default for PitchShifterParams { fn default() -> Self { Self { semitones: 0.0, mix: 1.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AmpSimParams { pub gain: f32, pub cab_hz: f32, pub mix: f32 }
impl Default for AmpSimParams { fn default() -> Self { Self { gain: 3.5, cab_hz: 3800.0, mix: 1.0 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VocoderParams { pub carrier_hz: f32, pub mix: f32 }
impl Default for VocoderParams { fn default() -> Self { Self { carrier_hz: 110.0, mix: 0.85 } } }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FxSlotConfig {
    pub enabled: bool,
    pub fx_type: FxType,
    pub eq: Eq3BandParams,
    pub filter: BiquadFilterParams,
    pub delay: StereoDelayParams,
    pub reverb: ReverbParams,
    #[serde(default)] pub compressor: CompressorParams,
    #[serde(default)] pub saturation: SaturationParams,
    #[serde(default)] pub bitcrusher: BitcrusherParams,
    #[serde(default)] pub chorus: ChorusParams,
    #[serde(default)] pub widener: WidenerParams,
    #[serde(default)] pub gate: NoiseGateParams,
    #[serde(default)] pub transient: TransientShaperParams,
    #[serde(default)] pub gross_beat: GrossBeatParams,
    #[serde(default)] pub phaser: PhaserParams,
    #[serde(default)] pub flanger: FlangerParams,
    #[serde(default)] pub auto_pan: AutoPanParams,
    #[serde(default)] pub ring_mod: RingModParams,
    #[serde(default)] pub soft_clip: SoftClipperParams,
    #[serde(default)] pub hard_dist: HardDistortionParams,
    #[serde(default)] pub sub_harm: SubHarmonicParams,
    #[serde(default)] pub exciter: ExciterParams,
    #[serde(default)] pub auto_filter: AutoFilterParams,
    #[serde(default)] pub formant: FormantFilterParams,
    #[serde(default)] pub stereo_pan: StereoPanParams,
    #[serde(default)] pub haas: HaasDelayParams,
    #[serde(default)] pub freq_shift: FreqShifterParams,
    #[serde(default)] pub vinyl: LoFiVinylParams,
    #[serde(default)] pub de_esser: DeEsserParams,
    #[serde(default)] pub comb: CombFilterParams,
    #[serde(default)] pub waveshaper: WaveshaperParams,
    #[serde(default)] pub tilt_eq: TiltEqParams,
    #[serde(default)] pub mb_comp: MultibandCompParams,
    #[serde(default)] pub pitch_shift: PitchShifterParams,
    #[serde(default)] pub amp_sim: AmpSimParams,
    #[serde(default)] pub vocoder: VocoderParams,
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
            gate: NoiseGateParams::default(),
            transient: TransientShaperParams::default(),
            gross_beat: GrossBeatParams::default(),
            phaser: PhaserParams::default(),
            flanger: FlangerParams::default(),
            auto_pan: AutoPanParams::default(),
            ring_mod: RingModParams::default(),
            soft_clip: SoftClipperParams::default(),
            hard_dist: HardDistortionParams::default(),
            sub_harm: SubHarmonicParams::default(),
            exciter: ExciterParams::default(),
            auto_filter: AutoFilterParams::default(),
            formant: FormantFilterParams::default(),
            stereo_pan: StereoPanParams::default(),
            haas: HaasDelayParams::default(),
            freq_shift: FreqShifterParams::default(),
            vinyl: LoFiVinylParams::default(),
            de_esser: DeEsserParams::default(),
            comb: CombFilterParams::default(),
            waveshaper: WaveshaperParams::default(),
            tilt_eq: TiltEqParams::default(),
            mb_comp: MultibandCompParams::default(),
            pitch_shift: PitchShifterParams::default(),
            amp_sim: AmpSimParams::default(),
            vocoder: VocoderParams::default(),
        }
    }
}

fn deserialize_fx_slots<'de, D>(deserializer: D) -> Result<[FxSlotConfig; FX_SLOTS_PER_TRACK], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw: Vec<FxSlotConfig> = Vec::deserialize(deserializer)?;
    let mut out = [FxSlotConfig::default(); FX_SLOTS_PER_TRACK];
    for (dst, src) in out.iter_mut().zip(raw.into_iter()) {
        *dst = src;
    }
    Ok(out)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MixerTrackConfig {
    pub name: String,
    pub volume: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    #[serde(deserialize_with = "deserialize_fx_slots")]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_legacy_four_fx_slot_track_into_eight_slots() {
        let slot_json = serde_json::to_string(&FxSlotConfig::default()).unwrap();
        let active_slot = FxSlotConfig {
            enabled: true,
            fx_type: FxType::Reverb,
            ..FxSlotConfig::default()
        };
        let active_json = serde_json::to_string(&active_slot).unwrap();
        let legacy_track_json = format!(
            r#"{{
                "name": "Legacy Lead",
                "volume": 0.75,
                "pan": -0.25,
                "mute": false,
                "solo": false,
                "fx_slots": [{active_json}, {slot_json}, {slot_json}, {slot_json}]
            }}"#
        );
        let parsed: MixerTrackConfig = serde_json::from_str(&legacy_track_json).unwrap();
        assert_eq!(parsed.name, "Legacy Lead");
        assert_eq!(parsed.fx_slots.len(), FX_SLOTS_PER_TRACK);
        assert_eq!(parsed.fx_slots[0].fx_type, FxType::Reverb);
        assert_eq!(parsed.fx_slots[4].fx_type, FxType::None);
        assert_eq!(parsed.fx_slots[7].fx_type, FxType::None);
    }
}
