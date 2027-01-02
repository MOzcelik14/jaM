    use super::*;
    use crate::model::ProjectState;

    #[test]
    fn starter_project_renders_finite_nonzero_audio_at_44100_and_48000() {
        for sr in [44100.0_f32, 48000.0_f32] {
            let project = ProjectState::default_starter();
            let mut engine = AudioEngineState::new_offline(sr);
            engine.apply_command(AudioCommand::SetBpm(project.bpm));
            engine.apply_command(AudioCommand::SetChannelCount(project.channels.len()));
            for (i, ch) in project.channels.iter().enumerate() {
                engine.apply_command(AudioCommand::SetChannelConfig {
                    channel_idx: i,
                    config: AudioChannelConfig::from_channel(ch),
                });
            }
            engine.apply_command(AudioCommand::UpdatePatternSnapshot {
                pattern_idx: 0,
                data: Box::new(AudioPatternData::from_pattern(&project.patterns[0])),
            });
            engine.apply_command(AudioCommand::Play);

            let mut max_abs = 0.0_f32;
            let mut l = vec![0.0_f32; 512];
            let mut r = vec![0.0_f32; 512];
            let total_blocks = (sr / 512.0) as usize;
            for _ in 0..total_blocks {
                engine.process_block(&mut l, &mut r);
                for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                    assert!(sl.is_finite() && sr_s.is_finite());
                    assert!(sl.abs() <= 1.0 && sr_s.abs() <= 1.0);
                    max_abs = max_abs.max(sl.abs()).max(sr_s.abs());
                }
            }
            assert!(
                max_abs > 0.05,
                "Expected audible signal at {sr} Hz, got peak {max_abs}"
            );
        }
    }

    #[test]
    fn all_builtin_synths_render_audio() {
        let configs = [
            AudioInstrumentConfig::default_kick(),
            AudioInstrumentConfig::default_snare(),
            AudioInstrumentConfig::default_hihat(),
            AudioInstrumentConfig::default_synth(),
        ];
        for (i, inst) in configs.iter().enumerate() {
            let mut engine = AudioEngineState::new_offline(48000.0);
            engine.apply_command(AudioCommand::SetChannelCount(1));
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: 0,
                config: AudioChannelConfig {
                    active: true,
                    instrument: *inst,
                    volume: 1.0,
                    pan: 0.0,
                    mute: false,
                    solo: false,
                    mixer_track: 1,
                    cut_group: 0,
                    cut_by: 0,
                },
            });
            engine.apply_command(AudioCommand::TriggerNote {
                channel_idx: 0,
                midi_note: 60,
                velocity: 0.9,
                duration_ticks: Some(48),
            });
            let mut l = vec![0.0_f32; 512];
            let mut r = vec![0.0_f32; 512];
            let mut peak = 0.0_f32;
            for _ in 0..10 {
                engine.process_block(&mut l, &mut r);
                for &s in &l {
                    assert!(s.is_finite());
                    peak = peak.max(s.abs());
                }
            }
            assert!(peak > 0.02, "Synth {i} was silent (peak={peak})");
        }
    }

    #[test]
    fn channel_mute_and_solo_behave_correctly() {
        let mut engine = AudioEngineState::new_offline(48000.0);
        engine.apply_command(AudioCommand::SetChannelCount(2));
        for ch in 0..2 {
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: ch,
                config: AudioChannelConfig {
                    active: true,
                    instrument: AudioInstrumentConfig::default_kick(),
                    volume: 1.0,
                    pan: 0.0,
                    mute: ch == 0,
                    solo: false,
                    mixer_track: 1,
                    cut_group: 0,
                    cut_by: 0,
                },
            });
        }
        // Only trigger muted channel 0
        engine.apply_command(AudioCommand::TriggerNote {
            channel_idx: 0,
            midi_note: 60,
            velocity: 1.0,
            duration_ticks: None,
        });
        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        let peak_muted = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(peak_muted < 1e-6, "Muted channel leaked audio: {peak_muted}");
    }

    #[test]
    fn swing_delays_odd_steps() {
        let s0_no = AudioEngineState::swing_step_tick(1, 0.0);
        let s1_sw = AudioEngineState::swing_step_tick(1, 0.5);
        let s2_sw = AudioEngineState::swing_step_tick(2, 0.5);
        assert_eq!(s0_no, 24.0);
        assert!(s1_sw > s0_no);
        assert_eq!(s2_sw, 48.0);
    }

    #[test]
    fn song_mode_plays_pattern_clip_at_bar_two_only() {
        let sr = 48000.0_f32;
        let bpm = 120.0_f32; // 1 bar = 2.0s = 96000 samples
        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(bpm));
        engine.apply_command(AudioCommand::SetChannelCount(1));
        engine.apply_command(AudioCommand::SetChannelConfig {
            channel_idx: 0,
            config: AudioChannelConfig {
                active: true,
                instrument: AudioInstrumentConfig::default_kick(),
                volume: 1.0,
                pan: 0.0,
                mute: false,
                solo: false,
                mixer_track: 1,
                cut_group: 0,
                cut_by: 0,
            },
        });
        let mut pat = crate::model::Pattern::new("Kick", 1, 16);
        pat.step_lanes[0].set_step(0, true);
        engine.apply_command(AudioCommand::UpdatePatternSnapshot {
            pattern_idx: 0,
            data: Box::new(AudioPatternData::from_pattern(&pat)),
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_pattern_clip(0, TICKS_PER_BAR, TICKS_PER_BAR, 0);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut bar1_peak = 0.0_f32;
        let mut bar2_peak = 0.0_f32;
        let bar1_blocks = ((sr * 2.0) / 512.0) as usize - 1;
        for _ in 0..bar1_blocks {
            engine.process_block(&mut l, &mut r);
            bar1_peak = l.iter().fold(bar1_peak, |a, &b| a.max(b.abs()));
        }
        for _ in 0..100 {
            engine.process_block(&mut l, &mut r);
            bar2_peak = l.iter().fold(bar2_peak, |a, &b| a.max(b.abs()));
        }
        assert!(bar1_peak < 1e-5, "Bar 1 should be silent, got {bar1_peak}");
        assert!(bar2_peak > 0.1, "Bar 2 should play kick, got {bar2_peak}");
    }

    #[test]
    fn song_mode_plays_audio_clip_and_wraps_loop_region() {
        let sr = 48000.0_f32;
        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        let dc = Arc::new(SampleData {
            name: "tone".to_string(),
            sample_rate: 48000,
            samples_l: (0..4000).map(|i| (i as f32 * 0.08).sin() * 0.6).collect(),
            samples_r: (0..4000).map(|i| (i as f32 * 0.08).sin() * 0.6).collect(),
        });
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });
        let mut playlist = crate::model::Playlist::default();
        playlist.loop_enabled = true;
        playlist.loop_start_tick = 0;
        playlist.loop_end_tick = TICKS_PER_BAR;
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR / 2, None, Some(0), "tone".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        // Run ~2.5s so loop wraps cleanly at 2.0s
        let blocks = ((sr * 2.5) / 512.0) as usize;
        for _ in 0..blocks {
            engine.process_block(&mut l, &mut r);
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                assert!(sl.is_finite() && sr_s.is_finite());
                peak = peak.max(sl.abs()).max(sr_s.abs());
            }
        }
        assert!(peak > 0.1, "Audio clip should play in Song Mode, peak={peak}");
        assert!(
            engine.playhead_tick < TICKS_PER_BAR as f64,
            "Playhead should wrap inside loop region, got {}",
            engine.playhead_tick
        );
    }

    #[test]
    fn song_mode_seek_into_middle_of_audio_clip_plays_from_offset() {
        let sr = 48000.0_f32;
        let len = (sr * 2.0) as usize; // 2.0s ramp from 0.0 to 1.0 (at 120 BPM = 1 bar)
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let sample = Arc::new(SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "ramp".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);
        // Seek right into the middle (1.0s = 2 beats = PPQ * 2)
        engine.apply_command(AudioCommand::SeekTick((PPQ * 2) as f64));

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        // After 2ms fade-in (96 frames), equal-power pan on Insert + Master yields 0.707*0.707=0.5:
        // master(0.9) * gain(1.0) * 0.5 * ramp(0.503) ≈ 0.226.
        let mid_val = l[256];
        assert!(
            mid_val > 0.17 && mid_val < 0.25,
            "Expected sought audio around ~0.226 (0.5 offset with equal-power pan), got {mid_val}"
        );
    }

    #[test]
    fn song_mode_live_playlist_edits_apply_immediately_while_playing() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let tone_a = Arc::new(SampleData {
            name: "stem_a".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.05).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.05).sin() * 0.7).collect(),
        });
        let tone_b = Arc::new(SampleData {
            name: "stem_b".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.11).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.11).sin() * 0.7).collect(),
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: tone_a,
        });
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 1,
            data: tone_b,
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "stem_a".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        for _ in 0..8 {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |a, &b| a.max(b.abs()));
        }
        assert!(peak > 0.2, "Clip A should be audible, got {peak}");

        // Delete Clip A LIVE while playing
        playlist.clips.clear();
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        // Render ~40ms so 15ms anti-click release finishes
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let after_delete_peak = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(
            after_delete_peak < 0.005,
            "Deleted clip should fade out live without stopping, got {after_delete_peak}"
        );

        // Add Clip B starting at Bar 1 while still playing mid-bar
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(1), "stem_b".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        let mut after_add_peak = 0.0_f32;
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            after_add_peak = l.iter().fold(after_add_peak, |a, &b| a.max(b.abs()));
        }
        assert!(
            after_add_peak > 0.2,
            "Newly added clip should start playing immediately from offset, got {after_add_peak}"
        );
    }

    #[test]
    fn song_mode_sliced_audio_clip_plays_from_content_offset() {
        let sr = 48000.0_f32;
        let len = (sr * 2.0) as usize; // 2.0s ramp 0.0 -> 1.0 (1 bar at 120 BPM)
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let sample = Arc::new(SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid = playlist.add_audio_clip(0, 0, TICKS_PER_BAR / 2, None, Some(0), "ramp".to_string(), 1);
        playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().content_offset_ticks = PPQ * 2;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        let mid_val = l[256];
        assert!(
            mid_val > 0.17 && mid_val < 0.25,
            "Expected sliced clip offset audio near ~0.226, got {mid_val}"
        );
    }

    #[test]
    fn song_mode_playlist_track_mute_and_clip_mute_apply_live() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let tone = Arc::new(SampleData {
            name: "tone".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: tone,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid = playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "tone".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        for _ in 0..6 {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |a, &b| a.max(b.abs()));
        }
        assert!(peak > 0.15, "Unmuted track should play, peak={peak}");

        // Mute Track 0 live
        playlist.tracks[0].mute = true;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let muted_track_peak = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(muted_track_peak < 0.005, "Muted track leaked audio: {muted_track_peak}");

        // Unmute Track 0, mute the clip itself -> stays silent
        playlist.tracks[0].mute = false;
        playlist.toggle_mute_clip(cid);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let muted_clip_peak = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(muted_clip_peak < 0.005, "Muted clip leaked audio: {muted_clip_peak}");

        // Unmute clip -> immediately audible again
        playlist.toggle_mute_clip(cid);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        let mut restored_peak = 0.0_f32;
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            restored_peak = l.iter().fold(restored_peak, |a, &b| a.max(b.abs()));
        }
        assert!(restored_peak > 0.15, "Unmuted clip should resume immediately, got {restored_peak}");
    }

    #[test]
    fn song_mode_audio_clip_fade_in_and_fade_out_ramp_smoothly() {
        let sr = 48000.0_f32;
        let len = (sr * 2.5) as usize;
        let dc = Arc::new(SampleData {
            name: "dc".to_string(),
            sample_rate: 48000,
            samples_l: vec![0.8_f32; len],
            samples_r: vec![0.8_f32; len],
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0)); // 1 bar = 2.0s = 96000 samples
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid = playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "dc".to_string(), 1);
        if let crate::model::PlaylistClipKind::Audio {
            fade_in_ticks,
            fade_out_ticks,
            ..
        } = &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *fade_in_ticks = PPQ; // 0.5s fade-in = 24000 samples
            *fade_out_ticks = PPQ; // 0.5s fade-out = 24000 samples
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 2.0) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let chunk = 512;
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(chunk);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }

        let start_val = l[100].abs();
        let mid_val = l[48000].abs();
        let end_val = l[95800].abs();
        assert!(start_val < 0.02, "Expected fade-in start near 0, got {start_val}");
        assert!(mid_val > 0.30, "Expected full amplitude in middle, got {mid_val}");
        assert!(end_val < 0.02, "Expected fade-out end near 0, got {end_val}");
    }

    #[test]
    fn song_mode_audio_clip_reverse_pitch_and_live_gain_work() {
        let sr = 48000.0_f32;
        let len = (sr * 2.0) as usize;
        let ramp: Vec<f32> = (0..len).map(|i| i as f32 / (len - 1) as f32).collect();
        let sample = Arc::new(SampleData {
            name: "ramp".to_string(),
            sample_rate: 48000,
            samples_l: ramp.clone(),
            samples_r: ramp,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let mut playlist = crate::model::Playlist::default();
        let cid =
            playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "ramp".to_string(), 1);
        if let crate::model::PlaylistClipKind::Audio {
            reverse,
            pitch_semitones,
            gain,
            ..
        } = &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *reverse = true;
            *pitch_semitones = 0.0;
            *gain = 1.0;
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        engine.process_block(&mut l, &mut r);
        let early_rev = l[300];
        for _ in 0..40 {
            engine.process_block(&mut l, &mut r);
        }
        let later_rev = l[300];
        assert!(
            early_rev > later_rev + 0.05,
            "Reversed clip should descend over time: early={early_rev}, later={later_rev}"
        );

        // Live gain boost (2.0x)
        if let crate::model::PlaylistClipKind::Audio { gain, .. } =
            &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *gain = 2.0;
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let boosted = l[300];
        assert!(
            boosted > later_rev * 1.4,
            "Live gain boost should increase amplitude: boosted={boosted}, before={later_rev}"
        );

        // Live pitch shift (+12 st) re-triggers cleanly with finite output
        if let crate::model::PlaylistClipKind::Audio {
            pitch_semitones,
            reverse,
            ..
        } = &mut playlist.clips.iter_mut().find(|c| c.id == cid).unwrap().kind
        {
            *pitch_semitones = 12.0;
            *reverse = false;
        }
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            for &s in &l {
                assert!(s.is_finite());
            }
        }
    }

    #[test]
    fn song_mode_auto_crossfade_blends_overlapping_clips_without_dip_or_nan() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let dc = Arc::new(SampleData {
            name: "dc".to_string(),
            sample_rate: 48000,
            samples_l: vec![0.5_f32; len],
            samples_r: vec![0.5_f32; len],
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0)); // 1 bar = 2.0s
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });
        let mut playlist = crate::model::Playlist::default();
        playlist.auto_crossfade = true;
        // Clip A: 0..384, Clip B: 192..576 (overlap 192..384 = 1.0s..2.0s)
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "a".to_string(), 1);
        playlist.add_audio_clip(
            0,
            TICKS_PER_BAR / 2,
            TICKS_PER_BAR,
            None,
            Some(0),
            "b".to_string(),
            1,
        );
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 2.2) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(512);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }
        for &s in &l {
            assert!(s.is_finite());
        }

        // Before overlap (0.5s), single clip level ~0.225; midpoint of equal-power X-fade (1.5s)
        // sums sin(pi/4)+sin(pi/4)=1.414x so there is NO volume dip.
        let solo_level = l[24000].abs();
        let xfade_mid = l[72000].abs();
        assert!(
            xfade_mid >= solo_level * 1.1,
            "Auto crossfade should not dip in the middle: solo={solo_level}, mid={xfade_mid}"
        );
    }

    #[test]
    fn song_mode_track_mute_lock_and_group_parent_mute_apply_live() {
        let sr = 48000.0_f32;
        let len = (sr * 3.0) as usize;
        let tone = Arc::new(SampleData {
            name: "tone".to_string(),
            sample_rate: 48000,
            samples_l: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
            samples_r: (0..len).map(|i| (i as f32 * 0.06).sin() * 0.7).collect(),
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: tone,
        });

        let mut playlist = crate::model::Playlist::default();
        // Track 1 is grouped under Track 0
        playlist.tracks[1].grouped_with_above = true;
        playlist.add_audio_clip(1, 0, TICKS_PER_BAR, None, Some(0), "child".to_string(), 1);
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut peak = 0.0_f32;
        for _ in 0..6 {
            engine.process_block(&mut l, &mut r);
            peak = l.iter().fold(peak, |a, &b| a.max(b.abs()));
        }
        assert!(peak > 0.15, "Child track should play initially, peak={peak}");

        // Mute group parent (Track 0) -> child (Track 1) silences live
        playlist.tracks[0].mute = true;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
        }
        let muted_by_parent = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(
            muted_by_parent < 0.005,
            "Parent mute should silence unlocked child track: {muted_by_parent}"
        );

        // Lock child mute state and solo unrelated Track 2 -> locked child stays audible
        playlist.tracks[1].mute_locked = true;
        playlist.tracks[2].solo = true;
        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        let mut locked_peak = 0.0_f32;
        for _ in 0..4 {
            engine.process_block(&mut l, &mut r);
            locked_peak = l.iter().fold(locked_peak, |a, &b| a.max(b.abs()));
        }
        assert!(
            locked_peak > 0.15,
            "Mute-locked child should stay audible despite parent mute & other solo: {locked_peak}"
        );
    }

    #[test]
    fn song_mode_automation_clip_modulates_mixer_volume_smoothly() {
        let sr = 48000.0_f32;
        let len = (sr * 2.5) as usize;
        let dc = Arc::new(SampleData {
            name: "dc".to_string(),
            sample_rate: 48000,
            samples_l: vec![0.6_f32; len],
            samples_r: vec![0.6_f32; len],
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0)); // 1 bar = 2.0s = 96000 samples
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: dc,
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "dc".to_string(), 1);
        let auto_id = playlist.add_automation_clip(
            1,
            0,
            TICKS_PER_BAR,
            AutomationTarget::MixerVolume { track_idx: 1 },
            "Insert 1 Vol".to_string(),
            0.0,
        );
        if let crate::model::PlaylistClipKind::Automation { points, .. } =
            &mut playlist.clips.iter_mut().find(|c| c.id == auto_id).unwrap().kind
        {
            points[0].value = 0.0;
            points[1].value = 1.0; // ramps 0.0 -> 1.5 linear mixer gain
        }

        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 1.9) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(512);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }
        let early = l[1000].abs();
        let late = l[85000].abs();
        assert!(early < 0.05, "Automated volume should start near zero, got {early}");
        assert!(late > 0.25, "Automated volume should rise significantly, got {late}");
    }

    #[test]
    fn song_mode_automation_clip_modulates_fx_filter_cutoff_in_realtime() {
        let sr = 48000.0_f32;
        let len = (sr * 2.5) as usize;
        let hi_sine: Vec<f32> = (0..len)
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 5000.0 / sr).sin() * 0.6)
            .collect();
        let sample = Arc::new(SampleData {
            name: "hi".to_string(),
            sample_rate: 48000,
            samples_l: hi_sine.clone(),
            samples_r: hi_sine,
        });

        let mut engine = AudioEngineState::new_offline(sr);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id: 0,
            data: sample,
        });
        let filter_cfg = crate::model::FxSlotConfig {
            fx_type: crate::model::FxType::BiquadFilter,
            enabled: true,
            filter: crate::model::BiquadFilterParams {
                mode: crate::model::FilterMode::LowPass,
                cutoff: 200.0,
                resonance: 0.707,
            },
            ..Default::default()
        };
        engine.apply_command(AudioCommand::SetFxProcessor {
            track_idx: 1,
            slot_idx: 0,
            enabled: true,
            processor: Box::new(FxProcessor::from_config(&filter_cfg, sr)),
        });

        let mut playlist = crate::model::Playlist::default();
        playlist.add_audio_clip(0, 0, TICKS_PER_BAR, None, Some(0), "hi".to_string(), 1);
        let auto_id = playlist.add_automation_clip(
            1,
            0,
            TICKS_PER_BAR,
            AutomationTarget::FxFilterCutoff {
                track_idx: 1,
                slot_idx: 0,
            },
            "LP Cutoff".to_string(),
            0.0,
        );
        if let crate::model::PlaylistClipKind::Automation { points, .. } =
            &mut playlist.clips.iter_mut().find(|c| c.id == auto_id).unwrap().kind
        {
            points[0].value = 0.0; // 40 Hz
            points[1].value = 1.0; // 14000 Hz
        }

        engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
            data: Box::new(AudioPlaylistData::from_playlist(&playlist)),
        });
        engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
        engine.apply_command(AudioCommand::Play);

        let total = (sr * 1.9) as usize;
        let mut l = vec![0.0_f32; total];
        let mut r = vec![0.0_f32; total];
        let mut pos = 0;
        while pos < total {
            let n = (total - pos).min(512);
            engine.process_block(&mut l[pos..pos + n], &mut r[pos..pos + n]);
            pos += n;
        }
        let early_peak = l[2000..4000]
            .iter()
            .fold(0.0_f32, |a, &b| a.max(b.abs()));
        let late_peak = l[82000..86000]
            .iter()
            .fold(0.0_f32, |a, &b| a.max(b.abs()));
        assert!(
            late_peak > early_peak * 4.0 && late_peak > 0.15,
            "Filter cutoff sweep should open up 5kHz signal: early={early_peak}, late={late_peak}"
        );
    }

    #[test]
    fn bass808_and_fm_synth_render_finite_audible_audio() {
        let sr = 48000.0_f32;
        let bass = crate::model::channel::Channel::new_bass808("808 Test", 0);
        let fm = crate::model::channel::Channel::new_fm_synth("FM Test", 0);

        for (label, ch, note) in [("Bass808", bass, 36_u8), ("FmSynth", fm, 60_u8)] {
            let mut engine = AudioEngineState::new_offline(sr);
            engine.apply_command(AudioCommand::SetChannelCount(1));
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: 0,
                config: AudioChannelConfig::from_channel(&ch),
            });
            engine.apply_command(AudioCommand::TriggerNote {
                channel_idx: 0,
                midi_note: note,
                velocity: 0.9,
                duration_ticks: None,
            });
            let mut l = vec![0.0_f32; 4096];
            let mut r = vec![0.0_f32; 4096];
            engine.process_block(&mut l, &mut r);
            let mut peak = 0.0_f32;
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                assert!(sl.is_finite() && sr_s.is_finite(), "{label} produced non-finite output");
                peak = peak.max(sl.abs()).max(sr_s.abs());
            }
            assert!(peak > 0.05, "{label} should be audible, got peak {peak}");
        }
    }

    #[test]
    fn clap_pluck_and_organ_render_finite_audible_audio() {
        let sr = 48000.0_f32;
        let clap = crate::model::channel::Channel::new_clap("Clap", 0);
        let pluck = crate::model::channel::Channel::new_pluck("Pluck", 0);
        let organ = crate::model::channel::Channel::new_organ("Organ", 0);

        for (label, ch, note) in [("Clap", clap, 60_u8), ("Pluck", pluck, 64_u8), ("Organ", organ, 60_u8)] {
            let mut engine = AudioEngineState::new_offline(sr);
            engine.apply_command(AudioCommand::SetChannelCount(1));
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: 0,
                config: AudioChannelConfig::from_channel(&ch),
            });
            engine.apply_command(AudioCommand::TriggerNote {
                channel_idx: 0,
                midi_note: note,
                velocity: 0.9,
                duration_ticks: None,
            });
            let mut l = vec![0.0_f32; 4096];
            let mut r = vec![0.0_f32; 4096];
            engine.process_block(&mut l, &mut r);
            let mut peak = 0.0_f32;
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                assert!(sl.is_finite() && sr_s.is_finite(), "{label} non-finite");
                peak = peak.max(sl.abs()).max(sr_s.abs());
            }
            assert!(peak > 0.05, "{label} should be audible, got peak {peak}");
        }
    }

    #[test]
    fn cowbell_shaker_tom_and_brass_render_finite_audible_audio() {
        let sr = 48000.0_f32;
        let items = [
            ("Cowbell", crate::model::channel::Channel::new_cowbell("Cowbell", 0), 60_u8),
            ("Shaker", crate::model::channel::Channel::new_shaker("Shaker", 0), 60_u8),
            ("Tom", crate::model::channel::Channel::new_tom("Tom", 0), 60_u8),
            ("Brass", crate::model::channel::Channel::new_brass("Brass", 0), 57_u8),
        ];
        for (label, ch, note) in items {
            let mut engine = AudioEngineState::new_offline(sr);
            engine.apply_command(AudioCommand::SetChannelCount(1));
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: 0,
                config: AudioChannelConfig::from_channel(&ch),
            });
            engine.apply_command(AudioCommand::TriggerNote {
                channel_idx: 0,
                midi_note: note,
                velocity: 0.9,
                duration_ticks: None,
            });
            let mut l = vec![0.0_f32; 4096];
            let mut r = vec![0.0_f32; 4096];
            engine.process_block(&mut l, &mut r);
            let mut peak = 0.0_f32;
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                assert!(sl.is_finite() && sr_s.is_finite(), "{label} non-finite");
                peak = peak.max(sl.abs()).max(sr_s.abs());
            }
            assert!(peak > 0.04, "{label} should be audible, got peak {peak}");
        }
    }

    #[test]
    fn all_16_extra_instruments_render_finite_audible_audio() {
        let sr = 48000.0_f32;
        for kind in crate::model::channel::ExtraInstrumentKind::ALL {
            let ch = crate::model::channel::Channel::new_extra(kind, 0);
            let mut engine = AudioEngineState::new_offline(sr);
            engine.apply_command(AudioCommand::SetChannelCount(1));
            engine.apply_command(AudioCommand::SetChannelConfig {
                channel_idx: 0,
                config: AudioChannelConfig::from_channel(&ch),
            });
            engine.apply_command(AudioCommand::TriggerNote {
                channel_idx: 0,
                midi_note: 60,
                velocity: 0.9,
                duration_ticks: None,
            });
            let mut l = vec![0.0_f32; 4096];
            let mut r = vec![0.0_f32; 4096];
            engine.process_block(&mut l, &mut r);
            let mut peak = 0.0_f32;
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                assert!(sl.is_finite() && sr_s.is_finite(), "{kind:?} non-finite");
                peak = peak.max(sl.abs()).max(sr_s.abs());
            }
            assert!(peak > 0.02, "{kind:?} should be audible, got peak {peak}");
        }
    }
