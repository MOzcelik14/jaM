use crate::dsp::sanitize;
use crate::model::Eq3BandParams;
use std::f32::consts::TAU;

/// Direct Form II Transposed stereo biquad filter stage.
#[derive(Clone, Copy, Debug)]
struct StereoBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1_l: f32,
    z2_l: f32,
    z1_r: f32,
    z2_r: f32,
}

impl StereoBiquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1_l: 0.0,
            z2_l: 0.0,
            z1_r: 0.0,
            z2_r: 0.0,
        }
    }

    fn set_low_shelf(&mut self, freq_hz: f32, gain_db: f32, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        let fc = freq_hz.clamp(25.0, sr * 0.42);
        let a = 10.0_f32.powf(gain_db.clamp(-18.0, 18.0) / 40.0);
        let w0 = TAU * fc / sr;
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w * 0.5 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha;
        self.apply_norm(b0, b1, b2, a0, a1, a2);
    }

    fn set_peaking(&mut self, freq_hz: f32, gain_db: f32, q: f32, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        let fc = freq_hz.clamp(80.0, sr * 0.42);
        let a = 10.0_f32.powf(gain_db.clamp(-18.0, 18.0) / 40.0);
        let w0 = TAU * fc / sr;
        let cos_w = w0.cos();
        let alpha = w0.sin() / (2.0 * q.clamp(0.35, 6.0));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w;
        let a2 = 1.0 - alpha / a;
        self.apply_norm(b0, b1, b2, a0, a1, a2);
    }

    fn set_high_shelf(&mut self, freq_hz: f32, gain_db: f32, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        let fc = freq_hz.clamp(800.0, sr * 0.45);
        let a = 10.0_f32.powf(gain_db.clamp(-18.0, 18.0) / 40.0);
        let w0 = TAU * fc / sr;
        let cos_w = w0.cos();
        let sin_w = w0.sin();
        let alpha = sin_w * 0.5 * 2.0_f32.sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha;
        self.apply_norm(b0, b1, b2, a0, a1, a2);
    }

    fn apply_norm(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let inv = if a0.abs() < 1e-8 { 1.0 } else { 1.0 / a0 };
        self.b0 = sanitize(b0 * inv);
        self.b1 = sanitize(b1 * inv);
        self.b2 = sanitize(b2 * inv);
        self.a1 = sanitize(a1 * inv);
        self.a2 = sanitize(a2 * inv);
    }

    #[inline(always)]
    fn process_stereo(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize(in_l);
        let yl = sanitize(self.b0 * xl + self.z1_l);
        self.z1_l = sanitize(self.b1 * xl - self.a1 * yl + self.z2_l);
        self.z2_l = sanitize(self.b2 * xl - self.a2 * yl);

        let xr = sanitize(in_r);
        let yr = sanitize(self.b0 * xr + self.z1_r);
        self.z1_r = sanitize(self.b1 * xr - self.a1 * yr + self.z2_r);
        self.z2_r = sanitize(self.b2 * xr - self.a2 * yr);

        (yl, yr)
    }
}

/// Real-time safe stereo 5-Band Parametric EQ (Low Shelf + Low-Mid/Mid/High-Mid Bells + High Shelf).
#[derive(Clone, Debug)]
pub struct ThreeBandEq {
    sample_rate: f32,
    params: Eq3BandParams,
    low: StereoBiquad,
    low_mid: StereoBiquad,
    mid: StereoBiquad,
    high_mid: StereoBiquad,
    high: StereoBiquad,
}

impl ThreeBandEq {
    pub fn new(params: Eq3BandParams, sample_rate: f32) -> Self {
        let mut eq = Self {
            sample_rate: sample_rate.max(8000.0),
            params,
            low: StereoBiquad::identity(),
            low_mid: StereoBiquad::identity(),
            mid: StereoBiquad::identity(),
            high_mid: StereoBiquad::identity(),
            high: StereoBiquad::identity(),
        };
        eq.update(params);
        eq
    }

    pub fn update(&mut self, params: Eq3BandParams) {
        self.params = params;
        self.low
            .set_low_shelf(params.low_freq, params.low_gain_db, self.sample_rate);
        self.low_mid.set_peaking(
            params.low_mid_freq,
            params.low_mid_gain_db,
            1.2,
            self.sample_rate,
        );
        self.mid
            .set_peaking(params.mid_freq, params.mid_gain_db, 1.0, self.sample_rate);
        self.high_mid.set_peaking(
            params.high_mid_freq,
            params.high_mid_gain_db,
            1.2,
            self.sample_rate,
        );
        self.high
            .set_high_shelf(params.high_freq, params.high_gain_db, self.sample_rate);
    }

    #[inline]
    pub fn set_low_gain_db(&mut self, db: f32) {
        let v = db.clamp(-15.0, 15.0);
        if (v - self.params.low_gain_db).abs() > 0.01 {
            self.params.low_gain_db = v;
            self.low
                .set_low_shelf(self.params.low_freq, v, self.sample_rate);
        }
    }

    #[inline]
    pub fn set_low_mid_gain_db(&mut self, db: f32) {
        let v = db.clamp(-15.0, 15.0);
        if (v - self.params.low_mid_gain_db).abs() > 0.01 {
            self.params.low_mid_gain_db = v;
            self.low_mid
                .set_peaking(self.params.low_mid_freq, v, 1.2, self.sample_rate);
        }
    }

    #[inline]
    pub fn set_high_mid_gain_db(&mut self, db: f32) {
        let v = db.clamp(-15.0, 15.0);
        if (v - self.params.high_mid_gain_db).abs() > 0.01 {
            self.params.high_mid_gain_db = v;
            self.high_mid
                .set_peaking(self.params.high_mid_freq, v, 1.2, self.sample_rate);
        }
    }

    #[inline]
    pub fn set_mid_gain_db(&mut self, db: f32) {
        let v = db.clamp(-15.0, 15.0);
        if (v - self.params.mid_gain_db).abs() > 0.01 {
            self.params.mid_gain_db = v;
            self.mid
                .set_peaking(self.params.mid_freq, v, 1.0, self.sample_rate);
        }
    }

    #[inline]
    pub fn set_high_gain_db(&mut self, db: f32) {
        let v = db.clamp(-15.0, 15.0);
        if (v - self.params.high_gain_db).abs() > 0.01 {
            self.params.high_gain_db = v;
            self.high
                .set_high_shelf(self.params.high_freq, v, self.sample_rate);
        }
    }

    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        for i in 0..n {
            let (l, r) = self.low.process_stereo(left[i], right[i]);
            let (l, r) = self.low_mid.process_stereo(l, r);
            let (l, r) = self.mid.process_stereo(l, r);
            let (l, r) = self.high_mid.process_stereo(l, r);
            let (l, r) = self.high.process_stereo(l, r);
            left[i] = l;
            right[i] = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_rms(freq_hz: f32, sr: f32, params: Eq3BandParams) -> f32 {
        let mut eq = ThreeBandEq::new(params, sr);
        let n = 8192;
        let mut l: Vec<f32> = (0..n)
            .map(|i| (TAU * freq_hz * i as f32 / sr).sin() * 0.25)
            .collect();
        let mut r = l.clone();
        eq.process_block(&mut l, &mut r);
        let tail = &l[n / 2..];
        let sum: f32 = tail.iter().map(|s| {
            assert!(s.is_finite());
            s * s
        }).sum();
        (sum / tail.len() as f32).sqrt()
    }

    #[test]
    fn three_band_eq_boosts_low_and_high_cleanly() {
        let flat = Eq3BandParams::default();
        let boosted_low = Eq3BandParams {
            low_gain_db: 9.0,
            ..flat
        };
        let boosted_high = Eq3BandParams {
            high_gain_db: 9.0,
            ..flat
        };
        let base_lo = sine_rms(70.0, 48000.0, flat);
        let hi_lo = sine_rms(70.0, 48000.0, boosted_low);
        assert!(hi_lo > base_lo * 1.8, "Expected low boost: {hi_lo} vs {base_lo}");

        let base_hi = sine_rms(9500.0, 48000.0, flat);
        let hi_hi = sine_rms(9500.0, 48000.0, boosted_high);
        assert!(hi_hi > base_hi * 1.8, "Expected high boost: {hi_hi} vs {base_hi}");
    }
}
