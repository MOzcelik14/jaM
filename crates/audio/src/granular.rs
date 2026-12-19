//! The Granular synth's voice: a cloud of short grains of its sample, each a windowed stretch
//! read at the note's pitch from around one place in the file (Roads, "Microsound", 2001, is the
//! textbook). Where, how fast, which way and how far to a side each grain plays is drawn from a
//! generator seeded by the note, so the same note is the same cloud in every render. A voice
//! holds a fixed number of grains and nothing on the heap but the box it is kept in.

use std::sync::Arc;

use jam_dsp::{AudioBuffer, Noise, pan_gains};
use jam_project::{Plugin, granular as gr};

use crate::key_ratio;

/// The most grains of one note that sound together; one that would be the next is left out.
pub(crate) const MAX_GRAINS: usize = 16;

/// A sounding grain; `pace` is 0 for a free place.
#[derive(Clone, Copy, Default)]
struct Grain {
    /// Where it reads the sample, and source frames per output frame (negative backwards).
    pos: f64,
    step: f64,
    /// How far through it is (0..1), and how much of it a frame is.
    age: f32,
    pace: f32,
    left: f32,
    right: f32,
}

pub(crate) struct Grains {
    /// `None` once the note has ended: a kept voice does not keep the sample alive.
    sample: Option<Arc<AudioBuffer>>,
    grains: [Grain; MAX_GRAINS],
    random: Noise,
    /// Frames until the next grain starts, and between two.
    wait: f32,
    every: f32,
    /// In source frames: the sample's length, where grains are taken from and how far around it.
    frames: f64,
    centre: f64,
    scatter: f64,
    /// Source frames per output frame at the note's pitch.
    step: f64,
    /// A grain's length in output frames.
    size: f32,
    pitch_jitter: f32,
    spread: f32,
    window: usize,
    reverse: f32,
    gain: f32,
}

/// The windows a grain is shaped by, at `t` of its length: a raised cosine, a triangle, a flat
/// top with short slopes, and a struck one that starts at once and dies away.
fn window(shape: usize, t: f32) -> f32 {
    match shape {
        1 => 1.0 - (2.0 * t - 1.0).abs(),
        2 => (t / 0.15).min((1.0 - t) / 0.15).clamp(0.0, 1.0),
        3 => (t / 0.02).min(1.0) * (1.0 - t) * (1.0 - t),
        _ => {
            // sin(pi t) by Bhaskara's approximation, within a fifth of a percent: no sine a grain a frame.
            let s = 16.0 * t * (1.0 - t) / (5.0 - 4.0 * t * (1.0 - t));
            s * s
        }
    }
}

impl Grains {
    /// The cloud of a note at `ratio` times the sample's own pitch.
    pub fn new(p: &Plugin, sample: Arc<AudioBuffer>, ratio: f32, sr: f32, seed: u32) -> Self {
        let frames = sample.frames() as f64;
        let (size, every) = (p.get(gr::SIZE) / 1000.0 * sr, sr / p.get(gr::DENSITY).max(0.1));
        Grains {
            grains: [Grain::default(); MAX_GRAINS],
            random: Noise(seed | 1),
            wait: 0.0,
            every,
            frames,
            centre: f64::from(p.get(gr::POSITION)) * frames,
            scatter: f64::from(p.get(gr::POSITION_JITTER)) * frames * 0.5,
            step: f64::from(sample.sample_rate) / f64::from(sr) * f64::from(ratio * key_ratio(p.get(gr::PITCH))),
            size: size.max(2.0),
            pitch_jitter: p.get(gr::PITCH_JITTER),
            spread: p.get(gr::SPREAD),
            window: p.get(gr::WINDOW) as usize,
            reverse: p.get(gr::REVERSE),
            // Grains that overlap add up: the more of them (as far as a voice holds), the less each counts.
            gain: 1.0 / ((size / every).min(MAX_GRAINS as f32) * 0.5).max(1.0),
            sample: Some(sample),
        }
    }

    /// Draws the cloud from `seed` instead: before the first frame, for a note that has one of its own.
    pub fn seed(&mut self, seed: u32) {
        self.random = Noise(seed.wrapping_mul(0x9E37_79B9) | 1);
    }

    /// Lets go of the sample.
    pub fn end(&mut self) {
        self.sample = None;
    }

    fn start(&mut self) {
        let frames = self.frames;
        // Drawn in this order whether or not there is a place, so that a full cloud does not shift the rest.
        let [at, tune, way, side] = std::array::from_fn(|_| self.random.next());
        let Some(grain) = self.grains.iter_mut().find(|g| g.pace == 0.0) else { return };
        let step = self.step * f64::from(key_ratio(tune * self.pitch_jitter));
        let from = (self.centre + self.scatter * f64::from(at)).clamp(0.0, (frames - 1.0).max(0.0));
        let backwards = way * 0.5 + 0.5 < self.reverse;
        let (left, right) = pan_gains(side * self.spread);
        // A grain played backwards ends where one played forwards would start.
        let (pos, step) = if backwards { ((from + f64::from(self.size) * step).min(frames - 1.0), -step) } else { (from, step) };
        *grain = Grain { pos, step, age: 0.0, pace: 1.0 / self.size, left, right };
    }

    /// The next frame; `bend` is the pitch ratio of a glide.
    pub fn next(&mut self, bend: f32) -> (f32, f32) {
        self.wait -= 1.0;
        if self.wait <= 0.0 {
            // Not quite evenly spaced: a steady rate of grains would be heard as a pitch of its own.
            self.wait += self.every * (1.0 + 0.25 * self.random.next());
            self.start();
        }
        let (Some(sample), frames) = (&self.sample, self.frames) else { return (0.0, 0.0) };
        let (mut l, mut r) = (0.0, 0.0);
        for grain in self.grains.iter_mut().filter(|g| g.pace > 0.0) {
            if grain.pos >= 0.0 && grain.pos < frames {
                let (level, (a, b)) = (window(self.window, grain.age), sample.frame_at(grain.pos));
                l += a * level * grain.left;
                r += b * level * grain.right;
            }
            grain.pos += grain.step * f64::from(bend);
            grain.age += grain.pace;
            if grain.age >= 1.0 || !grain.pos.is_finite() {
                grain.pace = 0.0;
            }
        }
        ((l * self.gain).clamp(-1.0, 1.0), (r * self.gain).clamp(-1.0, 1.0))
    }
}
