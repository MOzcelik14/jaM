use crate::audio::command::{AudioInstrumentConfig, SampleData};
use crate::audio::sampler::SamplerVoice;
use crate::dsp::{midi_to_freq, sanitize, OnePoleSmoother, TptSvf};
use crate::model::SynthWaveform;
use std::f32::consts::TAU;

/// Allocation-free, wait-free XorShift64 PRNG for snare & hi-hat noise.
#[derive(Clone, Copy, Debug)]
pub struct FastNoise {
    state: u64,
}

impl FastNoise {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.max(0x9E37_79B9_7F4A_7C15),
        }
    }

    #[inline(always)]
    pub fn next_bipolar(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        let norm = (x >> 40) as f32 / (1u64 << 24) as f32;
        norm * 2.0 - 1.0
    }
}

#[inline(always)]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KickVoice {
    active: bool,
    phase: f32,
    pitch_env: f32,
    amp_env: f32,
    base_freq: f32,
    punch_freq: f32,
    pitch_decay_coeff: f32,
    amp_decay_coeff: f32,
    drive: f32,
    velocity: f32,
    age: u64,
}

impl KickVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            phase: 0.0,
            pitch_env: 0.0,
            amp_env: 0.0,
            base_freq: 48.0,
            punch_freq: 175.0,
            pitch_decay_coeff: 0.999,
            amp_decay_coeff: 0.9995,
            drive: 1.35,
            velocity: 1.0,
            age: 0,
        }
    }

    pub fn trigger(
        &mut self,
        base_freq: f32,
        punch_freq: f32,
        pitch_decay: f32,
        amp_decay: f32,
        drive: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        let pitch_ratio = 2.0_f32.powf((midi_note as f32 - 60.0) / 12.0).clamp(0.5, 2.0);
        self.base_freq = (base_freq * pitch_ratio).clamp(24.0, 180.0);
        self.punch_freq = (punch_freq * pitch_ratio).clamp(self.base_freq, 900.0);
        self.pitch_decay_coeff = (-1.0 / (pitch_decay.clamp(0.005, 0.5) * sr)).exp();
        self.amp_decay_coeff = (-5.5 / (amp_decay.clamp(0.04, 2.0) * sr)).exp();
        self.drive = drive.clamp(0.8, 4.0);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.phase = 0.0;
        self.pitch_env = 1.0;
        self.amp_env = 1.0;
        self.active = true;
        self.age = 0;
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let freq = self.base_freq + (self.punch_freq - self.base_freq) * self.pitch_env;
        self.phase += freq * inv_sr;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let click = if self.age < 96 {
            (1.0 - self.age as f32 / 96.0) * 0.25
        } else {
            0.0
        };
        let raw = (self.phase * TAU).sin() + click;
        let driven = (raw * self.drive).tanh() * self.amp_env * self.velocity * 0.92;
        self.pitch_env = sanitize(self.pitch_env * self.pitch_decay_coeff);
        self.amp_env = sanitize(self.amp_env * self.amp_decay_coeff);
        self.age += 1;
        if self.amp_env < 1e-4 {
            self.active = false;
        }
        let s = sanitize(driven);
        (s, s)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SnareVoice {
    active: bool,
    phase: f32,
    tone_env: f32,
    noise_env: f32,
    tone_freq: f32,
    snappy: f32,
    tone_decay_coeff: f32,
    noise_decay_coeff: f32,
    velocity: f32,
    hp: TptSvf,
    noise: FastNoise,
}

impl SnareVoice {
    pub fn new(seed: u64) -> Self {
        Self {
            active: false,
            phase: 0.0,
            tone_env: 0.0,
            noise_env: 0.0,
            tone_freq: 185.0,
            snappy: 0.72,
            tone_decay_coeff: 0.999,
            noise_decay_coeff: 0.999,
            velocity: 1.0,
            hp: TptSvf::new(),
            noise: FastNoise::new(seed),
        }
    }

    pub fn trigger(
        &mut self,
        tone_freq: f32,
        snappy: f32,
        decay: f32,
        noise_hp: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        let pitch_ratio = 2.0_f32.powf((midi_note as f32 - 60.0) / 12.0).clamp(0.5, 2.0);
        self.tone_freq = (tone_freq * pitch_ratio).clamp(80.0, 500.0);
        self.snappy = snappy.clamp(0.0, 1.0);
        let d = decay.clamp(0.03, 1.2);
        self.tone_decay_coeff = (-6.5 / (d * 0.55 * sr)).exp();
        self.noise_decay_coeff = (-5.5 / (d * sr)).exp();
        self.hp.reset();
        self.hp.set_params(noise_hp.clamp(300.0, 8000.0), 0.15, sr);
        self.phase = 0.0;
        self.tone_env = 1.0;
        self.noise_env = 1.0;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.active = true;
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        // Triangle body with gentle pitch drop
        let freq = self.tone_freq * (1.0 + 0.5 * self.tone_env * self.tone_env);
        self.phase += freq * inv_sr;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let tri = 4.0 * (self.phase - 0.5).abs() - 1.0;
        let body = tri * self.tone_env * (1.0 - 0.45 * self.snappy);

        let n = self.noise.next_bipolar();
        let filtered_noise = self.hp.process_hp(n) * self.noise_env * (0.35 + 0.65 * self.snappy);

        let sample = sanitize((body + filtered_noise) * self.velocity * 0.68);
        self.tone_env = sanitize(self.tone_env * self.tone_decay_coeff);
        self.noise_env = sanitize(self.noise_env * self.noise_decay_coeff);
        if self.noise_env < 1e-4 && self.tone_env < 1e-4 {
            self.active = false;
        }
        (sample, sample)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HiHatVoice {
    active: bool,
    amp_env: f32,
    decay_coeff: f32,
    metallic: f32,
    velocity: f32,
    metal_phases: [f32; 4],
    hp: TptSvf,
    noise: FastNoise,
}

impl HiHatVoice {
    const METAL_RATIOS: [f32; 4] = [263.0, 400.0, 421.0, 543.0];

    pub fn new(seed: u64) -> Self {
        Self {
            active: false,
            amp_env: 0.0,
            decay_coeff: 0.999,
            metallic: 0.35,
            velocity: 1.0,
            metal_phases: [0.0; 4],
            hp: TptSvf::new(),
            noise: FastNoise::new(seed),
        }
    }

    pub fn trigger(
        &mut self,
        cutoff: f32,
        decay: f32,
        metallic: f32,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.decay_coeff = (-6.0 / (decay.clamp(0.015, 0.9) * sr)).exp();
        self.metallic = metallic.clamp(0.0, 1.0);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.amp_env = 1.0;
        self.hp.reset();
        self.hp.set_params(cutoff.clamp(1200.0, 14000.0), 0.25, sr);
        self.active = true;
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let mut metal = 0.0;
        for (i, p) in self.metal_phases.iter_mut().enumerate() {
            *p += Self::METAL_RATIOS[i] * 2.0 * inv_sr;
            if *p >= 1.0 {
                *p -= 1.0;
            }
            metal += if *p < 0.5 { 0.25 } else { -0.25 };
        }
        let noise = self.noise.next_bipolar();
        let src = noise * (1.0 - self.metallic * 0.5) + metal * self.metallic;
        let filtered = self.hp.process_hp(src);
        let sample = sanitize(filtered * self.amp_env * self.velocity * 0.45);
        self.amp_env = sanitize(self.amp_env * self.decay_coeff);
        if self.amp_env < 1e-4 {
            self.active = false;
        }
        (sample, sample)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdsrStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug)]
pub struct PolySynthVoice {
    active: bool,
    stage: AdsrStage,
    env: f32,
    phase: f32,
    phase_l: f32,
    phase_r: f32,
    sub_phase: f32,
    lfo_phase: f32,
    freq: f32,
    slide_target_freq: f32,
    slide_remaining: u64,
    waveform: SynthWaveform,
    attack_inc: f32,
    decay_coeff: f32,
    sustain: f32,
    release_coeff: f32,
    filter_cutoff: f32,
    filter_res: f32,
    filter_env_amt: f32,
    unison_voices: u8,
    detune_ratio: f32,
    sub_level: f32,
    lfo_rate_hz: f32,
    lfo_filter_amt: f32,
    lfo_pitch_amt: f32,
    sample_rate: f32,
    filter_update_counter: u8,
    velocity: f32,
    svf: TptSvf,
}

impl PolySynthVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            stage: AdsrStage::Idle,
            env: 0.0,
            phase: 0.0,
            phase_l: 0.17,
            phase_r: 0.63,
            sub_phase: 0.0,
            lfo_phase: 0.0,
            freq: 261.63,
            slide_target_freq: 261.63,
            slide_remaining: 0,
            waveform: SynthWaveform::Saw,
            attack_inc: 0.01,
            decay_coeff: 0.999,
            sustain: 0.5,
            release_coeff: 0.999,
            filter_cutoff: 2000.0,
            filter_res: 0.25,
            filter_env_amt: 0.4,
            unison_voices: 1,
            detune_ratio: 1.0,
            sub_level: 0.0,
            lfo_rate_hz: 4.5,
            lfo_filter_amt: 0.0,
            lfo_pitch_amt: 0.0,
            sample_rate: 48000.0,
            filter_update_counter: 0,
            velocity: 1.0,
            svf: TptSvf::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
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
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.sample_rate = sr;
        self.waveform = waveform;
        self.freq = midi_to_freq(midi_note).clamp(20.0, sr * 0.42);
        self.slide_target_freq = self.freq;
        self.slide_remaining = 0;
        self.attack_inc = 1.0 / (attack.clamp(0.001, 2.0) * sr);
        self.decay_coeff = (-5.0 / (decay.clamp(0.005, 3.0) * sr)).exp();
        self.sustain = sustain.clamp(0.0, 1.0);
        self.release_coeff = (-5.5 / (release.clamp(0.008, 4.0) * sr)).exp();
        self.filter_cutoff = filter_cutoff.clamp(60.0, 16000.0);
        self.filter_res = filter_res.clamp(0.0, 0.92);
        self.filter_env_amt = filter_env_amt.clamp(0.0, 1.0);
        self.unison_voices = if unison_voices >= 3 { 3 } else { 1 };
        self.detune_ratio = 2.0_f32.powf(detune_cents.clamp(0.0, 50.0) / 1200.0);
        self.sub_level = sub_level.clamp(0.0, 1.0);
        self.lfo_rate_hz = lfo_rate_hz.clamp(0.1, 20.0);
        self.lfo_filter_amt = lfo_filter_amt.clamp(0.0, 1.0);
        self.lfo_pitch_amt = lfo_pitch_amt.clamp(0.0, 1.0);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.phase = 0.0;
        self.phase_l = 0.17;
        self.phase_r = 0.63;
        self.sub_phase = 0.0;
        self.lfo_phase = 0.0;
        self.env = 0.0;
        self.stage = AdsrStage::Attack;
        self.filter_update_counter = 0;
        self.svf.reset();
        let start_cut = (self.filter_cutoff + self.filter_env_amt * 4000.0).min(sr * 0.45);
        self.svf.set_params(start_cut, self.filter_res, sr);
        self.active = true;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_params(
        &mut self,
        waveform: SynthWaveform,
        sustain: f32,
        filter_cutoff: f32,
        filter_res: f32,
        filter_env_amt: f32,
        unison_voices: u8,
        detune_cents: f32,
        sub_level: f32,
        lfo_rate_hz: f32,
        lfo_filter_amt: f32,
        lfo_pitch_amt: f32,
    ) {
        self.waveform = waveform;
        self.sustain = sustain.clamp(0.0, 1.0);
        self.filter_cutoff = filter_cutoff.clamp(60.0, 16000.0);
        self.filter_res = filter_res.clamp(0.0, 0.92);
        self.filter_env_amt = filter_env_amt.clamp(0.0, 1.0);
        self.unison_voices = if unison_voices >= 3 { 3 } else { 1 };
        self.detune_ratio = 2.0_f32.powf(detune_cents.clamp(0.0, 50.0) / 1200.0);
        self.sub_level = sub_level.clamp(0.0, 1.0);
        self.lfo_rate_hz = lfo_rate_hz.clamp(0.1, 20.0);
        self.lfo_filter_amt = lfo_filter_amt.clamp(0.0, 1.0);
        self.lfo_pitch_amt = lfo_pitch_amt.clamp(0.0, 1.0);
    }

    pub fn note_off(&mut self) {
        if self.active && self.stage != AdsrStage::Release && self.stage != AdsrStage::Idle {
            self.stage = AdsrStage::Release;
        }
    }

    /// FL Studio-style portamento / slide note: smoothly glides frequency to `target_midi`.
    #[inline]
    pub fn slide_to(&mut self, target_midi: u8, duration_samples: u64) {
        if !self.active {
            return;
        }
        let target_hz = midi_to_freq(target_midi).clamp(20.0, self.sample_rate * 0.42);
        if duration_samples <= 1 {
            self.freq = target_hz;
            self.slide_remaining = 0;
        } else {
            self.slide_target_freq = target_hz;
            self.slide_remaining = duration_samples;
        }
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        if self.slide_remaining > 0 {
            let df = (self.slide_target_freq - self.freq) / self.slide_remaining as f32;
            self.freq = (self.freq + df).clamp(20.0, self.sample_rate * 0.42);
            self.slide_remaining -= 1;
        }

        // Advance ADSR envelope
        match self.stage {
            AdsrStage::Idle => {
                self.active = false;
                return (0.0, 0.0);
            }
            AdsrStage::Attack => {
                self.env += self.attack_inc;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.stage = AdsrStage::Decay;
                }
            }
            AdsrStage::Decay => {
                let target = self.sustain;
                self.env = target + (self.env - target) * self.decay_coeff;
                if (self.env - target).abs() < 1e-4 {
                    self.env = target;
                    self.stage = AdsrStage::Sustain;
                }
            }
            AdsrStage::Sustain => {
                if self.sustain < 1e-4 {
                    self.stage = AdsrStage::Release;
                }
            }
            AdsrStage::Release => {
                self.env *= self.release_coeff;
                if self.env < 1e-4 {
                    self.env = 0.0;
                    self.stage = AdsrStage::Idle;
                    self.active = false;
                    return (0.0, 0.0);
                }
            }
        }

        // LFO oscillator (smooth sine for vibrato & filter wobble)
        let lfo = (self.lfo_phase * TAU).sin();
        self.lfo_phase += self.lfo_rate_hz * inv_sr;
        if self.lfo_phase >= 1.0 {
            self.lfo_phase -= 1.0;
        }
        let pitch_mod = 1.0 + lfo * self.lfo_pitch_amt * 0.028;
        let base_freq = (self.freq * pitch_mod).clamp(20.0, self.sample_rate * 0.42);

        let eval_osc = |t: f32, dt: f32, wf: SynthWaveform| -> f32 {
            match wf {
                SynthWaveform::Saw => {
                    let mut v = 2.0 * t - 1.0;
                    v -= poly_blep(t, dt);
                    v
                }
                SynthWaveform::Square => {
                    let mut v = if t < 0.5 { 1.0 } else { -1.0 };
                    v += poly_blep(t, dt);
                    v -= poly_blep((t + 0.5) % 1.0, dt);
                    v * 0.8
                }
                SynthWaveform::Sine => (t * TAU).sin(),
                SynthWaveform::Triangle => 4.0 * (t - 0.5).abs() - 1.0,
            }
        };

        // Main oscillator (+ optional 3-voice Supersaw unison detune)
        let dt = base_freq * inv_sr;
        let mut osc = eval_osc(self.phase, dt, self.waveform);
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        if self.unison_voices >= 3 {
            let dt_l = (base_freq / self.detune_ratio) * inv_sr;
            let dt_r = (base_freq * self.detune_ratio) * inv_sr;
            let v_l = eval_osc(self.phase_l, dt_l, self.waveform);
            let v_r = eval_osc(self.phase_r, dt_r, self.waveform);
            self.phase_l += dt_l;
            if self.phase_l >= 1.0 {
                self.phase_l -= 1.0;
            }
            self.phase_r += dt_r;
            if self.phase_r >= 1.0 {
                self.phase_r -= 1.0;
            }
            osc = (osc + v_l * 0.72 + v_r * 0.72) * 0.52;
        }

        // Optional -1 octave sub-oscillator
        if self.sub_level > 0.001 {
            osc += (self.sub_phase * TAU).sin() * self.sub_level * 0.55;
            self.sub_phase += (base_freq * 0.5) * inv_sr;
            if self.sub_phase >= 1.0 {
                self.sub_phase -= 1.0;
            }
        }

        // Update filter coefficients every 16 samples to keep CPU tiny while staying smooth
        if self.filter_update_counter == 0 {
            let env_hz = self.env * self.filter_env_amt * 5500.0;
            let lfo_hz = lfo * self.lfo_filter_amt * 2400.0;
            let cutoff = (self.filter_cutoff + env_hz + lfo_hz).clamp(40.0, self.sample_rate * 0.44);
            self.svf.set_params(cutoff, self.filter_res, self.sample_rate);
        }
        self.filter_update_counter = (self.filter_update_counter + 1) & 15;

        let filtered = self.svf.process_lp(osc);
        let sample = sanitize(filtered * self.env * self.velocity * 0.38);
        (sample, sample)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Voice {
    Inactive,
    Kick(KickVoice),
    Snare(SnareVoice),
    HiHat(HiHatVoice),
    PolySynth(PolySynthVoice),
    Sampler(SamplerVoice),
}

impl Voice {
    pub fn is_active(&self) -> bool {
        match self {
            Voice::Inactive => false,
            Voice::Kick(v) => v.active,
            Voice::Snare(v) => v.active,
            Voice::HiHat(v) => v.active,
            Voice::PolySynth(v) => v.active,
            Voice::Sampler(v) => v.active,
        }
    }

    pub fn note_off(&mut self) {
        match self {
            Voice::PolySynth(v) => v.note_off(),
            Voice::Sampler(v) => v.note_off(),
            _ => {}
        }
    }

    #[inline(always)]
    pub fn render_with_samples(
        &mut self,
        inv_sr: f32,
        samples: &[Option<std::sync::Arc<SampleData>>],
    ) -> (f32, f32) {
        match self {
            Voice::Inactive => (0.0, 0.0),
            Voice::Kick(v) => v.render(inv_sr),
            Voice::Snare(v) => v.render(inv_sr),
            Voice::HiHat(v) => v.render(inv_sr),
            Voice::PolySynth(v) => v.render(inv_sr),
            Voice::Sampler(v) => {
                if let Some(Some(data)) = samples.get(v.sample_id) {
                    v.render(data)
                } else {
                    v.active = false;
                    (0.0, 0.0)
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VoiceSlot {
    pub voice: Voice,
    pub channel_idx: usize,
    pub mixer_track: usize,
    pub midi_note: u8,
    pub gain_smoother: OnePoleSmoother,
    pub remaining_samples: Option<u64>,
    pub audio_clip_id: Option<u64>,
    pub pattern_clip_id: Option<u64>,
    pub age: u64,
    pub seed: u64,
}

impl VoiceSlot {
    pub fn new(index: usize) -> Self {
        Self {
            voice: Voice::Inactive,
            channel_idx: 0,
            mixer_track: 0,
            midi_note: 60,
            gain_smoother: OnePoleSmoother::new(1.0, 0.008, 48000.0),
            remaining_samples: None,
            audio_clip_id: None,
            pattern_clip_id: None,
            age: 0,
            seed: 0xA5A5_5A5A_1234_5678 ^ ((index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
        }
    }

    pub fn is_active(&self) -> bool {
        self.voice.is_active()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger_instrument(
        &mut self,
        channel_idx: usize,
        mixer_track: usize,
        inst: &AudioInstrumentConfig,
        midi_note: u8,
        velocity: f32,
        duration_samples: Option<u64>,
        sample_rate: f32,
        samples: &[Option<std::sync::Arc<SampleData>>],
    ) {
        self.channel_idx = channel_idx;
        self.mixer_track = mixer_track;
        self.midi_note = midi_note;
        self.gain_smoother = OnePoleSmoother::new(1.0, 0.008, sample_rate);
        self.remaining_samples = duration_samples;
        self.audio_clip_id = None;
        self.pattern_clip_id = None;
        self.age = 0;

        match *inst {
            AudioInstrumentConfig::Kick {
                base_freq,
                punch_freq,
                pitch_decay,
                amp_decay,
                drive,
            } => {
                let mut v = KickVoice::new();
                v.trigger(
                    base_freq,
                    punch_freq,
                    pitch_decay,
                    amp_decay,
                    drive,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::Kick(v);
            }
            AudioInstrumentConfig::Snare {
                tone_freq,
                snappy,
                decay,
                noise_hp,
            } => {
                let mut v = SnareVoice::new(self.seed);
                v.trigger(
                    tone_freq,
                    snappy,
                    decay,
                    noise_hp,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::Snare(v);
            }
            AudioInstrumentConfig::HiHat {
                cutoff,
                decay,
                metallic,
            } => {
                let mut v = HiHatVoice::new(self.seed.wrapping_add(17));
                v.trigger(cutoff, decay, metallic, velocity, sample_rate);
                self.voice = Voice::HiHat(v);
            }
            AudioInstrumentConfig::PolySynth {
                waveform,
                attack,
                decay,
                sustain,
                release,
                filter_cutoff,
                filter_res,
                filter_env_amt,
                unison_voices,
                detune_cents,
                sub_level,
                lfo_rate_hz,
                lfo_filter_amt,
                lfo_pitch_amt,
            } => {
                let mut v = PolySynthVoice::new();
                v.trigger(
                    waveform,
                    attack,
                    decay,
                    sustain,
                    release,
                    filter_cutoff,
                    filter_res,
                    filter_env_amt,
                    unison_voices,
                    detune_cents,
                    sub_level,
                    lfo_rate_hz,
                    lfo_filter_amt,
                    lfo_pitch_amt,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::PolySynth(v);
            }
            AudioInstrumentConfig::Sampler {
                sample_id,
                pitch_semitones,
                trim_start,
                trim_end,
                reverse,
            } => {
                if let Some(sid) = sample_id {
                    if let Some(Some(data)) = samples.get(sid) {
                        if let Some(sv) = SamplerVoice::trigger(
                            sid,
                            data,
                            pitch_semitones,
                            midi_note,
                            trim_start,
                            trim_end,
                            reverse,
                            velocity,
                            sample_rate,
                        ) {
                            self.voice = Voice::Sampler(sv);
                            return;
                        }
                    }
                }
                self.voice = Voice::Inactive;
            }
        }
    }
}
