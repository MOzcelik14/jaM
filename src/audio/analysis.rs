use crate::audio::command::SampleData;

/// Detects onset / transient frame indices in a sample using a half-wave rectified
/// short-window energy flux envelope. `sensitivity` is in `0.0..=1.0` (higher = more slices).
pub fn detect_transients(sample: &SampleData, sensitivity: f32) -> Vec<usize> {
    let frames = sample.frame_count();
    let sr = sample.sample_rate.max(8000) as usize;
    let win = (sr / 100).clamp(64, 512); // ~10 ms
    if frames < win * 3 {
        return Vec::new();
    }

    let hop = win / 2; // ~5 ms
    let num_hops = (frames.saturating_sub(win)) / hop;
    if num_hops < 4 {
        return Vec::new();
    }

    let mut env = Vec::with_capacity(num_hops);
    for h in 0..num_hops {
        let start = h * hop;
        let end = (start + win).min(frames);
        let mut sum_sq = 0.0_f32;
        for i in start..end {
            let m = (sample.samples_l[i] + sample.samples_r[i]) * 0.5;
            sum_sq += m * m;
        }
        env.push((sum_sq / (end - start).max(1) as f32).sqrt());
    }

    // Half-wave rectified onset strength curve
    let mut flux = vec![0.0_f32; num_hops];
    let mut max_flux = 0.0_f32;
    for h in 1..num_hops {
        let diff = (env[h] - env[h - 1]).max(0.0);
        flux[h] = diff;
        if diff > max_flux {
            max_flux = diff;
        }
    }
    if max_flux < 1e-4 {
        return Vec::new();
    }

    let sens = sensitivity.clamp(0.0, 1.0);
    // Higher sensitivity -> lower threshold
    let rel_thresh = 0.55 - sens * 0.42; // 0.55 (strict) .. 0.13 (sensitive)
    let abs_thresh = max_flux * rel_thresh;
    let min_gap_hops = ((sr * 6 / 100) / hop).max(3); // ~60 ms minimum between transients

    let mut out = Vec::new();
    let mut last_hop: Option<usize> = None;
    for h in 1..num_hops.saturating_sub(1) {
        let val = flux[h];
        if val >= abs_thresh && val >= flux[h - 1] && val >= flux[h + 1] {
            let too_close = last_hop
                .map(|lh| h.saturating_sub(lh) < min_gap_hops)
                .unwrap_or(false);
            if !too_close {
                out.push((h * hop).min(frames.saturating_sub(1)));
                last_hop = Some(h);
            }
        }
    }
    out
}

/// Estimates the tempo (BPM) of an audio sample using autocorrelation over a
/// half-wave rectified energy-flux onset envelope (`70..=180 BPM`).
pub fn estimate_bpm(sample: &SampleData) -> Option<f32> {
    let sr = sample.sample_rate.max(8000) as usize;
    // Analyze up to the first 20 seconds so detection stays snappy on long tracks.
    let max_frames = sample.frame_count().min(sr * 20);
    let hop = (sr / 100).clamp(64, 512); // ~10 ms per envelope frame
    let num_hops = max_frames / hop;
    if num_hops < 80 {
        return None;
    }

    let mut rms = Vec::with_capacity(num_hops);
    for h in 0..num_hops {
        let start = h * hop;
        let end = (start + hop).min(max_frames);
        let mut sum_sq = 0.0_f32;
        for i in start..end {
            let m = (sample.samples_l[i] + sample.samples_r[i]) * 0.5;
            sum_sq += m * m;
        }
        rms.push((sum_sq / (end - start).max(1) as f32).sqrt());
    }

    let mut onset = vec![0.0_f32; num_hops];
    let mut energy_total = 0.0_f32;
    for h in 1..num_hops {
        let d = (rms[h] - rms[h - 1]).max(0.0);
        onset[h] = d;
        energy_total += d;
    }
    if energy_total < 1e-3 {
        return None;
    }

    let env_sr = sr as f32 / hop as f32;
    let min_lag = ((60.0 / 180.0) * env_sr).floor().max(1.0) as usize;
    let max_lag = ((60.0 / 70.0) * env_sr).ceil() as usize;
    if max_lag >= num_hops / 2 {
        return None;
    }

    let mut best_lag = 0usize;
    let mut best_score = 0.0_f32;
    for lag in min_lag..=max_lag {
        let mut sum = 0.0_f32;
        let count = num_hops - lag;
        for i in 0..count {
            sum += onset[i] * onset[i + lag];
        }
        // Subtle perceptual weighting toward 110–140 BPM so half/double-time ambiguities
        // prefer the most common musical pulse.
        let bpm = 60.0 * env_sr / lag as f32;
        let dist = ((bpm - 124.0) / 55.0).abs();
        let weight = 1.0 - (dist * dist * 0.12).min(0.25);
        let score = (sum / count as f32) * weight;
        if score > best_score {
            best_score = score;
            best_lag = lag;
        }
    }

    if best_lag == 0 || best_score <= 1e-9 {
        return None;
    }

    let raw_bpm = 60.0 * env_sr / best_lag as f32;
    Some((raw_bpm * 10.0).round() / 10.0)
}

/// Computes the pitch-preserving `stretch_rate` that adapts a clip recorded at
/// `detected_bpm` to match `target_bpm`.
pub fn stretch_rate_for_bpm(detected_bpm: f32, target_bpm: f32) -> f32 {
    if !detected_bpm.is_finite() || detected_bpm <= 1.0 || !target_bpm.is_finite() {
        return 1.0;
    }
    (target_bpm / detected_bpm).clamp(0.25, 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_click_track(bpm: f32, seconds: f32, sample_rate: u32) -> SampleData {
        let total = (seconds * sample_rate as f32) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let beat_frames = ((60.0 / bpm) * sample_rate as f32) as usize;
        let mut pos = 0usize;
        while pos + 256 < total {
            for i in 0..256 {
                let env = (1.0 - i as f32 / 256.0).powi(2);
                let s = ((i as f32 / sample_rate as f32) * 180.0 * std::f32::consts::TAU).sin() * env * 0.9;
                l[pos + i] = s;
                r[pos + i] = s;
            }
            pos += beat_frames;
        }
        SampleData {
            name: "click".to_string(),
            sample_rate,
            samples_l: l,
            samples_r: r,
        }
    }

    #[test]
    fn estimate_bpm_detects_120_and_90_bpm_click_tracks() {
        let s120 = synthetic_click_track(120.0, 6.0, 44100);
        let b120 = estimate_bpm(&s120).expect("Should detect 120 BPM");
        assert!((b120 - 120.0).abs() < 4.0, "Expected ~120 BPM, got {b120}");

        let s90 = synthetic_click_track(90.0, 6.0, 44100);
        let b90 = estimate_bpm(&s90).expect("Should detect 90 BPM");
        assert!((b90 - 90.0).abs() < 4.0, "Expected ~90 BPM, got {b90}");

        let rate = stretch_rate_for_bpm(100.0, 125.0);
        assert!((rate - 1.25).abs() < 1e-4);
    }

    #[test]
    fn detect_transients_finds_regular_beats() {
        let s120 = synthetic_click_track(120.0, 2.0, 44100);
        let hits = detect_transients(&s120, 0.5);
        // 2 seconds at 120 BPM -> 4 beats (first at 0 may be skipped by flux[0] = 0 -> 3 hits)
        assert!(hits.len() >= 3 && hits.len() <= 5, "Expected 3..=5 hits, got {}", hits.len());
    }
}
