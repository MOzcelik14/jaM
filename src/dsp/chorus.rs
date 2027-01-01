use crate::dsp::sanitize;
use crate::model::ChorusParams;
use std::f32::consts::TAU;

const CHORUS_BUF_LEN: usize = 4096;

/// Real-time safe stereo chorus with quadrature LFO modulation. Zero heap allocations.
#[derive(Clone, Debug)]
pub struct StereoChorus {
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
    phase: f32,
    rate_hz: f32,
    depth: f32,
    mix: f32,
    sample_rate: f32,
}

impl StereoChorus {
    pub fn new(params: &ChorusParams, sample_rate: f32) -> Self {
        Self {
            buf_l: vec![0.0_f32; CHORUS_BUF_LEN],
            buf_r: vec![0.0_f32; CHORUS_BUF_LEN],
            write_pos: 0,
            phase: 0.0,
            rate_hz: params.rate_hz.clamp(0.1, 6.0),
            depth: params.depth.clamp(0.0, 1.0),
            mix: params.mix.clamp(0.0, 1.0),
            sample_rate: sample_rate.max(8000.0),
        }
    }

    pub fn update_params(&mut self, params: &ChorusParams) {
        self.rate_hz = params.rate_hz.clamp(0.1, 6.0);
        self.depth = params.depth.clamp(0.0, 1.0);
        self.mix = params.mix.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn set_rate_hz(&mut self, rate: f32) {
        self.rate_hz = rate.clamp(0.1, 6.0);
    }

    #[inline]
    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    fn read_linear(buf: &[f32], write_pos: usize, delay_samples: f32) -> f32 {
        let len = buf.len() as f32;
        let mut read = write_pos as f32 - delay_samples;
        while read < 0.0 {
            read += len;
        }
        let i0 = (read as usize) % buf.len();
        let i1 = (i0 + 1) % buf.len();
        let frac = read - read.floor();
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let base_delay = self.sample_rate * 0.018;
        let mod_depth = self.sample_rate * 0.008 * self.depth;
        let phase_inc = self.rate_hz / self.sample_rate;
        let wet = self.mix;
        let dry = 1.0 - wet;

        for i in 0..len {
            let il = sanitize(left[i]);
            let ir = sanitize(right[i]);
            self.buf_l[self.write_pos] = il;
            self.buf_r[self.write_pos] = ir;

            let lfo_l = (self.phase * TAU).sin();
            let lfo_r = ((self.phase + 0.25) * TAU).sin();
            let d_l = (base_delay + lfo_l * mod_depth).clamp(4.0, (CHORUS_BUF_LEN - 4) as f32);
            let d_r = (base_delay + lfo_r * mod_depth).clamp(4.0, (CHORUS_BUF_LEN - 4) as f32);

            let wl = Self::read_linear(&self.buf_l, self.write_pos, d_l);
            let wr = Self::read_linear(&self.buf_r, self.write_pos, d_r);

            left[i] = sanitize(il * dry + wl * wet);
            right[i] = sanitize(ir * dry + wr * wet);

            self.write_pos = (self.write_pos + 1) % CHORUS_BUF_LEN;
            self.phase = (self.phase + phase_inc).fract();
        }
    }
}
