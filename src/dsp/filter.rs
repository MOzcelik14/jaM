use crate::dsp::{sanitize, OnePoleSmoother};
use crate::model::{BiquadFilterParams, FilterMode};
use std::f32::consts::TAU;

/// Real-time safe stereo RBJ Biquad Filter (Low-Pass / High-Pass)
/// with smoothed cutoff modulation and clamped Q.
#[derive(Clone, Debug)]
pub struct BiquadFilterEffect {
    sample_rate: f32,
    mode: FilterMode,
    cutoff_smoother: OnePoleSmoother,
    resonance: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
    update_counter: u8,
}

impl BiquadFilterEffect {
    pub fn new(params: BiquadFilterParams, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let cutoff = params.cutoff.clamp(20.0, sr * 0.45);
        let mut f = Self {
            sample_rate: sr,
            mode: params.mode,
            cutoff_smoother: OnePoleSmoother::new(cutoff, 0.01, sr),
            resonance: params.resonance.clamp(0.5, 12.0),
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
            update_counter: 0,
        };
        f.recompute(cutoff);
        f
    }

    pub fn update(&mut self, params: BiquadFilterParams) {
        self.mode = params.mode;
        self.cutoff_smoother
            .set_target(params.cutoff.clamp(20.0, self.sample_rate * 0.45));
        self.resonance = params.resonance.clamp(0.5, 12.0);
        self.recompute(self.cutoff_smoother.current());
    }

    #[inline(always)]
    pub fn set_cutoff(&mut self, cutoff_hz: f32) {
        self.cutoff_smoother
            .set_target(cutoff_hz.clamp(20.0, self.sample_rate * 0.45));
    }

    #[inline(always)]
    pub fn set_resonance(&mut self, res: f32) {
        self.resonance = res.clamp(0.5, 12.0);
    }

    fn recompute(&mut self, cutoff_hz: f32) {
        let fc = cutoff_hz.clamp(20.0, self.sample_rate * 0.45);
        let q = self.resonance.clamp(0.5, 12.0);
        let w0 = TAU * fc / self.sample_rate;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = if a0.abs() < 1e-8 { 1.0 } else { 1.0 / a0 };

        let (b0, b1, b2) = match self.mode {
            FilterMode::LowPass => {
                let c = 1.0 - cos_w;
                (c * 0.5, c, c * 0.5)
            }
            FilterMode::HighPass => {
                let c = 1.0 + cos_w;
                (c * 0.5, -c, c * 0.5)
            }
        };
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha;

        self.b0 = sanitize(b0 * inv_a0);
        self.b1 = sanitize(b1 * inv_a0);
        self.b2 = sanitize(b2 * inv_a0);
        self.a1 = sanitize(a1 * inv_a0);
        self.a2 = sanitize(a2 * inv_a0);
    }

    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        for i in 0..n {
            let cut = self.cutoff_smoother.next();
            if self.update_counter == 0 {
                self.recompute(cut);
            }
            self.update_counter = (self.update_counter + 1) & 15;

            let xl = sanitize(left[i]);
            let yl = sanitize(self.b0 * xl + self.z1_l);
            self.z1_l = sanitize(self.b1 * xl - self.a1 * yl + self.z2_l);
            self.z2_l = sanitize(self.b2 * xl - self.a2 * yl);
            left[i] = yl;

            let xr = sanitize(right[i]);
            let yr = sanitize(self.b0 * xr + self.z1_r);
            self.z1_r = sanitize(self.b1 * xr - self.a1 * yr + self.z2_r);
            self.z2_r = sanitize(self.b2 * xr - self.a2 * yr);
            right[i] = yr;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_rms(mode: FilterMode, cutoff: f32, tone: f32, sr: f32) -> f32 {
        let mut f = BiquadFilterEffect::new(
            BiquadFilterParams {
                mode,
                cutoff,
                resonance: 0.707,
            },
            sr,
        );
        let n = 4096;
        let mut l: Vec<f32> = (0..n)
            .map(|i| (TAU * tone * i as f32 / sr).sin() * 0.5)
            .collect();
        let mut r = l.clone();
        f.process_block(&mut l, &mut r);
        let tail = &l[n / 2..];
        let sum: f32 = tail
            .iter()
            .map(|s| {
                assert!(s.is_finite());
                s * s
            })
            .sum();
        (sum / tail.len() as f32).sqrt()
    }

    #[test]
    fn lp_and_hp_attenuate_expected_bands_at_44100_and_48000() {
        for sr in [44100.0_f32, 48000.0_f32] {
            let lp_pass = test_rms(FilterMode::LowPass, 1000.0, 200.0, sr);
            let lp_stop = test_rms(FilterMode::LowPass, 1000.0, 8000.0, sr);
            assert!(lp_pass > lp_stop * 10.0, "LP failed at {sr} Hz");

            let hp_pass = test_rms(FilterMode::HighPass, 2000.0, 8000.0, sr);
            let hp_stop = test_rms(FilterMode::HighPass, 2000.0, 150.0, sr);
            assert!(hp_pass > hp_stop * 10.0, "HP failed at {sr} Hz");
        }
    }
}
