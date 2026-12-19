//! The Wavetable synth's tables and its scanning oscillator.
//!
//! Every table is made here from formulas, the first time a note needs one: no table data is
//! stored or loaded. A table is [`FRAMES`] single-cycle waves; each frame is described by its
//! harmonic spectrum ([`partial`]: Fourier series of the classic shapes and of a pulse, a moving
//! resonance, a sweep along the harmonic series) and turned into samples by additive synthesis,
//! done with an inverse FFT (radix-2 Cooley–Tukey).
//!
//! Band-limiting is by mip-mapping, one level per octave: level `k` keeps only the first
//! `512 >> k` harmonics of every frame, and a note reads the first level whose top harmonic stays
//! under half the sample rate at its (detuned) pitch. A level holds at least eight samples per
//! period of its top harmonic (four in the lowest octave), so the images of the linear
//! interpolation between samples stay low. Reference: Fourier series of the standard waveforms
//! and table-lookup oscillators as in Dodge & Jerse, "Computer Music", ch. 4, and J. O. Smith,
//! "Physical Audio Signal Processing" (interpolated table lookup).

use std::f32::consts::PI;
use std::sync::OnceLock;

use jam_dsp::{fract, fract_from, pan_gains};
use jam_project::{Plugin, wavetable as wt};

/// Waves per table.
pub(crate) const FRAMES: usize = 32;
pub(crate) const TABLES: usize = 4;
/// Harmonics in the lowest octave's level; each level above halves them, down to a sine.
const TOP: usize = 512;
const LEVELS: usize = 10;
const MAX_LEN: usize = 2048;
const MAX_UNISON: usize = 7;
/// Detune of the outermost unison voices at full detune, as a fraction of the frequency.
const DETUNE: f32 = 0.02;

/// One band-limited copy of a table: [`FRAMES`] waves of `len` samples (a power of two).
pub(crate) struct Level {
    len: usize,
    data: Vec<f32>,
}

/// Cosine and sine amplitude of harmonic `h` in the frame at `at` (0..1) of `table`.
fn partial(table: usize, at: f32, h: usize) -> (f32, f32) {
    let n = h as f32;
    let odd = h % 2 == 1;
    let alternate = |k: usize| if k.is_multiple_of(2) { 1.0 } else { -1.0 };
    match table {
        // Sine, triangle, saw, square: a blend of two neighbouring series.
        0 => {
            let shape = |s: usize| match s {
                0 if h == 1 => 1.0,
                1 if odd => 8.0 / (PI * PI) * alternate((h - 1) / 2) / (n * n),
                2 => 2.0 / PI * alternate(h + 1) / n,
                3 if odd => 4.0 / (PI * n),
                _ => 0.0,
            };
            let t = at * 3.0;
            let i = (t as usize).min(2);
            (0.0, shape(i) + (shape(i + 1) - shape(i)) * (t - i as f32))
        }
        // A pulse narrowing from a square to a twentieth of the period.
        1 => (4.0 / (PI * n) * (PI * n * (0.5 - 0.45 * at)).sin(), 0.0),
        // A saw-like spectrum with one resonance climbing through it.
        2 => {
            let centre = 1.0 + 23.0 * at;
            let x = (n - centre) / (1.5 + centre * 0.15);
            (0.0, (0.25 + 1.5 * (-x * x).exp()) / n)
        }
        // The harmonic series one partial at a time, over a quiet fundamental.
        _ => (0.0, (1.0 - (n - (1.0 + 15.0 * at)).abs()).max(0.0) + if h == 1 { 0.25 } else { 0.0 }),
    }
}

/// In-place inverse FFT without the 1/n scale; the length must be a power of two.
fn inverse_fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if !n.is_power_of_two() || im.len() != n {
        return;
    }
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut span = 2;
    while span <= n {
        let (ws, wc) = (std::f64::consts::TAU / span as f64).sin_cos();
        for start in (0..n).step_by(span) {
            let (mut cr, mut ci) = (1.0f64, 0.0f64);
            for k in 0..span / 2 {
                let (a, b) = (start + k, start + k + span / 2);
                let (xr, xi) = (re[b] * cr as f32 - im[b] * ci as f32, re[b] * ci as f32 + im[b] * cr as f32);
                (re[b], im[b]) = (re[a] - xr, im[a] - xi);
                re[a] += xr;
                im[a] += xi;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        span <<= 1;
    }
}

fn build(table: usize) -> Vec<Level> {
    let mut levels: Vec<Level> = (0..LEVELS)
        .map(|k| {
            let len = (8 * (TOP >> k)).clamp(64, MAX_LEN);
            Level { len, data: Vec::with_capacity(len * FRAMES) }
        })
        .collect();
    let (mut re, mut im) = (vec![0.0f32; MAX_LEN], vec![0.0f32; MAX_LEN]);
    let mut spectrum = [(0.0f32, 0.0f32); TOP + 1];
    for frame in 0..FRAMES {
        for (h, s) in spectrum.iter_mut().enumerate().skip(1) {
            *s = partial(table, frame as f32 / (FRAMES - 1) as f32, h);
        }
        // Every level of a frame is scaled alike, by the peak of its fullest version.
        let mut scale = 1.0;
        for (k, level) in levels.iter_mut().enumerate() {
            let len = level.len;
            let (re, im) = (&mut re[..len], &mut im[..len]);
            re.fill(0.0);
            im.fill(0.0);
            for (h, (cos, sin)) in spectrum.iter().enumerate().skip(1).take(TOP >> k) {
                (re[h], im[h]) = (cos / 2.0, -sin / 2.0);
                (re[len - h], im[len - h]) = (cos / 2.0, sin / 2.0);
            }
            inverse_fft(re, im);
            if k == 0 {
                scale = 1.0 / re.iter().fold(1e-6f32, |m, x| m.max(x.abs()));
            }
            level.data.extend(re.iter().map(|x| x * scale));
        }
    }
    levels
}

/// The level of `table` whose harmonics all fit under Nyquist at `inc` (frequency / sample rate).
pub(crate) fn level(table: usize, inc: f32) -> Option<&'static Level> {
    static BANK: OnceLock<Vec<Vec<Level>>> = OnceLock::new();
    let k = (0..LEVELS).find(|k| (TOP >> k) as f32 * inc <= 0.5).unwrap_or(LEVELS - 1);
    BANK.get_or_init(|| (0..TABLES).map(build).collect()).get(table)?.get(k)
}

/// Up to seven detuned, panned readers of one table level, with an LFO on the table position.
pub(crate) struct Scanner {
    level: &'static Level,
    /// The table, the fastest reader's increment and the pitch bend the level was picked for.
    table: usize,
    top: f32,
    bend: f32,
    /// Phase, increment, left gain, right gain.
    voices: [(f32, f32, f32, f32); MAX_UNISON],
    count: usize,
    position: f32,
    lfo: f32,
    lfo_inc: f32,
    lfo_depth: f32,
}

impl Scanner {
    /// `inc` is the note's frequency / sample rate.
    pub fn new(p: &Plugin, inc: f32, sample_rate: f32) -> Option<Self> {
        let inc = inc.clamp(0.0, 0.5);
        let count = (p.get(wt::UNISON) as usize + 1).min(MAX_UNISON);
        let (detune, spread) = (p.get(wt::DETUNE) * DETUNE, p.get(wt::SPREAD));
        let (table, top) = (p.get(wt::TABLE) as usize, inc * (1.0 + detune));
        let level = level(table, top)?;
        let amp = 0.35 / (count as f32).sqrt();
        let voices = std::array::from_fn(|i| {
            // -1..1 across the voices: the flattest is the leftmost.
            let offset = if count > 1 { i as f32 / (count - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
            let (l, r) = pan_gains(offset * spread);
            ((i as f32 * 0.137).fract(), inc * (1.0 + offset * detune), l * amp, r * amp)
        });
        // The LFO is a triangle starting at its centre, going up.
        let mut scanner = Scanner { level, table, top, bend: 1.0, voices, count, position: 0.0, lfo: 0.25, lfo_inc: 0.0, lfo_depth: 0.0 };
        scanner.follow(p, sample_rate);
        Some(scanner)
    }

    /// Takes from `p` what can move while a note is held: where the table is read and its LFO.
    pub fn follow(&mut self, p: &Plugin, sample_rate: f32) {
        (self.position, self.lfo_inc, self.lfo_depth) = (p.get(wt::POSITION), p.get(wt::LFO_RATE) / sample_rate, p.get(wt::LFO_DEPTH));
    }

    /// `bend` is the pitch ratio of a glide (1 = the note's own pitch).
    pub fn next(&mut self, bend: f32) -> (f32, f32) {
        // A bent note moves to the level whose harmonics fit under Nyquist at its new pitch.
        if bend != self.bend {
            self.bend = bend;
            self.level = level(self.table, self.top * bend).unwrap_or(self.level);
        }
        self.lfo = fract(self.lfo + self.lfo_inc);
        let sweep = 1.0 - 4.0 * (self.lfo - 0.5).abs();
        let scan = (self.position + self.lfo_depth * sweep * 0.5).clamp(0.0, 1.0) * (FRAMES - 1) as f32;
        let frame = (scan as usize).min(FRAMES - 2);
        let blend = scan - frame as f32;
        let len = self.level.len;
        let Some((a, b)) = self.level.data.get(frame * len..(frame + 2) * len).map(|rows| rows.split_at(len)) else { return (0.0, 0.0) };
        let (mut l, mut r) = (0.0, 0.0);
        for (phase, inc, left, right) in self.voices.iter_mut().take(self.count) {
            let x = *phase * len as f32;
            let whole = x as usize;
            let i = whole & (len - 1);
            let (j, t) = ((i + 1) & (len - 1), fract_from(x, whole));
            let read = |row: &[f32]| {
                let (p, q) = (row.get(i).copied().unwrap_or(0.0), row.get(j).copied().unwrap_or(0.0));
                p + (q - p) * t
            };
            let (lower, upper) = (read(a), read(b));
            let s = lower + (upper - lower) * blend;
            l += s * *left;
            r += s * *right;
            *phase = fract(*phase + *inc * bend);
        }
        (l, r)
    }
}
