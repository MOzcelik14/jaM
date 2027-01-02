use crate::dsp::sanitize;
use crate::model::GrossBeatParams;

const MAX_BUF_FRAMES: usize = 48000 * 4; // 4 seconds max @ 48 kHz (supports slow BPM half-time)

/// Hard real-time safe rhythmic time/volume effect inspired by FL Studio's Gross Beat.
/// Zero heap allocations after startup (pre-allocated stereo circular buffer).
///
/// Modes:
/// - `0`: Half-Time (0.5x pitch-dropped groove synced to beat)
/// - `1`: Trance Gate (1/16 rhythmic volume chopper synced to BPM)
/// - `2`: Beat Stutter (1/8 note freeze/repeat)
#[derive(Clone, Debug)]
pub struct GrossBeat {
    sample_rate: f32,
    mode: u8,
    mix: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write_pos: usize,
    read_pos: f64,
    phase_samples: f64,
    gate_env: f32,
}

impl GrossBeat {
    pub fn new(params: &GrossBeatParams, sample_rate: f32) -> Self {
        let mut g = Self {
            sample_rate: sample_rate.max(8000.0),
            mode: 0,
            mix: 1.0,
            buf_l: vec![0.0_f32; MAX_BUF_FRAMES],
            buf_r: vec![0.0_f32; MAX_BUF_FRAMES],
            write_pos: 0,
            read_pos: 0.0,
            phase_samples: 0.0,
            gate_env: 1.0,
        };
        g.update_params(params, sample_rate);
        g
    }

    pub fn update_params(&mut self, params: &GrossBeatParams, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.mode = params.mode.min(2);
        self.mix = params.mix.clamp(0.0, 1.0);
    }

    #[inline(always)]
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32], bpm: f32) {
        let len = self.buf_l.len();
        if len < 64 {
            return;
        }
        let spb = (60.0 / bpm.clamp(40.0, 240.0)) * self.sample_rate; // samples per beat
        let bar_samples = (spb * 4.0).clamp(256.0, (len - 16) as f32) as f64;
        let step_samples = (spb * 0.25).clamp(64.0, len as f32) as f64; // 1/16 step
        let eighth_samples = (spb * 0.5).clamp(64.0, (len - 16) as f32) as f64;

        let mix = self.mix;
        let dry = 1.0 - mix;

        for (l_out, r_out) in left.iter_mut().zip(right.iter_mut()) {
            let in_l = sanitize(*l_out);
            let in_r = sanitize(*r_out);

            self.buf_l[self.write_pos] = in_l;
            self.buf_r[self.write_pos] = in_r;

            let (wet_l, wet_r) = match self.mode {
                0 => {
                    // Half-Time (0.5x playback speed reset every bar)
                    if self.phase_samples >= bar_samples {
                        self.phase_samples -= bar_samples;
                        self.read_pos = self.write_pos as f64;
                    }
                    let rp = self.read_pos.rem_euclid(len as f64);
                    let i0 = rp as usize;
                    let i1 = (i0 + 1) % len;
                    let frac = (rp - i0 as f64) as f32;
                    let wl = self.buf_l[i0] + (self.buf_l[i1] - self.buf_l[i0]) * frac;
                    let wr = self.buf_r[i0] + (self.buf_r[i1] - self.buf_r[i0]) * frac;
                    self.read_pos = (self.read_pos + 0.5).rem_euclid(len as f64);
                    self.phase_samples += 1.0;
                    // Short anti-click fade near bar wrap
                    let fade = if self.phase_samples < 64.0 {
                        (self.phase_samples / 64.0) as f32
                    } else if bar_samples - self.phase_samples < 64.0 {
                        ((bar_samples - self.phase_samples) / 64.0).max(0.0) as f32
                    } else {
                        1.0
                    };
                    (wl * fade, wr * fade)
                }
                1 => {
                    // Trance Gate: 1/16 step rhythmic pattern
                    const GATE_PAT: [f32; 16] = [
                        1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0,
                        1.0,
                    ];
                    let step = ((self.phase_samples / step_samples) as usize) % 16;
                    let target = GATE_PAT[step];
                    self.gate_env += (target - self.gate_env) * 0.08;
                    self.phase_samples = (self.phase_samples + 1.0) % bar_samples;
                    (in_l * self.gate_env, in_r * self.gate_env)
                }
                _ => {
                    // Beat Stutter: repeats the most recent 1/8 note slice
                    let offset = self.phase_samples % eighth_samples;
                    let cycle_start =
                        (self.write_pos as f64 - self.phase_samples.min(eighth_samples * 4.0))
                            .rem_euclid(len as f64);
                    let rp = (cycle_start + offset).rem_euclid(len as f64);
                    let i0 = rp as usize;
                    let wl = self.buf_l[i0];
                    let wr = self.buf_r[i0];
                    self.phase_samples = (self.phase_samples + 1.0) % (eighth_samples * 4.0);
                    (wl, wr)
                }
            };

            self.write_pos = (self.write_pos + 1) % len;
            *l_out = sanitize(in_l * dry + wet_l * mix);
            *r_out = sanitize(in_r * dry + wet_r * mix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gross_beat_all_modes_produce_finite_audio() {
        for mode in 0..=2_u8 {
            let mut gb = GrossBeat::new(&GrossBeatParams { mode, mix: 1.0 }, 48000.0);
            let mut l: Vec<f32> = (0..2048).map(|i| (i as f32 * 0.05).sin() * 0.6).collect();
            let mut r = l.clone();
            gb.process_block(&mut l, &mut r, 128.0);
            let peak = l.iter().fold(0.0_f32, |a, &b| {
                assert!(b.is_finite());
                a.max(b.abs())
            });
            assert!(peak > 0.1, "GrossBeat mode {mode} should output audio, peak={peak}");
        }
    }
}
