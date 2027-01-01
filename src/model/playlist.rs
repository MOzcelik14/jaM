use super::{MAX_PLAYLIST_TRACKS, TICKS_PER_BAR};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const TRACK_PALETTE: [[u8; 3]; 6] = [
    [255, 140, 42],  // Orange
    [45, 212, 191],  // Teal
    [96, 165, 250],  // Blue
    [167, 139, 250], // Violet
    [238, 96, 85],   // Coral
    [245, 158, 11],  // Amber
];

fn default_track_color() -> [u8; 3] {
    TRACK_PALETTE[0]
}

fn default_true() -> bool {
    true
}

fn default_one() -> u64 {
    1
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_marker_color() -> [u8; 3] {
    TRACK_PALETTE[5]
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistMarker {
    pub id: u64,
    pub tick: u32,
    pub name: String,
    #[serde(default = "default_marker_color")]
    pub color: [u8; 3],
}

impl PlaylistMarker {
    pub fn cycle_color(&mut self) {
        let cur = TRACK_PALETTE
            .iter()
            .position(|&c| c == self.color)
            .unwrap_or(0);
        self.color = TRACK_PALETTE[(cur + 1) % TRACK_PALETTE.len()];
    }
}

/// Strips a trailing `" #<digits>"` suffix so Make Unique names don't nest (`Stem #2 #3`).
pub(super) fn strip_unique_suffix(name: &str) -> &str {
    if let Some((prefix, tail)) = name.rsplit_once(" #") {
        if !prefix.is_empty() && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return prefix;
        }
    }
    name
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaylistTrack {
    pub name: String,
    #[serde(default = "default_track_color")]
    pub color: [u8; 3],
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub mute_locked: bool,
    #[serde(default)]
    pub grouped_with_above: bool,
    #[serde(default)]
    pub collapsed: bool,
    /// Optional Mixer Insert routing override for Audio Clips on this track.
    #[serde(default)]
    pub mixer_track: Option<usize>,
}

impl PlaylistTrack {
    pub fn new(index: usize) -> Self {
        Self {
            name: format!("Track {}", index + 1),
            color: TRACK_PALETTE[index % TRACK_PALETTE.len()],
            mute: false,
            solo: false,
            mute_locked: false,
            grouped_with_above: false,
            collapsed: false,
            mixer_track: None,
        }
    }

    pub fn cycle_color(&mut self) {
        let cur = TRACK_PALETTE
            .iter()
            .position(|&c| c == self.color)
            .unwrap_or(0);
        self.color = TRACK_PALETTE[(cur + 1) % TRACK_PALETTE.len()];
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AutomationTarget {
    MixerVolume { track_idx: usize },
    MixerPan { track_idx: usize },
    ChannelVolume { channel_idx: usize },
    ChannelPan { channel_idx: usize },
    FxFilterCutoff { track_idx: usize, slot_idx: usize },
    FxFilterRes { track_idx: usize, slot_idx: usize },
    FxDelayMix { track_idx: usize, slot_idx: usize },
    FxDelayFeedback { track_idx: usize, slot_idx: usize },
    FxReverbMix { track_idx: usize, slot_idx: usize },
    FxReverbRoom { track_idx: usize, slot_idx: usize },
    FxReverbDamp { track_idx: usize, slot_idx: usize },
    FxEqLow { track_idx: usize, slot_idx: usize },
    FxEqLowMid { track_idx: usize, slot_idx: usize },
    FxEqMid { track_idx: usize, slot_idx: usize },
    FxEqHighMid { track_idx: usize, slot_idx: usize },
    FxEqHigh { track_idx: usize, slot_idx: usize },
    FxCompThreshold { track_idx: usize, slot_idx: usize },
    FxCompRatio { track_idx: usize, slot_idx: usize },
    FxCompMakeup { track_idx: usize, slot_idx: usize },
    FxSatDrive { track_idx: usize, slot_idx: usize },
    FxSatMix { track_idx: usize, slot_idx: usize },
    FxCrushBits { track_idx: usize, slot_idx: usize },
    FxCrushMix { track_idx: usize, slot_idx: usize },
    FxChorusRate { track_idx: usize, slot_idx: usize },
    FxChorusDepth { track_idx: usize, slot_idx: usize },
    FxChorusMix { track_idx: usize, slot_idx: usize },
    FxWidenerWidth { track_idx: usize, slot_idx: usize },
}

impl AutomationTarget {
    pub fn norm_to_param(self, norm: f32) -> f32 {
        let n = if norm.is_finite() {
            norm.clamp(0.0, 1.0)
        } else {
            self.default_norm()
        };
        match self {
            Self::MixerVolume { .. } | Self::ChannelVolume { .. } => n * 1.5,
            Self::MixerPan { .. } | Self::ChannelPan { .. } => n * 2.0 - 1.0,
            Self::FxFilterCutoff { .. } => 40.0 * (14000.0_f32 / 40.0).powf(n),
            Self::FxFilterRes { .. } => 0.5 + n * 7.5,
            Self::FxDelayMix { .. }
            | Self::FxReverbMix { .. }
            | Self::FxSatMix { .. }
            | Self::FxCrushMix { .. }
            | Self::FxChorusDepth { .. }
            | Self::FxChorusMix { .. } => n,
            Self::FxDelayFeedback { .. } => n * 0.9,
            Self::FxReverbRoom { .. } => 0.05 + n * 0.9,
            Self::FxReverbDamp { .. } => n * 0.92,
            Self::FxEqLow { .. }
            | Self::FxEqLowMid { .. }
            | Self::FxEqMid { .. }
            | Self::FxEqHighMid { .. }
            | Self::FxEqHigh { .. } => -15.0 + n * 30.0,
            Self::FxCompThreshold { .. } => -48.0 + n * 48.0,
            Self::FxCompRatio { .. } => 1.0 + n * 19.0,
            Self::FxCompMakeup { .. } => -12.0 + n * 36.0,
            Self::FxSatDrive { .. } => 1.0 + n * 9.0,
            Self::FxCrushBits { .. } => 2.0 + n * 14.0,
            Self::FxChorusRate { .. } => 0.1 + n * 5.9,
            Self::FxWidenerWidth { .. } => n * 2.5,
        }
    }

    pub fn param_to_norm(self, param: f32) -> f32 {
        let p = if param.is_finite() { param } else { 0.0 };
        match self {
            Self::MixerVolume { .. } | Self::ChannelVolume { .. } => (p / 1.5).clamp(0.0, 1.0),
            Self::MixerPan { .. } | Self::ChannelPan { .. } => ((p + 1.0) * 0.5).clamp(0.0, 1.0),
            Self::FxFilterCutoff { .. } => {
                let ratio = (p.clamp(40.0, 14000.0) / 40.0).ln() / (14000.0_f32 / 40.0).ln();
                ratio.clamp(0.0, 1.0)
            }
            Self::FxFilterRes { .. } => ((p - 0.5) / 7.5).clamp(0.0, 1.0),
            Self::FxDelayMix { .. }
            | Self::FxReverbMix { .. }
            | Self::FxSatMix { .. }
            | Self::FxCrushMix { .. }
            | Self::FxChorusDepth { .. }
            | Self::FxChorusMix { .. } => p.clamp(0.0, 1.0),
            Self::FxDelayFeedback { .. } => (p / 0.9).clamp(0.0, 1.0),
            Self::FxReverbRoom { .. } => ((p - 0.05) / 0.9).clamp(0.0, 1.0),
            Self::FxReverbDamp { .. } => (p / 0.92).clamp(0.0, 1.0),
            Self::FxEqLow { .. }
            | Self::FxEqLowMid { .. }
            | Self::FxEqMid { .. }
            | Self::FxEqHighMid { .. }
            | Self::FxEqHigh { .. } => ((p + 15.0) / 30.0).clamp(0.0, 1.0),
            Self::FxCompThreshold { .. } => ((p + 48.0) / 48.0).clamp(0.0, 1.0),
            Self::FxCompRatio { .. } => ((p - 1.0) / 19.0).clamp(0.0, 1.0),
            Self::FxCompMakeup { .. } => ((p + 12.0) / 36.0).clamp(0.0, 1.0),
            Self::FxSatDrive { .. } => ((p - 1.0) / 9.0).clamp(0.0, 1.0),
            Self::FxCrushBits { .. } => ((p - 2.0) / 14.0).clamp(0.0, 1.0),
            Self::FxChorusRate { .. } => ((p - 0.1) / 5.9).clamp(0.0, 1.0),
            Self::FxWidenerWidth { .. } => (p / 2.5).clamp(0.0, 1.0),
        }
    }

    pub fn default_norm(self) -> f32 {
        match self {
            Self::MixerVolume { track_idx: 0 } => 0.9 / 1.5,
            Self::MixerVolume { .. } => 1.0 / 1.5,
            Self::ChannelVolume { .. } => 0.8 / 1.5,
            Self::MixerPan { .. }
            | Self::ChannelPan { .. }
            | Self::FxEqLow { .. }
            | Self::FxEqLowMid { .. }
            | Self::FxEqMid { .. }
            | Self::FxEqHighMid { .. }
            | Self::FxEqHigh { .. } => 0.5,
            Self::FxFilterCutoff { .. } => self.param_to_norm(2200.0),
            Self::FxFilterRes { .. } => self.param_to_norm(1.0),
            Self::FxDelayMix { .. } | Self::FxReverbMix { .. } => 0.3,
            Self::FxDelayFeedback { .. } => 0.4,
            Self::FxReverbRoom { .. } => 0.5,
            Self::FxReverbDamp { .. } => 0.4,
            Self::FxCompThreshold { .. } => self.param_to_norm(-12.0),
            Self::FxCompRatio { .. } => self.param_to_norm(4.0),
            Self::FxCompMakeup { .. } => self.param_to_norm(0.0),
            Self::FxSatDrive { .. } => self.param_to_norm(2.0),
            Self::FxSatMix { .. } => 0.5,
            Self::FxCrushBits { .. } => self.param_to_norm(8.0),
            Self::FxCrushMix { .. } => 0.5,
            Self::FxChorusRate { .. } => self.param_to_norm(1.0),
            Self::FxChorusDepth { .. } => 0.5,
            Self::FxChorusMix { .. } => 0.4,
            Self::FxWidenerWidth { .. } => self.param_to_norm(1.0),
        }
    }

    pub fn format_value(self, norm: f32) -> String {
        let p = self.norm_to_param(norm);
        match self {
            Self::MixerVolume { .. } | Self::ChannelVolume { .. } => {
                format!("{:.0}%", p * 100.0)
            }
            Self::MixerPan { .. } | Self::ChannelPan { .. } => format!("{p:+.2}"),
            Self::FxFilterCutoff { .. } => {
                if p >= 1000.0 {
                    format!("{:.2} kHz", p / 1000.0)
                } else {
                    format!("{p:.0} Hz")
                }
            }
            Self::FxFilterRes { .. } => format!("Q {p:.2}"),
            Self::FxDelayMix { .. }
            | Self::FxDelayFeedback { .. }
            | Self::FxReverbMix { .. }
            | Self::FxReverbRoom { .. }
            | Self::FxReverbDamp { .. }
            | Self::FxSatMix { .. }
            | Self::FxCrushMix { .. }
            | Self::FxChorusDepth { .. }
            | Self::FxChorusMix { .. } => format!("{:.0}%", p * 100.0),
            Self::FxEqLow { .. }
            | Self::FxEqLowMid { .. }
            | Self::FxEqMid { .. }
            | Self::FxEqHighMid { .. }
            | Self::FxEqHigh { .. }
            | Self::FxCompThreshold { .. }
            | Self::FxCompMakeup { .. } => format!("{p:+.1} dB"),
            Self::FxCompRatio { .. } => format!("{p:.1}:1"),
            Self::FxSatDrive { .. } => format!("{p:.1}x"),
            Self::FxCrushBits { .. } => format!("{p:.1} bit"),
            Self::FxChorusRate { .. } => format!("{p:.2} Hz"),
            Self::FxWidenerWidth { .. } => format!("{:.0}%", p * 100.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutomationPoint {
    pub tick: u32,
    pub value: f32,
    #[serde(default)]
    pub tension: f32,
}

/// Evaluates a piecewise curve of sorted `AutomationPoint`s at `local_tick`, returning `[0.0, 1.0]`.
#[inline]
pub fn eval_automation_curve(points: &[AutomationPoint], local_tick: f64) -> f32 {
    if points.is_empty() {
        return 0.5;
    }
    if local_tick <= points[0].tick as f64 {
        return points[0].value.clamp(0.0, 1.0);
    }
    let last = &points[points.len() - 1];
    if local_tick >= last.tick as f64 {
        return last.value.clamp(0.0, 1.0);
    }
    for i in 0..points.len() - 1 {
        let a = &points[i];
        let b = &points[i + 1];
        if local_tick >= a.tick as f64 && local_tick <= b.tick as f64 {
            let span = (b.tick as f64 - a.tick as f64).max(1e-6);
            let t = ((local_tick - a.tick as f64) / span).clamp(0.0, 1.0) as f32;
            let tens = a.tension.clamp(-1.0, 1.0);
            let curved_t = if tens.abs() < 1e-4 {
                t
            } else {
                let exp = 2.0_f32.powf(tens * 3.0);
                t.powf(exp)
            };
            return (a.value + (b.value - a.value) * curved_t).clamp(0.0, 1.0);
        }
    }
    last.value.clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StretchMode {
    /// Classic tape/vinyl resampling: zero artifacts, pitch shifts naturally with tempo.
    #[default]
    Resample,
    /// Pitch-preserving granular WSOLA time-stretch.
    Wsola,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum PlaylistClipKind {
    Pattern {
        pattern_idx: usize,
    },
    Audio {
        sample_path: Option<PathBuf>,
        relative_path: Option<PathBuf>,
        #[serde(skip)]
        sample_id: Option<usize>,
        sample_name: String,
        mixer_track: usize,
        gain: f32,
        #[serde(default)]
        fade_in_ticks: u32,
        #[serde(default)]
        fade_out_ticks: u32,
        #[serde(default)]
        pitch_semitones: f32,
        #[serde(default)]
        reverse: bool,
        #[serde(default = "default_one_f32")]
        stretch_rate: f32,
        #[serde(default)]
        stretch_mode: StretchMode,
    },
    Automation {
        target: AutomationTarget,
        #[serde(default)]
        name: String,
        points: Vec<AutomationPoint>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaylistClip {
    pub id: u64,
    pub track_idx: usize,
    pub start_tick: u32,
    pub length_ticks: u32,
    #[serde(default)]
    pub content_offset_ticks: u32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub group_id: Option<u64>,
    pub kind: PlaylistClipKind,
}

impl PlaylistClip {
    pub fn end_tick(&self) -> u32 {
        self.start_tick.saturating_add(self.length_ticks.max(1))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Playlist {
    pub tracks: Vec<PlaylistTrack>,
    pub clips: Vec<PlaylistClip>,
    pub loop_enabled: bool,
    pub loop_start_tick: u32,
    pub loop_end_tick: u32,
    #[serde(default = "default_true")]
    pub auto_crossfade: bool,
    #[serde(default)]
    pub markers: Vec<PlaylistMarker>,
    #[serde(default = "default_one")]
    pub next_marker_id: u64,
    #[serde(default = "default_one")]
    pub next_group_id: u64,
    pub next_clip_id: u64,
}

impl Default for Playlist {
    fn default() -> Self {
        let tracks = (0..MAX_PLAYLIST_TRACKS).map(PlaylistTrack::new).collect();
        Self {
            tracks,
            clips: Vec::new(),
            loop_enabled: false,
            loop_start_tick: 0,
            loop_end_tick: TICKS_PER_BAR * 4,
            auto_crossfade: true,
            markers: Vec::new(),
            next_marker_id: 1,
            next_group_id: 1,
            next_clip_id: 1,
        }
    }
}

impl Playlist {
    pub fn alloc_clip_id(&mut self) -> u64 {
        let id = self.next_clip_id;
        self.next_clip_id = self.next_clip_id.saturating_add(1).max(1);
        id
    }

    pub fn alloc_marker_id(&mut self) -> u64 {
        let id = self.next_marker_id;
        self.next_marker_id = self.next_marker_id.saturating_add(1).max(1);
        id
    }

    pub fn alloc_group_id(&mut self) -> u64 {
        let id = self.next_group_id;
        self.next_group_id = self.next_group_id.saturating_add(1).max(1);
        id
    }

    pub fn track_group_parent(&self, track_idx: usize) -> Option<usize> {
        if track_idx == 0 || !self.tracks.get(track_idx)?.grouped_with_above {
            return None;
        }
        let mut p = track_idx;
        while p > 0 {
            p -= 1;
            if !self.tracks[p].grouped_with_above {
                return Some(p);
            }
        }
        None
    }

    pub fn track_has_children(&self, track_idx: usize) -> bool {
        let Some(t) = self.tracks.get(track_idx) else {
            return false;
        };
        !t.grouped_with_above
            && self
                .tracks
                .get(track_idx + 1)
                .map(|c| c.grouped_with_above)
                .unwrap_or(false)
    }

    pub fn track_child_count(&self, track_idx: usize) -> usize {
        let Some(t) = self.tracks.get(track_idx) else {
            return 0;
        };
        if t.grouped_with_above {
            return 0;
        }
        let mut count = 0usize;
        let mut i = track_idx + 1;
        while i < self.tracks.len() && self.tracks[i].grouped_with_above {
            count += 1;
            i += 1;
        }
        count
    }

    pub fn visible_tracks(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.tracks.len());
        let mut cur_collapsed = false;
        for (idx, tr) in self.tracks.iter().enumerate() {
            if tr.grouped_with_above && idx > 0 {
                if !cur_collapsed {
                    out.push(idx);
                }
            } else {
                cur_collapsed = tr.collapsed;
                out.push(idx);
            }
        }
        out
    }

    pub fn is_track_audible(&self, track_idx: usize) -> bool {
        let Some(track) = self.tracks.get(track_idx) else {
            return false;
        };
        let (parent_mute, parent_solo) = self
            .track_group_parent(track_idx)
            .and_then(|p| self.tracks.get(p))
            .map(|p| (p.mute, p.solo))
            .unwrap_or((false, false));

        let eff_mute = track.mute || (!track.mute_locked && parent_mute);
        if eff_mute {
            return false;
        }
        let any_solo = self.tracks.iter().any(|t| t.solo);
        let eff_solo = track.solo || parent_solo;
        if any_solo && !eff_solo && !track.mute_locked {
            return false;
        }
        true
    }

    pub fn add_marker(&mut self, tick: u32, name: impl Into<String>) -> u64 {
        let id = self.alloc_marker_id();
        let color = TRACK_PALETTE[(self.markers.len() + 5) % TRACK_PALETTE.len()];
        self.markers.push(PlaylistMarker {
            id,
            tick,
            name: name.into(),
            color,
        });
        self.markers.sort_by_key(|m| (m.tick, m.id));
        id
    }

    pub fn remove_marker(&mut self, marker_id: u64) -> bool {
        let before = self.markers.len();
        self.markers.retain(|m| m.id != marker_id);
        self.markers.len() != before
    }

    pub fn move_marker(&mut self, marker_id: u64, new_tick: u32) -> bool {
        let Some(m) = self.markers.iter_mut().find(|m| m.id == marker_id) else {
            return false;
        };
        if m.tick == new_tick {
            return false;
        }
        m.tick = new_tick;
        self.markers.sort_by_key(|m| (m.tick, m.id));
        true
    }

    pub fn marker_span_ticks(&self, marker_id: u64) -> Option<(u32, u32)> {
        let m = self.markers.iter().find(|m| m.id == marker_id)?;
        let next = self
            .markers
            .iter()
            .filter(|o| o.tick > m.tick)
            .map(|o| o.tick)
            .min()
            .unwrap_or_else(|| self.song_end_tick().max(m.tick.saturating_add(TICKS_PER_BAR)));
        Some((m.tick, next.max(m.tick.saturating_add(TICKS_PER_BAR))))
    }

    pub fn group_clips(&mut self, clip_ids: &[u64]) -> Option<u64> {
        let count = self.clips.iter().filter(|c| clip_ids.contains(&c.id)).count();
        if count < 2 {
            return None;
        }
        let gid = self.alloc_group_id();
        for c in &mut self.clips {
            if clip_ids.contains(&c.id) {
                c.group_id = Some(gid);
            }
        }
        self.cleanup_singleton_groups();
        Some(gid)
    }

    pub fn ungroup_clips(&mut self, clip_ids: &[u64]) -> bool {
        let mut changed = false;
        for c in &mut self.clips {
            if clip_ids.contains(&c.id) && c.group_id.is_some() {
                c.group_id = None;
                changed = true;
            }
        }
        if changed {
            self.cleanup_singleton_groups();
        }
        changed
    }

    fn cleanup_singleton_groups(&mut self) {
        let mut counts = std::collections::HashMap::<u64, usize>::new();
        for c in &self.clips {
            if let Some(g) = c.group_id {
                *counts.entry(g).or_insert(0) += 1;
            }
        }
        for c in &mut self.clips {
            if let Some(g) = c.group_id {
                if counts.get(&g).copied().unwrap_or(0) < 2 {
                    c.group_id = None;
                }
            }
        }
    }

    pub fn expand_selection_with_groups(
        &self,
        selected: &std::collections::HashSet<u64>,
    ) -> std::collections::HashSet<u64> {
        let mut out = selected.clone();
        let gids: std::collections::HashSet<u64> = self
            .clips
            .iter()
            .filter(|c| selected.contains(&c.id))
            .filter_map(|c| c.group_id)
            .collect();
        if !gids.is_empty() {
            for c in &self.clips {
                if let Some(g) = c.group_id {
                    if gids.contains(&g) {
                        out.insert(c.id);
                    }
                }
            }
        }
        out
    }

    /// Inserts empty timeline space at `start_tick`, splitting straddling clips and shifting
    /// subsequent clips and markers forward by `length_ticks`.
    pub fn insert_space(&mut self, start_tick: u32, length_ticks: u32) -> bool {
        if length_ticks == 0 {
            return false;
        }
        let straddlers: Vec<u64> = self
            .clips
            .iter()
            .filter(|c| {
                c.start_tick < start_tick
                    && c.end_tick() > start_tick
                    && start_tick >= c.start_tick.saturating_add(6)
                    && start_tick.saturating_add(6) <= c.end_tick()
            })
            .map(|c| c.id)
            .collect();
        for cid in straddlers {
            let _ = self.slice_clip(cid, start_tick);
        }
        for c in &mut self.clips {
            if c.start_tick >= start_tick {
                c.start_tick = c.start_tick.saturating_add(length_ticks);
            }
        }
        for m in &mut self.markers {
            if m.tick >= start_tick {
                m.tick = m.tick.saturating_add(length_ticks);
            }
        }
        self.markers.sort_by_key(|m| (m.tick, m.id));
        true
    }

    /// Removes timeline interval `[start_tick, end_tick)`, trimming/splitting overlapping clips
    /// and pulling subsequent clips and markers left by `end_tick - start_tick`.
    pub fn delete_space(&mut self, start_tick: u32, end_tick: u32) -> bool {
        if end_tick <= start_tick {
            return false;
        }
        let span = end_tick - start_tick;

        // First split clips that completely straddle [start_tick, end_tick].
        let mut to_add = Vec::new();
        for c in &mut self.clips {
            let c_end = c.end_tick();
            if c.start_tick < start_tick && c_end > end_tick {
                let left_len = start_tick - c.start_tick;
                let right_len = c_end - end_tick;
                let cut_offset = end_tick - c.start_tick;
                let mut right_kind = c.kind.clone();
                if let PlaylistClipKind::Audio {
                    fade_in_ticks,
                    fade_out_ticks,
                    ..
                } = &mut c.kind
                {
                    *fade_in_ticks = (*fade_in_ticks).min(left_len);
                    *fade_out_ticks = 0;
                }
                if let PlaylistClipKind::Audio {
                    fade_in_ticks,
                    fade_out_ticks,
                    ..
                } = &mut right_kind
                {
                    *fade_in_ticks = 0;
                    *fade_out_ticks = (*fade_out_ticks).min(right_len);
                }
                let orig_offset = c.content_offset_ticks;
                let track_idx = c.track_idx;
                let muted = c.muted;
                let group_id = c.group_id;
                c.length_ticks = left_len;
                to_add.push((
                    track_idx,
                    start_tick,
                    right_len,
                    orig_offset.saturating_add(cut_offset),
                    muted,
                    group_id,
                    right_kind,
                ));
            }
        }
        // Now retain/trim/shift remaining clips (split right-halves are appended AFTER
        // so retain_mut doesn't treat them as inside [start_tick, end_tick)).
        self.clips.retain_mut(|c| {
            let c_end = c.end_tick();
            if c.start_tick >= start_tick && c_end <= end_tick {
                false
            } else if c.start_tick >= end_tick {
                c.start_tick = c.start_tick.saturating_sub(span);
                true
            } else if c.start_tick < start_tick && c_end > start_tick {
                let new_len = start_tick - c.start_tick;
                if new_len < 6 {
                    return false;
                }
                c.length_ticks = new_len;
                if let PlaylistClipKind::Audio {
                    fade_in_ticks,
                    fade_out_ticks,
                    ..
                } = &mut c.kind
                {
                    *fade_in_ticks = (*fade_in_ticks).min(new_len);
                    *fade_out_ticks = (*fade_out_ticks).min(new_len);
                }
                true
            } else if c.start_tick >= start_tick && c.start_tick < end_tick && c_end > end_tick {
                let cut = end_tick - c.start_tick;
                let new_len = c.length_ticks.saturating_sub(cut);
                if new_len < 6 {
                    return false;
                }
                c.content_offset_ticks = c.content_offset_ticks.saturating_add(cut);
                c.length_ticks = new_len;
                c.start_tick = start_tick;
                if let PlaylistClipKind::Audio {
                    fade_in_ticks,
                    fade_out_ticks,
                    ..
                } = &mut c.kind
                {
                    *fade_in_ticks = (*fade_in_ticks).min(new_len);
                    *fade_out_ticks = (*fade_out_ticks).min(new_len);
                }
                true
            } else {
                true
            }
        });

        for (track_idx, st, len, offset, muted, group_id, kind) in to_add {
            let id = self.alloc_clip_id();
            self.clips.push(PlaylistClip {
                id,
                track_idx,
                start_tick: st,
                length_ticks: len,
                content_offset_ticks: offset,
                muted,
                group_id,
                kind,
            });
        }

        self.cleanup_singleton_groups();
        self.markers
            .retain(|m| !(m.tick > start_tick && m.tick < end_tick));
        for m in &mut self.markers {
            if m.tick >= end_tick {
                m.tick = m.tick.saturating_sub(span);
            }
        }
        self.markers.sort_by_key(|m| (m.tick, m.id));
        true
    }

    pub fn add_pattern_clip(
        &mut self,
        track_idx: usize,
        start_tick: u32,
        length_ticks: u32,
        pattern_idx: usize,
    ) -> u64 {
        let id = self.alloc_clip_id();
        self.clips.push(PlaylistClip {
            id,
            track_idx: track_idx.min(self.tracks.len().saturating_sub(1)),
            start_tick,
            length_ticks: length_ticks.max(24),
            content_offset_ticks: 0,
            muted: false,
            group_id: None,
            kind: PlaylistClipKind::Pattern { pattern_idx },
        });
        id
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_audio_clip(
        &mut self,
        track_idx: usize,
        start_tick: u32,
        length_ticks: u32,
        sample_path: Option<PathBuf>,
        sample_id: Option<usize>,
        sample_name: String,
        mixer_track: usize,
    ) -> u64 {
        let id = self.alloc_clip_id();
        self.clips.push(PlaylistClip {
            id,
            track_idx: track_idx.min(self.tracks.len().saturating_sub(1)),
            start_tick,
            length_ticks: length_ticks.max(24),
            content_offset_ticks: 0,
            muted: false,
            group_id: None,
            kind: PlaylistClipKind::Audio {
                sample_path,
                relative_path: None,
                sample_id,
                sample_name,
                mixer_track,
                gain: 1.0,
                fade_in_ticks: 0,
                fade_out_ticks: 0,
                pitch_semitones: 0.0,
                reverse: false,
                stretch_rate: 1.0,
                stretch_mode: StretchMode::default(),
            },
        });
        id
    }

    pub fn add_automation_clip(
        &mut self,
        track_idx: usize,
        start_tick: u32,
        length_ticks: u32,
        target: AutomationTarget,
        name: String,
        initial_norm: f32,
    ) -> u64 {
        let id = self.alloc_clip_id();
        let len = length_ticks.max(24);
        let val = initial_norm.clamp(0.0, 1.0);
        self.clips.push(PlaylistClip {
            id,
            track_idx: track_idx.min(self.tracks.len().saturating_sub(1)),
            start_tick,
            length_ticks: len,
            content_offset_ticks: 0,
            muted: false,
            group_id: None,
            kind: PlaylistClipKind::Automation {
                target,
                name,
                points: vec![
                    AutomationPoint {
                        tick: 0,
                        value: val,
                        tension: 0.0,
                    },
                    AutomationPoint {
                        tick: len,
                        value: val,
                        tension: 0.0,
                    },
                ],
            },
        });
        id
    }

    pub fn find_free_track_for_automation(&self, start_tick: u32, end_tick: u32) -> usize {
        for tr_idx in 0..self.tracks.len() {
            let overlaps = self.clips.iter().any(|c| {
                c.track_idx == tr_idx && start_tick < c.end_tick() && end_tick > c.start_tick
            });
            if !overlaps {
                return tr_idx;
            }
        }
        self.tracks.len().saturating_sub(1)
    }

    /// Splits a clip into two contiguous clips at `slice_tick`, preserving audio/pattern continuity.
    pub fn slice_clip(&mut self, clip_id: u64, slice_tick: u32) -> Option<u64> {
        let pos = self.clips.iter().position(|c| c.id == clip_id)?;
        let orig = self.clips[pos].clone();
        let end = orig.end_tick();
        if slice_tick < orig.start_tick.saturating_add(6) || slice_tick.saturating_add(6) > end {
            return None;
        }
        let left_len = slice_tick - orig.start_tick;
        let right_len = end - slice_tick;
        self.clips[pos].length_ticks = left_len;

        let mut right_kind = orig.kind;
        if let PlaylistClipKind::Audio {
            fade_in_ticks,
            fade_out_ticks,
            ..
        } = &mut self.clips[pos].kind
        {
            *fade_in_ticks = (*fade_in_ticks).min(left_len);
            *fade_out_ticks = 0;
        }
        if let PlaylistClipKind::Audio {
            fade_in_ticks,
            fade_out_ticks,
            ..
        } = &mut right_kind
        {
            *fade_in_ticks = 0;
            *fade_out_ticks = (*fade_out_ticks).min(right_len);
        }

        let new_id = self.alloc_clip_id();
        let right_clip = PlaylistClip {
            id: new_id,
            track_idx: orig.track_idx,
            start_tick: slice_tick,
            length_ticks: right_len,
            content_offset_ticks: orig.content_offset_ticks.saturating_add(left_len),
            muted: orig.muted,
            group_id: orig.group_id,
            kind: right_kind,
        };
        self.clips.push(right_clip);
        Some(new_id)
    }

    /// Computes effective `(fade_in_ticks, fade_out_ticks)` for a clip, combining manual fades
    /// with automatic head-tail crossfades when `auto_crossfade` is enabled.
    pub fn compute_clip_fades(&self, clip: &PlaylistClip) -> (u32, u32) {
        let PlaylistClipKind::Audio {
            fade_in_ticks,
            fade_out_ticks,
            ..
        } = clip.kind
        else {
            return (0, 0);
        };

        let len = clip.length_ticks.max(1);
        let c_start = clip.start_tick;
        let c_end = clip.end_tick();
        let mut fi = fade_in_ticks;
        let mut fo = fade_out_ticks;

        if self.auto_crossfade && !clip.muted && self.is_track_audible(clip.track_idx) {
            for other in &self.clips {
                if other.id == clip.id
                    || other.track_idx != clip.track_idx
                    || other.muted
                    || !matches!(other.kind, PlaylistClipKind::Audio { .. })
                {
                    continue;
                }
                let o_start = other.start_tick;
                let o_end = other.end_tick();
                // Head-tail overlap on this clip's tail
                if o_start > c_start && o_start < c_end && o_end >= c_end {
                    fo = fo.max(c_end - o_start);
                }
                // Head-tail overlap on this clip's head
                if o_start < c_start && o_end > c_start && o_end <= c_end {
                    fi = fi.max(o_end - c_start);
                }
            }
        }

        fi = fi.min(len);
        fo = fo.min(len);
        let sum = fi.saturating_add(fo);
        if sum > len {
            let scale = len as f64 / sum as f64;
            fi = (fi as f64 * scale).floor() as u32;
            fo = len.saturating_sub(fi);
        }
        (fi, fo)
    }

    /// Returns unique `(track_idx, overlap_start_tick, overlap_end_tick)` regions for all
    /// audible head-tail overlapping Audio Clip pairs when `auto_crossfade` is enabled.
    pub fn auto_crossfade_regions(&self) -> Vec<(usize, u32, u32)> {
        if !self.auto_crossfade {
            return Vec::new();
        }
        let mut regions = Vec::new();
        for a in &self.clips {
            if a.muted
                || !self.is_track_audible(a.track_idx)
                || !matches!(a.kind, PlaylistClipKind::Audio { .. })
            {
                continue;
            }
            let a_end = a.end_tick();
            for b in &self.clips {
                if b.id == a.id
                    || b.track_idx != a.track_idx
                    || b.muted
                    || !matches!(b.kind, PlaylistClipKind::Audio { .. })
                {
                    continue;
                }
                let b_end = b.end_tick();
                if a.start_tick < b.start_tick && b.start_tick < a_end && a_end <= b_end {
                    let region = (a.track_idx, b.start_tick, a_end);
                    if !regions.contains(&region) {
                        regions.push(region);
                    }
                }
            }
        }
        regions
    }

    /// Gives an Audio Clip an independent display label (`"<base> #2"`, `"<base> #3"`, ...).
    pub fn make_unique_audio_clip(&mut self, clip_id: u64) -> bool {
        let Some(pos) = self.clips.iter().position(|c| c.id == clip_id) else {
            return false;
        };
        let base = match &self.clips[pos].kind {
            PlaylistClipKind::Audio { sample_name, .. } => {
                strip_unique_suffix(sample_name).to_string()
            }
            PlaylistClipKind::Pattern { .. } | PlaylistClipKind::Automation { .. } => return false,
        };
        let mut n = 2usize;
        let candidate = loop {
            let name = format!("{base} #{n}");
            let exists = self.clips.iter().enumerate().any(|(i, c)| {
                i != pos
                    && matches!(
                        &c.kind,
                        PlaylistClipKind::Audio { sample_name, .. } if sample_name == &name
                    )
            });
            if !exists {
                break name;
            }
            n += 1;
        };
        if let PlaylistClipKind::Audio { sample_name, .. } = &mut self.clips[pos].kind {
            *sample_name = candidate;
            true
        } else {
            false
        }
    }

    /// Duplicates the specified clips immediately after their combined span.
    pub fn duplicate_clips(&mut self, clip_ids: &[u64]) -> Vec<u64> {
        let matching: Vec<PlaylistClip> = self
            .clips
            .iter()
            .filter(|c| clip_ids.contains(&c.id))
            .cloned()
            .collect();
        if matching.is_empty() {
            return Vec::new();
        }
        let min_start = matching.iter().map(|c| c.start_tick).min().unwrap_or(0);
        let max_end = matching.iter().map(|c| c.end_tick()).max().unwrap_or(0);
        let span = max_end.saturating_sub(min_start).max(24);

        let mut group_remap = std::collections::HashMap::<u64, u64>::new();
        let mut new_ids = Vec::with_capacity(matching.len());
        for mut clip in matching {
            clip.id = self.alloc_clip_id();
            clip.start_tick = clip.start_tick.saturating_add(span);
            if let Some(old_gid) = clip.group_id {
                let new_gid = *group_remap
                    .entry(old_gid)
                    .or_insert_with(|| self.alloc_group_id());
                clip.group_id = Some(new_gid);
            }
            new_ids.push(clip.id);
            self.clips.push(clip);
        }
        self.cleanup_singleton_groups();
        new_ids
    }

    pub fn toggle_mute_clip(&mut self, clip_id: u64) -> bool {
        if let Some(clip) = self.clips.iter_mut().find(|c| c.id == clip_id) {
            clip.muted = !clip.muted;
            true
        } else {
            false
        }
    }

    pub fn song_end_tick(&self) -> u32 {
        let max_end = self.clips.iter().map(|c| c.end_tick()).max().unwrap_or(0);
        if max_end == 0 {
            TICKS_PER_BAR * 4
        } else {
            max_end.div_ceil(TICKS_PER_BAR) * TICKS_PER_BAR
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_clip_preserves_continuity_and_content_offset() {
        let mut pl = Playlist::default();
        let id = pl.add_audio_clip(0, 384, 768, None, Some(0), "stem".to_string(), 1);
        let right_id = pl.slice_clip(id, 576).expect("Should slice clip");
        let left = pl.clips.iter().find(|c| c.id == id).unwrap();
        let right = pl.clips.iter().find(|c| c.id == right_id).unwrap();

        assert_eq!(left.start_tick, 384);
        assert_eq!(left.length_ticks, 192);
        assert_eq!(left.content_offset_ticks, 0);

        assert_eq!(right.start_tick, 576);
        assert_eq!(right.length_ticks, 576);
        assert_eq!(right.content_offset_ticks, 192);

        // Edge cut too close should return None
        assert!(pl.slice_clip(id, 386).is_none());
    }

    #[test]
    fn duplicate_clips_shifts_by_selection_span() {
        let mut pl = Playlist::default();
        let a = pl.add_pattern_clip(0, 0, 384, 0);
        let b = pl.add_pattern_clip(1, 384, 192, 0);
        let dupes = pl.duplicate_clips(&[a, b]);
        assert_eq!(dupes.len(), 2);
        let dup_a = pl.clips.iter().find(|c| c.id == dupes[0]).unwrap();
        let dup_b = pl.clips.iter().find(|c| c.id == dupes[1]).unwrap();
        assert_eq!(dup_a.start_tick, 576);
        assert_eq!(dup_b.start_tick, 960);
    }

    #[test]
    fn track_mute_and_solo_audibility() {
        let mut pl = Playlist::default();
        assert!(pl.is_track_audible(0));
        assert!(pl.is_track_audible(1));

        pl.tracks[0].mute = true;
        assert!(!pl.is_track_audible(0));
        assert!(pl.is_track_audible(1));

        pl.tracks[0].mute = false;
        pl.tracks[1].solo = true;
        assert!(!pl.is_track_audible(0));
        assert!(pl.is_track_audible(1));

        // Muted + Soloed stays muted
        pl.tracks[1].mute = true;
        assert!(!pl.is_track_audible(1));
    }

    #[test]
    fn auto_crossfade_computes_overlap_fades_and_respects_toggle() {
        let mut pl = Playlist::default();
        let a = pl.add_audio_clip(0, 0, 400, None, Some(0), "stem_a".to_string(), 1);
        let b = pl.add_audio_clip(0, 300, 400, None, Some(1), "stem_b".to_string(), 1);

        let ca = pl.clips.iter().find(|c| c.id == a).unwrap();
        let cb = pl.clips.iter().find(|c| c.id == b).unwrap();
        assert_eq!(pl.compute_clip_fades(ca), (0, 100));
        assert_eq!(pl.compute_clip_fades(cb), (100, 0));
        assert_eq!(pl.auto_crossfade_regions(), vec![(0, 300, 400)]);

        pl.auto_crossfade = false;
        let ca = pl.clips.iter().find(|c| c.id == a).unwrap();
        let cb = pl.clips.iter().find(|c| c.id == b).unwrap();
        assert_eq!(pl.compute_clip_fades(ca), (0, 0));
        assert_eq!(pl.compute_clip_fades(cb), (0, 0));
        assert!(pl.auto_crossfade_regions().is_empty());
    }

    #[test]
    fn slice_audio_clip_preserves_outer_fades_and_zeros_cut_edge() {
        let mut pl = Playlist::default();
        let id = pl.add_audio_clip(0, 0, 800, None, Some(0), "vocal".to_string(), 1);
        if let PlaylistClipKind::Audio {
            fade_in_ticks,
            fade_out_ticks,
            pitch_semitones,
            reverse,
            ..
        } = &mut pl.clips[0].kind
        {
            *fade_in_ticks = 120;
            *fade_out_ticks = 150;
            *pitch_semitones = 3.0;
            *reverse = true;
        }
        let right_id = pl.slice_clip(id, 400).expect("Should slice audio clip");
        let left = pl.clips.iter().find(|c| c.id == id).unwrap();
        let right = pl.clips.iter().find(|c| c.id == right_id).unwrap();

        match (&left.kind, &right.kind) {
            (
                PlaylistClipKind::Audio {
                    fade_in_ticks: l_fi,
                    fade_out_ticks: l_fo,
                    pitch_semitones: l_p,
                    reverse: l_r,
                    ..
                },
                PlaylistClipKind::Audio {
                    fade_in_ticks: r_fi,
                    fade_out_ticks: r_fo,
                    pitch_semitones: r_p,
                    reverse: r_r,
                    ..
                },
            ) => {
                assert_eq!((*l_fi, *l_fo), (120, 0));
                assert_eq!((*r_fi, *r_fo), (0, 150));
                assert_eq!(*l_p, 3.0);
                assert_eq!(*r_p, 3.0);
                assert!(*l_r && *r_r);
            }
            _ => panic!("Expected audio clips"),
        }
    }

    #[test]
    fn make_unique_audio_clip_assigns_distinct_name() {
        let mut pl = Playlist::default();
        let a = pl.add_audio_clip(0, 0, 384, None, Some(0), "vocal".to_string(), 1);
        let b = pl.add_audio_clip(0, 384, 384, None, Some(0), "vocal".to_string(), 1);
        assert!(pl.make_unique_audio_clip(b));
        assert!(pl.make_unique_audio_clip(a));

        let name_b = match &pl.clips.iter().find(|c| c.id == b).unwrap().kind {
            PlaylistClipKind::Audio { sample_name, .. } => sample_name.clone(),
            _ => panic!(),
        };
        let name_a = match &pl.clips.iter().find(|c| c.id == a).unwrap().kind {
            PlaylistClipKind::Audio { sample_name, .. } => sample_name.clone(),
            _ => panic!(),
        };
        assert_eq!(name_b, "vocal #2");
        assert_eq!(name_a, "vocal #3");
    }

    #[test]
    fn markers_add_sort_move_and_span_loop() {
        let mut pl = Playlist::default();
        let m_drop = pl.add_marker(TICKS_PER_BAR * 4, "Drop");
        let m_intro = pl.add_marker(0, "Intro");
        let m_verse = pl.add_marker(TICKS_PER_BAR * 2, "Verse");

        assert_eq!(pl.markers.len(), 3);
        assert_eq!(pl.markers[0].name, "Intro");
        assert_eq!(pl.markers[1].name, "Verse");
        assert_eq!(pl.markers[2].name, "Drop");

        assert_eq!(pl.marker_span_ticks(m_intro), Some((0, TICKS_PER_BAR * 2)));
        assert_eq!(
            pl.marker_span_ticks(m_verse),
            Some((TICKS_PER_BAR * 2, TICKS_PER_BAR * 4))
        );
        assert_eq!(
            pl.marker_span_ticks(m_drop),
            Some((TICKS_PER_BAR * 4, TICKS_PER_BAR * 5))
        );

        assert!(pl.move_marker(m_drop, TICKS_PER_BAR));
        assert_eq!(pl.markers[1].name, "Drop");
        assert_eq!(pl.marker_span_ticks(m_intro), Some((0, TICKS_PER_BAR)));

        assert!(pl.remove_marker(m_verse));
        assert_eq!(pl.markers.len(), 2);
    }

    #[test]
    fn clip_grouping_group_ungroup_expand_and_duplicate_remaps_group() {
        let mut pl = Playlist::default();
        let a = pl.add_pattern_clip(0, 0, 384, 0);
        let b = pl.add_pattern_clip(1, 0, 384, 0);
        let c = pl.add_pattern_clip(2, 384, 384, 0);

        let gid = pl.group_clips(&[a, b]).expect("Should group two clips");
        let mut sel = std::collections::HashSet::new();
        sel.insert(a);
        let expanded = pl.expand_selection_with_groups(&sel);
        assert!(expanded.contains(&a) && expanded.contains(&b) && !expanded.contains(&c));

        let dupes = pl.duplicate_clips(&[a, b]);
        assert_eq!(dupes.len(), 2);
        let da_g = pl.clips.iter().find(|cl| cl.id == dupes[0]).unwrap().group_id;
        let db_g = pl.clips.iter().find(|cl| cl.id == dupes[1]).unwrap().group_id;
        assert!(da_g.is_some());
        assert_eq!(da_g, db_g);
        assert_ne!(da_g, Some(gid));

        assert!(pl.ungroup_clips(&[a]));
        // Singleton cleanup removes group_id from b as well
        assert_eq!(pl.clips.iter().find(|cl| cl.id == b).unwrap().group_id, None);
    }

    #[test]
    fn insert_and_delete_space_shifts_splits_clips_and_markers() {
        let mut pl = Playlist::default();
        let long_id = pl.add_audio_clip(0, 0, 768, None, Some(0), "stem".to_string(), 1);
        let late_id = pl.add_pattern_clip(1, 768, 384, 0);
        let m_id = pl.add_marker(768, "Chorus");

        // Insert 1 bar (384) at tick 384: splits long clip into [0,384] and [768,1152], shifts late & marker to 1152
        assert!(pl.insert_space(384, 384));
        let left = pl.clips.iter().find(|c| c.id == long_id).unwrap();
        assert_eq!((left.start_tick, left.length_ticks), (0, 384));
        let late = pl.clips.iter().find(|c| c.id == late_id).unwrap();
        assert_eq!(late.start_tick, 1152);
        assert_eq!(pl.markers.iter().find(|m| m.id == m_id).unwrap().tick, 1152);

        // Delete [384, 768): pulls split right half back to 384 and late/marker back to 768
        assert!(pl.delete_space(384, 768));
        assert_eq!(pl.clips.iter().find(|c| c.id == late_id).unwrap().start_tick, 768);
        assert_eq!(pl.markers.iter().find(|m| m.id == m_id).unwrap().tick, 768);

        // Delete middle out of a straddling clip [0, 384): remove [128, 256)
        assert!(pl.delete_space(128, 256));
        let parts: Vec<&PlaylistClip> = pl.clips.iter().filter(|c| c.track_idx == 0).collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().any(|c| c.start_tick == 0 && c.length_ticks == 128 && c.content_offset_ticks == 0));
        assert!(parts.iter().any(|c| c.start_tick == 128 && c.length_ticks == 128 && c.content_offset_ticks == 256));
        assert!(parts.iter().any(|c| c.start_tick == 256 && c.length_ticks == 384 && c.content_offset_ticks == 384));
    }

    #[test]
    fn track_grouping_collapse_visibility_and_mute_lock_audibility() {
        let mut pl = Playlist::default();
        pl.tracks[1].grouped_with_above = true;
        pl.tracks[2].grouped_with_above = true;

        assert!(pl.track_has_children(0));
        assert_eq!(pl.track_child_count(0), 2);
        assert_eq!(pl.track_group_parent(1), Some(0));
        assert_eq!(pl.track_group_parent(2), Some(0));

        pl.tracks[0].collapsed = true;
        let vis = pl.visible_tracks();
        assert!(!vis.contains(&1) && !vis.contains(&2));
        assert!(vis.contains(&0) && vis.contains(&3));

        // Parent mute mutes unlocked child, but mute_locked child stays audible
        pl.tracks[0].mute = true;
        assert!(!pl.is_track_audible(1));
        pl.tracks[2].mute_locked = true;
        assert!(pl.is_track_audible(2));

        // Solo on Track 3 silences unlocked tracks, but mute_locked Track 2 remains audible
        pl.tracks[0].mute = false;
        pl.tracks[3].solo = true;
        assert!(!pl.is_track_audible(0));
        assert!(!pl.is_track_audible(1));
        assert!(pl.is_track_audible(2));
        assert!(pl.is_track_audible(3));
    }

    #[test]
    fn automation_curve_linear_and_tension_evaluation() {
        let pts = vec![
            AutomationPoint {
                tick: 0,
                value: 0.0,
                tension: 0.0,
            },
            AutomationPoint {
                tick: 100,
                value: 1.0,
                tension: 0.5,
            },
            AutomationPoint {
                tick: 200,
                value: 0.0,
                tension: 0.0,
            },
        ];
        assert!((eval_automation_curve(&pts, -10.0) - 0.0).abs() < 1e-5);
        assert!((eval_automation_curve(&pts, 50.0) - 0.5).abs() < 1e-4);
        assert!((eval_automation_curve(&pts, 100.0) - 1.0).abs() < 1e-4);
        // Positive tension bends segment downward (curved_t < 0.5 -> value > 0.5 while descending)
        let mid_desc = eval_automation_curve(&pts, 150.0);
        assert!(mid_desc > 0.65, "Expected tension bend > 0.65, got {mid_desc}");
        assert!((eval_automation_curve(&pts, 250.0) - 0.0).abs() < 1e-5);
    }

    #[test]
    fn automation_target_norm_param_roundtrip() {
        let targets = [
            AutomationTarget::MixerVolume { track_idx: 0 },
            AutomationTarget::MixerPan { track_idx: 1 },
            AutomationTarget::FxFilterCutoff {
                track_idx: 0,
                slot_idx: 0,
            },
            AutomationTarget::FxFilterRes {
                track_idx: 0,
                slot_idx: 0,
            },
            AutomationTarget::FxDelayMix {
                track_idx: 1,
                slot_idx: 1,
            },
            AutomationTarget::FxEqLow {
                track_idx: 2,
                slot_idx: 0,
            },
        ];
        for t in targets {
            for &n in &[0.0_f32, 0.25, 0.5, 0.75, 1.0] {
                let p = t.norm_to_param(n);
                let back = t.param_to_norm(p);
                assert!(
                    (back - n).abs() < 1e-4,
                    "Roundtrip failed for {t:?} at norm={n}: p={p}, back={back}"
                );
            }
        }
        // Logarithmic filter midpoint should be geometric mean sqrt(40 * 14000) ~ 748 Hz
        let mid_hz = AutomationTarget::FxFilterCutoff {
            track_idx: 0,
            slot_idx: 0,
        }
        .norm_to_param(0.5);
        assert!((mid_hz - (40.0_f32 * 14000.0).sqrt()).abs() < 2.0);
    }
}
