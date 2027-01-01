use crate::dsp::{sanitize, OnePoleSmoother};
use crate::model::ReverbParams;

#[derive(Clone, Debug)]
struct CombFilter {
    buffer: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(len: usize) -> Self {
        Self {
            buffer: vec![0.0; len.max(8)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline(always)]
    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let output = sanitize(self.buffer[self.idx]);
        self.filter_store = sanitize(output * damp2 + self.filter_store * damp1);
        self.buffer[self.idx] = sanitize(input + self.filter_store * feedback);
        self.idx += 1;
        if self.idx >= self.buffer.len() {
            self.idx = 0;
        }
        output
    }
}

#[derive(Clone, Debug)]
struct AllpassFilter {
    buffer: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(len: usize) -> Self {
        Self {
            buffer: vec![0.0; len.max(4)],
            idx: 0,
        }
    }

    #[inline(always)]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = sanitize(self.buffer[self.idx]);
        let output = sanitize(-input + buf_out);
        self.buffer[self.idx] = sanitize(input + buf_out * 0.5);
        self.idx += 1;
        if self.idx >= self.buffer.len() {
            self.idx = 0;
        }
        output
    }
}

/// Real-time safe Freeverb/Schroeder-style Algorithmic Reverb:
/// 4 parallel LP-damped comb filters + 2 series allpass filters per stereo channel.
/// Buffers are allocated once at construction, scaled cleanly to host sample rate.
#[derive(Clone, Debug)]
pub struct SchroederReverb {
    combs_l: [CombFilter; 4],
    combs_r: [CombFilter; 4],
    allpass_l: [AllpassFilter; 2],
    allpass_r: [AllpassFilter; 2],
    room_size: f32,
    damping: f32,
    mix_smoother: OnePoleSmoother,
}

impl SchroederReverb {
    // Base tunings at 44100 Hz (subset of Freeverb prime-ish lengths with stereo spread)
    const COMB_BASE: [usize; 4] = [1116, 1277, 1422, 1557];
    const ALLPASS_BASE: [usize; 2] = [556, 341];
    const STEREO_SPREAD: usize = 23;

    pub fn new(params: ReverbParams, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let scale = sr / 44100.0;
        let scaled = |n: usize| ((n as f32 * scale).round() as usize).max(8);

        Self {
            combs_l: std::array::from_fn(|i| CombFilter::new(scaled(Self::COMB_BASE[i]))),
            combs_r: std::array::from_fn(|i| {
                CombFilter::new(scaled(Self::COMB_BASE[i] + Self::STEREO_SPREAD))
            }),
            allpass_l: std::array::from_fn(|i| AllpassFilter::new(scaled(Self::ALLPASS_BASE[i]))),
            allpass_r: std::array::from_fn(|i| {
                AllpassFilter::new(scaled(Self::ALLPASS_BASE[i] + Self::STEREO_SPREAD))
            }),
            room_size: params.room_size.clamp(0.05, 0.96),
            damping: params.damping.clamp(0.0, 0.95),
            mix_smoother: OnePoleSmoother::new(params.mix.clamp(0.0, 1.0), 0.01, sr),
        }
    }

    pub fn update(&mut self, params: ReverbParams) {
        self.room_size = params.room_size.clamp(0.05, 0.96);
        self.damping = params.damping.clamp(0.0, 0.95);
        self.mix_smoother.set_target(params.mix.clamp(0.0, 1.0));
    }

    #[inline(always)]
    pub fn set_mix(&mut self, mix: f32) {
        self.mix_smoother.set_target(mix.clamp(0.0, 1.0));
    }

    #[inline(always)]
    pub fn set_room_size(&mut self, room: f32) {
        self.room_size = room.clamp(0.05, 0.96);
    }

    #[inline(always)]
    pub fn set_damping(&mut self, damp: f32) {
        self.damping = damp.clamp(0.0, 0.95);
    }

    #[inline]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        let feedback = (0.55 + self.room_size * 0.41).clamp(0.5, 0.96);
        let damp1 = self.damping * 0.7;
        let damp2 = 1.0 - damp1;

        for i in 0..n {
            let in_l = sanitize(left[i]);
            let in_r = sanitize(right[i]);
            let mono_in = (in_l + in_r) * 0.015 * 4.0;

            let mut out_l = 0.0_f32;
            let mut out_r = 0.0_f32;
            for c in 0..4 {
                out_l += self.combs_l[c].process(mono_in, feedback, damp1, damp2);
                out_r += self.combs_r[c].process(mono_in, feedback, damp1, damp2);
            }
            for a in 0..2 {
                out_l = self.allpass_l[a].process(out_l);
                out_r = self.allpass_r[a].process(out_r);
            }

            let wet_l = sanitize(out_l * 2.2);
            let wet_r = sanitize(out_r * 2.2);
            let mix = self.mix_smoother.next();
            left[i] = sanitize(in_l * (1.0 - mix) + wet_l * mix);
            right[i] = sanitize(in_r * (1.0 - mix) + wet_r * mix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverb_produces_stereo_tail_and_stays_bounded() {
        let mut rev = SchroederReverb::new(
            ReverbParams {
                room_size: 0.75,
                damping: 0.35,
                mix: 0.6,
            },
            48000.0,
        );
        let n = 100_000;
        let mut l = vec![0.0_f32; n];
        let mut r = vec![0.0_f32; n];
        l[0] = 1.0;
        r[0] = 1.0;
        rev.process_block(&mut l, &mut r);

        let tail_energy: f32 = l[3000..15000].iter().map(|x| x.abs()).sum();
        assert!(tail_energy > 1.0, "Expected reverb tail energy, got {tail_energy}");
        let mut stereo_diff = 0.0_f32;
        for i in 2000..10000 {
            stereo_diff += (l[i] - r[i]).abs();
        }
        assert!(stereo_diff > 0.1, "Expected stereo spread in reverb");
        assert!(l.iter().all(|x| x.is_finite() && x.abs() < 4.0));
        assert!(r.iter().all(|x| x.is_finite() && x.abs() < 4.0));
    }
}
