use crate::dsp::sanitize;
use crate::model::WidenerParams;

/// Real-time safe Mid/Side Stereo Shaper / Widener. Zero heap allocations.
#[derive(Clone, Copy, Debug)]
pub struct StereoWidener {
    width: f32,
}

impl StereoWidener {
    pub fn new(params: &WidenerParams) -> Self {
        Self {
            width: params.width.clamp(0.0, 2.5),
        }
    }

    pub fn update_params(&mut self, params: &WidenerParams) {
        self.width = params.width.clamp(0.0, 2.5);
    }

    #[inline]
    pub fn set_width(&mut self, width: f32) {
        self.width = width.clamp(0.0, 2.5);
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let w = self.width;
        for i in 0..len {
            let l = sanitize(left[i]);
            let r = sanitize(right[i]);
            let mid = (l + r) * 0.5;
            let side = (l - r) * 0.5 * w;
            left[i] = sanitize(mid + side);
            right[i] = sanitize(mid - side);
        }
    }
}
