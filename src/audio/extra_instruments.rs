use crate::audio::synth::FastNoise;
use crate::dsp::{midi_to_freq, sanitize, TptSvf};
use crate::model::channel::ExtraInstrumentKind;
use std::f32::consts::TAU;

/// Zero-allocation, hard real-time safe polyphonic voice covering 16 distinct
/// percussion, bass, pad, lead, and FX instruments.
#[derive(Clone, Copy, Debug)]
pub struct ExtraVoice {
    pub active: bool,
    releasing: bool,
    kind: ExtraInstrumentKind,
    phases: [f32; 6],
    freq: f32,
    env: f32,
    attack_env: f32,
    attack_step: f32,
    decay_coeff: f32,
    release_coeff: f32,
    pitch_env: f32,
    pitch_coeff: f32,
    tone: f32,
    param: f32,
    drive: f32,
    velocity: f32,
    sample_rate: f32,
    noise: FastNoise,
    svf: TptSvf,
    svf2: TptSvf,
    ctrl: u8,
}

impl ExtraVoice {
    pub fn new(seed: u64) -> Self {
        Self {
            active: false,
            releasing: false,
            kind: ExtraInstrumentKind::Rimshot,
            phases: [0.0; 6],
            freq: 220.0,
            env: 0.0,
            attack_env: 0.0,
            attack_step: 0.05,
            decay_coeff: 0.999,
            release_coeff: 0.996,
            pitch_env: 0.0,
            pitch_coeff: 0.998,
            tone: 1200.0,
            param: 0.5,
            drive: 1.2,
            velocity: 1.0,
            sample_rate: 48000.0,
            noise: FastNoise::new(seed),
            svf: TptSvf::new(),
            svf2: TptSvf::new(),
            ctrl: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        kind: ExtraInstrumentKind,
        tone_hz: f32,
        decay: f32,
        param: f32,
        drive: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.kind = kind;
        self.sample_rate = sr;
        self.freq = midi_to_freq(midi_note);
        self.phases = [0.0, 0.13, 0.27, 0.41, 0.59, 0.77];
        self.tone = tone_hz.clamp(80.0, sr * 0.42);
        self.param = param.clamp(0.0, 1.0);
        self.drive = drive.clamp(0.5, 6.0);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.releasing = false;
        self.env = 1.0;
        self.pitch_env = 1.0;
        self.ctrl = 0;

        let atk_s = match kind {
            ExtraInstrumentKind::StringPad | ExtraInstrumentKind::ChoirPad => 0.14,
            ExtraInstrumentKind::NoiseRiser => 0.45,
            _ => 0.002,
        };
        self.attack_env = if atk_s > 0.01 { 0.0 } else { 1.0 };
        self.attack_step = 1.0 / (atk_s * sr).max(1.0);
        self.decay_coeff = (-5.5 / (decay.clamp(0.03, 4.0) * sr)).exp();
        self.release_coeff = (-5.5 / (0.12 * sr)).exp();
        self.pitch_coeff = (-1.0 / (0.035 * sr)).exp();

        self.svf.reset();
        self.svf2.reset();
        match kind {
            ExtraInstrumentKind::Acid303 => {
                self.svf.set_params(self.tone.clamp(120.0, 6000.0), 1.5 + self.param * 5.0, sr);
            }
            ExtraInstrumentKind::ChoirPad => {
                self.svf.set_params(570.0 + self.param * 300.0, 4.0, sr);
                self.svf2.set_params(1100.0 + self.param * 900.0, 4.2, sr);
            }
            ExtraInstrumentKind::RideCymbal
            | ExtraInstrumentKind::CrashCymbal
            | ExtraInstrumentKind::TrianglePerc => {
                self.svf.set_params(self.tone.clamp(1800.0, sr * 0.42), 1.2, sr);
            }
            _ => {
                self.svf.set_params(self.tone.clamp(120.0, sr * 0.42), 1.0, sr);
            }
        }
        self.active = true;
    }

    pub fn note_off(&mut self) {
        if self.active {
            self.releasing = true;
        }
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }

        if self.attack_env < 1.0 && !self.releasing {
            self.attack_env = (self.attack_env + self.attack_step).min(1.0);
        }

        let sig = match self.kind {
            ExtraInstrumentKind::Rimshot => {
                let p1 = self.phases[0] * TAU;
                let p2 = self.phases[1] * TAU;
                self.phases[0] = (self.phases[0] + 490.0 * inv_sr).fract();
                self.phases[1] = (self.phases[1] + 1680.0 * inv_sr).fract();
                (p1.sin() * 0.55 + p2.sin() * 0.65) * self.drive
            }
            ExtraInstrumentKind::RideCymbal | ExtraInstrumentKind::CrashCymbal => {
                const RATIOS: [f32; 6] = [1.0, 1.342, 1.713, 2.137, 2.681, 3.219];
                let base = if matches!(self.kind, ExtraInstrumentKind::RideCymbal) {
                    620.0
                } else {
                    440.0
                };
                let mut sum = 0.0_f32;
                for i in 0..6 {
                    sum += if self.phases[i] < 0.5 { 1.0 } else { -1.0 };
                    self.phases[i] = (self.phases[i] + base * RATIOS[i] * inv_sr).fract();
                }
                let n = self.noise.next_bipolar();
                self.svf.process_hp(sum * 0.12 + n * 0.65)
            }
            ExtraInstrumentKind::Woodblock => {
                let f = self.tone * (0.4 + 0.6 * (self.freq / 261.63).clamp(0.4, 2.5));
                let p1 = (self.phases[0] * TAU).sin();
                let p2 = (self.phases[1] * TAU).sin();
                self.phases[0] = (self.phases[0] + f * inv_sr).fract();
                self.phases[1] = (self.phases[1] + f * 1.48 * inv_sr).fract();
                (p1 * 0.65 + p2 * 0.35).tanh()
            }
            ExtraInstrumentKind::Conga | ExtraInstrumentKind::Bongo => {
                let base = if matches!(self.kind, ExtraInstrumentKind::Conga) {
                    185.0
                } else {
                    310.0
                };
                let f = (base + 140.0 * self.pitch_env) * (self.freq / 261.63).clamp(0.5, 2.2);
                self.phases[0] = (self.phases[0] + f * inv_sr).fract();
                ((self.phases[0] * TAU).sin() * self.drive).tanh()
            }
            ExtraInstrumentKind::TrianglePerc => {
                const R: [f32; 4] = [1.0, 2.756, 5.404, 8.93];
                let mut s = 0.0_f32;
                for i in 0..4 {
                    s += (self.phases[i] * TAU).sin() * (0.45 / (i as f32 + 1.0));
                    self.phases[i] = (self.phases[i] + 1950.0 * R[i] * inv_sr).fract();
                }
                s
            }
            ExtraInstrumentKind::Acid303 => {
                let f = self.freq * 0.5;
                let p = self.phases[0];
                let osc = if self.param > 0.75 {
                    if p < 0.5 { 1.0 } else { -1.0 }
                } else {
                    p * 2.0 - 1.0
                };
                self.phases[0] = (p + f * inv_sr).fract();
                if self.ctrl == 0 {
                    let cut = (self.tone * 0.25 + self.tone * 1.8 * self.env)
                        .clamp(100.0, self.sample_rate * 0.42);
                    self.svf.set_params(cut, 2.2 + self.param * 5.0, self.sample_rate);
                }
                self.ctrl = (self.ctrl + 1) & 15;
                (self.svf.process_lp(osc) * self.drive).tanh() * 0.78
            }
            ExtraInstrumentKind::Chip8Bit => {
                let duty = 0.125 + self.param * 0.375;
                let p = self.phases[0];
                self.phases[0] = (p + self.freq * inv_sr).fract();
                (if p < duty { 0.8 } else { -0.8 }) * 0.52
            }
            ExtraInstrumentKind::SubSine => {
                let f = (self.freq * 0.25).clamp(24.0, 180.0);
                self.phases[0] = (self.phases[0] + f * inv_sr).fract();
                ((self.phases[0] * TAU).sin() * self.drive).tanh() * 0.85
            }
            ExtraInstrumentKind::StringPad => {
                const DET: [f32; 4] = [0.992, 0.997, 1.003, 1.008];
                let mut sum = 0.0_f32;
                for i in 0..4 {
                    sum += self.phases[i] * 2.0 - 1.0;
                    self.phases[i] = (self.phases[i] + self.freq * DET[i] * inv_sr).fract();
                }
                self.svf.process_lp(sum * 0.19)
            }
            ExtraInstrumentKind::ChoirPad => {
                let saw = (self.phases[0] * 2.0 - 1.0) * 0.5 + (self.phases[1] * 2.0 - 1.0) * 0.5;
                self.phases[0] = (self.phases[0] + self.freq * 0.996 * inv_sr).fract();
                self.phases[1] = (self.phases[1] + self.freq * 1.004 * inv_sr).fract();
                self.svf.process_lp(saw) * 0.55 + self.svf2.process_lp(saw) * 0.45
            }
            ExtraInstrumentKind::BellChime => {
                let m = (self.phases[1] * TAU).sin() * (1.6 + self.param * 3.0) * self.env;
                let c = (self.phases[0] * TAU + m).sin();
                self.phases[0] = (self.phases[0] + self.freq * inv_sr).fract();
                self.phases[1] = (self.phases[1] + self.freq * 3.5 * inv_sr).fract();
                c * 0.55
            }
            ExtraInstrumentKind::Mallet => {
                let h1 = (self.phases[0] * TAU).sin();
                let h2 = (self.phases[1] * TAU).sin() * 0.28 * self.env;
                self.phases[0] = (self.phases[0] + self.freq * inv_sr).fract();
                self.phases[1] = (self.phases[1] + self.freq * 4.0 * inv_sr).fract();
                (h1 + h2) * 0.62
            }
            ExtraInstrumentKind::NoiseRiser => {
                let n = self.noise.next_bipolar();
                if self.ctrl == 0 {
                    let cut = (200.0 + self.attack_env * 6500.0).clamp(150.0, self.sample_rate * 0.42);
                    self.svf.set_params(cut, 2.8, self.sample_rate);
                }
                self.ctrl = (self.ctrl + 1) & 15;
                self.svf.process_lp(n) * 0.65
            }
            ExtraInstrumentKind::LaserZap => {
                let f = 90.0 + 1800.0 * self.pitch_env * self.pitch_env;
                self.phases[0] = (self.phases[0] + f * inv_sr).fract();
                ((self.phases[0] * TAU).sin() * self.drive).tanh() * 0.72
            }
            ExtraInstrumentKind::GranularPad => {
                let shimmer = (self.phases[4] * TAU).sin() * 0.015;
                self.phases[4] = (self.phases[4] + (3.5 + self.param * 8.0) * inv_sr).fract();
                let mut sum = 0.0_f32;
                for i in 0..3 {
                    let mult = 1.0 + i as f32 * 0.5 + shimmer;
                    sum += (self.phases[i] * TAU).sin() * (0.45 / (i as f32 + 1.0));
                    self.phases[i] = (self.phases[i] + self.freq * mult * inv_sr).fract();
                }
                let grain_env = 0.6 + 0.4 * (self.phases[5] * TAU).sin().abs();
                self.phases[5] = (self.phases[5] + (9.0 + self.param * 16.0) * inv_sr).fract();
                self.svf.process_lp(sum * grain_env) * 0.72
            }
            ExtraInstrumentKind::ElectricBass => {
                let f = (self.freq * 0.5).clamp(32.0, 320.0);
                let p = self.phases[0];
                let raw = (p * TAU).sin() * 0.65 + (p * 2.0 - 1.0) * 0.35;
                self.phases[0] = (p + f * inv_sr).fract();
                ((self.svf.process_lp(raw) * self.drive).tanh()) * 0.85
            }
            ExtraInstrumentKind::AdditiveSynth => {
                let mut sum = 0.0_f32;
                let tilt = 0.4 + self.param * 0.55;
                for h in 1..=6 {
                    let amp = 1.0 / (h as f32).powf(2.0 - tilt);
                    sum += (self.phases[h - 1] * TAU).sin() * amp;
                    self.phases[h - 1] = (self.phases[h - 1] + self.freq * h as f32 * inv_sr).fract();
                }
                self.svf.process_lp(sum * 0.48)
            }
        };

        let out = sanitize(sig * self.env * self.attack_env * self.velocity * 0.78);
        self.pitch_env *= self.pitch_coeff;
        self.env *= if self.releasing {
            self.release_coeff
        } else {
            self.decay_coeff
        };
        if self.env < 1e-4 {
            self.active = false;
        }
        (out, out)
    }
}
