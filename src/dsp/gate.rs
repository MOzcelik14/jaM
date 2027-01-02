use crate::dsp::{db_to_linear, sanitize};
use crate::model::NoiseGateParams;

/// Hard real-time safe stereo Noise Gate with attack, hold, and release.
#[derive(Clone, Debug)]
pub struct NoiseGate {
    sample_rate: f32,
    threshold_lin: f32,
    attack_coeff: f32,
    release_coeff: f32,
    hold_samples: u32,
    hold_counter: u32,
    env: f32,
    gain: f32,
}

impl NoiseGate {
    pub fn new(params: &NoiseGateParams, sample_rate: f32) -> Self {
        let mut g = Self {
            sample_rate: sample_rate.max(8000.0),
            threshold_lin: 0.01,
            attack_coeff: 0.9,
            release_coeff: 0.999,
            hold_samples: 0,
            hold_counter: 0,
            env: 0.0,
            gain: 1.0,
        };
        g.update_params(params, sample_rate);
        g
    }

    pub fn update_params(&mut self, params: &NoiseGateParams, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.threshold_lin = db_to_linear(params.threshold_db.clamp(-60.0, 0.0));
        let atk_s = (params.attack_ms.clamp(0.5, 50.0)) * 0.001;
        let rel_s = (params.release_ms.clamp(10.0, 800.0)) * 0.001;
        self.attack_coeff = (-1.0 / (atk_s * self.sample_rate)).exp();
        self.release_coeff = (-1.0 / (rel_s * self.sample_rate)).exp();
        self.hold_samples = ((params.hold_ms.clamp(0.0, 300.0) * 0.001) * self.sample_rate) as u32;
    }

    #[allow(dead_code)]
    pub fn reset(&mut self) {
        self.env = 0.0;
        self.gain = 0.0;
        self.hold_counter = 0;
    }

    #[inline(always)]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        self.env = if peak > self.env {
            peak + (self.env - peak) * self.attack_coeff
        } else {
            peak + (self.env - peak) * self.release_coeff
        };
        let target_gain = if self.env >= self.threshold_lin {
            self.hold_counter = self.hold_samples;
            1.0
        } else if self.hold_counter > 0 {
            self.hold_counter -= 1;
            1.0
        } else {
            0.0
        };
        let coeff = if target_gain > self.gain {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.gain = target_gain + (self.gain - target_gain) * coeff;
        (sanitize(l * self.gain), sanitize(r * self.gain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_gate_attenuates_quiet_and_passes_loud_signals() {
        let params = NoiseGateParams {
            threshold_db: -20.0,
            attack_ms: 1.0,
            hold_ms: 0.0,
            release_ms: 15.0,
        };
        let mut gate = NoiseGate::new(&params, 48000.0);
        // Feed quiet noise below -20 dB (~0.1)
        let mut quiet_peak = 0.0_f32;
        for i in 0..8000 {
            let (l, _) = gate.process_sample(0.01, 0.01);
            if i > 6000 {
                quiet_peak = quiet_peak.max(l.abs());
            }
        }
        assert!(quiet_peak < 0.002, "Expected gate closed, got {quiet_peak}");

        // Feed loud signal above -20 dB
        let mut loud_peak = 0.0_f32;
        for _ in 0..4000 {
            let (l, _) = gate.process_sample(0.5, 0.5);
            loud_peak = loud_peak.max(l.abs());
        }
        assert!(loud_peak > 0.45, "Expected gate open, got {loud_peak}");
    }
}
