use crate::dsp::sanitize;
use crate::model::BitcrusherParams;

/// Real-time safe Lo-Fi bitcrusher & sample-rate reducer (MPC/SP-1200 flavor). Zero allocations.
#[derive(Clone, Copy, Debug)]
pub struct Bitcrusher {
    bits: f32,
    downsample: u32,
    mix: f32,
    counter: u32,
    hold_l: f32,
    hold_r: f32,
}

impl Bitcrusher {
    pub fn new(params: &BitcrusherParams) -> Self {
        Self {
            bits: params.bits.clamp(2.0, 16.0),
            downsample: params.downsample.clamp(1, 32),
            mix: params.mix.clamp(0.0, 1.0),
            counter: 0,
            hold_l: 0.0,
            hold_r: 0.0,
        }
    }

    pub fn update_params(&mut self, params: &BitcrusherParams) {
        self.bits = params.bits.clamp(2.0, 16.0);
        self.downsample = params.downsample.clamp(1, 32);
        self.mix = params.mix.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn set_bits(&mut self, bits: f32) {
        self.bits = bits.clamp(2.0, 16.0);
    }

    #[inline]
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let steps = 2.0_f32.powf(self.bits - 1.0).max(1.0);
        let ds = self.downsample.max(1);
        let wet_mix = self.mix;
        let dry_mix = 1.0 - wet_mix;
        for i in 0..len {
            let dl = sanitize(left[i]);
            let dr = sanitize(right[i]);
            if self.counter == 0 {
                self.hold_l = (dl * steps).round() / steps;
                self.hold_r = (dr * steps).round() / steps;
            }
            self.counter += 1;
            if self.counter >= ds {
                self.counter = 0;
            }
            left[i] = sanitize(dl * dry_mix + self.hold_l * wet_mix);
            right[i] = sanitize(dr * dry_mix + self.hold_r * wet_mix);
        }
    }
}
