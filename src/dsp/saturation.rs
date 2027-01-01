use crate::dsp::sanitize;
use crate::model::SaturationParams;

/// Real-time safe analog tape / soft-clip saturation effect. Zero heap allocations.
#[derive(Clone, Copy, Debug)]
pub struct TapeSaturation {
    drive: f32,
    mix: f32,
    output: f32,
}

impl TapeSaturation {
    pub fn new(params: &SaturationParams) -> Self {
        Self {
            drive: params.drive.clamp(1.0, 10.0),
            mix: params.mix.clamp(0.0, 1.0),
            output: params.output.clamp(0.2, 1.5),
        }
    }

    pub fn update_params(&mut self, params: &SaturationParams) {
        self.drive = params.drive.clamp(1.0, 10.0);
        self.mix = params.mix.clamp(0.0, 1.0);
        self.output = params.output.clamp(0.2, 1.5);
    }

    #[inline]
    pub fn set_drive(&mut self, drive: f32) {
        self.drive = drive.clamp(1.0, 10.0);
    }

    #[inline]
    pub fn set_mix(&mut self, mix: f32) {
        self.mix = mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let drive = self.drive;
        let norm = 1.0 / drive.tanh().max(1e-4);
        let wet_mix = self.mix;
        let dry_mix = 1.0 - wet_mix;
        let out_g = self.output;
        for i in 0..len {
            let dl = sanitize(left[i]);
            let dr = sanitize(right[i]);
            let wl = (dl * drive).tanh() * norm;
            let wr = (dr * drive).tanh() * norm;
            left[i] = sanitize((dl * dry_mix + wl * wet_mix) * out_g);
            right[i] = sanitize((dr * dry_mix + wr * wet_mix) * out_g);
        }
    }
}
