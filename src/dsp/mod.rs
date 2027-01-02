pub mod bitcrusher;
pub mod chorus;
pub mod compressor;
pub mod delay;
pub mod eq;
pub mod filter;
pub mod fl_gaps;
pub mod gate;
pub mod gross_beat;
pub mod modulation;
pub mod reverb;
pub mod saturation;
pub mod studio_fx;
pub mod transient;
pub mod widener;

use crate::model::{
    AutoPanParams, AutomationTarget, BiquadFilterParams, BitcrusherParams, ChorusParams,
    CompressorParams, Eq3BandParams, FlangerParams, FxSlotConfig, FxType, GrossBeatParams,
    NoiseGateParams, PhaserParams, ReverbParams, RingModParams, SaturationParams,
    StereoDelayParams, TransientShaperParams, WidenerParams,
};
use bitcrusher::Bitcrusher;
use chorus::StereoChorus;
use compressor::StereoCompressor;
use gate::NoiseGate;
use fl_gaps::{AmpSimFx, MultibandCompFx, PitchShifterFx, VocoderFx};
use gross_beat::GrossBeat;
use modulation::{AutoPanTremolo, RingModulator, StereoFlanger, StereoPhaser};
use studio_fx::{
    AutoFilterFx, CombFilterFx, DeEsserFx, ExciterFx, FormantFilterFx, FreqShifterFx, HaasDelayFx,
    HardDistortionFx, LoFiVinylFx, SoftClipperFx, StereoPanFx, SubHarmonicFx, TiltEqFx,
    WaveshaperFx,
};
use saturation::TapeSaturation;
use transient::TransientShaper;
use widener::StereoWidener;
use delay::StereoDelay;
use eq::ThreeBandEq;
use filter::BiquadFilterEffect;
use reverb::SchroederReverb;
use std::f32::consts::PI;

/// Flushes NaN, Inf, and denormal values to zero.
#[inline(always)]
pub fn sanitize(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < 1e-20 {
        0.0
    } else {
        x
    }
}

/// Master safety limiter / soft clipper.
/// Linear up to |x| <= 0.8, smooth tanh knee above 0.8, hard clamped to [-1.0, 1.0].
#[inline(always)]
pub fn soft_clip(x: f32) -> f32 {
    let x = sanitize(x);
    let abs = x.abs();
    if abs <= 0.8 {
        x
    } else {
        let sign = x.signum();
        let excess = (abs - 0.8) / 0.2;
        let shaped = 0.8 + 0.2 * excess.tanh();
        (sign * shaped).clamp(-1.0, 1.0)
    }
}

#[inline(always)]
pub fn midi_to_freq(midi_note: u8) -> f32 {
    440.0 * 2.0_f32.powf((midi_note as f32 - 69.0) / 12.0)
}

#[allow(dead_code)]
#[inline(always)]
pub fn db_to_linear(db: f32) -> f32 {
    if db <= -60.0 {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}

#[inline(always)]
pub fn linear_to_db(lin: f32) -> f32 {
    if lin <= 1e-5 {
        -60.0
    } else {
        (20.0 * lin.log10()).max(-60.0)
    }
}

/// Equal-power stereo pan law for pan in [-1.0, 1.0].
#[inline(always)]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * 0.25 * PI;
    (angle.cos(), angle.sin())
}

/// One-pole parameter smoother to eliminate zipper noise and clicks.
#[derive(Clone, Copy, Debug)]
pub struct OnePoleSmoother {
    current: f32,
    target: f32,
    coeff: f32,
}

impl OnePoleSmoother {
    pub fn new(initial: f32, time_seconds: f32, sample_rate: f32) -> Self {
        let mut s = Self {
            current: initial,
            target: initial,
            coeff: 1.0,
        };
        s.set_time(time_seconds, sample_rate);
        s
    }

    pub fn set_time(&mut self, time_seconds: f32, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        let t = time_seconds.max(0.0001);
        self.coeff = 1.0 - (-1.0 / (t * sr)).exp();
    }

    #[inline(always)]
    pub fn set_target(&mut self, target: f32) {
        self.target = sanitize(target);
    }

    #[inline(always)]
    pub fn snap(&mut self, value: f32) {
        let v = sanitize(value);
        self.current = v;
        self.target = v;
    }

    #[inline(always)]
    pub fn current(&self) -> f32 {
        self.current
    }

    #[inline(always)]
    pub fn next(&mut self) -> f32 {
        let diff = self.target - self.current;
        if diff.abs() < 1e-6 {
            self.current = self.target;
        } else {
            self.current = sanitize(self.current + self.coeff * diff);
        }
        self.current
    }
}

/// Topology-Preserving Transform State Variable Filter (low-pass / high-pass).
/// Stable under fast cutoff modulation inside PolySynth and Hi-Hat voices.
#[derive(Clone, Copy, Debug)]
pub struct TptSvf {
    ic1eq: f32,
    ic2eq: f32,
    g: f32,
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl TptSvf {
    pub fn new() -> Self {
        let mut f = Self {
            ic1eq: 0.0,
            ic2eq: 0.0,
            g: 0.1,
            k: 1.4,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
        };
        f.set_params(2000.0, 0.2, 48000.0);
        f
    }

    pub fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }

    /// Resonance in [0.0, 0.95].
    #[inline]
    pub fn set_params(&mut self, cutoff_hz: f32, resonance: f32, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let q = 0.5 + resonance.clamp(0.0, 0.95) * 9.5;
        self.g = (PI * fc / sr).tan();
        self.k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    #[inline(always)]
    pub fn process_lp(&mut self, input: f32) -> f32 {
        let v0 = sanitize(input);
        let v3 = v0 - self.ic2eq;
        let v1 = self.a1 * self.ic1eq + self.a2 * v3;
        let v2 = self.ic2eq + self.a2 * self.ic1eq + self.a3 * v3;
        self.ic1eq = sanitize(2.0 * v1 - self.ic1eq);
        self.ic2eq = sanitize(2.0 * v2 - self.ic2eq);
        sanitize(v2)
    }

    #[inline(always)]
    pub fn process_hp(&mut self, input: f32) -> f32 {
        let v0 = sanitize(input);
        let v3 = v0 - self.ic2eq;
        let v1 = self.a1 * self.ic1eq + self.a2 * v3;
        let v2 = self.ic2eq + self.a2 * self.ic1eq + self.a3 * v3;
        self.ic1eq = sanitize(2.0 * v1 - self.ic1eq);
        self.ic2eq = sanitize(2.0 * v2 - self.ic2eq);
        sanitize(v0 - self.k * v1 - v2)
    }
}

impl Default for TptSvf {
    fn default() -> Self {
        Self::new()
    }
}

/// Real-time swappable FX slot processor.
/// Constructed off the audio thread on `FxType` change and swapped via lock-free ring buffer;
/// old processor is retired via `gc_tx` so zero alloc/dealloc happens in the audio callback.
#[derive(Clone, Debug)]
pub enum FxProcessor {
    Bypass,
    Eq3Band(ThreeBandEq),
    BiquadFilter(BiquadFilterEffect),
    StereoDelay(StereoDelay),
    Reverb(SchroederReverb),
    Compressor(StereoCompressor),
    Saturation(TapeSaturation),
    Bitcrusher(Bitcrusher),
    Chorus(StereoChorus),
    Widener(StereoWidener),
    NoiseGate(NoiseGate),
    TransientShaper(TransientShaper),
    GrossBeat(GrossBeat),
    Phaser(StereoPhaser),
    Flanger(StereoFlanger),
    AutoPan(AutoPanTremolo),
    RingMod(RingModulator),
    SoftClipper(SoftClipperFx),
    HardDistortion(HardDistortionFx),
    SubHarmonic(SubHarmonicFx),
    Exciter(ExciterFx),
    AutoFilter(AutoFilterFx),
    FormantFilter(FormantFilterFx),
    StereoPan(StereoPanFx),
    HaasDelay(HaasDelayFx),
    FreqShifter(FreqShifterFx),
    LoFiVinyl(LoFiVinylFx),
    DeEsser(DeEsserFx),
    CombFilter(CombFilterFx),
    Waveshaper(WaveshaperFx),
    TiltEq(TiltEqFx),
    MultibandComp(MultibandCompFx),
    PitchShifter(PitchShifterFx),
    AmpSim(AmpSimFx),
    Vocoder(VocoderFx),
}

impl FxProcessor {
    pub fn from_config(cfg: &FxSlotConfig, sample_rate: f32) -> Self {
        match cfg.fx_type {
            FxType::None => FxProcessor::Bypass,
            FxType::Eq3Band => FxProcessor::Eq3Band(ThreeBandEq::new(cfg.eq, sample_rate)),
            FxType::BiquadFilter => {
                FxProcessor::BiquadFilter(BiquadFilterEffect::new(cfg.filter, sample_rate))
            }
            FxType::StereoDelay => {
                FxProcessor::StereoDelay(StereoDelay::new(cfg.delay, sample_rate))
            }
            FxType::Reverb => FxProcessor::Reverb(SchroederReverb::new(cfg.reverb, sample_rate)),
            FxType::Compressor => {
                FxProcessor::Compressor(StereoCompressor::new(&cfg.compressor, sample_rate))
            }
            FxType::Saturation => FxProcessor::Saturation(TapeSaturation::new(&cfg.saturation)),
            FxType::Bitcrusher => FxProcessor::Bitcrusher(Bitcrusher::new(&cfg.bitcrusher)),
            FxType::Chorus => FxProcessor::Chorus(StereoChorus::new(&cfg.chorus, sample_rate)),
            FxType::Widener => FxProcessor::Widener(StereoWidener::new(&cfg.widener)),
            FxType::NoiseGate => FxProcessor::NoiseGate(NoiseGate::new(&cfg.gate, sample_rate)),
            FxType::TransientShaper => {
                FxProcessor::TransientShaper(TransientShaper::new(&cfg.transient, sample_rate))
            }
            FxType::GrossBeat => FxProcessor::GrossBeat(GrossBeat::new(&cfg.gross_beat, sample_rate)),
            FxType::Phaser => FxProcessor::Phaser(StereoPhaser::new(&cfg.phaser, sample_rate)),
            FxType::Flanger => FxProcessor::Flanger(StereoFlanger::new(&cfg.flanger, sample_rate)),
            FxType::AutoPan => FxProcessor::AutoPan(AutoPanTremolo::new(&cfg.auto_pan, sample_rate)),
            FxType::RingMod => FxProcessor::RingMod(RingModulator::new(&cfg.ring_mod, sample_rate)),
            FxType::SoftClipper => FxProcessor::SoftClipper(SoftClipperFx::new(&cfg.soft_clip)),
            FxType::HardDistortion => FxProcessor::HardDistortion(HardDistortionFx::new(&cfg.hard_dist, sample_rate)),
            FxType::SubHarmonic => FxProcessor::SubHarmonic(SubHarmonicFx::new(&cfg.sub_harm, sample_rate)),
            FxType::Exciter => FxProcessor::Exciter(ExciterFx::new(&cfg.exciter, sample_rate)),
            FxType::AutoFilter => FxProcessor::AutoFilter(AutoFilterFx::new(&cfg.auto_filter, sample_rate)),
            FxType::FormantFilter => FxProcessor::FormantFilter(FormantFilterFx::new(&cfg.formant, sample_rate)),
            FxType::StereoPan => FxProcessor::StereoPan(StereoPanFx::new(&cfg.stereo_pan, sample_rate)),
            FxType::HaasDelay => FxProcessor::HaasDelay(HaasDelayFx::new(&cfg.haas, sample_rate)),
            FxType::FreqShifter => FxProcessor::FreqShifter(FreqShifterFx::new(&cfg.freq_shift, sample_rate)),
            FxType::LoFiVinyl => FxProcessor::LoFiVinyl(LoFiVinylFx::new(&cfg.vinyl, sample_rate)),
            FxType::DeEsser => FxProcessor::DeEsser(DeEsserFx::new(&cfg.de_esser, sample_rate)),
            FxType::CombFilter => FxProcessor::CombFilter(CombFilterFx::new(&cfg.comb, sample_rate)),
            FxType::Waveshaper => FxProcessor::Waveshaper(WaveshaperFx::new(&cfg.waveshaper)),
            FxType::TiltEq => FxProcessor::TiltEq(TiltEqFx::new(&cfg.tilt_eq, sample_rate)),
            FxType::MultibandComp => FxProcessor::MultibandComp(MultibandCompFx::new(&cfg.mb_comp, sample_rate)),
            FxType::PitchShifter => FxProcessor::PitchShifter(PitchShifterFx::new(&cfg.pitch_shift, sample_rate)),
            FxType::AmpSim => FxProcessor::AmpSim(AmpSimFx::new(&cfg.amp_sim, sample_rate)),
            FxType::Vocoder => FxProcessor::Vocoder(VocoderFx::new(&cfg.vocoder, sample_rate)),
        }
    }

    pub fn update_eq(&mut self, params: Eq3BandParams) {
        if let FxProcessor::Eq3Band(fx) = self {
            fx.update(params);
        }
    }

    pub fn update_filter(&mut self, params: BiquadFilterParams) {
        if let FxProcessor::BiquadFilter(fx) = self {
            fx.update(params);
        }
    }

    pub fn update_delay(&mut self, params: StereoDelayParams) {
        if let FxProcessor::StereoDelay(fx) = self {
            fx.update(params);
        }
    }

    pub fn update_reverb(&mut self, params: ReverbParams) {
        if let FxProcessor::Reverb(fx) = self {
            fx.update(params);
        }
    }

    pub fn update_compressor(&mut self, params: CompressorParams) {
        if let FxProcessor::Compressor(fx) = self {
            fx.update_params(&params);
        }
    }

    pub fn update_saturation(&mut self, params: SaturationParams) {
        if let FxProcessor::Saturation(fx) = self {
            fx.update_params(&params);
        }
    }

    pub fn update_bitcrusher(&mut self, params: BitcrusherParams) {
        if let FxProcessor::Bitcrusher(fx) = self {
            fx.update_params(&params);
        }
    }

    pub fn update_chorus(&mut self, params: ChorusParams) {
        if let FxProcessor::Chorus(fx) = self {
            fx.update_params(&params);
        }
    }

    pub fn update_widener(&mut self, params: WidenerParams) {
        if let FxProcessor::Widener(fx) = self {
            fx.update_params(&params);
        }
    }

    pub fn update_gate(&mut self, params: NoiseGateParams, sample_rate: f32) {
        if let FxProcessor::NoiseGate(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_transient(&mut self, params: TransientShaperParams, sample_rate: f32) {
        if let FxProcessor::TransientShaper(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_gross_beat(&mut self, params: GrossBeatParams, sample_rate: f32) {
        if let FxProcessor::GrossBeat(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_phaser(&mut self, params: PhaserParams, sample_rate: f32) {
        if let FxProcessor::Phaser(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_flanger(&mut self, params: FlangerParams, sample_rate: f32) {
        if let FxProcessor::Flanger(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_auto_pan(&mut self, params: AutoPanParams, sample_rate: f32) {
        if let FxProcessor::AutoPan(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_ring_mod(&mut self, params: RingModParams, sample_rate: f32) {
        if let FxProcessor::RingMod(fx) = self {
            fx.update_params(&params, sample_rate);
        }
    }

    pub fn update_from_config(&mut self, cfg: &FxSlotConfig, sample_rate: f32) {
        match self {
            FxProcessor::SoftClipper(fx) => fx.update(&cfg.soft_clip),
            FxProcessor::HardDistortion(fx) => fx.update(&cfg.hard_dist, sample_rate),
            FxProcessor::SubHarmonic(fx) => fx.update(&cfg.sub_harm, sample_rate),
            FxProcessor::Exciter(fx) => fx.update(&cfg.exciter, sample_rate),
            FxProcessor::AutoFilter(fx) => fx.update(&cfg.auto_filter, sample_rate),
            FxProcessor::FormantFilter(fx) => fx.update(&cfg.formant, sample_rate),
            FxProcessor::StereoPan(fx) => fx.update(&cfg.stereo_pan, sample_rate),
            FxProcessor::HaasDelay(fx) => fx.update(&cfg.haas, sample_rate),
            FxProcessor::FreqShifter(fx) => fx.update(&cfg.freq_shift, sample_rate),
            FxProcessor::LoFiVinyl(fx) => fx.update(&cfg.vinyl, sample_rate),
            FxProcessor::DeEsser(fx) => fx.update(&cfg.de_esser, sample_rate),
            FxProcessor::CombFilter(fx) => fx.update(&cfg.comb, sample_rate),
            FxProcessor::Waveshaper(fx) => fx.update(&cfg.waveshaper),
            FxProcessor::TiltEq(fx) => fx.update(&cfg.tilt_eq, sample_rate),
            FxProcessor::MultibandComp(fx) => fx.update(&cfg.mb_comp, sample_rate),
            FxProcessor::PitchShifter(fx) => fx.update(&cfg.pitch_shift),
            FxProcessor::AmpSim(fx) => fx.update(&cfg.amp_sim, sample_rate),
            FxProcessor::Vocoder(fx) => fx.update(&cfg.vocoder, sample_rate),
            _ => {}
        }
    }

    #[inline]
    pub fn apply_automation(&mut self, target: AutomationTarget, param_val: f32) {
        match (self, target) {
            (FxProcessor::BiquadFilter(fx), AutomationTarget::FxFilterCutoff { .. }) => {
                fx.set_cutoff(param_val);
            }
            (FxProcessor::BiquadFilter(fx), AutomationTarget::FxFilterRes { .. }) => {
                fx.set_resonance(param_val);
            }
            (FxProcessor::StereoDelay(fx), AutomationTarget::FxDelayMix { .. }) => {
                fx.set_mix(param_val);
            }
            (FxProcessor::StereoDelay(fx), AutomationTarget::FxDelayFeedback { .. }) => {
                fx.set_feedback(param_val);
            }
            (FxProcessor::Reverb(fx), AutomationTarget::FxReverbMix { .. }) => {
                fx.set_mix(param_val);
            }
            (FxProcessor::Reverb(fx), AutomationTarget::FxReverbRoom { .. }) => {
                fx.set_room_size(param_val);
            }
            (FxProcessor::Reverb(fx), AutomationTarget::FxReverbDamp { .. }) => {
                fx.set_damping(param_val);
            }
            (FxProcessor::Eq3Band(fx), AutomationTarget::FxEqLow { .. }) => {
                fx.set_low_gain_db(param_val);
            }
            (FxProcessor::Eq3Band(fx), AutomationTarget::FxEqLowMid { .. }) => {
                fx.set_low_mid_gain_db(param_val);
            }
            (FxProcessor::Eq3Band(fx), AutomationTarget::FxEqMid { .. }) => {
                fx.set_mid_gain_db(param_val);
            }
            (FxProcessor::Eq3Band(fx), AutomationTarget::FxEqHighMid { .. }) => {
                fx.set_high_mid_gain_db(param_val);
            }
            (FxProcessor::Eq3Band(fx), AutomationTarget::FxEqHigh { .. }) => {
                fx.set_high_gain_db(param_val);
            }
            (FxProcessor::Compressor(fx), AutomationTarget::FxCompThreshold { .. }) => {
                fx.set_threshold_db(param_val);
            }
            (FxProcessor::Compressor(fx), AutomationTarget::FxCompRatio { .. }) => {
                fx.set_ratio(param_val);
            }
            (FxProcessor::Compressor(fx), AutomationTarget::FxCompMakeup { .. }) => {
                fx.set_makeup_db(param_val);
            }
            (FxProcessor::Saturation(fx), AutomationTarget::FxSatDrive { .. }) => {
                fx.set_drive(param_val);
            }
            (FxProcessor::Saturation(fx), AutomationTarget::FxSatMix { .. }) => {
                fx.set_mix(param_val);
            }
            (FxProcessor::Bitcrusher(fx), AutomationTarget::FxCrushBits { .. }) => {
                fx.set_bits(param_val);
            }
            (FxProcessor::Bitcrusher(fx), AutomationTarget::FxCrushMix { .. }) => {
                fx.set_mix(param_val);
            }
            (FxProcessor::Chorus(fx), AutomationTarget::FxChorusRate { .. }) => {
                fx.set_rate_hz(param_val);
            }
            (FxProcessor::Chorus(fx), AutomationTarget::FxChorusDepth { .. }) => {
                fx.set_depth(param_val);
            }
            (FxProcessor::Chorus(fx), AutomationTarget::FxChorusMix { .. }) => {
                fx.set_mix(param_val);
            }
            (FxProcessor::Widener(fx), AutomationTarget::FxWidenerWidth { .. }) => {
                fx.set_width(param_val);
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32], bpm: f32) {
        match self {
            FxProcessor::Bypass => {}
            FxProcessor::Eq3Band(fx) => fx.process_block(left, right),
            FxProcessor::BiquadFilter(fx) => fx.process_block(left, right),
            FxProcessor::StereoDelay(fx) => fx.process_block(left, right, bpm),
            FxProcessor::Reverb(fx) => fx.process_block(left, right),
            FxProcessor::Compressor(fx) => fx.process_block(left, right),
            FxProcessor::Saturation(fx) => fx.process_block(left, right),
            FxProcessor::Bitcrusher(fx) => fx.process_block(left, right),
            FxProcessor::Chorus(fx) => fx.process_block(left, right),
            FxProcessor::Widener(fx) => fx.process_block(left, right),
            FxProcessor::NoiseGate(fx) => {
                for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                    let (nl, nr) = fx.process_sample(*l, *r);
                    *l = nl;
                    *r = nr;
                }
            }
            FxProcessor::TransientShaper(fx) => {
                for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                    let (nl, nr) = fx.process_sample(*l, *r);
                    *l = nl;
                    *r = nr;
                }
            }
            FxProcessor::GrossBeat(fx) => fx.process_block(left, right, bpm),
            FxProcessor::Phaser(fx) => fx.process_block(left, right),
            FxProcessor::Flanger(fx) => fx.process_block(left, right),
            FxProcessor::AutoPan(fx) => fx.process_block(left, right),
            FxProcessor::RingMod(fx) => fx.process_block(left, right),
            FxProcessor::SoftClipper(fx) => fx.process_block(left, right),
            FxProcessor::HardDistortion(fx) => fx.process_block(left, right),
            FxProcessor::SubHarmonic(fx) => fx.process_block(left, right),
            FxProcessor::Exciter(fx) => fx.process_block(left, right),
            FxProcessor::AutoFilter(fx) => fx.process_block(left, right),
            FxProcessor::FormantFilter(fx) => fx.process_block(left, right),
            FxProcessor::StereoPan(fx) => fx.process_block(left, right),
            FxProcessor::HaasDelay(fx) => fx.process_block(left, right),
            FxProcessor::FreqShifter(fx) => fx.process_block(left, right),
            FxProcessor::LoFiVinyl(fx) => fx.process_block(left, right),
            FxProcessor::DeEsser(fx) => fx.process_block(left, right),
            FxProcessor::CombFilter(fx) => fx.process_block(left, right),
            FxProcessor::Waveshaper(fx) => fx.process_block(left, right),
            FxProcessor::TiltEq(fx) => fx.process_block(left, right),
            FxProcessor::MultibandComp(fx) => fx.process_block(left, right),
            FxProcessor::PitchShifter(fx) => fx.process_block(left, right),
            FxProcessor::AmpSim(fx) => fx.process_block(left, right),
            FxProcessor::Vocoder(fx) => fx.process_block(left, right),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_handles_nan_inf_and_denormals() {
        assert_eq!(sanitize(f32::NAN), 0.0);
        assert_eq!(sanitize(f32::INFINITY), 0.0);
        assert_eq!(sanitize(f32::NEG_INFINITY), 0.0);
        assert_eq!(sanitize(1e-30), 0.0);
        assert_eq!(sanitize(-1e-25), 0.0);
        assert_eq!(sanitize(0.5), 0.5);
    }

    #[test]
    fn soft_clip_is_linear_below_threshold_and_bounded() {
        assert!((soft_clip(0.5) - 0.5).abs() < 1e-6);
        assert!((soft_clip(-0.7) - (-0.7)).abs() < 1e-6);
        assert!(soft_clip(5.0) <= 1.0 && soft_clip(5.0) > 0.8);
        assert!(soft_clip(-5.0) >= -1.0 && soft_clip(-5.0) < -0.8);
        assert_eq!(soft_clip(f32::NAN), 0.0);
    }

    #[test]
    fn one_pole_smoother_converges_cleanly() {
        let mut s = OnePoleSmoother::new(0.0, 0.01, 48000.0);
        s.set_target(1.0);
        let first = s.next();
        assert!(first > 0.0 && first < 0.05);
        for _ in 0..4800 {
            s.next();
        }
        assert!((s.current() - 1.0).abs() < 1e-4);
    }
}
