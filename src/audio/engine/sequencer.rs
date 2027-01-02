use super::*;

impl AudioEngineState {
    /// Evaluates active Playlist Automation Clips at `tick` and updates RT smoothers/DSP targets.
    /// Strictly zero heap allocations, zero deallocations, zero locks.
    pub(super) fn apply_song_automation(&mut self, tick: f64) {
        let Some(pl) = self.playlist.as_ref() else {
            return;
        };
        if pl.automations.is_empty() {
            return;
        }
        for ac in &pl.automations {
            let c_start = ac.start_tick as f64;
            let c_end = c_start + ac.length_ticks.max(1) as f64;
            if tick < c_start || tick >= c_end {
                continue;
            }
            let p_end = ac.point_start.saturating_add(ac.point_len);
            if p_end > pl.auto_points.len() || ac.point_len == 0 {
                continue;
            }
            let pts = &pl.auto_points[ac.point_start..p_end];
            let local_tick = (tick - c_start) + ac.content_offset_ticks as f64;
            let norm = eval_automation_curve(pts, local_tick);
            let val = ac.target.norm_to_param(norm);

            match ac.target {
                AutomationTarget::MixerVolume { track_idx } => {
                    if track_idx < TOTAL_MIXER_TRACKS {
                        self.mixer[track_idx]
                            .vol_smoother
                            .set_target(val.clamp(0.0, 1.5));
                    }
                }
                AutomationTarget::MixerPan { track_idx } => {
                    if track_idx < TOTAL_MIXER_TRACKS {
                        self.mixer[track_idx]
                            .pan_smoother
                            .set_target(val.clamp(-1.0, 1.0));
                    }
                }
                AutomationTarget::ChannelVolume { channel_idx } => {
                    if channel_idx < MAX_CHANNELS {
                        self.channel_vol_smoothers[channel_idx]
                            .set_target(val.clamp(0.0, 1.5));
                    }
                }
                AutomationTarget::ChannelPan { channel_idx } => {
                    if channel_idx < MAX_CHANNELS {
                        self.channel_pan_smoothers[channel_idx]
                            .set_target(val.clamp(-1.0, 1.0));
                    }
                }
                AutomationTarget::FxFilterCutoff { track_idx, slot_idx }
                | AutomationTarget::FxFilterRes { track_idx, slot_idx }
                | AutomationTarget::FxDelayMix { track_idx, slot_idx }
                | AutomationTarget::FxDelayFeedback { track_idx, slot_idx }
                | AutomationTarget::FxReverbMix { track_idx, slot_idx }
                | AutomationTarget::FxReverbRoom { track_idx, slot_idx }
                | AutomationTarget::FxReverbDamp { track_idx, slot_idx }
                | AutomationTarget::FxEqLow { track_idx, slot_idx }
                | AutomationTarget::FxEqLowMid { track_idx, slot_idx }
                | AutomationTarget::FxEqMid { track_idx, slot_idx }
                | AutomationTarget::FxEqHighMid { track_idx, slot_idx }
                | AutomationTarget::FxEqHigh { track_idx, slot_idx }
                | AutomationTarget::FxCompThreshold { track_idx, slot_idx }
                | AutomationTarget::FxCompRatio { track_idx, slot_idx }
                | AutomationTarget::FxCompMakeup { track_idx, slot_idx }
                | AutomationTarget::FxSatDrive { track_idx, slot_idx }
                | AutomationTarget::FxSatMix { track_idx, slot_idx }
                | AutomationTarget::FxCrushBits { track_idx, slot_idx }
                | AutomationTarget::FxCrushMix { track_idx, slot_idx }
                | AutomationTarget::FxChorusRate { track_idx, slot_idx }
                | AutomationTarget::FxChorusDepth { track_idx, slot_idx }
                | AutomationTarget::FxChorusMix { track_idx, slot_idx }
                | AutomationTarget::FxWidenerWidth { track_idx, slot_idx } => {
                    if track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK {
                        self.mixer[track_idx].fx_processors[slot_idx]
                            .apply_automation(ac.target, val);
                    }
                }
            }
        }
    }

    pub(super) fn find_voice_slot(&mut self) -> usize {
        for (i, slot) in self.voices.iter().enumerate() {
            if !slot.is_active() {
                return i;
            }
        }
        // Voice steal: oldest active voice
        let mut oldest_idx = 0;
        let mut oldest_age = 0;
        for (i, slot) in self.voices.iter().enumerate() {
            if slot.age >= oldest_age {
                oldest_age = slot.age;
                oldest_idx = i;
            }
        }
        oldest_idx
    }

    pub(super) fn trigger_channel(
        &mut self,
        channel_idx: usize,
        midi_note: u8,
        velocity: f32,
        duration_samples: Option<u64>,
    ) {
        self.trigger_channel_for_clip(channel_idx, midi_note, velocity, duration_samples, None);
    }

    pub(super) fn slide_channel_voices(&mut self, channel_idx: usize, target_midi: u8, duration_samples: u64) {
        if channel_idx >= MAX_CHANNELS {
            return;
        }
        let sr = self.sample_rate.max(8000.0) as f64;
        for slot in &mut self.voices {
            if !slot.is_active() || slot.channel_idx != channel_idx {
                continue;
            }
            match &mut slot.voice {
                Voice::PolySynth(v) => v.slide_to(target_midi, duration_samples),
                Voice::Bass808(v) => v.slide_to(target_midi, duration_samples),
                Voice::FmSynth(v) => v.slide_to(target_midi, duration_samples),
                Voice::Sampler(v) => {
                    let s_sr = self
                        .samples
                        .get(v.sample_id)
                        .and_then(|o| o.as_ref())
                        .map(|s| s.sample_rate.max(1) as f64)
                        .unwrap_or(sr);
                    v.slide_to(target_midi, s_sr / sr, duration_samples);
                }
                _ => {}
            }
        }
    }

    pub(super) fn trigger_channel_for_clip(
        &mut self,
        channel_idx: usize,
        midi_note: u8,
        velocity: f32,
        duration_samples: Option<u64>,
        pattern_clip_id: Option<u64>,
    ) {
        if channel_idx >= MAX_CHANNELS || !self.channels[channel_idx].active {
            return;
        }
        let cfg = self.channels[channel_idx];
        // FL Studio-style Cut / Cut By choke group: silence active voices in matching cut_group.
        if cfg.cut_by > 0 {
            let target_group = cfg.cut_by;
            for v in &mut self.voices {
                if v.is_active()
                    && v.audio_clip_id.is_none()
                    && v.channel_idx < MAX_CHANNELS
                    && self.channels[v.channel_idx].cut_group == target_group
                {
                    v.voice.note_off();
                }
            }
        }
        let slot_idx = self.find_voice_slot();
        self.voices[slot_idx].trigger_instrument(
            channel_idx,
            cfg.mixer_track.min(TOTAL_MIXER_TRACKS - 1),
            &cfg.instrument,
            midi_note,
            velocity,
            duration_samples,
            self.sample_rate,
            &self.samples,
        );
        self.voices[slot_idx].pattern_clip_id = pattern_clip_id;
    }

    pub(super) fn trigger_audio_clip(&mut self, trig: AudioClipTrigger) {
        if trig.sample_id >= MAX_SAMPLES {
            return;
        }
        let sv = {
            let Some(sample) = self.samples[trig.sample_id].as_deref() else {
                return;
            };
            SamplerVoice::trigger_at_offset(
                trig.sample_id,
                sample,
                trig.pitch_semitones,
                60,
                0.0,
                1.0,
                trig.reverse,
                1.0,
                self.sample_rate,
                trig.offset_secs,
            )
        };
        if let Some(mut voice) = sv {
            voice.set_clip_envelope(
                trig.elapsed_samples,
                trig.total_samples,
                trig.fade_in_samples,
                trig.fade_out_samples,
            );
            voice.set_stretch_rate(trig.stretch_rate);
            voice.set_preserve_pitch(trig.stretch_mode == crate::model::StretchMode::Wsola);
            let slot_idx = self.find_voice_slot();
            let slot = &mut self.voices[slot_idx];
            slot.voice = Voice::Sampler(voice);
            // Sentinel channel_idx == MAX_CHANNELS bypasses Channel Rack mute/solo/vol/pan.
            slot.channel_idx = MAX_CHANNELS;
            slot.mixer_track = trig.mixer_track.min(TOTAL_MIXER_TRACKS - 1);
            slot.midi_note = 60;
            slot.gain_smoother = OnePoleSmoother::new(trig.gain.clamp(0.0, 4.0), 0.008, self.sample_rate);
            slot.remaining_samples = trig.duration_samples;
            slot.audio_clip_id = Some(trig.clip_id);
            slot.pattern_clip_id = None;
            slot.age = 0;
        }
    }

    /// Reconciles active Pattern-clip voices when the Playlist changes mid-playback.
    /// Zero allocations, zero locks.
    pub(super) fn reconcile_pattern_clip_voices(&mut self) {
        let tick = self.playhead_tick;
        let Some(pl) = self.playlist.as_ref() else {
            for slot in &mut self.voices {
                if slot.pattern_clip_id.is_some() {
                    slot.pattern_clip_id = None;
                    slot.remaining_samples = None;
                    slot.voice.note_off();
                }
            }
            return;
        };
        for slot in &mut self.voices {
            let Some(cid) = slot.pattern_clip_id else {
                continue;
            };
            if !slot.is_active() {
                slot.pattern_clip_id = None;
                continue;
            }
            let still_covering = pl.clips.iter().any(|c| {
                c.id == cid
                    && matches!(c.kind, AudioPlaylistClipKind::Pattern { .. })
                    && tick >= c.start_tick as f64
                    && tick < (c.start_tick as f64 + c.length_ticks.max(1) as f64)
            });
            if !still_covering {
                slot.pattern_clip_id = None;
                slot.remaining_samples = None;
                slot.voice.note_off();
            }
        }
    }

    /// Starts, stops, updates, or phase-resyncs Playlist audio clips against `self.playhead_tick`.
    /// Called on Play, SeekTick, SetPlayMode(Song), UpdatePlaylistSnapshot, LoadSampleSlot, and loop wrap.
    /// Strictly zero heap allocations / deallocations / locks.
    pub(super) fn sync_active_song_audio_clips(&mut self) {
        let tick = self.playhead_tick;
        let ticks_per_sec = (self.bpm.max(1.0) as f64 / 60.0) * PPQ as f64;
        let tps = self.ticks_per_sample();
        if ticks_per_sec <= 0.0 {
            return;
        }

        // Fixed stack buffer — strictly zero heap allocation.
        let mut to_trigger: [AudioClipTrigger; 16] = [AudioClipTrigger::EMPTY; 16];
        let mut trigger_count = 0usize;

        if let Some(pl) = self.playlist.as_ref() {
            // Pass 1: reconcile existing non-releasing audio-clip voices
            for slot in &mut self.voices {
                let Some(cid) = slot.audio_clip_id else {
                    continue;
                };
                if !slot.is_active() {
                    slot.audio_clip_id = None;
                    continue;
                }
                let is_releasing = matches!(slot.voice, Voice::Sampler(sv) if sv.is_releasing());
                if is_releasing {
                    continue;
                }

                let found = pl.clips.iter().find(|c| c.id == cid).and_then(|c| {
                    if let AudioPlaylistClipKind::Audio {
                        sample_id,
                        mixer_track,
                        gain,
                        fade_in_ticks,
                        fade_out_ticks,
                        pitch_semitones,
                        reverse,
                        stretch_rate,
                        stretch_mode,
                    } = c.kind
                    {
                        Some((
                            c.start_tick as f64,
                            c.length_ticks.max(1) as f64,
                            c.content_offset_ticks as f64,
                            sample_id,
                            mixer_track,
                            gain,
                            fade_in_ticks as f64,
                            fade_out_ticks as f64,
                            pitch_semitones,
                            reverse,
                            stretch_rate,
                            stretch_mode,
                        ))
                    } else {
                        None
                    }
                });

                let Some((
                    c_start,
                    c_len,
                    c_offset,
                    sample_id,
                    mixer_track,
                    gain,
                    fade_in_ticks,
                    fade_out_ticks,
                    pitch_semitones,
                    reverse,
                    stretch_rate,
                    stretch_mode,
                )) = found
                else {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    continue;
                };

                let c_end = c_start + c_len;
                if tick < c_start || tick >= c_end {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    continue;
                }

                let (cur_sid, cur_frame, cur_reverse, cur_pitch) = match slot.voice {
                    Voice::Sampler(sv) => (
                        sv.sample_id,
                        sv.current_frame(),
                        sv.is_reverse(),
                        sv.pitch_semitones(),
                    ),
                    _ => {
                        slot.voice.note_off();
                        slot.audio_clip_id = None;
                        slot.remaining_samples = None;
                        continue;
                    }
                };

                if cur_sid != sample_id {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    continue;
                }

                let offset_secs =
                    ((tick - c_start) + c_offset) / ticks_per_sec * stretch_rate.clamp(0.25, 4.0) as f64;
                let (sample_sr, sample_end_frame) = self
                    .samples
                    .get(sample_id)
                    .and_then(|s| s.as_ref())
                    .map(|s| (s.sample_rate.max(1) as f64, s.frame_count().saturating_sub(1) as f64))
                    .unwrap_or((self.sample_rate as f64, 0.0));
                let pitch_ratio = 2.0_f64.powf((pitch_semitones.clamp(-24.0, 24.0) as f64) / 12.0);
                let offset_frames = offset_secs * sample_sr * pitch_ratio;
                let expected_frame = if reverse {
                    sample_end_frame - offset_frames
                } else {
                    offset_frames
                };
                let drift_secs = if (stretch_rate - 1.0).abs() > 0.01 { 0.060 } else { 0.025 };
                let drift_limit =
                    sample_sr * pitch_ratio * stretch_rate.clamp(0.25, 4.0) as f64 * drift_secs;
                let param_retrigger =
                    cur_reverse != reverse || (cur_pitch - pitch_semitones).abs() > 0.001;

                let rem_ticks = (c_end - tick).max(1.0);
                let dur_samples = if tps > 0.0 {
                    Some((rem_ticks / tps).round().max(1.0) as u64)
                } else {
                    None
                };
                let total_samples = if tps > 0.0 {
                    (c_len / tps).round().max(1.0) as u64
                } else {
                    0
                };
                let elapsed_samples = if tps > 0.0 && tick > c_start {
                    ((tick - c_start) / tps).round().max(0.0) as u64
                } else {
                    0
                };
                let fade_in_samples = if tps > 0.0 && fade_in_ticks > 0.0 {
                    (fade_in_ticks / tps).round().max(0.0) as u64
                } else {
                    0
                };
                let fade_out_samples = if tps > 0.0 && fade_out_ticks > 0.0 {
                    (fade_out_ticks / tps).round().max(0.0) as u64
                } else {
                    0
                };

                if param_retrigger || (cur_frame - expected_frame).abs() > drift_limit {
                    slot.voice.note_off();
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    if trigger_count < to_trigger.len() {
                        to_trigger[trigger_count] = AudioClipTrigger {
                            clip_id: cid,
                            sample_id,
                            mixer_track,
                            gain,
                            pitch_semitones,
                            reverse,
                            stretch_rate,
                            stretch_mode,
                            offset_secs,
                            elapsed_samples,
                            total_samples,
                            fade_in_samples,
                            fade_out_samples,
                            duration_samples: dur_samples,
                        };
                        trigger_count += 1;
                    }
                } else {
                    slot.mixer_track = mixer_track.min(TOTAL_MIXER_TRACKS - 1);
                    slot.gain_smoother.set_target(gain.clamp(0.0, 4.0));
                    slot.remaining_samples = dur_samples;
                    if let Voice::Sampler(sv) = &mut slot.voice {
                        sv.update_clip_fades(total_samples, fade_in_samples, fade_out_samples);
                        sv.set_stretch_rate(stretch_rate);
                        sv.set_preserve_pitch(stretch_mode == crate::model::StretchMode::Wsola);
                    }
                }
            }

            // Pass 2: start newly-covering audio clips that have no active voice
            for clip in &pl.clips {
                let AudioPlaylistClipKind::Audio {
                    sample_id,
                    mixer_track,
                    gain,
                    fade_in_ticks,
                    fade_out_ticks,
                    pitch_semitones,
                    reverse,
                    stretch_rate,
                    stretch_mode,
                } = clip.kind
                else {
                    continue;
                };
                let c_start = clip.start_tick as f64;
                let c_len = clip.length_ticks.max(1) as f64;
                let c_end = c_start + c_len;
                if tick < c_start || tick >= c_end {
                    continue;
                }
                let already_playing = self.voices.iter().any(|slot| {
                    slot.is_active()
                        && slot.audio_clip_id == Some(clip.id)
                        && !matches!(slot.voice, Voice::Sampler(sv) if sv.is_releasing())
                });
                let already_queued = to_trigger[..trigger_count]
                    .iter()
                    .any(|entry| entry.clip_id == clip.id);
                if !already_playing && !already_queued && trigger_count < to_trigger.len() {
                    let offset_secs = ((tick - c_start) + clip.content_offset_ticks as f64)
                        / ticks_per_sec
                        * stretch_rate.clamp(0.25, 4.0) as f64;
                    let rem_ticks = (c_end - tick).max(1.0);
                    let dur_samples = if tps > 0.0 {
                        Some((rem_ticks / tps).round().max(1.0) as u64)
                    } else {
                        None
                    };
                    let total_samples = if tps > 0.0 {
                        (c_len / tps).round().max(1.0) as u64
                    } else {
                        0
                    };
                    let elapsed_samples = if tps > 0.0 && tick > c_start {
                        ((tick - c_start) / tps).round().max(0.0) as u64
                    } else {
                        0
                    };
                    let fade_in_samples = if tps > 0.0 && fade_in_ticks > 0 {
                        (fade_in_ticks as f64 / tps).round().max(0.0) as u64
                    } else {
                        0
                    };
                    let fade_out_samples = if tps > 0.0 && fade_out_ticks > 0 {
                        (fade_out_ticks as f64 / tps).round().max(0.0) as u64
                    } else {
                        0
                    };
                    to_trigger[trigger_count] = AudioClipTrigger {
                        clip_id: clip.id,
                        sample_id,
                        mixer_track,
                        gain,
                        pitch_semitones,
                        reverse,
                        stretch_rate,
                        stretch_mode,
                        offset_secs,
                        elapsed_samples,
                        total_samples,
                        fade_in_samples,
                        fade_out_samples,
                        duration_samples: dur_samples,
                    };
                    trigger_count += 1;
                }
            }
        } else {
            for slot in &mut self.voices {
                if slot.audio_clip_id.is_some() {
                    slot.audio_clip_id = None;
                    slot.remaining_samples = None;
                    slot.voice.note_off();
                }
            }
        }

        for i in 0..trigger_count {
            self.trigger_audio_clip(to_trigger[i]);
        }
    }

    /// Advances the Song-Mode arrangement timeline for a single sample frame.
    pub(super) fn advance_song_sequencer(&mut self, tps: f64) {
        let (loop_start, loop_end, clips_len) = match self.playlist.as_ref() {
            Some(pl) => {
                if pl.loop_enabled && pl.loop_end_tick > pl.loop_start_tick {
                    (
                        pl.loop_start_tick as f64,
                        pl.loop_end_tick as f64,
                        pl.clips.len(),
                    )
                } else {
                    (0.0, pl.song_end_tick.max(TICKS_PER_BAR) as f64, pl.clips.len())
                }
            }
            None => return,
        };
        if clips_len == 0 || loop_end <= loop_start {
            self.playhead_tick += tps;
            if self.playhead_tick >= loop_end {
                self.playhead_tick = loop_start;
            }
            return;
        }

        let prev_tick = self.playhead_tick;
        let mut curr_tick = prev_tick + tps;
        let mut wrapped = false;
        if curr_tick >= loop_end || prev_tick < loop_start {
            if curr_tick >= loop_end {
                curr_tick = loop_start + (curr_tick - loop_end).max(0.0);
                if curr_tick >= loop_end {
                    curr_tick = loop_start;
                }
                wrapped = true;
            }
        }

        // Fixed stack buffers guarantee zero heap allocation in the audio thread.
        // pat_triggers: (channel_idx, midi_note, velocity, duration_samples, clip_id, slide)
        let mut pat_triggers: [(usize, u8, f32, Option<u64>, u64, bool); 32] =
            [(0, 60, 0.8, None, 0, false); 32];
        let mut pat_trigger_count = 0usize;
        let mut audio_triggers: [AudioClipTrigger; 16] = [AudioClipTrigger::EMPTY; 16];
        let mut audio_trigger_count = 0usize;
        let ticks_per_sec = (self.bpm.max(1.0) as f64 / 60.0) * PPQ as f64;

        if let Some(pl) = self.playlist.as_ref() {
            for clip in &pl.clips {
                let c_start = clip.start_tick as f64;
                let c_len = clip.length_ticks.max(1) as f64;
                let c_end = c_start + c_len;
                let c_offset = clip.content_offset_ticks as f64;

                match clip.kind {
                    AudioPlaylistClipKind::Audio {
                        sample_id,
                        mixer_track,
                        gain,
                        fade_in_ticks,
                        fade_out_ticks,
                        pitch_semitones,
                        reverse,
                        stretch_rate,
                        stretch_mode,
                    } => {
                        let crossed = if !wrapped {
                            c_start >= prev_tick && c_start < curr_tick
                        } else {
                            (c_start >= prev_tick && c_start < loop_end)
                                || (c_start >= loop_start && c_start < curr_tick)
                        };
                        let already_playing = self.voices.iter().any(|slot| {
                            slot.is_active()
                                && slot.audio_clip_id == Some(clip.id)
                                && !matches!(slot.voice, Voice::Sampler(sv) if sv.is_releasing())
                        });
                        if crossed
                            && !already_playing
                            && audio_trigger_count < audio_triggers.len()
                        {
                            let total_samples = if tps > 0.0 {
                                (c_len / tps).round().max(1.0) as u64
                            } else {
                                0
                            };
                            let dur_samples = if total_samples > 0 {
                                Some(total_samples)
                            } else {
                                None
                            };
                            let offset_secs = if ticks_per_sec > 0.0 {
                                c_offset / ticks_per_sec * stretch_rate.clamp(0.25, 4.0) as f64
                            } else {
                                0.0
                            };
                            let fade_in_samples = self.ticks_to_samples_opt(fade_in_ticks as f64);
                            let fade_out_samples = self.ticks_to_samples_opt(fade_out_ticks as f64);
                            audio_triggers[audio_trigger_count] = AudioClipTrigger {
                                clip_id: clip.id,
                                sample_id,
                                mixer_track,
                                gain,
                                pitch_semitones,
                                reverse,
                                stretch_rate,
                                stretch_mode,
                                offset_secs,
                                elapsed_samples: 0,
                                total_samples,
                                fade_in_samples,
                                fade_out_samples,
                                duration_samples: dur_samples,
                            };
                            audio_trigger_count += 1;
                        }
                    }
                    AudioPlaylistClipKind::Pattern { pattern_idx } => {
                        if curr_tick < c_start || curr_tick >= c_end {
                            continue;
                        }
                        let Some(pat) = self.patterns.get(pattern_idx).and_then(|p| p.as_ref())
                        else {
                            continue;
                        };
                        let pat_len = pat.length_ticks.max(TICKS_PER_STEP) as f64;
                        let step_count = pat.step_count.max(16);
                        let local_curr = (curr_tick - c_start + c_offset) % pat_len;
                        let (local_prev, local_wrapped) = if prev_tick < c_start {
                            (c_offset % pat_len, false)
                        } else if wrapped {
                            let lp = ((loop_start - c_start).max(0.0) + c_offset) % pat_len;
                            (lp, local_curr < lp)
                        } else {
                            let lp = (prev_tick - c_start + c_offset) % pat_len;
                            (lp, local_curr < lp)
                        };
                        let remaining_in_clip = (c_end - curr_tick).max(1.0);
                        let max_ch = pat.channels.len().min(self.channel_count).min(MAX_CHANNELS);

                        for ch_idx in 0..max_ch {
                            let ch_pat = &pat.channels[ch_idx];
                            if !ch_pat.notes.is_empty() {
                                for note in &ch_pat.notes {
                                    let nt = note.start_tick as f64;
                                    if nt < pat_len
                                        && Self::tick_in_range(
                                            nt,
                                            local_prev,
                                            local_curr,
                                            local_wrapped,
                                            pat_len,
                                        )
                                        && pat_trigger_count < pat_triggers.len()
                                    {
                                        let dur_t =
                                            (note.duration_ticks.max(1) as f64).min(remaining_in_clip);
                                        let dur_s = if tps > 0.0 {
                                            Some((dur_t / tps).round().max(1.0) as u64)
                                        } else {
                                            None
                                        };
                                        pat_triggers[pat_trigger_count] =
                                            (ch_idx, note.midi_note, note.velocity, dur_s, clip.id, note.slide);
                                        pat_trigger_count += 1;
                                    }
                                }
                            } else {
                                let max_steps = ch_pat.steps.len().min(step_count);
                                for step in 0..max_steps {
                                    if !ch_pat.steps[step] {
                                        continue;
                                    }
                                    let st = Self::swing_step_tick(step, self.swing);
                                    if st < pat_len
                                        && Self::tick_in_range(
                                            st,
                                            local_prev,
                                            local_curr,
                                            local_wrapped,
                                            pat_len,
                                        )
                                        && pat_trigger_count < pat_triggers.len()
                                    {
                                        let vel =
                                            ch_pat.velocities.get(step).copied().unwrap_or(0.82);
                                        let dur_s = if matches!(
                                            self.channels[ch_idx].instrument,
                                            AudioInstrumentConfig::PolySynth { .. }
                                                | AudioInstrumentConfig::FmSynth { .. }
                                                | AudioInstrumentConfig::Bass808 { .. }
                                        ) && tps > 0.0
                                        {
                                            let dt = (TICKS_PER_STEP as f64 * 0.85)
                                                .min(remaining_in_clip);
                                            Some((dt / tps).round().max(1.0) as u64)
                                        } else {
                                            None
                                        };
                                        pat_triggers[pat_trigger_count] =
                                            (ch_idx, 60, vel, dur_s, clip.id, false);
                                        pat_trigger_count += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        self.playhead_tick = curr_tick;

        if wrapped {
            self.release_all_voices();
            self.apply_song_automation(self.playhead_tick);
            self.sync_active_song_audio_clips();
        }
        for &(ch_idx, midi, vel, dur, cid, is_slide) in &pat_triggers[..pat_trigger_count] {
            if is_slide {
                self.slide_channel_voices(ch_idx, midi, dur.unwrap_or(2048));
            } else {
                self.trigger_channel_for_clip(ch_idx, midi, vel, dur, Some(cid));
            }
        }
        for i in 0..audio_trigger_count {
            if !wrapped {
                self.trigger_audio_clip(audio_triggers[i]);
            }
        }
    }

    /// Computes swing-adjusted start tick for a given step inside a pattern.
    #[inline(always)]
    pub(super) fn swing_step_tick(step: usize, swing: f32) -> f64 {
        let base = (step as u32 * TICKS_PER_STEP) as f64;
        if step % 2 == 1 {
            // Delay odd 16th steps up to 40% of a step (~triplets at high swing).
            base + (swing.clamp(0.0, 1.0) as f64) * 0.4 * (TICKS_PER_STEP as f64)
        } else {
            base
        }
    }

    #[inline(always)]
    pub(super) fn tick_in_range(tick: f64, prev: f64, curr: f64, wrapped: bool, loop_len: f64) -> bool {
        if !wrapped {
            tick >= prev && tick < curr
        } else {
            (tick >= prev && tick < loop_len) || (tick >= 0.0 && tick < curr)
        }
    }

    /// Advances the Pattern-mode sequencer for a single sample frame and triggers events.
    pub(super) fn advance_pattern_sequencer(&mut self, tps: f64) {
        let pat_idx = self.active_pattern;
        let (step_count, length_ticks) = match self.patterns.get(pat_idx).and_then(|p| p.as_ref()) {
            Some(p) => (p.step_count.max(16), p.length_ticks.max(TICKS_PER_STEP) as f64),
            None => return,
        };

        let prev_tick = self.playhead_tick;
        let mut curr_tick = prev_tick + tps;
        let wrapped = curr_tick >= length_ticks;
        if wrapped {
            curr_tick -= length_ticks;
            if curr_tick >= length_ticks {
                curr_tick = 0.0;
            }
            self.last_step_triggered = None;
        }

        // First collect step/note triggers using a tiny fixed stack buffer (no heap allocation).
        let mut triggers: [(usize, u8, f32, Option<u64>); 32] = [(0, 60, 0.8, None); 32];
        let mut trigger_count = 0usize;

        if let Some(pat) = self.patterns[pat_idx].as_ref() {
            let max_ch = pat.channels.len().min(self.channel_count).min(MAX_CHANNELS);
            for ch_idx in 0..max_ch {
                let ch_pat = &pat.channels[ch_idx];
                if !ch_pat.notes.is_empty() {
                    // Piano Roll overrides step lane for this channel.
                    for note in &ch_pat.notes {
                        let nt = note.start_tick as f64;
                        if nt < length_ticks
                            && Self::tick_in_range(nt, prev_tick, curr_tick, wrapped, length_ticks)
                            && trigger_count < triggers.len()
                        {
                            let dur_samples = if tps > 0.0 {
                                Some(((note.duration_ticks.max(1) as f64) / tps).round().max(1.0) as u64)
                            } else {
                                None
                            };
                            triggers[trigger_count] =
                                (ch_idx, note.midi_note, note.velocity, dur_samples);
                            trigger_count += 1;
                        }
                    }
                } else {
                    // Step sequencer lane with swing offset on odd 16th steps.
                    let max_steps = ch_pat.steps.len().min(step_count);
                    for step in 0..max_steps {
                        if !ch_pat.steps[step] {
                            continue;
                        }
                        let st = Self::swing_step_tick(step, self.swing);
                        if st < length_ticks
                            && Self::tick_in_range(st, prev_tick, curr_tick, wrapped, length_ticks)
                            && trigger_count < triggers.len()
                        {
                            let vel = ch_pat.velocities.get(step).copied().unwrap_or(0.82);
                            let dur_samples = if matches!(
                                self.channels[ch_idx].instrument,
                                AudioInstrumentConfig::PolySynth { .. }
                                    | AudioInstrumentConfig::FmSynth { .. }
                                    | AudioInstrumentConfig::Bass808 { .. }
                            ) && tps > 0.0
                            {
                                Some(((TICKS_PER_STEP as f64 * 0.85) / tps).round().max(1.0) as u64)
                            } else {
                                None
                            };
                            triggers[trigger_count] = (ch_idx, 60, vel, dur_samples);
                            trigger_count += 1;
                        }
                    }
                }
            }
        }

        // Fire collected triggers
        for &(ch_idx, midi_note, vel, dur) in &triggers[..trigger_count] {
            self.trigger_channel(ch_idx, midi_note, vel, dur);
        }

        let current_step = ((curr_tick / TICKS_PER_STEP as f64) as usize) % step_count;
        self.last_step_triggered = Some(current_step);
        self.playhead_tick = curr_tick;
    }

}
