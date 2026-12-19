//! The Spectrum Analyser's measurement: the level of each frequency bin of what passes through,
//! from a Hann-windowed transform of the last [`SIZE`] samples taken every half window (Welch's
//! overlapped segments). It runs on the audio thread, one transform per [`SIZE`]` / 2` samples and
//! no allocation; the editor reads the levels through [`crate::Renderer::spectrum`].

use std::f32::consts::TAU;

use jam_dsp::Fft;

/// Samples per transform: bins of about 21 Hz at 44.1 kHz.
pub(crate) const SIZE: usize = 2048;
/// The most of a level that is left one transform later, at full smoothing.
const HOLD: f32 = 0.97;

pub(crate) struct Analyser {
    fft: Fft,
    window: Vec<f32>,
    /// The last [`SIZE`] samples; the oldest is at `at`.
    recent: Vec<f32>,
    at: usize,
    re: Vec<f32>,
    im: Vec<f32>,
    /// Per bin from 0 Hz to half the sample rate, as an amplitude: a full-scale sine reads 1.
    levels: Vec<f32>,
}

impl Analyser {
    pub fn new() -> Self {
        Analyser {
            fft: Fft::new(SIZE),
            window: (0..SIZE).map(|i| 0.5 - 0.5 * (TAU * i as f32 / SIZE as f32).cos()).collect(),
            recent: vec![0.0; SIZE],
            at: 0,
            re: vec![0.0; SIZE],
            im: vec![0.0; SIZE],
            levels: vec![0.0; SIZE / 2],
        }
    }

    pub fn levels(&self) -> &[f32] {
        &self.levels
    }

    /// Lets levels that have fallen away be nothing ([`jam_dsp::settle`]).
    pub fn settle(&mut self, floor: f32) -> bool {
        jam_dsp::settle(&mut self.levels, floor)
    }

    /// Takes in the next sample. A level rises at once and falls back by `smoothing` (0..1).
    pub fn push(&mut self, x: f32, smoothing: f32) {
        if let Some(s) = self.recent.get_mut(self.at) {
            *s = if x.is_finite() { x } else { 0.0 };
        }
        self.at = (self.at + 1) % SIZE;
        if !self.at.is_multiple_of(SIZE / 2) {
            return;
        }
        let oldest_first = self.recent.iter().cycle().skip(self.at);
        for ((re, x), w) in self.re.iter_mut().zip(oldest_first).zip(&self.window) {
            *re = x * w;
        }
        self.im.fill(0.0);
        self.fft.forward(&mut self.re, &mut self.im);
        let keep = smoothing.clamp(0.0, 1.0) * HOLD;
        for ((level, re), im) in self.levels.iter_mut().zip(&self.re).zip(&self.im) {
            // A Hann window passes a quarter of a sine's amplitude times the size into its bin.
            let now = re.hypot(*im) * 4.0 / SIZE as f32;
            *level = if now.is_finite() { now.max(*level * keep) } else { 0.0 };
        }
    }
}
