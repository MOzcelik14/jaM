use crate::dsp::{db_to_linear, sanitize, OnePoleSmoother};
use crate::model::CompressorParams;

/// Real-time safe stereo bus compressor / limiter with smooth envelope detection,
/// soft-knee gain reduction, and makeup gain. Zero heap allocations.
#[derive(Clone, Copy, Debug)]
pub struct StereoCompressor {
    threshold_db: f32,
    ratio: f32,
    attack_coeff: f32,
    release_coeff: f32,
    makeup_gain: OnePoleSmoother,
    env: f32,
    gr_db: f32,
    sample_rate: f32,
}

impl StereoCompressor {
    pub fn new(params: &CompressorParams, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let mut comp = Self {
            threshold_db: -12.0,
            ratio: 4.0,
            attack_coeff: 0.9,
            release_coeff: 0.999,
            makeup_gain: OnePoleSmoother::new(1.0, 0.015, sr),
            env: 0.0,
            gr_db: 0.0,
            sample_rate: sr,
        };
        comp.update_params(params);
        comp.makeup_gain.snap(db_to_linear(params.makeup_db.clamp(-12.0, 24.0)));
        comp
    }

    pub fn update_params(&mut self, params: &CompressorParams) {
        self.threshold_db = params.threshold_db.clamp(-48.0, 0.0);
        self.ratio = params.ratio.clamp(1.0, 20.0);
        let attack_s = (params.attack_ms.clamp(0.5, 100.0)) * 0.001;
        let release_s = (params.release_ms.clamp(10.0, 1000.0)) * 0.001;
        self.attack_coeff = (-1.0 / (attack_s * self.sample_rate)).exp();
        self.release_coeff = (-1.0 / (release_s * self.sample_rate)).exp();
        self.makeup_gain
            .set_target(db_to_linear(params.makeup_db.clamp(-12.0, 24.0)));
    }

    #[inline]
    pub fn set_threshold_db(&mut self, db: f32) {
        self.threshold_db = db.clamp(-48.0, 0.0);
    }

    #[inline]
    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.clamp(1.0, 20.0);
    }

    #[inline]
    pub fn set_makeup_db(&mut self, db: f32) {
        self.makeup_gain.set_target(db_to_linear(db.clamp(-12.0, 24.0)));
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.env = 0.0;
        self.gr_db = 0.0;
    }

    #[allow(dead_code)]
    #[inline(always)]
    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db
    }

    #[inline(always)]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let in_l = sanitize(l);
        let in_r = sanitize(r);
        let peak = in_l.abs().max(in_r.abs());

        let coeff = if peak > self.env {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.env = sanitize(coeff * self.env + (1.0 - coeff) * peak);

        let gr_db = if self.env > 1e-6 {
            let level_db = 20.0 * self.env.log10();
            let over = level_db - self.threshold_db;
            if over > 0.0 {
                over * (1.0 - 1.0 / self.ratio)
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.gr_db = gr_db;

        let comp_gain = 10.0_f32.powf(-gr_db / 20.0);
        let makeup = self.makeup_gain.next();
        let gain = comp_gain * makeup;
        (sanitize(in_l * gain), sanitize(in_r * gain))
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        for i in 0..len {
            let (l, r) = self.process_sample(left[i], right[i]);
            left[i] = l;
            right[i] = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressor_reduces_loud_peaks_and_stays_finite() {
        let params = CompressorParams {
            threshold_db: -18.0,
            ratio: 8.0,
            attack_ms: 1.0,
            release_ms: 40.0,
            makeup_db: 0.0,
        };
        let mut comp = StereoCompressor::new(&params, 48000.0);
        let mut last = (0.0_f32, 0.0_f32);
        for _ in 0..4800 {
            last = comp.process_sample(0.95, -0.95);
            assert!(last.0.is_finite() && last.1.is_finite());
        }
        assert!(last.0.abs() < 0.35, "Expected heavy compression, got {}", last.0);
        assert!(comp.gain_reduction_db() > 10.0);
    }
}
