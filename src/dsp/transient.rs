use crate::dsp::sanitize;
use crate::model::TransientShaperParams;

/// Hard real-time safe dual-envelope stereo Transient Shaper.
/// Emphasizes or softens drum attacks and sustain tails with zero allocation.
#[derive(Clone, Debug)]
pub struct TransientShaper {
    attack_amt: f32,
    sustain_amt: f32,
    output_gain: f32,
    fast_atk: f32,
    fast_rel: f32,
    slow_atk: f32,
    slow_rel: f32,
    fast_env: f32,
    slow_env: f32,
}

impl TransientShaper {
    pub fn new(params: &TransientShaperParams, sample_rate: f32) -> Self {
        let mut ts = Self {
            attack_amt: 0.0,
            sustain_amt: 0.0,
            output_gain: 1.0,
            fast_atk: 0.9,
            fast_rel: 0.99,
            slow_atk: 0.99,
            slow_rel: 0.999,
            fast_env: 0.0,
            slow_env: 0.0,
        };
        ts.update_params(params, sample_rate);
        ts
    }

    pub fn update_params(&mut self, params: &TransientShaperParams, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.attack_amt = params.attack.clamp(-1.0, 1.0);
        self.sustain_amt = params.sustain.clamp(-1.0, 1.0);
        self.output_gain = params.output_gain.clamp(0.1, 2.0);
        self.fast_atk = (-1.0 / (0.0015 * sr)).exp();
        self.fast_rel = (-1.0 / (0.030 * sr)).exp();
        self.slow_atk = (-1.0 / (0.025 * sr)).exp();
        self.slow_rel = (-1.0 / (0.180 * sr)).exp();
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.fast_env = 0.0;
        self.slow_env = 0.0;
    }

    #[inline(always)]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let x = l.abs().max(r.abs());
        self.fast_env = if x > self.fast_env {
            x + (self.fast_env - x) * self.fast_atk
        } else {
            x + (self.fast_env - x) * self.fast_rel
        };
        self.slow_env = if x > self.slow_env {
            x + (self.slow_env - x) * self.slow_atk
        } else {
            x + (self.slow_env - x) * self.slow_rel
        };

        let diff = self.fast_env - self.slow_env;
        let transient_boost = if diff > 0.0 {
            diff * self.attack_amt * 3.5
        } else {
            -diff * self.sustain_amt * 2.2
        };
        let gain = (1.0 + transient_boost).clamp(0.1, 4.0) * self.output_gain;
        (sanitize(l * gain), sanitize(r * gain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_shaper_boosts_sharp_attack_and_stays_finite() {
        let sr = 48000.0;
        let mut dry = TransientShaper::new(&TransientShaperParams::default(), sr);
        let mut punch = TransientShaper::new(
            &TransientShaperParams {
                attack: 0.85,
                sustain: 0.0,
                output_gain: 1.0,
            },
            sr,
        );
        let mut peak_dry = 0.0_f32;
        let mut peak_punch = 0.0_f32;
        for i in 0..400 {
            let sig = if i < 200 { 0.4 } else { 0.0 };
            let (dl, _) = dry.process_sample(sig, sig);
            let (pl, _) = punch.process_sample(sig, sig);
            assert!(pl.is_finite());
            peak_dry = peak_dry.max(dl.abs());
            peak_punch = peak_punch.max(pl.abs());
        }
        assert!(
            peak_punch > peak_dry * 1.25,
            "Expected punch boost: dry={peak_dry}, punch={peak_punch}"
        );
    }
}
