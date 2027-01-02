use crate::dsp::{db_to_linear, sanitize, TptSvf};
use crate::model::{AmpSimParams, MultibandCompParams, PitchShifterParams, VocoderParams};
use std::f32::consts::{PI, TAU};

/// 1. 3-Band Multiband Compressor / Maximizer (Maximus-style). Zero allocations.
#[derive(Clone, Debug)]
pub struct MultibandCompFx {
    low_c: f32,
    high_c: f32,
    lp_l: f32, lp_r: f32,
    hp_l: f32, hp_r: f32,
    env_lo: f32, env_mid: f32, env_hi: f32,
    thresh_lo: f32, thresh_mid: f32, thresh_hi: f32,
    ratio: f32,
    mix: f32,
}

impl MultibandCompFx {
    pub fn new(p: &MultibandCompParams, sr: f32) -> Self {
        let mut m = Self {
            low_c: 0.96, high_c: 0.65,
            lp_l: 0.0, lp_r: 0.0, hp_l: 0.0, hp_r: 0.0,
            env_lo: 0.0, env_mid: 0.0, env_hi: 0.0,
            thresh_lo: 0.25, thresh_mid: 0.25, thresh_hi: 0.20,
            ratio: 4.0, mix: 1.0,
        };
        m.update(p, sr);
        m
    }

    pub fn update(&mut self, p: &MultibandCompParams, sr: f32) {
        let sr = sr.max(8000.0);
        self.low_c = (-TAU * 220.0 / sr).exp();
        self.high_c = (-TAU * 2600.0 / sr).exp();
        self.thresh_lo = db_to_linear(p.low_thresh_db.clamp(-40.0, 0.0));
        self.thresh_mid = db_to_linear(p.mid_thresh_db.clamp(-40.0, 0.0));
        self.thresh_hi = db_to_linear(p.high_thresh_db.clamp(-40.0, 0.0));
        self.ratio = p.ratio.clamp(1.0, 12.0);
        self.mix = p.mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    fn comp_gain(env: &mut f32, peak: f32, thresh: f32, ratio: f32) -> f32 {
        let coeff = if peak > *env { 0.08 } else { 0.004 };
        *env += (peak - *env) * coeff;
        if *env > thresh {
            let over = *env / thresh.max(1e-4);
            (1.0 / over.powf(1.0 - 1.0 / ratio)).clamp(0.15, 1.0)
        } else {
            1.0
        }
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            self.lp_l = sanitize(il + (self.lp_l - il) * self.low_c);
            self.lp_r = sanitize(ir + (self.lp_r - ir) * self.low_c);
            self.hp_l = sanitize(il + (self.hp_l - il) * self.high_c);
            self.hp_r = sanitize(ir + (self.hp_r - ir) * self.high_c);

            let (lo_l, lo_r) = (self.lp_l, self.lp_r);
            let (hi_l, hi_r) = (il - self.hp_l, ir - self.hp_r);
            let (mid_l, mid_r) = (self.hp_l - lo_l, self.hp_r - lo_r);

            let g_lo = Self::comp_gain(&mut self.env_lo, lo_l.abs().max(lo_r.abs()), self.thresh_lo, self.ratio) * 1.15;
            let g_mid = Self::comp_gain(&mut self.env_mid, mid_l.abs().max(mid_r.abs()), self.thresh_mid, self.ratio) * 1.12;
            let g_hi = Self::comp_gain(&mut self.env_hi, hi_l.abs().max(hi_r.abs()), self.thresh_hi, self.ratio) * 1.18;

            let wl = (lo_l * g_lo + mid_l * g_mid + hi_l * g_hi).tanh();
            let wr = (lo_r * g_lo + mid_r * g_mid + hi_r * g_hi).tanh();
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 2. Dual-head Hann-windowed Pitch Shifter (Pitcher-lite). Zero allocations after startup.
#[derive(Clone, Debug)]
pub struct PitchShifterFx {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    wp: usize,
    phase: f64,
    semitones: f32,
    mix: f32,
    grain_len: f64,
}

impl PitchShifterFx {
    pub fn new(p: &PitchShifterParams, sr: f32) -> Self {
        let len = ((sr.max(8000.0) * 0.12) as usize).max(1024);
        let mut s = Self {
            buf_l: vec![0.0; len],
            buf_r: vec![0.0; len],
            wp: 0,
            phase: 0.0,
            semitones: 0.0,
            mix: 1.0,
            grain_len: (len / 2) as f64,
        };
        s.update(p);
        s
    }

    pub fn update(&mut self, p: &PitchShifterParams) {
        self.semitones = p.semitones.clamp(-12.0, 12.0);
        self.mix = p.mix.clamp(0.0, 1.0);
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = self.buf_l.len();
        let ratio = 2.0_f64.powf(self.semitones as f64 / 12.0);
        let slope = (1.0 - ratio) / self.grain_len;
        let dry = 1.0 - self.mix;

        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            self.buf_l[self.wp] = il;
            self.buf_r[self.wp] = ir;

            let pa = self.phase;
            let pb = (self.phase + 0.5).fract();
            let wa = (0.5 - 0.5 * (pa as f32 * 2.0 * PI).cos()).max(0.0);
            let wb = (0.5 - 0.5 * (pb as f32 * 2.0 * PI).cos()).max(0.0);

            let read = |buf: &[f32], wp: usize, off: f64| -> f32 {
                let rp = (wp as f64 - off * self.grain_len).rem_euclid(len as f64);
                let i0 = rp as usize;
                let i1 = (i0 + 1) % len;
                let frac = (rp - i0 as f64) as f32;
                buf[i0] + (buf[i1] - buf[i0]) * frac
            };

            let wl = read(&self.buf_l, self.wp, pa) * wa + read(&self.buf_l, self.wp, pb) * wb;
            let wr = read(&self.buf_r, self.wp, pa) * wa + read(&self.buf_r, self.wp, pb) * wb;

            self.phase = (self.phase + slope).rem_euclid(1.0);
            self.wp = (self.wp + 1) % len;
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 3. Guitar Amp Simulator (Hardcore-lite). Zero allocations.
#[derive(Clone, Debug)]
pub struct AmpSimFx {
    gain: f32,
    mix: f32,
    cab_lp_l: TptSvf, cab_lp_r: TptSvf,
    cab_hp_l: TptSvf, cab_hp_r: TptSvf,
}

impl AmpSimFx {
    pub fn new(p: &AmpSimParams, sr: f32) -> Self {
        let mut a = Self {
            gain: 3.0, mix: 1.0,
            cab_lp_l: TptSvf::new(), cab_lp_r: TptSvf::new(),
            cab_hp_l: TptSvf::new(), cab_hp_r: TptSvf::new(),
        };
        a.update(p, sr);
        a
    }

    pub fn update(&mut self, p: &AmpSimParams, sr: f32) {
        let sr = sr.max(8000.0);
        self.gain = p.gain.clamp(1.0, 12.0);
        self.mix = p.mix.clamp(0.0, 1.0);
        let cab_hi = p.cab_hz.clamp(1200.0, 7500.0);
        self.cab_lp_l.set_params(cab_hi, 1.1, sr);
        self.cab_lp_r.set_params(cab_hi, 1.1, sr);
        self.cab_hp_l.set_params(110.0, 0.707, sr);
        self.cab_hp_r.set_params(110.0, 0.707, sr);
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let dl = ((il * self.gain + 0.08 * il * il).tanh()) * 0.85;
            let dr = ((ir * self.gain + 0.08 * ir * ir).tanh()) * 0.85;
            let wl = self.cab_hp_l.process_hp(self.cab_lp_l.process_lp(dl));
            let wr = self.cab_hp_r.process_hp(self.cab_lp_r.process_lp(dr));
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 4. 6-Band Sawtooth Vocoder (Vocodex-lite). Zero allocations.
#[derive(Clone, Debug)]
pub struct VocoderFx {
    sr: f32,
    carrier_hz: f32,
    mix: f32,
    phase: f32,
    mod_f: [TptSvf; 6],
    car_f: [TptSvf; 6],
    env: [f32; 6],
}

impl VocoderFx {
    pub fn new(p: &VocoderParams, sr: f32) -> Self {
        let mut v = Self {
            sr: sr.max(8000.0),
            carrier_hz: 110.0,
            mix: 0.85,
            phase: 0.0,
            mod_f: std::array::from_fn(|_| TptSvf::new()),
            car_f: std::array::from_fn(|_| TptSvf::new()),
            env: [0.0; 6],
        };
        v.update(p, sr);
        v
    }

    pub fn update(&mut self, p: &VocoderParams, sr: f32) {
        self.sr = sr.max(8000.0);
        self.carrier_hz = p.carrier_hz.clamp(55.0, 440.0);
        self.mix = p.mix.clamp(0.0, 1.0);
        const BANDS: [f32; 6] = [260.0, 520.0, 1000.0, 1900.0, 3400.0, 5600.0];
        for i in 0..6 {
            self.mod_f[i].set_params(BANDS[i], 3.2, self.sr);
            self.car_f[i].set_params(BANDS[i], 3.2, self.sr);
        }
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let inv_sr = 1.0 / self.sr;
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let mono = 0.5 * (il + ir);
            let saw = self.phase * 2.0 - 1.0;
            self.phase = (self.phase + self.carrier_hz * inv_sr).fract();

            let mut out = 0.0_f32;
            for i in 0..6 {
                let mb = self.mod_f[i].process_lp(mono) - self.mod_f[i].process_hp(mono) * 0.2;
                let a = mb.abs();
                self.env[i] += (a - self.env[i]) * if a > self.env[i] { 0.12 } else { 0.008 };
                let cb = self.car_f[i].process_lp(saw) - self.car_f[i].process_hp(saw) * 0.2;
                out += cb * self.env[i];
            }
            let wet = sanitize((out * 1.4).tanh());
            *l = sanitize(il * dry + wet * self.mix);
            *r = sanitize(ir * dry + wet * self.mix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fl_gap_fx_all_produce_finite_audio() {
        let sr = 48000.0;
        let input: Vec<f32> = (0..1024).map(|i| (i as f32 * 0.06).sin() * 0.55).collect();
        let (mut l, mut r) = (input.clone(), input.clone());
        MultibandCompFx::new(&MultibandCompParams::default(), sr).process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.05));

        let mut ps = PitchShifterFx::new(&PitchShifterParams { semitones: 5.0, mix: 1.0 }, sr);
        let mut l = vec![0.0_f32; 1024];
        let mut r = vec![0.0_f32; 1024];
        for _ in 0..4 {
            l.copy_from_slice(&input);
            r.copy_from_slice(&input);
            ps.process_block(&mut l, &mut r);
        }
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.05));

        let (mut l, mut r) = (input.clone(), input.clone());
        AmpSimFx::new(&AmpSimParams::default(), sr).process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.05));

        let (mut l, mut r) = (input.clone(), input);
        VocoderFx::new(&VocoderParams::default(), sr).process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.01));
    }
}
