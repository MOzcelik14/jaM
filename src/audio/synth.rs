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
pub struct Bass808Voice {
    active: bool,
    releasing: bool,
    phase: f32,
    base_freq: f32,
    target_freq: f32,
    slide_remaining: u64,
    punch_freq: f32,
    pitch_env: f32,
    pitch_decay_coeff: f32,
    amp_env: f32,
    amp_decay_coeff: f32,
    release_coeff: f32,
    drive: f32,
    velocity: f32,
    sample_rate: f32,
    svf: TptSvf,
}

impl Bass808Voice {
    pub fn new() -> Self {
        Self {
            active: false,
            releasing: false,
            phase: 0.0,
            base_freq: 41.2,
            target_freq: 41.2,
            slide_remaining: 0,
            punch_freq: 145.0,
            pitch_env: 0.0,
            pitch_decay_coeff: 0.999,
            amp_env: 0.0,
            amp_decay_coeff: 0.9997,
            release_coeff: 0.996,
            drive: 1.8,
            velocity: 1.0,
            sample_rate: 48000.0,
            svf: TptSvf::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        base_freq: f32,
        punch_freq: f32,
        pitch_decay: f32,
        amp_decay: f32,
        drive: f32,
        tone_cutoff: f32,
        _glide_ms: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        let note_freq = midi_to_freq(midi_note);
        // Scale around E1 (~41.2 Hz) relative to MIDI C3 (48) or use direct note pitch scaled to bass octave
        let scale = (base_freq / 41.2).clamp(0.5, 2.0);
        let f = (note_freq * 0.25 * scale).clamp(24.0, 260.0);
        self.base_freq = f;
        self.target_freq = f;
        self.slide_remaining = 0;
        self.punch_freq = (punch_freq * (f / base_freq.max(24.0))).clamp(f, 900.0);
        self.pitch_decay_coeff = (-1.0 / (pitch_decay.clamp(0.005, 0.4) * sr)).exp();
        self.amp_decay_coeff = (-5.5 / (amp_decay.clamp(0.08, 4.0) * sr)).exp();
        self.release_coeff = (-5.5 / (0.045 * sr)).exp();
        self.drive = drive.clamp(0.8, 5.0);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.sample_rate = sr;
        self.phase = 0.0;
        self.pitch_env = 1.0;
        self.amp_env = 1.0;
        self.releasing = false;
        self.active = true;
        self.svf.reset();
        self.svf.set_params(tone_cutoff.clamp(80.0, sr * 0.42), 0.707, sr);
    }

    pub fn slide_to(&mut self, target_midi: u8, duration_samples: u64) {
        let f = (midi_to_freq(target_midi) * 0.25).clamp(24.0, 520.0);
        if duration_samples == 0 {
            self.base_freq = f;
            self.target_freq = f;
            self.slide_remaining = 0;
        } else {
            self.target_freq = f;
            self.slide_remaining = duration_samples;
        }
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
        if self.slide_remaining > 0 {
            let step = (self.target_freq - self.base_freq) / self.slide_remaining as f32;
            self.base_freq += step;
            self.slide_remaining -= 1;
        }
        let freq = self.base_freq + (self.punch_freq - self.base_freq) * self.pitch_env;
        self.phase += freq * inv_sr;
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
        }
        let sine = (self.phase * TAU).sin();
        let driven = (sine * self.drive).tanh();
        let filtered = self.svf.process_lp(driven);
        let out = sanitize(filtered * self.amp_env * self.velocity * 0.92);

        self.pitch_env *= self.pitch_decay_coeff;
        self.amp_env *= if self.releasing {
            self.release_coeff
        } else {
            self.amp_decay_coeff
        };
        if self.amp_env < 1e-4 {
            self.active = false;
        }
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FmSynthVoice {
    active: bool,
    carrier_phase: f32,
    mod_phase: f32,
    mod_prev: f32,
    carrier_freq: f32,
    target_freq: f32,
    slide_remaining: u64,
    mod_ratio: f32,
    mod_index: f32,
    feedback: f32,
    env: f32,
    env_stage: u8, // 0=attack, 1=decay, 2=sustain, 3=release
    attack_step: f32,
    decay_coeff: f32,
    sustain_level: f32,
    release_coeff: f32,
    velocity: f32,
}

impl FmSynthVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            carrier_phase: 0.0,
            mod_phase: 0.0,
            mod_prev: 0.0,
            carrier_freq: 440.0,
            target_freq: 440.0,
            slide_remaining: 0,
            mod_ratio: 2.0,
            mod_index: 2.4,
            feedback: 0.15,
            env: 0.0,
            env_stage: 0,
            attack_step: 0.01,
            decay_coeff: 0.999,
            sustain_level: 0.45,
            release_coeff: 0.999,
            velocity: 1.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        mod_ratio: f32,
        mod_index: f32,
        feedback: f32,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        let f = midi_to_freq(midi_note);
        self.carrier_freq = f;
        self.target_freq = f;
        self.slide_remaining = 0;
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.mod_prev = 0.0;
        self.mod_ratio = mod_ratio.clamp(0.25, 16.0);
        self.mod_index = mod_index.clamp(0.0, 12.0);
        self.feedback = feedback.clamp(0.0, 1.5);
        self.attack_step = 1.0 / (attack.clamp(0.001, 4.0) * sr).max(1.0);
        self.decay_coeff = (-5.5 / (decay.clamp(0.005, 5.0) * sr)).exp();
        self.sustain_level = sustain.clamp(0.0, 1.0);
        self.release_coeff = (-5.5 / (release.clamp(0.005, 6.0) * sr)).exp();
        self.velocity = velocity.clamp(0.0, 1.0);
        self.env = 0.0;
        self.env_stage = 0;
        self.active = true;
    }

    pub fn slide_to(&mut self, target_midi: u8, duration_samples: u64) {
        let f = midi_to_freq(target_midi);
        if duration_samples == 0 {
            self.carrier_freq = f;
            self.target_freq = f;
            self.slide_remaining = 0;
        } else {
            self.target_freq = f;
            self.slide_remaining = duration_samples;
        }
    }

    pub fn note_off(&mut self) {
        if self.active {
            self.env_stage = 3;
        }
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        match self.env_stage {
            0 => {
                self.env += self.attack_step;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.env_stage = 1;
                }
            }
            1 => {
                self.env = self.sustain_level + (self.env - self.sustain_level) * self.decay_coeff;
                if (self.env - self.sustain_level).abs() < 1e-4 {
                    self.env = self.sustain_level;
                    self.env_stage = 2;
                }
            }
            3 => {
                self.env *= self.release_coeff;
                if self.env < 1e-4 {
                    self.active = false;
                    return (0.0, 0.0);
                }
            }
            _ => {}
        }

        if self.slide_remaining > 0 {
            let step = (self.target_freq - self.carrier_freq) / self.slide_remaining as f32;
            self.carrier_freq += step;
            self.slide_remaining -= 1;
        }

        self.mod_phase += self.carrier_freq * self.mod_ratio * inv_sr;
        if self.mod_phase >= 1.0 {
            self.mod_phase -= self.mod_phase.floor();
        }
        let modulator = (self.mod_phase * TAU + self.mod_prev * self.feedback).sin();
        self.mod_prev = modulator;

        self.carrier_phase += self.carrier_freq * inv_sr;
        if self.carrier_phase >= 1.0 {
            self.carrier_phase -= self.carrier_phase.floor();
        }
        // Envelope scales FM index slightly for bright attack -> warm sustain
        let dynamic_index = self.mod_index * (0.25 + 0.75 * self.env);
        let carrier = (self.carrier_phase * TAU + modulator * dynamic_index).sin();
        let out = sanitize(carrier * self.env * self.velocity * 0.42);
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ClapVoice {
    active: bool,
    noise: FastNoise,
    age: u32,
    spread_samples: u32,
    env: f32,
    decay_coeff: f32,
    snappy: f32,
    velocity: f32,
    bp: TptSvf,
}

impl ClapVoice {
    pub fn new(seed: u64) -> Self {
        Self {
            active: false,
            noise: FastNoise::new(seed),
            age: 0,
            spread_samples: 528,
            env: 0.0,
            decay_coeff: 0.999,
            snappy: 0.85,
            velocity: 1.0,
            bp: TptSvf::new(),
        }
    }

    pub fn trigger(
        &mut self,
        tone_hz: f32,
        spread_ms: f32,
        decay: f32,
        snappy: f32,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.age = 0;
        self.spread_samples = ((spread_ms.clamp(3.0, 28.0) * 0.001) * sr).max(32.0) as u32;
        self.decay_coeff = (-5.5 / (decay.clamp(0.05, 1.2) * sr)).exp();
        self.snappy = snappy.clamp(0.1, 1.0);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.env = 1.0;
        self.bp.reset();
        self.bp.set_params(tone_hz.clamp(400.0, 3500.0), 1.4, sr);
        self.active = true;
    }

    #[inline(always)]
    pub fn render(&mut self, _inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        // Classic TR-808/909 3-burst clap transient followed by resonant noise tail
        let burst = if self.age < self.spread_samples * 3 {
            let local = self.age % self.spread_samples;
            let t = local as f32 / self.spread_samples.max(1) as f32;
            (1.0 - t * 0.92).max(0.08) * self.snappy
        } else {
            self.env *= self.decay_coeff;
            self.env
        };
        let n = self.noise.next_bipolar();
        let filtered = self.bp.process_lp(n) - self.bp.process_hp(n) * 0.15;
        let out = sanitize(filtered * burst * self.velocity * 0.95);
        self.age = self.age.saturating_add(1);
        if self.age >= self.spread_samples * 3 && self.env < 1e-4 {
            self.active = false;
        }
        (out, out)
    }
}

const PLUCK_MAX_BUF: usize = 768; // Covers down to ~62 Hz (C2) @ 48 kHz with zero heap alloc

#[derive(Clone, Copy, Debug)]
pub struct PluckVoice {
    active: bool,
    buf: [f32; PLUCK_MAX_BUF],
    delay_len: usize,
    pos: usize,
    prev: f32,
    damping: f32,
    decay: f32,
    velocity: f32,
    releasing: bool,
}

impl PluckVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            buf: [0.0; PLUCK_MAX_BUF],
            delay_len: 128,
            pos: 0,
            prev: 0.0,
            damping: 0.45,
            decay: 0.992,
            velocity: 1.0,
            releasing: false,
        }
    }

    pub fn trigger(
        &mut self,
        damping: f32,
        brightness: f32,
        decay: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
        seed: u64,
    ) {
        let sr = sample_rate.max(8000.0);
        let freq = midi_to_freq(midi_note).max(65.0);
        let len = (sr / freq).round().clamp(16.0, (PLUCK_MAX_BUF - 2) as f32) as usize;
        self.delay_len = len;
        self.pos = 0;
        self.prev = 0.0;
        self.damping = damping.clamp(0.05, 0.95);
        self.decay = decay.clamp(0.90, 0.9985);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.releasing = false;

        // Fill string delay line with brightness-filtered noise burst
        let mut rng = FastNoise::new(seed ^ (midi_note as u64).wrapping_mul(2654435761));
        let b = brightness.clamp(0.1, 1.0);
        let mut lp = 0.0_f32;
        for i in 0..len {
            let n = rng.next_bipolar();
            lp = lp + (n - lp) * b;
            self.buf[i] = lp * self.velocity * 0.85;
        }
        self.active = true;
    }

    pub fn note_off(&mut self) {
        self.releasing = true;
    }

    #[inline(always)]
    pub fn render(&mut self, _inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let cur = self.buf[self.pos];
        let damp = self.damping;
        let filtered = cur + (self.prev - cur) * damp;
        self.prev = filtered;
        let d = if self.releasing {
            self.decay * 0.96
        } else {
            self.decay
        };
        let next = sanitize(filtered * d);
        self.buf[self.pos] = next;
        self.pos += 1;
        if self.pos >= self.delay_len {
            self.pos = 0;
        }
        if cur.abs() < 1e-4 && next.abs() < 1e-4 && self.releasing {
            self.active = false;
        }
        let out = sanitize(cur * 0.72);
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OrganVoice {
    active: bool,
    releasing: bool,
    phase: f32,
    freq: f32,
    drawbar_8: f32,
    drawbar_4: f32,
    drawbar_2: f32,
    trem_phase: f32,
    trem_rate: f32,
    trem_depth: f32,
    env: f32,
    attack_step: f32,
    release_coeff: f32,
    velocity: f32,
}

impl OrganVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            releasing: false,
            phase: 0.0,
            freq: 440.0,
            drawbar_8: 0.85,
            drawbar_4: 0.55,
            drawbar_2: 0.28,
            trem_phase: 0.0,
            trem_rate: 4.5,
            trem_depth: 0.22,
            env: 0.0,
            attack_step: 0.01,
            release_coeff: 0.999,
            velocity: 1.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        drawbar_8: f32,
        drawbar_4: f32,
        drawbar_2: f32,
        tremolo_rate: f32,
        tremolo_depth: f32,
        release: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.freq = midi_to_freq(midi_note);
        self.phase = 0.0;
        self.trem_phase = 0.0;
        self.drawbar_8 = drawbar_8.clamp(0.0, 1.0);
        self.drawbar_4 = drawbar_4.clamp(0.0, 1.0);
        self.drawbar_2 = drawbar_2.clamp(0.0, 1.0);
        self.trem_rate = tremolo_rate.clamp(0.5, 12.0);
        self.trem_depth = tremolo_depth.clamp(0.0, 0.8);
        self.attack_step = 1.0 / (0.008 * sr).max(1.0);
        self.release_coeff = (-5.5 / (release.clamp(0.02, 3.0) * sr)).exp();
        self.env = 0.0;
        self.releasing = false;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.active = true;
    }

    pub fn note_off(&mut self) {
        self.releasing = true;
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        if self.releasing {
            self.env *= self.release_coeff;
            if self.env < 1e-4 {
                self.active = false;
                return (0.0, 0.0);
            }
        } else if self.env < 1.0 {
            self.env = (self.env + self.attack_step).min(1.0);
        }

        let p = self.phase * TAU;
        let sum = p.sin() * self.drawbar_8
            + (p * 2.0).sin() * self.drawbar_4
            + (p * 4.0).sin() * self.drawbar_2;
        self.phase = (self.phase + self.freq * inv_sr).fract();

        let trem = 1.0 - self.trem_depth * (0.5 + 0.5 * (self.trem_phase * TAU).sin());
        self.trem_phase = (self.trem_phase + self.trem_rate * inv_sr).fract();

        let norm = (self.drawbar_8 + self.drawbar_4 + self.drawbar_2).max(0.5);
        let out = sanitize((sum / norm) * self.env * trem * self.velocity * 0.48);
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CowbellVoice {
    active: bool,
    phase_a: f32,
    phase_b: f32,
    freq_a: f32,
    freq_b: f32,
    env: f32,
    decay_coeff: f32,
    velocity: f32,
    bp: TptSvf,
}

impl CowbellVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            phase_a: 0.0,
            phase_b: 0.0,
            freq_a: 540.0,
            freq_b: 800.0,
            env: 0.0,
            decay_coeff: 0.999,
            velocity: 1.0,
            bp: TptSvf::new(),
        }
    }

    pub fn trigger(
        &mut self,
        freq_a: f32,
        freq_b: f32,
        decay: f32,
        tone_hz: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        let ratio = 2.0_f32.powf((midi_note as f32 - 60.0) / 12.0).clamp(0.25, 4.0);
        self.freq_a = (freq_a * ratio).clamp(150.0, 2600.0);
        self.freq_b = (freq_b * ratio).clamp(200.0, 3800.0);
        self.phase_a = 0.0;
        self.phase_b = 0.0;
        self.env = 1.0;
        self.decay_coeff = (-5.5 / (decay.clamp(0.05, 1.5) * sr)).exp();
        self.velocity = velocity.clamp(0.0, 1.0);
        self.bp.reset();
        self.bp.set_params((tone_hz * ratio).clamp(400.0, 4800.0), 2.2, sr);
        self.active = true;
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let sq_a = if self.phase_a < 0.5 { 1.0 } else { -1.0 };
        let sq_b = if self.phase_b < 0.5 { 1.0 } else { -1.0 };
        self.phase_a = (self.phase_a + self.freq_a * inv_sr).fract();
        self.phase_b = (self.phase_b + self.freq_b * inv_sr).fract();
        let raw = (sq_a + sq_b) * 0.5;
        let filt = self.bp.process_lp(raw) - self.bp.process_hp(raw) * 0.35;
        let out = sanitize(filt * self.env * self.velocity * 0.72);
        self.env *= self.decay_coeff;
        if self.env < 1e-4 {
            self.active = false;
        }
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ShakerVoice {
    active: bool,
    noise: FastNoise,
    hp: TptSvf,
    stage: u8, // 0=attack, 1=decay
    env: f32,
    attack_step: f32,
    decay_coeff: f32,
    velocity: f32,
}

impl ShakerVoice {
    pub fn new(seed: u64) -> Self {
        Self {
            active: false,
            noise: FastNoise::new(seed),
            hp: TptSvf::new(),
            stage: 0,
            env: 0.0,
            attack_step: 0.01,
            decay_coeff: 0.998,
            velocity: 1.0,
        }
    }

    pub fn trigger(
        &mut self,
        cutoff: f32,
        attack: f32,
        decay: f32,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.hp.reset();
        self.hp.set_params(cutoff.clamp(1500.0, sr * 0.42), 0.9, sr);
        self.attack_step = 1.0 / (attack.clamp(0.002, 0.12) * sr).max(1.0);
        self.decay_coeff = (-5.5 / (decay.clamp(0.02, 0.6) * sr)).exp();
        self.env = 0.0;
        self.stage = 0;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.active = true;
    }

    #[inline(always)]
    pub fn render(&mut self, _inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        if self.stage == 0 {
            self.env += self.attack_step;
            if self.env >= 1.0 {
                self.env = 1.0;
                self.stage = 1;
            }
        } else {
            self.env *= self.decay_coeff;
            if self.env < 1e-4 {
                self.active = false;
                return (0.0, 0.0);
            }
        }
        let n = self.hp.process_hp(self.noise.next_bipolar());
        let out = sanitize(n * self.env * self.velocity * 0.52);
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TomVoice {
    active: bool,
    phase: f32,
    base_freq: f32,
    sweep_hz: f32,
    pitch_env: f32,
    amp_env: f32,
    pitch_coeff: f32,
    amp_coeff: f32,
    drive: f32,
    velocity: f32,
}

impl TomVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            phase: 0.0,
            base_freq: 110.0,
            sweep_hz: 90.0,
            pitch_env: 0.0,
            amp_env: 0.0,
            pitch_coeff: 0.998,
            amp_coeff: 0.999,
            drive: 1.15,
            velocity: 1.0,
        }
    }

    pub fn trigger(
        &mut self,
        base_freq: f32,
        sweep_hz: f32,
        decay: f32,
        drive: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        let ratio = 2.0_f32.powf((midi_note as f32 - 60.0) / 12.0).clamp(0.4, 2.8);
        self.base_freq = (base_freq * ratio).clamp(50.0, 420.0);
        self.sweep_hz = (sweep_hz * ratio).clamp(10.0, 400.0);
        self.pitch_coeff = (-1.0 / (0.045 * sr)).exp();
        self.amp_coeff = (-5.5 / (decay.clamp(0.06, 1.5) * sr)).exp();
        self.drive = drive.clamp(0.8, 3.5);
        self.phase = 0.0;
        self.pitch_env = 1.0;
        self.amp_env = 1.0;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.active = true;
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let freq = self.base_freq + self.sweep_hz * self.pitch_env;
        self.phase = (self.phase + freq * inv_sr).fract();
        let s = ((self.phase * TAU).sin() * self.drive).tanh();
        let out = sanitize(s * self.amp_env * self.velocity * 0.84);
        self.pitch_env *= self.pitch_coeff;
        self.amp_env *= self.amp_coeff;
        if self.amp_env < 1e-4 {
            self.active = false;
        }
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BrassVoice {
    active: bool,
    phases: [f32; 3],
    freq: f32,
    detune_ratio: f32,
    env: f32,
    env_stage: u8,
    attack_step: f32,
    decay_coeff: f32,
    sustain_level: f32,
    release_coeff: f32,
    base_cutoff: f32,
    sample_rate: f32,
    svf: TptSvf,
    ctrl: u8,
    velocity: f32,
}

impl BrassVoice {
    pub fn new() -> Self {
        Self {
            active: false,
            phases: [0.0; 3],
            freq: 220.0,
            detune_ratio: 1.008,
            env: 0.0,
            env_stage: 0,
            attack_step: 0.005,
            decay_coeff: 0.999,
            sustain_level: 0.72,
            release_coeff: 0.999,
            base_cutoff: 2400.0,
            sample_rate: 48000.0,
            svf: TptSvf::new(),
            ctrl: 0,
            velocity: 1.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn trigger(
        &mut self,
        detune_cents: f32,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        cutoff: f32,
        midi_note: u8,
        velocity: f32,
        sample_rate: f32,
    ) {
        let sr = sample_rate.max(8000.0);
        self.sample_rate = sr;
        self.freq = midi_to_freq(midi_note);
        self.detune_ratio = 2.0_f32.powf(detune_cents.clamp(1.0, 40.0) / 1200.0);
        self.phases = [0.0, 0.17, 0.43];
        self.attack_step = 1.0 / (attack.clamp(0.005, 2.0) * sr).max(1.0);
        self.decay_coeff = (-5.5 / (decay.clamp(0.02, 3.0) * sr)).exp();
        self.sustain_level = sustain.clamp(0.05, 1.0);
        self.release_coeff = (-5.5 / (release.clamp(0.02, 4.0) * sr)).exp();
        self.base_cutoff = cutoff.clamp(250.0, 9000.0);
        self.env = 0.0;
        self.env_stage = 0;
        self.ctrl = 0;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.svf.reset();
        self.svf.set_params((self.base_cutoff * 0.35).clamp(150.0, sr * 0.42), 0.85, sr);
        self.active = true;
    }

    pub fn note_off(&mut self) {
        if self.active {
            self.env_stage = 3;
        }
    }

    #[inline(always)]
    pub fn render(&mut self, inv_sr: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        match self.env_stage {
            0 => {
                self.env += self.attack_step;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.env_stage = 1;
                }
            }
            1 => {
                self.env = self.sustain_level + (self.env - self.sustain_level) * self.decay_coeff;
                if (self.env - self.sustain_level).abs() < 1e-4 {
                    self.env = self.sustain_level;
                    self.env_stage = 2;
                }
            }
            3 => {
                self.env *= self.release_coeff;
                if self.env < 1e-4 {
                    self.active = false;
                    return (0.0, 0.0);
                }
            }
            _ => {}
        }

        let freqs = [self.freq / self.detune_ratio, self.freq, self.freq * self.detune_ratio];
        let mut saw = 0.0_f32;
        for i in 0..3 {
            let dt = (freqs[i] * inv_sr).clamp(1e-5, 0.45);
            let p = self.phases[i];
            saw += (p * 2.0 - 1.0) - poly_blep(p, dt);
            let np = p + dt;
            self.phases[i] = if np >= 1.0 { np - 1.0 } else { np };
        }
        saw *= 0.333;

        if self.ctrl == 0 {
            let cut = (self.base_cutoff * (0.28 + 0.95 * self.env)).clamp(150.0, self.sample_rate * 0.42);
            self.svf.set_params(cut, 0.85, self.sample_rate);
        }
        self.ctrl = (self.ctrl + 1) & 15;

        let out = sanitize(self.svf.process_lp(saw) * self.env * self.velocity * 0.56);
        (out, out)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Voice {
    Inactive,
    Kick(KickVoice),
    Snare(SnareVoice),
    HiHat(HiHatVoice),
    Clap(ClapVoice),
    Cowbell(CowbellVoice),
    Shaker(ShakerVoice),
    Tom(TomVoice),
    PolySynth(PolySynthVoice),
    Bass808(Bass808Voice),
    FmSynth(FmSynthVoice),
    Pluck(PluckVoice),
    Organ(OrganVoice),
    Brass(BrassVoice),
    Extra(crate::audio::extra_instruments::ExtraVoice),
    Sampler(SamplerVoice),
}

impl Voice {
    pub fn is_active(&self) -> bool {
        match self {
            Voice::Inactive => false,
            Voice::Kick(v) => v.active,
            Voice::Snare(v) => v.active,
            Voice::HiHat(v) => v.active,
            Voice::Clap(v) => v.active,
            Voice::Cowbell(v) => v.active,
            Voice::Shaker(v) => v.active,
            Voice::Tom(v) => v.active,
            Voice::PolySynth(v) => v.active,
            Voice::Bass808(v) => v.active,
            Voice::FmSynth(v) => v.active,
            Voice::Pluck(v) => v.active,
            Voice::Organ(v) => v.active,
            Voice::Brass(v) => v.active,
            Voice::Extra(v) => v.active,
            Voice::Sampler(v) => v.active,
        }
    }

    pub fn note_off(&mut self) {
        match self {
            Voice::PolySynth(v) => v.note_off(),
            Voice::Bass808(v) => v.note_off(),
            Voice::FmSynth(v) => v.note_off(),
            Voice::Pluck(v) => v.note_off(),
            Voice::Organ(v) => v.note_off(),
            Voice::Brass(v) => v.note_off(),
            Voice::Extra(v) => v.note_off(),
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
            Voice::Clap(v) => v.render(inv_sr),
            Voice::Cowbell(v) => v.render(inv_sr),
            Voice::Shaker(v) => v.render(inv_sr),
            Voice::Tom(v) => v.render(inv_sr),
            Voice::PolySynth(v) => v.render(inv_sr),
            Voice::Bass808(v) => v.render(inv_sr),
            Voice::FmSynth(v) => v.render(inv_sr),
            Voice::Pluck(v) => v.render(inv_sr),
            Voice::Organ(v) => v.render(inv_sr),
            Voice::Brass(v) => v.render(inv_sr),
            Voice::Extra(v) => v.render(inv_sr),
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
            AudioInstrumentConfig::Bass808 {
                base_freq,
                punch_freq,
                pitch_decay,
                amp_decay,
                drive,
                tone_cutoff,
                glide_ms,
            } => {
                let mut v = Bass808Voice::new();
                v.trigger(
                    base_freq,
                    punch_freq,
                    pitch_decay,
                    amp_decay,
                    drive,
                    tone_cutoff,
                    glide_ms,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::Bass808(v);
            }
            AudioInstrumentConfig::FmSynth {
                mod_ratio,
                mod_index,
                feedback,
                attack,
                decay,
                sustain,
                release,
            } => {
                let mut v = FmSynthVoice::new();
                v.trigger(
                    mod_ratio,
                    mod_index,
                    feedback,
                    attack,
                    decay,
                    sustain,
                    release,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::FmSynth(v);
            }
            AudioInstrumentConfig::Clap {
                tone_hz,
                spread_ms,
                decay,
                snappy,
            } => {
                let mut v = ClapVoice::new(self.seed.wrapping_add(31));
                v.trigger(tone_hz, spread_ms, decay, snappy, velocity, sample_rate);
                self.voice = Voice::Clap(v);
            }
            AudioInstrumentConfig::Pluck {
                damping,
                brightness,
                decay,
            } => {
                let mut v = PluckVoice::new();
                v.trigger(
                    damping,
                    brightness,
                    decay,
                    midi_note,
                    velocity,
                    sample_rate,
                    self.seed,
                );
                self.voice = Voice::Pluck(v);
            }
            AudioInstrumentConfig::Organ {
                drawbar_8,
                drawbar_4,
                drawbar_2,
                tremolo_rate,
                tremolo_depth,
                release,
            } => {
                let mut v = OrganVoice::new();
                v.trigger(
                    drawbar_8,
                    drawbar_4,
                    drawbar_2,
                    tremolo_rate,
                    tremolo_depth,
                    release,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::Organ(v);
            }
            AudioInstrumentConfig::Cowbell {
                freq_a,
                freq_b,
                decay,
                tone_hz,
            } => {
                let mut v = CowbellVoice::new();
                v.trigger(freq_a, freq_b, decay, tone_hz, midi_note, velocity, sample_rate);
                self.voice = Voice::Cowbell(v);
            }
            AudioInstrumentConfig::Shaker {
                cutoff,
                attack,
                decay,
            } => {
                let mut v = ShakerVoice::new(self.seed.wrapping_add(71));
                v.trigger(cutoff, attack, decay, velocity, sample_rate);
                self.voice = Voice::Shaker(v);
            }
            AudioInstrumentConfig::Tom {
                base_freq,
                sweep_hz,
                decay,
                drive,
            } => {
                let mut v = TomVoice::new();
                v.trigger(base_freq, sweep_hz, decay, drive, midi_note, velocity, sample_rate);
                self.voice = Voice::Tom(v);
            }
            AudioInstrumentConfig::Brass {
                detune_cents,
                attack,
                decay,
                sustain,
                release,
                cutoff,
            } => {
                let mut v = BrassVoice::new();
                v.trigger(
                    detune_cents,
                    attack,
                    decay,
                    sustain,
                    release,
                    cutoff,
                    midi_note,
                    velocity,
                    sample_rate,
                );
                self.voice = Voice::Brass(v);
            }
            AudioInstrumentConfig::Extra {
                kind,
                tone_hz,
                decay,
                param,
                drive,
            } => {
                let mut v = crate::audio::extra_instruments::ExtraVoice::new(
                    self.seed.wrapping_add(131),
                );
                v.trigger(kind, tone_hz, decay, param, drive, midi_note, velocity, sample_rate);
                self.voice = Voice::Extra(v);
            }
            AudioInstrumentConfig::Sampler {
                sample_id,
                pitch_semitones,
                trim_start,
                trim_end,
                reverse,
                attack,
                decay,
                sustain,
                release,
                loop_enabled,
                loop_start,
                loop_end,
            } => {
                if let Some(sid) = sample_id {
                    if let Some(Some(data)) = samples.get(sid) {
                        if let Some(mut sv) = SamplerVoice::trigger(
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
                            sv.configure_adsr_loop(
                                data.frame_count(),
                                attack,
                                decay,
                                sustain,
                                release,
                                loop_enabled,
                                loop_start,
                                loop_end,
                                sample_rate,
                            );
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
