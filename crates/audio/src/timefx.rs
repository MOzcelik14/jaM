//! The two effects that work on the song's time. The Volume Shaper turns the level along a curve
//! that repeats with the bars of the song: it reads the playhead, not a clock of its own, so a
//! bar sounds the same on every pass and in every render. The Stutter keeps the last few seconds
//! of what passed through and, while it is held, plays a slice of that again and again, backwards,
//! or slowing to a halt like a tape; it fades in and out of everything it does, so nothing clicks.

use std::f32::consts::TAU;

use jam_project::{Plugin, shaper as sh, stutter as st};

use crate::more::Ctx;

/// The sixteen steps of the two trance gates, the first in the lowest bit.
const TRANCE: [u16; 2] = [0b1011_0110_1101_1011, 0b1110_1011_1010_1110];

/// The Volume Shaper's curves: the gain (0..1) at `t`, the share of a pass that has gone by. A
/// duck starts shut and opens, softly or late and fast; a gate is open for the first half of each
/// of its eight or sixteen steps, a trance gate for the steps of its pattern.
pub(crate) fn curve(shape: usize, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let steps = |n: f32| ((t * n) as usize, (t * n).fract());
    match shape {
        0 => {
            let s = (t / 0.6).min(1.0);
            s * s * (3.0 - 2.0 * s)
        }
        1 => ((t - 0.05) / 0.3).clamp(0.0, 1.0).powi(3),
        2 => f32::from(steps(8.0).1 < 0.5),
        3 => f32::from(steps(16.0).1 < 0.5),
        4 | 5 => f32::from(TRANCE.get(shape - 4).is_some_and(|steps_open| steps_open >> steps(16.0).0.min(15) & 1 == 1)),
        6 => t,
        7 => 1.0 - t,
        _ => 0.5 + 0.5 * (t * TAU).cos(),
    }
}

/// The Volume Shaper's memory: the gain, on its way to where the curve has it.
pub(crate) struct Shaper(f32);

impl Default for Shaper {
    fn default() -> Self {
        Shaper(1.0)
    }
}

impl Shaper {
    pub fn process(&mut self, p: &Plugin, l: &mut [f32], r: &mut [f32], ctx: &Ctx) {
        let (shape, depth, wet) = (p.get(sh::SHAPE) as usize, p.get(sh::DEPTH), p.get(sh::MIX));
        let bars = sh::BARS.get(p.get(sh::LENGTH) as usize).copied().unwrap_or(1.0);
        let (period, phase) = ((ctx.song.bar * f64::from(bars)).max(1.0), f64::from(p.get(sh::PHASE) / 360.0));
        let smooth = p.get(sh::SMOOTH) / 1000.0 * ctx.sr;
        let step = if smooth < 1.0 { 1.0 } else { 1.0 - (-1.0 / smooth).exp() };
        let song = ctx.song;
        ctx.run(l, r, |i, a, b| {
            // A song that stands still has no place in the curve: what is played by hand passes as it is.
            let target = if song.tps > 0.0 {
                let t = ((song.pos + i as f64 * song.tps) / period + phase).rem_euclid(1.0) as f32;
                1.0 - depth * (1.0 - curve(shape, t))
            } else {
                1.0
            };
            self.0 += (target - self.0) * step;
            if !self.0.is_finite() {
                self.0 = 1.0;
            }
            let gain = 1.0 + (self.0 - 1.0) * wet;
            (a * gain, b * gain)
        });
    }
}

/// The longest slice the Stutter holds, in seconds: a bar at 60 BPM. A longer one is cut to this.
pub(crate) const MAX_SLICE_SECS: f32 = 4.0;
/// The fade at each end of a slice and into and out of the effect, in seconds.
const FADE_SECS: f32 = 0.003;
const REPEAT: usize = 0;
const TAPE: usize = 1;

/// The Stutter's memory: what passed through, and where in it the held slice is.
pub(crate) struct Stutter {
    /// The last seconds of each side, written round and round; `write` is where the next frame goes.
    tape: [Vec<f32>; 2],
    write: usize,
    held: bool,
    /// As the hold began: what it does, the slice's length in frames and where the slice ends.
    mode: usize,
    len: usize,
    end: usize,
    /// Frames since the hold began, and how far the slowing tape has run from there.
    age: usize,
    run: f64,
    /// How much of the effect is heard: it fades in as the hold begins and out as it ends.
    wet: f32,
}

impl Stutter {
    pub fn new(sr: f32) -> Self {
        // Room for the longest slice, and for the stretch a stopping tape falls behind by.
        let frames = ((MAX_SLICE_SECS + st::MAX_STOP) * sr) as usize + 8;
        Stutter { tape: [vec![0.0; frames], vec![0.0; frames]], write: 0, held: false, mode: REPEAT, len: 1, end: 0, age: 0, run: 0.0, wet: 0.0 }
    }

    /// The frame of each side `back` frames before `at` (a fractional `back` reads between two).
    fn read(&self, at: usize, back: f64) -> (f32, f32) {
        let n = self.tape[0].len();
        let pos = (at as f64 - back).rem_euclid(n as f64);
        let (i, f) = (pos as usize % n, pos.fract() as f32);
        let side = |tape: &Vec<f32>| {
            let (a, b) = (tape.get(i).copied().unwrap_or(0.0), tape.get((i + 1) % n).copied().unwrap_or(0.0));
            a + (b - a) * f
        };
        (side(&self.tape[0]), side(&self.tape[1]))
    }

    pub fn process(&mut self, p: &Plugin, l: &mut [f32], r: &mut [f32], ctx: &Ctx) {
        let n = self.tape[0].len();
        let (hold, wet, gate, repeats) = (p.get(st::HOLD) >= 0.5, p.get(st::MIX), p.get(st::GATE), p.get(st::REPEATS).round() as usize);
        let fade = (FADE_SECS * ctx.sr).max(1.0);
        let stop = (p.get(st::STOP_TIME) * ctx.sr).max(1.0);
        if hold && !self.held {
            let slice = ctx.bar_secs() * st::BARS.get(p.get(st::LENGTH) as usize).copied().unwrap_or(0.125);
            (self.mode, self.end, self.age, self.run) = (p.get(st::MODE) as usize, self.write, 0, 0.0);
            self.len = ((slice.min(MAX_SLICE_SECS) * ctx.sr) as usize).clamp(4, n - 1);
        }
        self.held = hold;
        ctx.run(l, r, |_, a, b| {
            // The slice has been played as often as was asked: the sound comes back while still held.
            let over = self.mode != TAPE && repeats > 0 && self.age >= repeats * self.len;
            let target = if self.held && !over { 1.0 } else { 0.0 };
            // All the way there on the last step, so that fully in is the effect alone and fully out the sound as it came.
            self.wet = if (target - self.wet).abs() <= 1.0 / fade { target } else { self.wet + (target - self.wet).signum() / fade };
            // The tape runs on under a slice that is still heard only where it is the tape that stops.
            // shortcut: what passes while a slice is held is not kept, so a hold right after another
            // may take a slice with a splice in it; keep a second tape for the held slice if that is heard.
            if self.wet <= 0.0 || self.mode == TAPE {
                for (tape, x) in self.tape.iter_mut().zip([a, b]) {
                    if let Some(s) = tape.get_mut(self.write) {
                        *s = if x.is_finite() { x } else { 0.0 };
                    }
                }
                self.write = (self.write + 1) % n;
            }
            if self.wet <= 0.0 {
                return (a, b);
            }
            let at = self.age % self.len;
            // Each pass of a slice fades in and, where its gate shuts, out.
            let open = (gate * self.len as f32).max(2.0);
            let edge = fade.min(open / 2.0);
            let shape = (at as f32 / edge).min((open - at as f32) / edge).clamp(0.0, 1.0);
            let (x, y) = match self.mode {
                REPEAT => {
                    let (x, y) = self.read(self.end, (self.len - at) as f64);
                    (x * shape, y * shape)
                }
                TAPE => {
                    // The speed falls in a straight line to nothing, and the level with it.
                    let speed = (1.0 - self.age as f32 / stop).max(0.0);
                    let (x, y) = if speed > 0.0 { self.read(self.end, -self.run) } else { (0.0, 0.0) };
                    self.run += f64::from(speed);
                    (x * speed.sqrt(), y * speed.sqrt())
                }
                _ => {
                    let (x, y) = self.read(self.end, (at + 1) as f64);
                    (x * shape, y * shape)
                }
            };
            self.age = self.age.saturating_add(1);
            let mix = self.wet * wet;
            (a + (x - a) * mix, b + (y - b) * mix)
        });
    }
}
