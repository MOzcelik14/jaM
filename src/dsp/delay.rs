use crate::dsp::{sanitize, OnePoleSmoother};
use crate::model::{DelaySync, StereoDelayParams};

/// Real-time safe BPM-synced Stereo Delay with optional ping-pong crossfeed
/// and 1-pole damped feedback. Buffer allocated once at construction (2.0s max).
#[derive(Clone, Debug)]
pub struct StereoDelay {
    sample_rate: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_idx: usize,
    sync: DelaySync,
    feedback: f32,
    ping_pong: bool,
    mix_smoother: OnePoleSmoother,
    lp_state_l: f32,
    lp_state_r: f32,
}

impl StereoDelay {
    pub fn new(params: StereoDelayParams, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let cap = (sr * 2.1).ceil() as usize + 4;
        Self {
            sample_rate: sr,
            buf_l: vec![0.0; cap],
            buf_r: vec![0.0; cap],
            write_idx: 0,
            sync: params.sync,
            feedback: params.feedback.clamp(0.0, 0.93),
            ping_pong: params.ping_pong,
            mix_smoother: OnePoleSmoother::new(params.mix.clamp(0.0, 1.0), 0.01, sr),
            lp_state_l: 0.0,
            lp_state_r: 0.0,
        }
    }

    pub fn update(&mut self, params: StereoDelayParams) {
        self.sync = params.sync;
        self.feedback = params.feedback.clamp(0.0, 0.93);
        self.ping_pong = params.ping_pong;
        self.mix_smoother.set_target(params.mix.clamp(0.0, 1.0));
    }

    #[inline(always)]
    pub fn set_mix(&mut self, mix: f32) {
        self.mix_smoother.set_target(mix.clamp(0.0, 1.0));
    }

    #[inline(always)]
    pub fn set_feedback(&mut self, fb: f32) {
        self.feedback = fb.clamp(0.0, 0.93);
    }

    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32], bpm: f32) {
        let n = left.len().min(right.len());
        let cap = self.buf_l.len();
        if cap < 4 {
            return;
        }
        let safe_bpm = bpm.clamp(40.0, 240.0);
        let delay_sec = (60.0 / safe_bpm) * self.sync.beats();
        let delay_samples = ((delay_sec * self.sample_rate).round() as usize).clamp(1, cap - 2);
        let fb = self.feedback;
        let damp = 0.35;

        for i in 0..n {
            let read_idx = (self.write_idx + cap - delay_samples) % cap;
            let dl = sanitize(self.buf_l[read_idx]);
            let dr = sanitize(self.buf_r[read_idx]);

            // Subtle high-frequency damping in feedback loop
            self.lp_state_l = sanitize(self.lp_state_l + damp * (dl - self.lp_state_l));
            self.lp_state_r = sanitize(self.lp_state_r + damp * (dr - self.lp_state_r));

            let in_l = sanitize(left[i]);
            let in_r = sanitize(right[i]);

            if self.ping_pong {
                self.buf_l[self.write_idx] = sanitize(in_l + self.lp_state_r * fb);
                self.buf_r[self.write_idx] = sanitize(in_r * 0.25 + self.lp_state_l * fb);
            } else {
                self.buf_l[self.write_idx] = sanitize(in_l + self.lp_state_l * fb);
                self.buf_r[self.write_idx] = sanitize(in_r + self.lp_state_r * fb);
            }

            let mix = self.mix_smoother.next();
            left[i] = sanitize(in_l * (1.0 - mix) + dl * mix);
            right[i] = sanitize(in_r * (1.0 - mix) + dr * mix);

            self.write_idx += 1;
            if self.write_idx >= cap {
                self.write_idx = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_delay_echoes_at_bpm_synced_offset_and_decays() {
        let sr = 48000.0_f32;
        let bpm = 120.0_f32; // Quarter note = 0.5s = 24000 samples
        let mut delay = StereoDelay::new(
            StereoDelayParams {
                sync: DelaySync::Quarter,
                feedback: 0.5,
                mix: 0.5,
                ping_pong: false,
            },
            sr,
        );
        let total = 60000;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        l[0] = 1.0;
        r[0] = 1.0;
        delay.process_block(&mut l, &mut r, bpm);

        assert!((l[0] - 0.5).abs() < 1e-4);
        assert!(l[24000] > 0.4, "Expected first echo at sample 24000, got {}", l[24000]);
        assert!(
            l[48000] > 0.05 && l[48000] < l[24000],
            "Expected decaying second echo at 48000, got {}",
            l[48000]
        );
        assert!(l.iter().all(|x| x.is_finite()));
    }
}
