    use super::*;

    #[test]
    fn edge_stretch_preserves_ratio_and_clamps_bounds() {
        // Doubling length halves playback rate (0.5x).
        let (len_2x, rate_half) = compute_edge_stretch(384, 1.0, 768, 12);
        assert_eq!(len_2x, 768);
        assert!((rate_half - 0.5).abs() < 1e-4);

        // Halving length doubles playback rate (2.0x).
        let (len_half, rate_2x) = compute_edge_stretch(384, 1.0, 192, 12);
        assert_eq!(len_half, 192);
        assert!((rate_2x - 2.0).abs() < 1e-4);

        // Extreme stretch clamps cleanly to 0.25x..=4.0x and adjusts clip length to match.
        let (len_slow_clamp, rate_min) = compute_edge_stretch(384, 1.0, 10_000, 12);
        assert!((rate_min - 0.25).abs() < 1e-4);
        assert_eq!(len_slow_clamp, 384 * 4);

        let (len_fast_clamp, rate_max) = compute_edge_stretch(384, 1.0, 16, 12);
        assert!((rate_max - 4.0).abs() < 1e-4);
        assert_eq!(len_fast_clamp, 96);
    }

    #[test]
    fn rescale_content_offset_keeps_cut_point_locked() {
        // Sliced clip starting at 384 ticks at 1.0x stretch, stretched to 0.5x (2x longer):
        // offset must double to 768 ticks so `offset * stretch_rate == 384` remains invariant.
        let new_off = rescale_content_offset(384, 1.0, 0.5);
        assert_eq!(new_off, 768);
        assert!((new_off as f32 * 0.5 - 384.0).abs() < 1.0);

        // Stretching back from 0.5x to 2.0x returns to 192 ticks -> 192 * 2.0 == 384.
        let faster_off = rescale_content_offset(new_off, 0.5, 2.0);
        assert_eq!(faster_off, 192);
        assert!((faster_off as f32 * 2.0 - 384.0).abs() < 1.0);

        // Zero offset always stays zero.
        assert_eq!(rescale_content_offset(0, 1.0, 0.5), 0);
    }

    #[test]
    fn waveform_peaks_preserve_single_sample_transient_and_reverse() {
        let len = 4096usize;
        let mut l = vec![0.0_f32; len];
        let mut r = vec![0.0_f32; len];
        // Single-sample spike at index 1000
        l[1000] = 0.92;
        r[1000] = 0.92;
        let sample = SampleData {
            name: "spike".to_string(),
            sample_rate: 48000,
            samples_l: l,
            samples_r: r,
        };
        let peaks = WaveformPeaks::from_sample(&sample);
        // Zoomed-out query covering first half must catch the spike.
        let p_fwd = peaks.peak_in_range(&sample, 0, 2048, false);
        assert!(p_fwd > 0.9, "Expected transient peak > 0.9, got {p_fwd}");
        // Second half forward should be silent.
        assert!(peaks.peak_in_range(&sample, 2048, 4096, false) < 1e-4);
        // Reversed second half maps to first half and catches the spike.
        let p_rev = peaks.peak_in_range(&sample, 2048, 4096, true);
        assert!(p_rev > 0.9, "Expected reversed transient peak > 0.9, got {p_rev}");
    }
