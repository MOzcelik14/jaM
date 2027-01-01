use super::{
    AutomationPoint, AutomationTarget, Channel, InstrumentKind, MixerState, Note, Pattern,
    Playlist, PlaylistClipKind, DEFAULT_BPM, FX_SLOTS_PER_TRACK, MAX_BPM, MAX_MIXER_TRACKS,
    MIN_BPM, TICKS_PER_BAR, TOTAL_MIXER_TRACKS,
};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const PROJECT_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayMode {
    Pattern,
    Song,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectState {
    pub format_version: u32,
    pub bpm: f32,
    pub swing: f32,
    pub play_mode: PlayMode,
    pub active_pattern: usize,
    pub channels: Vec<Channel>,
    pub patterns: Vec<Pattern>,
    pub playlist: Playlist,
    pub mixer: MixerState,
}

impl ProjectState {
    pub fn default_starter() -> Self {
        let channels = vec![
            Channel::new_kick("Kick", 1),
            Channel::new_snare("Snare", 2),
            Channel::new_hihat("Hi-Hat", 3),
            Channel::new_poly_synth("Lead Synth", 4),
        ];

        let mut pattern = Pattern::new("Pattern 1", channels.len(), 16);
        // Kick: four-on-the-floor
        for step in [0, 4, 8, 12] {
            pattern.step_lanes[0].set_step(step, true);
        }
        // Snare: backbeat
        for step in [4, 12] {
            pattern.step_lanes[1].set_step(step, true);
        }
        // Hi-Hat: off-beats + subtle groove
        for step in [2, 6, 10, 14] {
            pattern.step_lanes[2].set_step(step, true);
            pattern.step_lanes[2].velocities[step] = 0.78;
        }
        pattern.step_lanes[2].set_step(15, true);
        pattern.step_lanes[2].velocities[15] = 0.45;

        // Starter melody in Piano Roll for Lead Synth (C4 - Eb4 - G4 - F4)
        pattern.piano_roll[3] = vec![
            Note {
                midi_note: 60,
                start_tick: 0,
                duration_ticks: 72,
                velocity: 0.78,
                slide: false,
            },
            Note {
                midi_note: 63,
                start_tick: 96,
                duration_ticks: 72,
                velocity: 0.72,
                slide: false,
            },
            Note {
                midi_note: 67,
                start_tick: 192,
                duration_ticks: 72,
                velocity: 0.85,
                slide: false,
            },
            Note {
                midi_note: 65,
                start_tick: 288,
                duration_ticks: 84,
                velocity: 0.76,
                slide: false,
            },
        ];

        let mut playlist = Playlist::default();
        playlist.add_pattern_clip(0, 0, TICKS_PER_BAR, 0);
        playlist.add_pattern_clip(0, TICKS_PER_BAR, TICKS_PER_BAR, 0);

        let mut mixer = MixerState::default();
        mixer.tracks[1].name = "Kick".to_string();
        mixer.tracks[2].name = "Snare".to_string();
        mixer.tracks[3].name = "Hi-Hat".to_string();
        mixer.tracks[4].name = "Synth".to_string();

        Self {
            format_version: PROJECT_FORMAT_VERSION,
            bpm: DEFAULT_BPM,
            swing: 0.0,
            play_mode: PlayMode::Pattern,
            active_pattern: 0,
            channels,
            patterns: vec![pattern],
            playlist,
            mixer,
        }
    }

    pub fn active_pattern(&self) -> &Pattern {
        let idx = self.active_pattern.min(self.patterns.len().saturating_sub(1));
        &self.patterns[idx]
    }

    pub fn active_pattern_mut(&mut self) -> &mut Pattern {
        let idx = self.active_pattern.min(self.patterns.len().saturating_sub(1));
        &mut self.patterns[idx]
    }

    pub fn add_channel(&mut self, channel: Channel) -> usize {
        let idx = self.channels.len();
        self.channels.push(channel);
        for pat in &mut self.patterns {
            pat.add_channel();
        }
        idx
    }

    pub fn remove_channel(&mut self, idx: usize) {
        if idx < self.channels.len() && self.channels.len() > 1 {
            self.channels.remove(idx);
            for pat in &mut self.patterns {
                pat.remove_channel(idx);
            }
            self.playlist.clips.retain_mut(|clip| {
                if let PlaylistClipKind::Automation { target, .. } = &mut clip.kind {
                    match target {
                        AutomationTarget::ChannelVolume { channel_idx }
                        | AutomationTarget::ChannelPan { channel_idx } => {
                            if *channel_idx == idx {
                                return false;
                            }
                            if *channel_idx > idx {
                                *channel_idx -= 1;
                            }
                        }
                        _ => {}
                    }
                }
                true
            });
        }
    }

    pub fn automation_target_current_norm(&self, target: AutomationTarget) -> f32 {
        let param = match target {
            AutomationTarget::MixerVolume { track_idx } => self
                .mixer
                .tracks
                .get(track_idx)
                .map(|t| t.volume)
                .unwrap_or(1.0),
            AutomationTarget::MixerPan { track_idx } => self
                .mixer
                .tracks
                .get(track_idx)
                .map(|t| t.pan)
                .unwrap_or(0.0),
            AutomationTarget::ChannelVolume { channel_idx } => self
                .channels
                .get(channel_idx)
                .map(|c| c.volume)
                .unwrap_or(0.8),
            AutomationTarget::ChannelPan { channel_idx } => self
                .channels
                .get(channel_idx)
                .map(|c| c.pan)
                .unwrap_or(0.0),
            AutomationTarget::FxFilterCutoff {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.filter.cutoff)
                .unwrap_or(2200.0),
            AutomationTarget::FxFilterRes {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.filter.resonance)
                .unwrap_or(1.0),
            AutomationTarget::FxDelayMix {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.delay.mix)
                .unwrap_or(0.3),
            AutomationTarget::FxDelayFeedback {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.delay.feedback)
                .unwrap_or(0.4),
            AutomationTarget::FxReverbMix {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.reverb.mix)
                .unwrap_or(0.3),
            AutomationTarget::FxReverbRoom {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.reverb.room_size)
                .unwrap_or(0.5),
            AutomationTarget::FxReverbDamp {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.reverb.damping)
                .unwrap_or(0.4),
            AutomationTarget::FxEqLow {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.eq.low_gain_db)
                .unwrap_or(0.0),
            AutomationTarget::FxEqMid {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.eq.mid_gain_db)
                .unwrap_or(0.0),
            AutomationTarget::FxEqLowMid { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.eq.low_mid_gain_db).unwrap_or(0.0),
            AutomationTarget::FxEqHighMid { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.eq.high_mid_gain_db).unwrap_or(0.0),
            AutomationTarget::FxCompThreshold { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.compressor.threshold_db).unwrap_or(-12.0),
            AutomationTarget::FxCompRatio { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.compressor.ratio).unwrap_or(4.0),
            AutomationTarget::FxCompMakeup { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.compressor.makeup_db).unwrap_or(0.0),
            AutomationTarget::FxSatDrive { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.saturation.drive).unwrap_or(2.0),
            AutomationTarget::FxSatMix { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.saturation.mix).unwrap_or(0.5),
            AutomationTarget::FxCrushBits { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.bitcrusher.bits).unwrap_or(8.0),
            AutomationTarget::FxCrushMix { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.bitcrusher.mix).unwrap_or(0.5),
            AutomationTarget::FxChorusRate { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.chorus.rate_hz).unwrap_or(1.0),
            AutomationTarget::FxChorusDepth { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.chorus.depth).unwrap_or(0.5),
            AutomationTarget::FxChorusMix { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.chorus.mix).unwrap_or(0.4),
            AutomationTarget::FxWidenerWidth { track_idx, slot_idx } => self
                .mixer.tracks.get(track_idx).and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.widener.width).unwrap_or(1.0),
            AutomationTarget::FxEqHigh {
                track_idx,
                slot_idx,
            } => self
                .mixer
                .tracks
                .get(track_idx)
                .and_then(|t| t.fx_slots.get(slot_idx))
                .map(|s| s.eq.high_gain_db)
                .unwrap_or(0.0),
        };
        target.param_to_norm(param)
    }

    pub fn automation_target_label(&self, target: AutomationTarget, tr: bool) -> String {
        let track_name = |idx: usize| -> String {
            self.mixer
                .tracks
                .get(idx)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| format!("I{idx}"))
        };
        let ch_name = |idx: usize| -> String {
            self.channels
                .get(idx)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("Ch {}", idx + 1))
        };
        match target {
            AutomationTarget::MixerVolume { track_idx } => {
                let lbl = if tr { "Ses" } else { "Volume" };
                format!("{} — {lbl}", track_name(track_idx))
            }
            AutomationTarget::MixerPan { track_idx } => {
                format!("{} — Pan", track_name(track_idx))
            }
            AutomationTarget::ChannelVolume { channel_idx } => {
                let lbl = if tr { "Ses" } else { "Volume" };
                format!("{} — {lbl}", ch_name(channel_idx))
            }
            AutomationTarget::ChannelPan { channel_idx } => {
                format!("{} — Pan", ch_name(channel_idx))
            }
            AutomationTarget::FxFilterCutoff {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Filtre Kesim" } else { "Filter Cutoff" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxFilterRes {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Filtre Rez" } else { "Filter Res" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxDelayMix {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Delay Islak" } else { "Delay Mix" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxDelayFeedback {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Delay FB" } else { "Delay FB" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxReverbMix {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Reverb Islak" } else { "Reverb Mix" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxReverbRoom {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Reverb Oda" } else { "Reverb Room" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxReverbDamp {
                track_idx,
                slot_idx,
            } => {
                let lbl = if tr { "Reverb Sönüm" } else { "Reverb Damp" };
                format!("{} S{} {lbl}", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxEqLow {
                track_idx,
                slot_idx,
            } => format!("{} S{} EQ Bas", track_name(track_idx), slot_idx + 1),
            AutomationTarget::FxEqMid {
                track_idx,
                slot_idx,
            } => format!("{} S{} EQ Orta", track_name(track_idx), slot_idx + 1),
            AutomationTarget::FxEqLowMid { track_idx, slot_idx } => {
                format!("{} S{} EQ Alt-Orta", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxEqHighMid { track_idx, slot_idx } => {
                format!("{} S{} EQ Üst-Orta", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxCompThreshold { track_idx, slot_idx } => {
                format!("{} S{} Comp Thresh", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxCompRatio { track_idx, slot_idx } => {
                format!("{} S{} Comp Ratio", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxCompMakeup { track_idx, slot_idx } => {
                format!("{} S{} Comp Makeup", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxSatDrive { track_idx, slot_idx } => {
                format!("{} S{} Sat Drive", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxSatMix { track_idx, slot_idx } => {
                format!("{} S{} Sat Mix", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxCrushBits { track_idx, slot_idx } => {
                format!("{} S{} Crush Bits", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxCrushMix { track_idx, slot_idx } => {
                format!("{} S{} Crush Mix", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxChorusRate { track_idx, slot_idx } => {
                format!("{} S{} Chorus Rate", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxChorusDepth { track_idx, slot_idx } => {
                format!("{} S{} Chorus Depth", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxChorusMix { track_idx, slot_idx } => {
                format!("{} S{} Chorus Mix", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxWidenerWidth { track_idx, slot_idx } => {
                format!("{} S{} Widener", track_name(track_idx), slot_idx + 1)
            }
            AutomationTarget::FxEqHigh {
                track_idx,
                slot_idx,
            } => format!("{} S{} EQ Tiz", track_name(track_idx), slot_idx + 1),
        }
    }

    pub fn add_pattern(&mut self, name: Option<String>) -> usize {
        let idx = self.patterns.len();
        let pat_name = name.unwrap_or_else(|| format!("Pattern {}", idx + 1));
        let step_count = self
            .patterns
            .get(self.active_pattern)
            .map(|p| p.step_count)
            .unwrap_or(16);
        self.patterns
            .push(Pattern::new(pat_name, self.channels.len(), step_count));
        self.active_pattern = idx;
        idx
    }

    pub fn clone_active_pattern(&mut self) -> usize {
        let src = self.active_pattern().clone();
        let idx = self.patterns.len();
        let mut cloned = src;
        cloned.name = format!("{} (Copy)", cloned.name);
        self.patterns.push(cloned);
        self.active_pattern = idx;
        idx
    }

    /// FL Studio-style `Split by Channel`: creates one independent pattern for each
    /// channel that has active steps or piano-roll notes in the active pattern.
    pub fn split_active_pattern_by_channel(&mut self) -> Vec<usize> {
        let src = self.active_pattern().clone();
        let ch_count = self.channels.len();
        let mut created = Vec::new();
        for ch_idx in 0..ch_count {
            if self.patterns.len() >= super::MAX_PATTERNS {
                break;
            }
            let has_steps = src
                .step_lanes
                .get(ch_idx)
                .map(|l| l.steps.iter().any(|&s| s))
                .unwrap_or(false);
            let has_notes = src
                .piano_roll
                .get(ch_idx)
                .map(|n| !n.is_empty())
                .unwrap_or(false);
            if !has_steps && !has_notes {
                continue;
            }
            let ch_name = self
                .channels
                .get(ch_idx)
                .map(|c| c.name.as_str())
                .unwrap_or("Ch");
            let mut pat = Pattern::new(
                format!("{} - {ch_name}", src.name),
                ch_count,
                src.step_count,
            );
            if let Some(lane) = src.step_lanes.get(ch_idx) {
                pat.step_lanes[ch_idx] = lane.clone();
            }
            if let Some(notes) = src.piano_roll.get(ch_idx) {
                pat.piano_roll[ch_idx] = notes.clone();
            }
            let idx = self.patterns.len();
            self.patterns.push(pat);
            created.push(idx);
        }
        if let Some(&first) = created.first() {
            self.active_pattern = first;
        }
        created
    }

    /// FL Studio-style `Merge Pattern Clips` (`Ctrl+G`): merges two or more selected
    /// pattern clips into one new combined pattern (converting step-sequencer hits and
    /// piano-roll notes to absolute offsets from the earliest selected clip) and replaces
    /// the original clips with a single merged clip.
    pub fn merge_selected_pattern_clips(
        &mut self,
        selected_ids: &std::collections::HashSet<u64>,
    ) -> Option<usize> {
        if self.patterns.len() >= super::MAX_PATTERNS {
            return None;
        }
        let matching: Vec<super::PlaylistClip> = self
            .playlist
            .clips
            .iter()
            .filter(|c| {
                selected_ids.contains(&c.id)
                    && matches!(c.kind, PlaylistClipKind::Pattern { .. })
            })
            .cloned()
            .collect();
        if matching.len() < 2 {
            return None;
        }
        let min_start = matching.iter().map(|c| c.start_tick).min()?;
        let max_end = matching.iter().map(|c| c.end_tick()).max()?;
        let total_len = max_end.saturating_sub(min_start).max(TICKS_PER_BAR);
        let track_idx = matching.iter().map(|c| c.track_idx).min().unwrap_or(0);
        let ch_count = self.channels.len();

        let mut merged = Pattern::new(
            format!("Merged {}", self.patterns.len() + 1),
            ch_count,
            32,
        );
        for clip in &matching {
            let PlaylistClipKind::Pattern { pattern_idx } = clip.kind else {
                continue;
            };
            let Some(src_pat) = self.patterns.get(pattern_idx) else {
                continue;
            };
            let pat_len = src_pat.length_ticks().max(super::TICKS_PER_STEP);
            let rel_start = clip.start_tick.saturating_sub(min_start);
            let rel_end = rel_start.saturating_add(clip.length_ticks);

            // Convert active step lanes into notes at their exact timeline positions.
            for (ch_idx, lane) in src_pat.step_lanes.iter().enumerate() {
                if ch_idx >= ch_count {
                    break;
                }
                let mut loop_t = 0u32;
                while loop_t < clip.length_ticks {
                    for (s_idx, &active) in lane.steps.iter().enumerate() {
                        if !active {
                            continue;
                        }
                        let off = loop_t.saturating_add(s_idx as u32 * super::TICKS_PER_STEP);
                        if off >= clip.content_offset_ticks && off < clip.content_offset_ticks + clip.length_ticks {
                            let dest_t = rel_start.saturating_add(off - clip.content_offset_ticks);
                            if dest_t < rel_end {
                                merged.piano_roll[ch_idx].push(super::Note {
                                    midi_note: 60,
                                    start_tick: dest_t,
                                    duration_ticks: super::TICKS_PER_STEP,
                                    velocity: lane.velocity_at(s_idx),
                                    slide: false,
                                });
                            }
                        }
                    }
                    loop_t = loop_t.saturating_add(pat_len);
                }
            }

            // Copy piano-roll notes shifted to merged timeline.
            for (ch_idx, notes) in src_pat.piano_roll.iter().enumerate() {
                if ch_idx >= ch_count {
                    break;
                }
                let mut loop_t = 0u32;
                while loop_t < clip.length_ticks {
                    for n in notes {
                        let off = loop_t.saturating_add(n.start_tick);
                        if off >= clip.content_offset_ticks && off < clip.content_offset_ticks + clip.length_ticks {
                            let dest_t = rel_start.saturating_add(off - clip.content_offset_ticks);
                            if dest_t < rel_end {
                                merged.piano_roll[ch_idx].push(super::Note {
                                    midi_note: n.midi_note,
                                    start_tick: dest_t,
                                    duration_ticks: n.duration_ticks,
                                    velocity: n.velocity,
                                    slide: n.slide,
                                });
                            }
                        }
                    }
                    loop_t = loop_t.saturating_add(pat_len);
                }
            }
        }

        let new_pat_idx = self.patterns.len();
        self.patterns.push(merged);
        self.active_pattern = new_pat_idx;

        let remove_ids: std::collections::HashSet<u64> = matching.iter().map(|c| c.id).collect();
        self.playlist.clips.retain(|c| !remove_ids.contains(&c.id));
        self.playlist
            .add_pattern_clip(track_idx, min_start, total_len, new_pat_idx);
        Some(new_pat_idx)
    }

    /// Clones the pattern referenced by `clip_id` into an independent pattern and points only
    /// that clip to the new pattern index.
    pub fn make_unique_pattern_clip(&mut self, clip_id: u64) -> Option<usize> {
        if self.patterns.len() >= super::MAX_PATTERNS {
            return None;
        }
        let pos = self.playlist.clips.iter().position(|c| c.id == clip_id)?;
        let old_idx = match self.playlist.clips[pos].kind {
            PlaylistClipKind::Pattern { pattern_idx } => pattern_idx,
            PlaylistClipKind::Audio { .. } | PlaylistClipKind::Automation { .. } => return None,
        };
        let mut cloned = self.patterns.get(old_idx)?.clone();
        let base = super::playlist::strip_unique_suffix(&cloned.name).to_string();
        let mut n = 2usize;
        let unique_name = loop {
            let candidate = format!("{base} #{n}");
            if !self.patterns.iter().any(|p| p.name == candidate) {
                break candidate;
            }
            n += 1;
        };
        cloned.name = unique_name;
        let new_idx = self.patterns.len();
        self.patterns.push(cloned);
        self.playlist.clips[pos].kind = PlaylistClipKind::Pattern {
            pattern_idx: new_idx,
        };
        Some(new_idx)
    }

    pub fn remove_active_pattern(&mut self) -> bool {
        if self.patterns.len() <= 1 {
            return false;
        }
        let removed = self.active_pattern;
        self.patterns.remove(removed);
        // Update playlist clips referencing patterns
        self.playlist.clips.retain_mut(|clip| match &mut clip.kind {
            PlaylistClipKind::Pattern { pattern_idx } => {
                if *pattern_idx == removed {
                    false
                } else {
                    if *pattern_idx > removed {
                        *pattern_idx -= 1;
                    }
                    true
                }
            }
            PlaylistClipKind::Audio { .. } | PlaylistClipKind::Automation { .. } => true,
        });
        if self.active_pattern >= self.patterns.len() {
            self.active_pattern = self.patterns.len() - 1;
        }
        true
    }

    pub fn ensure_valid(&mut self) {
        self.bpm = if self.bpm.is_finite() {
            self.bpm.clamp(MIN_BPM, MAX_BPM)
        } else {
            DEFAULT_BPM
        };
        self.swing = if self.swing.is_finite() {
            self.swing.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.mixer.ensure_valid();
        if self.patterns.is_empty() {
            self.patterns
                .push(Pattern::new("Pattern 1", self.channels.len(), 16));
        }
        if self.active_pattern >= self.patterns.len() {
            self.active_pattern = self.patterns.len() - 1;
        }
        let ch_count = self.channels.len();
        for ch in &mut self.channels {
            ch.mixer_track = ch.mixer_track.min(MAX_MIXER_TRACKS);
            ch.volume = ch.volume.clamp(0.0, 1.5);
            ch.pan = ch.pan.clamp(-1.0, 1.0);
        }
        for pat in &mut self.patterns {
            pat.ensure_channel_count(ch_count);
        }
        let pat_count = self.patterns.len();
        while self.playlist.tracks.len() < super::MAX_PLAYLIST_TRACKS {
            let idx = self.playlist.tracks.len();
            self.playlist
                .tracks
                .push(super::playlist::PlaylistTrack::new(idx));
        }
        if let Some(first) = self.playlist.tracks.first_mut() {
            first.grouped_with_above = false;
        }
        for track in &mut self.playlist.tracks {
            if let Some(m) = track.mixer_track.as_mut() {
                *m = (*m).min(MAX_MIXER_TRACKS);
            }
        }
        self.playlist.markers.sort_by_key(|m| (m.tick, m.id));
        let max_marker_id = self
            .playlist
            .markers
            .iter()
            .map(|m| m.id)
            .max()
            .unwrap_or(0);
        if self.playlist.next_marker_id <= max_marker_id {
            self.playlist.next_marker_id = max_marker_id.saturating_add(1);
        }
        let max_group_id = self
            .playlist
            .clips
            .iter()
            .filter_map(|c| c.group_id)
            .max()
            .unwrap_or(0);
        if self.playlist.next_group_id <= max_group_id {
            self.playlist.next_group_id = max_group_id.saturating_add(1);
        }
        self.playlist.clips.retain_mut(|c| {
            c.track_idx = c.track_idx.min(self.playlist.tracks.len().saturating_sub(1));
            let clip_len = c.length_ticks.max(1);
            match &mut c.kind {
                PlaylistClipKind::Pattern { pattern_idx } => *pattern_idx < pat_count,
                PlaylistClipKind::Audio {
                    mixer_track,
                    gain,
                    fade_in_ticks,
                    fade_out_ticks,
                    pitch_semitones,
                    stretch_rate,
                    ..
                } => {
                    *mixer_track = (*mixer_track).min(MAX_MIXER_TRACKS);
                    *gain = if gain.is_finite() {
                        gain.clamp(0.0, 4.0)
                    } else {
                        1.0
                    };
                    *pitch_semitones = if pitch_semitones.is_finite() {
                        pitch_semitones.clamp(-24.0, 24.0)
                    } else {
                        0.0
                    };
                    *stretch_rate = if stretch_rate.is_finite() {
                        stretch_rate.clamp(0.25, 4.0)
                    } else {
                        1.0
                    };
                    *fade_in_ticks = (*fade_in_ticks).min(clip_len);
                    *fade_out_ticks = (*fade_out_ticks).min(clip_len);
                    true
                }
                PlaylistClipKind::Automation { target, points, .. } => {
                    let valid_target = match *target {
                        AutomationTarget::MixerVolume { track_idx }
                        | AutomationTarget::MixerPan { track_idx } => track_idx < TOTAL_MIXER_TRACKS,
                        AutomationTarget::ChannelVolume { channel_idx }
                        | AutomationTarget::ChannelPan { channel_idx } => channel_idx < ch_count,
                        AutomationTarget::FxFilterCutoff { track_idx, slot_idx }
                        | AutomationTarget::FxFilterRes { track_idx, slot_idx }
                        | AutomationTarget::FxDelayMix { track_idx, slot_idx }
                        | AutomationTarget::FxDelayFeedback { track_idx, slot_idx }
                        | AutomationTarget::FxReverbMix { track_idx, slot_idx }
                        | AutomationTarget::FxReverbRoom { track_idx, slot_idx }
                        | AutomationTarget::FxReverbDamp { track_idx, slot_idx }
                        | AutomationTarget::FxEqLow { track_idx, slot_idx }
                        | AutomationTarget::FxEqMid { track_idx, slot_idx }
                        | AutomationTarget::FxEqLowMid { track_idx, slot_idx }
                        | AutomationTarget::FxEqHighMid { track_idx, slot_idx }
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
                        | AutomationTarget::FxWidenerWidth { track_idx, slot_idx }
                        | AutomationTarget::FxEqHigh { track_idx, slot_idx } => {
                            track_idx < TOTAL_MIXER_TRACKS && slot_idx < FX_SLOTS_PER_TRACK
                        }
                    };
                    if !valid_target {
                        return false;
                    }
                    for pt in points.iter_mut() {
                        pt.value = if pt.value.is_finite() {
                            pt.value.clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        pt.tension = if pt.tension.is_finite() {
                            pt.tension.clamp(-1.0, 1.0)
                        } else {
                            0.0
                        };
                    }
                    points.sort_by_key(|p| p.tick);
                    if points.is_empty() {
                        let d = target.default_norm();
                        points.push(AutomationPoint {
                            tick: 0,
                            value: d,
                            tension: 0.0,
                        });
                        points.push(AutomationPoint {
                            tick: clip_len,
                            value: d,
                            tension: 0.0,
                        });
                    }
                    true
                }
            }
        });
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let mut snapshot = self.clone();
        if let Some(base_dir) = path.parent() {
            for ch in &mut snapshot.channels {
                if let InstrumentKind::Sampler(smp) = &mut ch.instrument {
                    smp.relative_path = smp
                        .sample_path
                        .as_deref()
                        .and_then(|p| make_relative_path(base_dir, p));
                }
            }
            for clip in &mut snapshot.playlist.clips {
                if let PlaylistClipKind::Audio {
                    sample_path,
                    relative_path,
                    ..
                } = &mut clip.kind
                {
                    *relative_path = sample_path
                        .as_deref()
                        .and_then(|p| make_relative_path(base_dir, p));
                }
            }
        }
        let json = serde_json::to_string_pretty(&snapshot)
            .map_err(|e| format!("Failed to serialize project: {e}"))?;
        std::fs::write(path, json).map_err(|e| format!("Failed to write file: {e}"))
    }

    /// Collects all external samples referenced by Sampler channels and Playlist Audio Clips
    /// into `<target_dir>/samples/`, rewrites paths relatively, and saves `<project_name>.jam`.
    pub fn bundle_to_dir(
        &self,
        target_dir: &Path,
        project_name: &str,
    ) -> Result<(PathBuf, usize), String> {
        let samples_dir = target_dir.join("samples");
        std::fs::create_dir_all(&samples_dir)
            .map_err(|e| format!("Cannot create samples directory: {e}"))?;

        let mut snapshot = self.clone();
        let mut copied: std::collections::HashMap<PathBuf, PathBuf> =
            std::collections::HashMap::new();
        let mut copy_one = |src: &Path| -> Result<PathBuf, String> {
            if let Some(existing) = copied.get(src) {
                return Ok(existing.clone());
            }
            let file_name = src
                .file_name()
                .ok_or_else(|| format!("Invalid sample path: {}", src.display()))?;
            let mut dest = samples_dir.join(file_name);
            let mut suffix = 2usize;
            while dest.exists() && dest != src {
                let stem = src
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "sample".to_string());
                let ext = src
                    .extension()
                    .map(|s| format!(".{}", s.to_string_lossy()))
                    .unwrap_or_default();
                dest = samples_dir.join(format!("{stem}_{suffix}{ext}"));
                suffix += 1;
            }
            if dest != src {
                std::fs::copy(src, &dest)
                    .map_err(|e| format!("Failed to copy {}: {e}", src.display()))?;
            }
            copied.insert(src.to_path_buf(), dest.clone());
            Ok(dest)
        };

        for ch in &mut snapshot.channels {
            if let InstrumentKind::Sampler(smp) = &mut ch.instrument {
                if let Some(src) = smp.sample_path.clone().filter(|p| p.is_file()) {
                    let dest = copy_one(&src)?;
                    smp.relative_path = make_relative_path(target_dir, &dest);
                    smp.sample_path = Some(dest);
                }
            }
        }
        for clip in &mut snapshot.playlist.clips {
            if let PlaylistClipKind::Audio {
                sample_path,
                relative_path,
                ..
            } = &mut clip.kind
            {
                if let Some(src) = sample_path.clone().filter(|p| p.is_file()) {
                    let dest = copy_one(&src)?;
                    *relative_path = make_relative_path(target_dir, &dest);
                    *sample_path = Some(dest);
                }
            }
        }

        let safe_name = project_name.trim().trim_end_matches(".jam");
        let jam_file = target_dir.join(format!(
            "{}.jam",
            if safe_name.is_empty() {
                "jaM_bundle"
            } else {
                safe_name
            }
        ));
        let json = serde_json::to_string_pretty(&snapshot)
            .map_err(|e| format!("Failed to serialize bundled project: {e}"))?;
        std::fs::write(&jam_file, json)
            .map_err(|e| format!("Failed to write bundled .jam: {e}"))?;
        Ok((jam_file, copied.len()))
    }

    /// Bundles the project and all referenced samples into a single portable `.zip` archive.
    pub fn export_zip(&self, zip_path: &Path) -> Result<usize, String> {
        let stem = zip_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "jaM_project".to_string());
        let tmp_root = std::env::temp_dir().join(format!(
            "jam_zip_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let bundle_dir = tmp_root.join(&stem);
        let (_, count) = match self.bundle_to_dir(&bundle_dir, &stem) {
            Ok(res) => res,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp_root);
                return Err(e);
            }
        };

        let abs_zip = if zip_path.is_absolute() {
            zip_path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|d| d.join(zip_path))
                .unwrap_or_else(|_| zip_path.to_path_buf())
        };
        let _ = std::fs::remove_file(&abs_zip);

        #[cfg(not(target_os = "windows"))]
        let status = std::process::Command::new("zip")
            .current_dir(&tmp_root)
            .args(["-r", "-q"])
            .arg(&abs_zip)
            .arg(&stem)
            .status();

        #[cfg(target_os = "windows")]
        let status = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
                    bundle_dir.display(),
                    abs_zip.display()
                ),
            ])
            .status();

        let _ = std::fs::remove_dir_all(&tmp_root);

        match status {
            Ok(st) if st.success() => Ok(count),
            Ok(st) => Err(format!("zip exited with status {st}")),
            Err(e) => Err(format!("Failed to launch zip (install: sudo apt install zip): {e}")),
        }
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let json =
            std::fs::read_to_string(path).map_err(|e| format!("Failed to read file: {e}"))?;
        let mut project: ProjectState =
            serde_json::from_str(&json).map_err(|e| format!("Invalid .jam project file: {e}"))?;
        if let Some(base_dir) = path.parent() {
            for ch in &mut project.channels {
                if let InstrumentKind::Sampler(smp) = &mut ch.instrument {
                    let resolved = resolve_sample_path(
                        base_dir,
                        smp.relative_path.as_deref(),
                        smp.sample_path.as_deref(),
                    );
                    smp.sample_path = resolved;
                    smp.sample_id = None;
                }
            }
            for clip in &mut project.playlist.clips {
                if let PlaylistClipKind::Audio {
                    sample_path,
                    relative_path,
                    sample_id,
                    ..
                } = &mut clip.kind
                {
                    let resolved = resolve_sample_path(
                        base_dir,
                        relative_path.as_deref(),
                        sample_path.as_deref(),
                    );
                    *sample_path = resolved;
                    *sample_id = None;
                }
            }
        }
        project.ensure_valid();
        Ok(project)
    }
}

pub fn make_relative_path(base_dir: &Path, target: &Path) -> Option<PathBuf> {
    let base = if base_dir.is_absolute() {
        base_dir.to_path_buf()
    } else {
        std::fs::canonicalize(base_dir).ok()?
    };
    let tgt = if target.is_absolute() {
        target.to_path_buf()
    } else {
        std::fs::canonicalize(target).ok()?
    };

    let base_comps: Vec<Component<'_>> = base.components().collect();
    let tgt_comps: Vec<Component<'_>> = tgt.components().collect();

    let mut common = 0;
    while common < base_comps.len()
        && common < tgt_comps.len()
        && base_comps[common] == tgt_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return None;
    }

    let mut out = PathBuf::new();
    for comp in &base_comps[common..] {
        if matches!(comp, Component::Normal(_)) {
            out.push("..");
        }
    }
    for comp in &tgt_comps[common..] {
        out.push(comp.as_os_str());
    }
    Some(out)
}

pub fn resolve_sample_path(
    base_dir: &Path,
    relative_path: Option<&Path>,
    fallback_absolute: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(rel) = relative_path {
        let candidate = base_dir.join(rel);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    if let Some(abs) = fallback_absolute {
        if abs.exists() {
            return Some(abs.to_path_buf());
        }
    }
    relative_path
        .map(|rel| base_dir.join(rel))
        .or_else(|| fallback_absolute.map(|p| p.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FxType, Note};

    #[test]
    fn jam_project_save_and_load_round_trip_with_relative_sample_paths() {
        let dir = std::env::temp_dir().join(format!("jam_persist_test_{}", std::process::id()));
        let samples_dir = dir.join("samples");
        std::fs::create_dir_all(&samples_dir).unwrap();
        let fake_wav = samples_dir.join("kick.wav");
        std::fs::write(&fake_wav, b"RIFF").unwrap();
        let jam_path = dir.join("track.jam");

        let mut proj = ProjectState::default_starter();
        proj.bpm = 136.5;
        proj.swing = 0.32;
        proj.mixer.tracks[0].fx_slots[0].fx_type = FxType::Eq3Band;
        proj.mixer.tracks[0].fx_slots[0].eq.low_gain_db = 4.5;
        proj.add_pattern(Some("Drop".to_string()));
        proj.active_pattern_mut().piano_roll[3].push(Note {
            midi_note: 72,
            start_tick: 96,
            duration_ticks: 48,
            velocity: 0.91,
            slide: false,
        });
        let smp_ch = Channel::new_sampler("MyKick", fake_wav.clone(), Some(3), 5);
        proj.add_channel(smp_ch);
        let pc_a = proj
            .playlist
            .add_pattern_clip(1, TICKS_PER_BAR * 2, TICKS_PER_BAR, 1);
        proj.playlist.auto_crossfade = false;
        proj.playlist.tracks[1].grouped_with_above = true;
        proj.playlist.tracks[0].collapsed = true;
        proj.playlist.tracks[2].mute_locked = true;
        let m_id = proj.playlist.add_marker(TICKS_PER_BAR * 2, "Drop");
        let ac_id = proj.playlist.add_audio_clip(
            2,
            0,
            TICKS_PER_BAR,
            Some(fake_wav.clone()),
            Some(3),
            "kick".to_string(),
            5,
        );
        let gid = proj.playlist.group_clips(&[pc_a, ac_id]).unwrap();
        let auto_target = AutomationTarget::FxFilterCutoff {
            track_idx: 0,
            slot_idx: 0,
        };
        let auto_id = proj.playlist.add_automation_clip(
            3,
            0,
            TICKS_PER_BAR * 2,
            auto_target,
            "Master Cutoff".to_string(),
            0.2,
        );
        if let PlaylistClipKind::Automation { points, .. } = &mut proj
            .playlist
            .clips
            .iter_mut()
            .find(|c| c.id == auto_id)
            .unwrap()
            .kind
        {
            points[0].tension = 0.4;
            points[1].value = 0.9;
        }
        if let PlaylistClipKind::Audio {
            gain,
            fade_in_ticks,
            fade_out_ticks,
            pitch_semitones,
            stretch_rate,
            reverse,
            ..
        } = &mut proj
            .playlist
            .clips
            .iter_mut()
            .find(|c| c.id == ac_id)
            .unwrap()
            .kind
        {
            *gain = 1.45;
            *fade_in_ticks = 48;
            *fade_out_ticks = 96;
            *pitch_semitones = -3.5;
            *stretch_rate = 1.25;
            *reverse = true;
        }

        proj.save_to_file(&jam_path).unwrap();
        let raw = std::fs::read_to_string(&jam_path).unwrap();
        assert!(raw.contains("samples/kick.wav"), "Expected relative path in .jam JSON");

        let loaded = ProjectState::load_from_file(&jam_path).unwrap();
        assert!((loaded.bpm - 136.5).abs() < 1e-4);
        assert!((loaded.swing - 0.32).abs() < 1e-4);
        assert_eq!(loaded.patterns.len(), 2);
        assert_eq!(loaded.patterns[1].name, "Drop");
        assert_eq!(loaded.mixer.tracks[0].fx_slots[0].fx_type, FxType::Eq3Band);
        assert!((loaded.mixer.tracks[0].fx_slots[0].eq.low_gain_db - 4.5).abs() < 1e-4);
        assert!(!loaded.playlist.auto_crossfade);
        assert!(loaded.playlist.tracks[1].grouped_with_above);
        assert!(loaded.playlist.tracks[0].collapsed);
        assert!(loaded.playlist.tracks[2].mute_locked);
        assert_eq!(loaded.playlist.markers.len(), 1);
        assert_eq!(loaded.playlist.markers[0].id, m_id);
        assert_eq!(loaded.playlist.markers[0].name, "Drop");
        let loaded_ac = loaded
            .playlist
            .clips
            .iter()
            .find(|c| c.id == ac_id)
            .unwrap();
        assert_eq!(loaded_ac.group_id, Some(gid));
        let loaded_auto = loaded
            .playlist
            .clips
            .iter()
            .find(|c| c.id == auto_id)
            .unwrap();
        if let PlaylistClipKind::Automation {
            target,
            name,
            points,
        } = &loaded_auto.kind
        {
            assert_eq!(*target, auto_target);
            assert_eq!(name, "Master Cutoff");
            assert_eq!(points.len(), 2);
            assert!((points[0].tension - 0.4).abs() < 1e-4);
            assert!((points[1].value - 0.9).abs() < 1e-4);
        } else {
            panic!("Expected automation clip round-trip");
        }
        if let PlaylistClipKind::Audio {
            sample_id,
            gain,
            fade_in_ticks,
            fade_out_ticks,
            pitch_semitones,
            stretch_rate,
            reverse,
            ..
        } = &loaded_ac.kind
        {
            assert_eq!(*sample_id, None);
            assert!((*gain - 1.45).abs() < 1e-4);
            assert_eq!(*fade_in_ticks, 48);
            assert_eq!(*fade_out_ticks, 96);
            assert!((*pitch_semitones + 3.5).abs() < 1e-4);
            assert!((*stretch_rate - 1.25).abs() < 1e-4);
            assert!(*reverse);
        } else {
            panic!("Expected audio clip round-trip");
        }
        if let InstrumentKind::Sampler(smp) = &loaded.channels[4].instrument {
            assert_eq!(smp.sample_id, None);
            assert!(smp.sample_path.as_deref().unwrap().ends_with("samples/kick.wav"));
        } else {
            panic!("Expected sampler channel at index 4");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn make_unique_pattern_clip_clones_independently() {
        let mut proj = ProjectState::default_starter();
        let c0 = proj.playlist.clips[0].id;
        let c1 = proj.playlist.clips[1].id;
        let new_pat_idx = proj
            .make_unique_pattern_clip(c1)
            .expect("Should clone pattern clip");
        assert_eq!(new_pat_idx, 1);
        assert_eq!(proj.patterns.len(), 2);
        assert_eq!(proj.patterns[1].name, "Pattern 1 #2");

        // Mutating the unique pattern does not touch Pattern 0
        proj.patterns[1].step_lanes[0].set_step(0, false);
        assert!(proj.patterns[0].step_lanes[0].is_active(0));

        match proj.playlist.clips.iter().find(|c| c.id == c0).unwrap().kind {
            PlaylistClipKind::Pattern { pattern_idx } => assert_eq!(pattern_idx, 0),
            _ => panic!(),
        }
        match proj.playlist.clips.iter().find(|c| c.id == c1).unwrap().kind {
            PlaylistClipKind::Pattern { pattern_idx } => assert_eq!(pattern_idx, 1),
            _ => panic!(),
        }
    }

    #[test]
    fn split_active_pattern_by_channel_creates_one_pattern_per_active_channel() {
        let mut proj = ProjectState::default_starter();
        let created = proj.split_active_pattern_by_channel();
        // Starter Pattern 1 has 4 active channels (Kick, Snare, Hi-Hat, Lead Synth).
        assert_eq!(created.len(), 4);
        assert_eq!(proj.patterns.len(), 5);
        assert!(proj.patterns[created[0]].name.contains("Kick"));
        assert!(proj.patterns[created[0]].step_lanes[0].steps.iter().any(|&s| s));
        assert!(!proj.patterns[created[0]].step_lanes[1].steps.iter().any(|&s| s));
    }
}
