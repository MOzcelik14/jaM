use crate::dsp::{db_to_linear, sanitize, TptSvf};
use crate::model::{
    AutoFilterParams, CombFilterParams, DeEsserParams, ExciterParams, FormantFilterParams,
    FreqShifterParams, HaasDelayParams, HardDistortionParams, LoFiVinylParams, SoftClipperParams,
    StereoPanParams, SubHarmonicParams, TiltEqParams, WaveshaperParams,
};
use std::f32::consts::TAU;

#[inline(always)]
fn one_pole_coeff(freq_hz: f32, sr: f32) -> f32 {
    (-TAU * freq_hz.clamp(20.0, sr * 0.45) / sr).exp()
}

/// 1. Soft Clipper
#[derive(Clone, Debug)]
pub struct SoftClipperFx {
    drive: f32,
    ceiling: f32,
    mix: f32,
}
impl SoftClipperFx {
    pub fn new(p: &SoftClipperParams) -> Self {
        let mut s = Self { drive: 1.5, ceiling: 0.9, mix: 1.0 };
        s.update(p);
        s
    }
    pub fn update(&mut self, p: &SoftClipperParams) {
        self.drive = p.drive.clamp(1.0, 8.0);
        self.ceiling = p.ceiling.clamp(0.2, 1.0);
        self.mix = p.mix.clamp(0.0, 1.0);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let wl = (il * self.drive).tanh() * self.ceiling;
            let wr = (ir * self.drive).tanh() * self.ceiling;
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 2. Hard / Asymmetric Distortion
#[derive(Clone, Debug)]
pub struct HardDistortionFx {
    drive: f32,
    mix: f32,
    svf_l: TptSvf,
    svf_r: TptSvf,
    sr: f32,
}
impl HardDistortionFx {
    pub fn new(p: &HardDistortionParams, sr: f32) -> Self {
        let mut s = Self { drive: 3.0, mix: 0.8, svf_l: TptSvf::new(), svf_r: TptSvf::new(), sr: sr.max(8000.0) };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &HardDistortionParams, sr: f32) {
        self.sr = sr.max(8000.0);
        self.drive = p.drive.clamp(1.0, 16.0);
        self.mix = p.mix.clamp(0.0, 1.0);
        let c = p.tone_hz.clamp(400.0, self.sr * 0.42);
        self.svf_l.set_params(c, 0.707, self.sr);
        self.svf_r.set_params(c, 0.707, self.sr);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let wl = self.svf_l.process_lp((il * self.drive).clamp(-0.75, 0.95));
            let wr = self.svf_r.process_lp((ir * self.drive).clamp(-0.75, 0.95));
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 3. Sub-Harmonic Generator
#[derive(Clone, Debug)]
pub struct SubHarmonicFx {
    amount: f32,
    mix: f32,
    prev_sign_l: f32,
    prev_sign_r: f32,
    sub_l: f32,
    sub_r: f32,
    lp_l: f32,
    lp_r: f32,
    coeff: f32,
}
impl SubHarmonicFx {
    pub fn new(p: &SubHarmonicParams, sr: f32) -> Self {
        let mut s = Self { amount: 0.5, mix: 0.5, prev_sign_l: 1.0, prev_sign_r: 1.0, sub_l: 1.0, sub_r: 1.0, lp_l: 0.0, lp_r: 0.0, coeff: 0.98 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &SubHarmonicParams, sr: f32) {
        self.amount = p.amount.clamp(0.0, 1.5);
        self.mix = p.mix.clamp(0.0, 1.0);
        self.coeff = one_pole_coeff(p.cutoff_hz.clamp(40.0, 260.0), sr.max(8000.0));
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let sl = if il >= 0.0 { 1.0 } else { -1.0 };
            let sr = if ir >= 0.0 { 1.0 } else { -1.0 };
            if sl > 0.0 && self.prev_sign_l < 0.0 { self.sub_l = -self.sub_l; }
            if sr > 0.0 && self.prev_sign_r < 0.0 { self.sub_r = -self.sub_r; }
            self.prev_sign_l = sl;
            self.prev_sign_r = sr;
            let raw_l = self.sub_l * il.abs();
            let raw_r = self.sub_r * ir.abs();
            self.lp_l = sanitize(raw_l + (self.lp_l - raw_l) * self.coeff);
            self.lp_r = sanitize(raw_r + (self.lp_r - raw_r) * self.coeff);
            *l = sanitize(il + self.lp_l * self.amount * self.mix);
            *r = sanitize(ir + self.lp_r * self.amount * self.mix);
        }
    }
}

/// 4. Harmonic Air Exciter
#[derive(Clone, Debug)]
pub struct ExciterFx {
    amount: f32,
    mix: f32,
    hp_l: TptSvf,
    hp_r: TptSvf,
}
impl ExciterFx {
    pub fn new(p: &ExciterParams, sr: f32) -> Self {
        let mut s = Self { amount: 0.5, mix: 0.5, hp_l: TptSvf::new(), hp_r: TptSvf::new() };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &ExciterParams, sr: f32) {
        let sr = sr.max(8000.0);
        self.amount = p.amount.clamp(0.0, 2.0);
        self.mix = p.mix.clamp(0.0, 1.0);
        let c = p.freq_hz.clamp(1500.0, sr * 0.4);
        self.hp_l.set_params(c, 0.707, sr);
        self.hp_r.set_params(c, 0.707, sr);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let hl = self.hp_l.process_hp(il);
            let hr = self.hp_r.process_hp(ir);
            let ex_l = (hl * (1.0 + self.amount * 3.0)).tanh() - hl;
            let ex_r = (hr * (1.0 + self.amount * 3.0)).tanh() - hr;
            *l = sanitize(il + ex_l * self.mix * 0.7);
            *r = sanitize(ir + ex_r * self.mix * 0.7);
        }
    }
}

/// 5. Auto-Filter (Envelope Wah)
#[derive(Clone, Debug)]
pub struct AutoFilterFx {
    sr: f32,
    sens: f32,
    base_freq: f32,
    res: f32,
    mix: f32,
    env: f32,
    svf_l: TptSvf,
    svf_r: TptSvf,
}
impl AutoFilterFx {
    pub fn new(p: &AutoFilterParams, sr: f32) -> Self {
        let mut s = Self { sr: sr.max(8000.0), sens: 0.7, base_freq: 350.0, res: 2.2, mix: 0.8, env: 0.0, svf_l: TptSvf::new(), svf_r: TptSvf::new() };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &AutoFilterParams, sr: f32) {
        self.sr = sr.max(8000.0);
        self.sens = p.sensitivity.clamp(0.0, 2.0);
        self.base_freq = p.freq_hz.clamp(80.0, 3000.0);
        self.res = p.res.clamp(0.6, 6.0);
        self.mix = p.mix.clamp(0.0, 1.0);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let peak = il.abs().max(ir.abs());
            let c = if peak > self.env { 0.08 } else { 0.002 };
            self.env += (peak - self.env) * c;
            if (i & 15) == 0 {
                let cut = (self.base_freq + self.env * self.sens * 4200.0).clamp(80.0, self.sr * 0.42);
                self.svf_l.set_params(cut, self.res, self.sr);
                self.svf_r.set_params(cut, self.res, self.sr);
            }
            let wl = self.svf_l.process_lp(il);
            let wr = self.svf_r.process_lp(ir);
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 6. Formant Filter (Vowel A/E/I/O/U)
#[derive(Clone, Debug)]
pub struct FormantFilterFx {
    mix: f32,
    b1_l: TptSvf, b1_r: TptSvf,
    b2_l: TptSvf, b2_r: TptSvf,
}
impl FormantFilterFx {
    pub fn new(p: &FormantFilterParams, sr: f32) -> Self {
        let mut s = Self { mix: 0.7, b1_l: TptSvf::new(), b1_r: TptSvf::new(), b2_l: TptSvf::new(), b2_r: TptSvf::new() };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &FormantFilterParams, sr: f32) {
        let sr = sr.max(8000.0);
        self.mix = p.mix.clamp(0.0, 1.0);
        const VOWELS: [(f32, f32); 5] = [
            (730.0, 1090.0), // A
            (530.0, 1840.0), // E
            (270.0, 2290.0), // I
            (570.0, 840.0),  // O
            (300.0, 870.0),  // U
        ];
        let v = p.vowel.clamp(0.0, 4.0);
        let idx = (v as usize).min(3);
        let frac = v - idx as f32;
        let f1 = VOWELS[idx].0 + (VOWELS[idx + 1].0 - VOWELS[idx].0) * frac;
        let f2 = VOWELS[idx].1 + (VOWELS[idx + 1].1 - VOWELS[idx].1) * frac;
        self.b1_l.set_params(f1, 4.2, sr); self.b1_r.set_params(f1, 4.2, sr);
        self.b2_l.set_params(f2, 4.5, sr); self.b2_r.set_params(f2, 4.5, sr);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let wl = (self.b1_l.process_lp(il) - self.b1_l.process_hp(il) * 0.2) * 0.7
                   + (self.b2_l.process_lp(il) - self.b2_l.process_hp(il) * 0.2) * 0.5;
            let wr = (self.b1_r.process_lp(ir) - self.b1_r.process_hp(ir) * 0.2) * 0.7
                   + (self.b2_r.process_lp(ir) - self.b2_r.process_hp(ir) * 0.2) * 0.5;
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 7. Stereo Pan + Mono Bass Crossover
#[derive(Clone, Debug)]
pub struct StereoPanFx {
    pan: f32,
    lp_s: f32,
    coeff: f32,
}
impl StereoPanFx {
    pub fn new(p: &StereoPanParams, sr: f32) -> Self {
        let mut s = Self { pan: 0.0, lp_s: 0.0, coeff: 0.98 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &StereoPanParams, sr: f32) {
        self.pan = p.pan.clamp(-1.0, 1.0);
        self.coeff = one_pole_coeff(p.mono_bass_hz.clamp(20.0, 320.0), sr.max(8000.0));
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let (gl, gr) = crate::dsp::pan_gains(self.pan);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let mid = 0.5 * (il + ir);
            let side = 0.5 * (il - ir);
            self.lp_s = sanitize(side + (self.lp_s - side) * self.coeff);
            let clean_side = side - self.lp_s; // remove low-frequency side energy -> mono bass
            *l = sanitize((mid + clean_side) * gl * 1.414);
            *r = sanitize((mid - clean_side) * gr * 1.414);
        }
    }
}

/// 8. Haas Stereo Delay
#[derive(Clone, Debug)]
pub struct HaasDelayFx {
    sr: f32,
    delay_samples: usize,
    mix: f32,
    buf_r: Vec<f32>,
    wp: usize,
}
impl HaasDelayFx {
    pub fn new(p: &HaasDelayParams, sr: f32) -> Self {
        let sr = sr.max(8000.0);
        let max_len = ((sr * 0.05) as usize).max(256);
        let mut s = Self { sr, delay_samples: 400, mix: 0.8, buf_r: vec![0.0; max_len], wp: 0 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &HaasDelayParams, sr: f32) {
        self.sr = sr.max(8000.0);
        self.delay_samples = ((p.delay_ms.clamp(0.5, 40.0) * 0.001) * self.sr) as usize;
        self.delay_samples = self.delay_samples.clamp(1, self.buf_r.len().saturating_sub(2));
        self.mix = p.mix.clamp(0.0, 1.0);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = self.buf_r.len();
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let ir = sanitize(*r);
            self.buf_r[self.wp] = ir;
            let rp = (self.wp + len - self.delay_samples) % len;
            let wr = self.buf_r[rp];
            self.wp = (self.wp + 1) % len;
            *l = sanitize(*l);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 9. Frequency Shifter (Simple quadrature/SSB modulation)
#[derive(Clone, Debug)]
pub struct FreqShifterFx {
    sr: f32,
    shift_hz: f32,
    mix: f32,
    phase: f32,
}
impl FreqShifterFx {
    pub fn new(p: &FreqShifterParams, sr: f32) -> Self {
        let mut s = Self { sr: sr.max(8000.0), shift_hz: 15.0, mix: 0.5, phase: 0.0 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &FreqShifterParams, sr: f32) {
        self.sr = sr.max(8000.0);
        self.shift_hz = p.shift_hz.clamp(-500.0, 500.0);
        self.mix = p.mix.clamp(0.0, 1.0);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let inv_sr = 1.0 / self.sr;
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let c = (self.phase * TAU).cos();
            let s = (self.phase * TAU).sin();
            self.phase = (self.phase + self.shift_hz * inv_sr).rem_euclid(1.0);
            let wl = il * c - ir * s;
            let wr = ir * c + il * s;
            *l = sanitize(il * dry + wl * self.mix);
            *r = sanitize(ir * dry + wr * self.mix);
        }
    }
}

/// 10. Lo-Fi Vinyl (Wobble + Crackle + Tone)
#[derive(Clone, Debug)]
pub struct LoFiVinylFx {
    sr: f32,
    wobble: f32,
    crackle: f32,
    mix: f32,
    phase: f32,
    noise_state: u64,
    lp_l: f32,
    lp_r: f32,
    coeff: f32,
}
impl LoFiVinylFx {
    pub fn new(p: &LoFiVinylParams, sr: f32) -> Self {
        let mut s = Self { sr: sr.max(8000.0), wobble: 0.3, crackle: 0.2, mix: 0.8, phase: 0.0, noise_state: 0x1234_5678_9ABC_DEF0, lp_l: 0.0, lp_r: 0.0, coeff: 0.5 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &LoFiVinylParams, sr: f32) {
        self.sr = sr.max(8000.0);
        self.wobble = p.wobble.clamp(0.0, 1.0);
        self.crackle = p.crackle.clamp(0.0, 1.0);
        self.mix = p.mix.clamp(0.0, 1.0);
        self.coeff = one_pole_coeff(p.tone_hz.clamp(800.0, 12000.0), self.sr);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let inv_sr = 1.0 / self.sr;
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let wob = 1.0 - self.wobble * 0.08 * (0.5 + 0.5 * (self.phase * TAU).sin());
            self.phase = (self.phase + 0.65 * inv_sr).fract();
            let mut x = self.noise_state;
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            self.noise_state = x;
            let rnd = (x >> 40) as f32 / (1u64 << 24) as f32;
            let pop = if rnd > 0.9982 { (rnd - 0.9982) * 180.0 * self.crackle } else { 0.0 };
            let hiss = (rnd * 2.0 - 1.0) * 0.008 * self.crackle;
            self.lp_l = sanitize((il * wob + hiss + pop) + (self.lp_l - (il * wob + hiss + pop)) * self.coeff);
            self.lp_r = sanitize((ir * wob + hiss + pop) + (self.lp_r - (ir * wob + hiss + pop)) * self.coeff);
            *l = sanitize(il * dry + self.lp_l * self.mix);
            *r = sanitize(ir * dry + self.lp_r * self.mix);
        }
    }
}

/// 11. De-Esser
#[derive(Clone, Debug)]
pub struct DeEsserFx {
    thresh: f32,
    ratio: f32,
    env: f32,
    hp_l: TptSvf,
    hp_r: TptSvf,
}
impl DeEsserFx {
    pub fn new(p: &DeEsserParams, sr: f32) -> Self {
        let mut s = Self { thresh: 0.15, ratio: 4.0, env: 0.0, hp_l: TptSvf::new(), hp_r: TptSvf::new() };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &DeEsserParams, sr: f32) {
        let sr = sr.max(8000.0);
        self.thresh = db_to_linear(p.threshold_db.clamp(-40.0, 0.0));
        self.ratio = p.ratio.clamp(1.0, 10.0);
        let f = p.freq_hz.clamp(2500.0, 10000.0);
        self.hp_l.set_params(f, 1.2, sr);
        self.hp_r.set_params(f, 1.2, sr);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let sl = self.hp_l.process_hp(il);
            let sr = self.hp_r.process_hp(ir);
            let peak = sl.abs().max(sr.abs());
            self.env += (peak - self.env) * if peak > self.env { 0.15 } else { 0.01 };
            let gain = if self.env > self.thresh {
                let over = self.env / self.thresh.max(1e-4);
                (1.0 / over.powf(1.0 - 1.0 / self.ratio)).clamp(0.15, 1.0)
            } else {
                1.0
            };
            *l = sanitize((il - sl) + sl * gain);
            *r = sanitize((ir - sr) + sr * gain);
        }
    }
}

/// 12. Resonant Comb Filter
#[derive(Clone, Debug)]
pub struct CombFilterFx {
    sr: f32,
    delay_samples: usize,
    feedback: f32,
    mix: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    wp: usize,
}
impl CombFilterFx {
    pub fn new(p: &CombFilterParams, sr: f32) -> Self {
        let sr = sr.max(8000.0);
        let max_len = ((sr / 30.0) as usize).max(256);
        let mut s = Self { sr, delay_samples: 200, feedback: 0.7, mix: 0.5, buf_l: vec![0.0; max_len], buf_r: vec![0.0; max_len], wp: 0 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &CombFilterParams, sr: f32) {
        self.sr = sr.max(8000.0);
        let f = p.freq_hz.clamp(40.0, 2000.0);
        self.delay_samples = ((self.sr / f) as usize).clamp(4, self.buf_l.len().saturating_sub(2));
        self.feedback = p.feedback.clamp(-0.92, 0.92);
        self.mix = p.mix.clamp(0.0, 1.0);
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = self.buf_l.len();
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            let rp = (self.wp + len - self.delay_samples) % len;
            let dl = self.buf_l[rp];
            let dr = self.buf_r[rp];
            self.buf_l[self.wp] = sanitize((il + dl * self.feedback).clamp(-2.0, 2.0));
            self.buf_r[self.wp] = sanitize((ir + dr * self.feedback).clamp(-2.0, 2.0));
            self.wp = (self.wp + 1) % len;
            *l = sanitize(il * dry + dl * self.mix);
            *r = sanitize(ir * dry + dr * self.mix);
        }
    }
}

/// 13. Multi-mode Waveshaper (Tanh / Foldback / Cubic)
#[derive(Clone, Debug)]
pub struct WaveshaperFx {
    drive: f32,
    mode: u8,
    mix: f32,
}
impl WaveshaperFx {
    pub fn new(p: &WaveshaperParams) -> Self {
        let mut s = Self { drive: 2.5, mode: 0, mix: 0.7 };
        s.update(p);
        s
    }
    pub fn update(&mut self, p: &WaveshaperParams) {
        self.drive = p.drive.clamp(1.0, 10.0);
        self.mode = p.mode.min(2);
        self.mix = p.mix.clamp(0.0, 1.0);
    }
    #[inline(always)]
    fn shape(&self, x: f32) -> f32 {
        let d = x * self.drive;
        match self.mode {
            0 => d.tanh(),
            1 => (d * 1.5).sin(), // foldback
            _ => {
                let c = d.clamp(-1.0, 1.0);
                1.5 * c - 0.5 * c * c * c // cubic warmth
            }
        }
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let dry = 1.0 - self.mix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            *l = sanitize(il * dry + self.shape(il) * self.mix);
            *r = sanitize(ir * dry + self.shape(ir) * self.mix);
        }
    }
}

/// 14. Analog Tilt EQ
#[derive(Clone, Debug)]
pub struct TiltEqFx {
    low_gain: f32,
    high_gain: f32,
    lp_l: f32,
    lp_r: f32,
    coeff: f32,
}
impl TiltEqFx {
    pub fn new(p: &TiltEqParams, sr: f32) -> Self {
        let mut s = Self { low_gain: 1.0, high_gain: 1.0, lp_l: 0.0, lp_r: 0.0, coeff: 0.9 };
        s.update(p, sr);
        s
    }
    pub fn update(&mut self, p: &TiltEqParams, sr: f32) {
        let t = p.tilt_db.clamp(-12.0, 12.0);
        self.low_gain = db_to_linear(-t * 0.5);
        self.high_gain = db_to_linear(t * 0.5);
        self.coeff = one_pole_coeff(p.pivot_hz.clamp(200.0, 4000.0), sr.max(8000.0));
    }
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (il, ir) = (sanitize(*l), sanitize(*r));
            self.lp_l = sanitize(il + (self.lp_l - il) * self.coeff);
            self.lp_r = sanitize(ir + (self.lp_r - ir) * self.coeff);
            let hl = il - self.lp_l;
            let hr = ir - self.lp_r;
            *l = sanitize(self.lp_l * self.low_gain + hl * self.high_gain);
            *r = sanitize(self.lp_r * self.low_gain + hr * self.high_gain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_14_studio_fx_produce_finite_audio() {
        let sr = 48000.0;
        let base: Vec<f32> = (0..512).map(|i| (i as f32 * 0.07).sin() * 0.5).collect();
        let check = |name: &str, l: &[f32], r: &[f32]| {
            assert!(l.iter().all(|v| v.is_finite()) && r.iter().all(|v| v.is_finite()), "{name} non-finite");
            assert!(l.iter().any(|v| v.abs() > 0.05), "{name} silent");
        };
        let (mut l, mut r) = (base.clone(), base.clone());
        SoftClipperFx::new(&SoftClipperParams::default()).process_block(&mut l, &mut r); check("SoftClipper", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        HardDistortionFx::new(&HardDistortionParams::default(), sr).process_block(&mut l, &mut r); check("HardDistortion", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        SubHarmonicFx::new(&SubHarmonicParams::default(), sr).process_block(&mut l, &mut r); check("SubHarmonic", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        ExciterFx::new(&ExciterParams::default(), sr).process_block(&mut l, &mut r); check("Exciter", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        AutoFilterFx::new(&AutoFilterParams::default(), sr).process_block(&mut l, &mut r); check("AutoFilter", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        FormantFilterFx::new(&FormantFilterParams::default(), sr).process_block(&mut l, &mut r); check("FormantFilter", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        StereoPanFx::new(&StereoPanParams::default(), sr).process_block(&mut l, &mut r); check("StereoPan", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        HaasDelayFx::new(&HaasDelayParams::default(), sr).process_block(&mut l, &mut r); check("HaasDelay", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        FreqShifterFx::new(&FreqShifterParams::default(), sr).process_block(&mut l, &mut r); check("FreqShifter", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        LoFiVinylFx::new(&LoFiVinylParams::default(), sr).process_block(&mut l, &mut r); check("LoFiVinyl", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        DeEsserFx::new(&DeEsserParams::default(), sr).process_block(&mut l, &mut r); check("DeEsser", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        CombFilterFx::new(&CombFilterParams::default(), sr).process_block(&mut l, &mut r); check("CombFilter", &l, &r);
        let (mut l, mut r) = (base.clone(), base.clone());
        WaveshaperFx::new(&WaveshaperParams::default()).process_block(&mut l, &mut r); check("Waveshaper", &l, &r);
        let (mut l, mut r) = (base.clone(), base);
        TiltEqFx::new(&TiltEqParams::default(), sr).process_block(&mut l, &mut r); check("TiltEq", &l, &r);
    }
}
