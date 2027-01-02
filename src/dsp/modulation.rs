use crate::dsp::sanitize;
use crate::model::{AutoPanParams, FlangerParams, PhaserParams, RingModParams};
use std::f32::consts::TAU;

/// 4-stage stereo all-pass Phaser (Fruity Phaser style). Zero allocations.
#[derive(Clone, Debug)]
pub struct StereoPhaser {
    sample_rate: f32,
    rate_hz: f32,
    depth: f32,
    feedback: f32,
    mix: f32,
    phase: f32,
    ap_l: [f32; 4],
    ap_r: [f32; 4],
    fb_l: f32,
    fb_r: f32,
}

impl StereoPhaser {
    pub fn new(params: &PhaserParams, sample_rate: f32) -> Self {
        let mut p = Self {
            sample_rate: sample_rate.max(8000.0),
            rate_hz: 0.5,
            depth: 0.7,
            feedback: 0.5,
            mix: 0.5,
            phase: 0.0,
            ap_l: [0.0; 4],
            ap_r: [0.0; 4],
            fb_l: 0.0,
            fb_r: 0.0,
        };
        p.update_params(params, sample_rate);
        p
    }

    pub fn update_params(&mut self, params: &PhaserParams, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.rate_hz = params.rate_hz.clamp(0.05, 8.0);
        self.depth = params.depth.clamp(0.0, 1.0);
        self.feedback = params.feedback.clamp(0.0, 0.9);
        self.mix = params.mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    fn allpass(x: f32, state: &mut f32, a: f32) -> f32 {
        let y = -a * x + *state;
        *state = sanitize(x + a * y);
        y
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let inv_sr = 1.0 / self.sample_rate;
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let in_l = sanitize(*l);
            let in_r = sanitize(*r);

            let lfo_l = 0.5 + 0.5 * (self.phase * TAU).sin();
            let lfo_r = 0.5 + 0.5 * ((self.phase + 0.25) * TAU).sin();
            self.phase = (self.phase + self.rate_hz * inv_sr).fract();

            let f_l = 220.0 + lfo_l * self.depth * 2400.0;
            let f_r = 220.0 + lfo_r * self.depth * 2400.0;
            let a_l = ((std::f32::consts::PI * f_l * inv_sr).tan() - 1.0)
                / ((std::f32::consts::PI * f_l * inv_sr).tan() + 1.0);
            let a_r = ((std::f32::consts::PI * f_r * inv_sr).tan() - 1.0)
                / ((std::f32::consts::PI * f_r * inv_sr).tan() + 1.0);

            let mut yl = in_l + self.fb_l * self.feedback;
            let mut yr = in_r + self.fb_r * self.feedback;
            for s in &mut self.ap_l {
                yl = Self::allpass(yl, s, a_l);
            }
            for s in &mut self.ap_r {
                yr = Self::allpass(yr, s, a_r);
            }
            self.fb_l = sanitize(yl.clamp(-2.0, 2.0));
            self.fb_r = sanitize(yr.clamp(-2.0, 2.0));

            *l = sanitize(in_l * dry + yl * self.mix);
            *r = sanitize(in_r * dry + yr * self.mix);
        }
    }
}

/// Short modulated comb-delay stereo Flanger (Fruity Flanger style). Zero alloc after startup.
#[derive(Clone, Debug)]
pub struct StereoFlanger {
    sample_rate: f32,
    rate_hz: f32,
    depth: f32,
    feedback: f32,
    mix: f32,
    phase: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
}

impl StereoFlanger {
    pub fn new(params: &FlangerParams, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let max_delay = ((sr * 0.025) as usize).max(256);
        let mut f = Self {
            sample_rate: sr,
            rate_hz: 0.35,
            depth: 0.7,
            feedback: 0.45,
            mix: 0.5,
            phase: 0.0,
            buf_l: vec![0.0_f32; max_delay],
            buf_r: vec![0.0_f32; max_delay],
            write_pos: 0,
        };
        f.update_params(params, sr);
        f
    }

    pub fn update_params(&mut self, params: &FlangerParams, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.rate_hz = params.rate_hz.clamp(0.05, 6.0);
        self.depth = params.depth.clamp(0.0, 1.0);
        self.feedback = params.feedback.clamp(0.0, 0.88);
        self.mix = params.mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = self.buf_l.len();
        let inv_sr = 1.0 / self.sample_rate;
        let max_d = (self.sample_rate * 0.010).min((len - 4) as f32);
        let min_d = self.sample_rate * 0.0007;
        let dry = 1.0 - self.mix;

        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let in_l = sanitize(*l);
            let in_r = sanitize(*r);

            let lfo_l = 0.5 + 0.5 * (self.phase * TAU).sin();
            let lfo_r = 0.5 + 0.5 * ((self.phase + 0.25) * TAU).sin();
            self.phase = (self.phase + self.rate_hz * inv_sr).fract();

            let d_l = min_d + lfo_l * self.depth * max_d;
            let d_r = min_d + lfo_r * self.depth * max_d;

            let read = |buf: &[f32], wp: usize, d: f32| -> f32 {
                let rp = (wp as f32 - d).rem_euclid(len as f32);
                let i0 = rp as usize;
                let i1 = (i0 + 1) % len;
                let frac = rp - i0 as f32;
                buf[i0] + (buf[i1] - buf[i0]) * frac
            };

            let dl = read(&self.buf_l, self.write_pos, d_l);
            let dr = read(&self.buf_r, self.write_pos, d_r);

            self.buf_l[self.write_pos] = sanitize((in_l + dl * self.feedback).clamp(-2.0, 2.0));
            self.buf_r[self.write_pos] = sanitize((in_r + dr * self.feedback).clamp(-2.0, 2.0));
            self.write_pos = (self.write_pos + 1) % len;

            *l = sanitize(in_l * dry + dl * self.mix);
            *r = sanitize(in_r * dry + dr * self.mix);
        }
    }
}

/// Stereo Auto-Pan / Tremolo (Fruity PanOMatic style). Zero allocations.
#[derive(Clone, Debug)]
pub struct AutoPanTremolo {
    sample_rate: f32,
    rate_hz: f32,
    depth: f32,
    pan_mode: bool,
    phase: f32,
}

impl AutoPanTremolo {
    pub fn new(params: &AutoPanParams, sample_rate: f32) -> Self {
        let mut a = Self {
            sample_rate: sample_rate.max(8000.0),
            rate_hz: 2.0,
            depth: 0.7,
            pan_mode: true,
            phase: 0.0,
        };
        a.update_params(params, sample_rate);
        a
    }

    pub fn update_params(&mut self, params: &AutoPanParams, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.rate_hz = params.rate_hz.clamp(0.1, 16.0);
        self.depth = params.depth.clamp(0.0, 1.0);
        self.pan_mode = params.pan_mode;
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let inv_sr = 1.0 / self.sample_rate;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let s = (self.phase * TAU).sin();
            self.phase = (self.phase + self.rate_hz * inv_sr).fract();
            let (gl, gr) = if self.pan_mode {
                let gl = 1.0 - self.depth * (0.5 + 0.5 * s);
                let gr = 1.0 - self.depth * (0.5 - 0.5 * s);
                (gl, gr)
            } else {
                let g = 1.0 - self.depth * (0.5 + 0.5 * s);
                (g, g)
            };
            *l = sanitize(*l * gl);
            *r = sanitize(*r * gr);
        }
    }
}

/// Stereo Ring Modulator for sci-fi, metallic, and experimental textures. Zero allocations.
#[derive(Clone, Debug)]
pub struct RingModulator {
    sample_rate: f32,
    freq_hz: f32,
    mix: f32,
    phase: f32,
}

impl RingModulator {
    pub fn new(params: &RingModParams, sample_rate: f32) -> Self {
        let mut r = Self {
            sample_rate: sample_rate.max(8000.0),
            freq_hz: 180.0,
            mix: 0.5,
            phase: 0.0,
        };
        r.update_params(params, sample_rate);
        r
    }

    pub fn update_params(&mut self, params: &RingModParams, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.freq_hz = params.freq_hz.clamp(20.0, 4000.0);
        self.mix = params.mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let inv_sr = 1.0 / self.sample_rate;
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let carrier = (self.phase * TAU).sin();
            self.phase = (self.phase + self.freq_hz * inv_sr).fract();
            let in_l = sanitize(*l);
            let in_r = sanitize(*r);
            *l = sanitize(in_l * dry + (in_l * carrier) * self.mix);
            *r = sanitize(in_r * dry + (in_r * carrier) * self.mix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modulation_fx_all_stay_finite_and_audible() {
        let sr = 48000.0;
        let input: Vec<f32> = (0..1024).map(|i| (i as f32 * 0.08).sin() * 0.5).collect();

        let mut ph = StereoPhaser::new(&PhaserParams::default(), sr);
        let (mut l, mut r) = (input.clone(), input.clone());
        ph.process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.1));

        let mut fl = StereoFlanger::new(&FlangerParams::default(), sr);
        let (mut l, mut r) = (input.clone(), input.clone());
        fl.process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.1));

        let mut ap = AutoPanTremolo::new(&AutoPanParams::default(), sr);
        let (mut l, mut r) = (input.clone(), input.clone());
        ap.process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.1));

        let mut rm = RingModulator::new(&RingModParams::default(), sr);
        let (mut l, mut r) = (input.clone(), input);
        rm.process_block(&mut l, &mut r);
        assert!(l.iter().all(|v| v.is_finite()) && l.iter().any(|v| v.abs() > 0.1));
    }
}
