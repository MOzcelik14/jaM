use crate::audio::command::{AudioCommand, SampleData};
use crate::audio::AudioEngine;
use crate::dsp::linear_to_db;
use crate::i18n::Lang;
use crate::model::{
    eval_automation_curve, AutomationPoint, AutomationTarget, PlayMode, Playlist, PlaylistClip,
    PlaylistClipKind, ProjectState, MAX_MIXER_TRACKS, PPQ, TICKS_PER_BAR, TICKS_PER_STEP,
};
use crate::model::playlist::TRACK_PALETTE;
use crate::ui::icons::{
    icon_button, paint_automation_curve, paint_brush, paint_chevron, paint_clip_menu_icon,
    paint_consolidate, paint_crossfade_icon, paint_delete_space, paint_group_indent,
    paint_insert_space, paint_link_chain, paint_lock, paint_marker_flag, paint_marquee,
    paint_mute_clip, paint_pattern_grid, paint_pencil, paint_plus, paint_razor, paint_redo,
    paint_slip_arrows, paint_stretch_icon, paint_undo, paint_wave,
};
use crate::ui::theme::{
    ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED, ACCENT_TEAL, BG_DEEP, BG_ELEVATED, BG_PANEL,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{
    Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const TRACK_HEADER_W: f32 = 168.0;
const CLIP_HEADER_H: f32 = 15.0;
const MARKER_LANE_H: f32 = 18.0;
const RULER_HEIGHT: f32 = 26.0;
const TOP_HEADER_H: f32 = MARKER_LANE_H + RULER_HEIGHT;
const PICKER_WIDTH: f32 = 172.0;
const MAX_UNDO_STEPS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistTool {
    Draw,
    Paint,
    Slice,
    Select,
    Mute,
    Slip,
}

impl PlaylistTool {
    pub fn shortcut(self) -> &'static str {
        match self {
            PlaylistTool::Draw => "P",
            PlaylistTool::Paint => "B",
            PlaylistTool::Slice => "C",
            PlaylistTool::Select => "E",
            PlaylistTool::Mute => "T",
            PlaylistTool::Slip => "S",
        }
    }

    pub fn tooltip(self, lang: Lang) -> &'static str {
        match self {
            PlaylistTool::Draw => lang.pick("Çiz (P) — Ekle, taşı, kenardan kırp", "Draw (P) — Place, move, trim edges"),
            PlaylistTool::Paint => lang.pick("Boya (B) — Sürükleyerek art arda döşe", "Paint (B) — Drag to repeat clips"),
            PlaylistTool::Slice => lang.pick("Kes (C) — Dikey çizgiyle klipleri böl", "Slice (C) — Drag across clips to split"),
            PlaylistTool::Select => lang.pick("Seç (E) — Kutuyla çoklu seçim", "Select (E) — Marquee multi-select"),
            PlaylistTool::Mute => lang.pick("Sustur (T) — Klibi sustur/aç", "Mute (T) — Toggle clip mute"),
            PlaylistTool::Slip => lang.pick("Kaydır (S) — Klibin içindeki sesi kaydır", "Slip (S) — Slide content inside clip"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistSnap {
    Bar,
    HalfBar,
    Beat,
    HalfBeat,
    Step,
    None,
}

impl PlaylistSnap {
    pub fn ticks(self) -> u32 {
        match self {
            PlaylistSnap::Bar => TICKS_PER_BAR,
            PlaylistSnap::HalfBar => TICKS_PER_BAR / 2,
            PlaylistSnap::Beat => PPQ,
            PlaylistSnap::HalfBeat => PPQ / 2,
            PlaylistSnap::Step => TICKS_PER_STEP,
            PlaylistSnap::None => 1,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            PlaylistSnap::Bar => lang.pick("Ölçü", "Bar"),
            PlaylistSnap::HalfBar => lang.pick("1/2 Ölçü", "1/2 Bar"),
            PlaylistSnap::Beat => lang.pick("Vuruş", "Beat"),
            PlaylistSnap::HalfBeat => lang.pick("1/2 Vuruş", "1/2 Beat"),
            PlaylistSnap::Step => lang.pick("Adım (1/16)", "Step (1/16)"),
            PlaylistSnap::None => lang.pick("Yok", "None"),
        }
    }

    pub const ALL: [PlaylistSnap; 6] = [
        PlaylistSnap::Bar,
        PlaylistSnap::HalfBar,
        PlaylistSnap::Beat,
        PlaylistSnap::HalfBeat,
        PlaylistSnap::Step,
        PlaylistSnap::None,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipBrush {
    Pattern(usize),
    Audio {
        sample_id: usize,
        path: Option<PathBuf>,
        name: String,
    },
}

#[derive(Clone, Debug)]
pub struct PlaylistDropRequest {
    pub path: PathBuf,
    pub track_idx: usize,
    pub start_tick: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct ConsolidateRequest {
    pub start_tick: u32,
    pub end_tick: u32,
    pub only_track: Option<usize>,
    pub mute_source_clips: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PlaylistOutput {
    pub drop_request: Option<PlaylistDropRequest>,
    pub consolidate_request: Option<ConsolidateRequest>,
}

#[derive(Clone, Debug)]
enum ClipDrag {
    Move {
        grab_tick: i64,
        grab_track: i32,
        originals: Vec<(u64, u32, usize)>,
        undo_pushed: bool,
    },
    ResizeRight {
        clip_id: u64,
        stretch: bool,
        orig_len: u32,
        orig_offset: u32,
        orig_stretch: f32,
        undo_pushed: bool,
    },
    ResizeLeft {
        clip_id: u64,
        stretch: bool,
        orig_start: u32,
        orig_len: u32,
        orig_offset: u32,
        orig_stretch: f32,
        undo_pushed: bool,
    },
    Slip {
        clip_id: u64,
        grab_x: f32,
        orig_offset: u32,
        undo_pushed: bool,
    },
    FadeIn {
        clip_id: u64,
        undo_pushed: bool,
    },
    FadeOut {
        clip_id: u64,
        undo_pushed: bool,
    },
    ClipGain {
        clip_id: u64,
        grab_y: f32,
        orig_norm: f32,
        undo_pushed: bool,
    },
    AutoPoint {
        clip_id: u64,
        point_idx: usize,
        undo_pushed: bool,
    },
    AutoTension {
        clip_id: u64,
        seg_idx: usize,
        grab_y: f32,
        orig_tension: f32,
        invert_sign: f32,
        undo_pushed: bool,
    },
}

pub struct PlaylistState {
    pub brush: ClipBrush,
    pub tool: PlaylistTool,
    pub snap: PlaylistSnap,
    pub px_per_bar: f32,
    pub track_height: f32,
    pub total_bars: u32,
    pub stretch_mode: bool,
    selected_clips: HashSet<u64>,
    undo_stack: Vec<Playlist>,
    redo_stack: Vec<Playlist>,
    drag: Option<ClipDrag>,
    clip_menu: Option<(u64, Pos2)>,
    last_menu_rect: Option<Rect>,
    marker_menu: Option<(u64, Pos2, bool)>,
    last_marker_menu_rect: Option<Rect>,
    dragging_marker: Option<(u64, bool)>,
    last_viewport_rect: Option<Rect>,
    last_scroll_offset: Vec2,
    panning: bool,
    marquee_start: Option<Pos2>,
    slice_line: Option<(Pos2, Pos2)>,
    paint_last_cell: Option<(usize, u32)>,
    paint_undo_pushed: bool,
    renaming_track: Option<usize>,
    loop_drag_anchor: Option<u32>,
    scrubbing_ruler: bool,
    last_scrub_tick: Option<u32>,
    waveform_cache: HashMap<usize, WaveformPeaks>,
    bpm_cache: HashMap<usize, Option<f32>>,
}

const WAVEFORM_BUCKET_FRAMES: usize = 256;

struct WaveformPeaks {
    frame_count: usize,
    peaks: Vec<f32>,
}

impl WaveformPeaks {
    fn from_sample(sample: &SampleData) -> Self {
        let frames = sample.frame_count();
        if frames == 0 {
            return Self {
                frame_count: 0,
                peaks: Vec::new(),
            };
        }
        let bucket_count = frames.div_ceil(WAVEFORM_BUCKET_FRAMES);
        let mut peaks = Vec::with_capacity(bucket_count);
        for b in 0..bucket_count {
            let start = b * WAVEFORM_BUCKET_FRAMES;
            let end = (start + WAVEFORM_BUCKET_FRAMES).min(frames);
            let mut max_p = 0.0_f32;
            for i in start..end {
                let v = (sample.samples_l[i].abs() + sample.samples_r[i].abs()) * 0.5;
                if v > max_p {
                    max_p = v;
                }
            }
            peaks.push(max_p);
        }
        Self {
            frame_count: frames,
            peaks,
        }
    }

    fn peak_in_range(&self, sample: &SampleData, i0: usize, i1: usize, reverse: bool) -> f32 {
        let frames = self.frame_count;
        if frames == 0 || i0 >= frames {
            return 0.0;
        }
        let end = i1.min(frames).max(i0 + 1);
        let (r0, r1) = if reverse {
            (frames.saturating_sub(end), frames.saturating_sub(i0))
        } else {
            (i0, end)
        };
        let span = r1.saturating_sub(r0);
        // When zoomed in closely, read exact sample peaks.
        if span <= WAVEFORM_BUCKET_FRAMES * 2 || self.peaks.is_empty() {
            let step = (span / 64).max(1);
            let mut peak = 0.0_f32;
            let mut idx = r0;
            while idx < r1 {
                let v = (sample.samples_l[idx].abs() + sample.samples_r[idx].abs()) * 0.5;
                if v > peak {
                    peak = v;
                }
                idx += step;
            }
            return peak;
        }
        // When zoomed out, read exact precomputed bucket peaks so transients are never missed.
        let b0 = r0 / WAVEFORM_BUCKET_FRAMES;
        let b1 = r1.div_ceil(WAVEFORM_BUCKET_FRAMES).min(self.peaks.len());
        let mut peak = 0.0_f32;
        for &bp in &self.peaks[b0..b1.max(b0 + 1).min(self.peaks.len())] {
            if bp > peak {
                peak = bp;
            }
        }
        peak
    }
}

impl PlaylistState {
    pub fn new() -> Self {
        Self {
            brush: ClipBrush::Pattern(0),
            tool: PlaylistTool::Draw,
            snap: PlaylistSnap::Bar,
            px_per_bar: 108.0,
            track_height: 52.0,
            total_bars: 16,
            stretch_mode: false,
            selected_clips: HashSet::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            drag: None,
            clip_menu: None,
            last_menu_rect: None,
            marker_menu: None,
            last_marker_menu_rect: None,
            dragging_marker: None,
            last_viewport_rect: None,
            last_scroll_offset: Vec2::ZERO,
            panning: false,
            marquee_start: None,
            slice_line: None,
            paint_last_cell: None,
            paint_undo_pushed: false,
            renaming_track: None,
            loop_drag_anchor: None,
            scrubbing_ruler: false,
            last_scrub_tick: None,
            waveform_cache: HashMap::new(),
            bpm_cache: HashMap::new(),
        }
    }

    pub fn push_undo(&mut self, snapshot: &Playlist) {
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot.clone());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, project: &mut ProjectState) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut project.playlist, prev);
        self.redo_stack.push(current);
        self.selected_clips
            .retain(|id| project.playlist.clips.iter().any(|c| c.id == *id));
        true
    }

    pub fn redo(&mut self, project: &mut ProjectState) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut project.playlist, next);
        self.undo_stack.push(current);
        self.selected_clips
            .retain(|id| project.playlist.clips.iter().any(|c| c.id == *id));
        true
    }

    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.selected_clips.clear();
        self.drag = None;
        self.clip_menu = None;
        self.last_menu_rect = None;
        self.marker_menu = None;
        self.last_marker_menu_rect = None;
        self.dragging_marker = None;
        self.panning = false;
        self.marquee_start = None;
        self.slice_line = None;
        self.renaming_track = None;
    }

    fn effective_snap_ticks(&self, alt_down: bool) -> u32 {
        if alt_down {
            1
        } else {
            self.snap.ticks()
        }
    }

    fn snap_floor(tick: u32, snap_ticks: u32) -> u32 {
        if snap_ticks <= 1 {
            tick
        } else {
            (tick / snap_ticks) * snap_ticks
        }
    }

    fn snap_round(tick: u32, snap_ticks: u32) -> u32 {
        if snap_ticks <= 1 {
            tick
        } else {
            ((tick + snap_ticks / 2) / snap_ticks) * snap_ticks
        }
    }

    fn active_space_range(project: &ProjectState, playhead_tick: f32) -> (u32, u32) {
        if project.playlist.loop_enabled
            && project.playlist.loop_end_tick > project.playlist.loop_start_tick
        {
            (project.playlist.loop_start_tick, project.playlist.loop_end_tick)
        } else {
            let start = (playhead_tick.max(0.0) as u32 / TICKS_PER_BAR) * TICKS_PER_BAR;
            (start, start.saturating_add(TICKS_PER_BAR))
        }
    }

    fn add_marker_at_playhead(
        &mut self,
        project: &mut ProjectState,
        playhead_tick: f32,
        lang: Lang,
    ) {
        let tick = Self::snap_floor(playhead_tick.max(0.0) as u32, self.snap.ticks());
        let name = format!(
            "{} {}",
            lang.pick("Bölüm", "Section"),
            project.playlist.markers.len() + 1
        );
        self.push_undo(&project.playlist);
        let mid = project.playlist.add_marker(tick, name);
        let anchor = self
            .last_viewport_rect
            .map(|r| Pos2::new(r.left() + 24.0, r.top() + MARKER_LANE_H + 4.0))
            .unwrap_or(Pos2::new(300.0, 140.0));
        self.marker_menu = Some((mid, anchor, true));
    }

    fn handle_shortcuts(
        &mut self,
        ctx: &egui::Context,
        project: &mut ProjectState,
        playhead_tick: f32,
        lang: Lang,
        dirty_playlist: &mut bool,
        consolidate_req: &mut Option<ConsolidateRequest>,
        merged_pat_idx: &mut Option<usize>,
    ) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (undo, redo, dup, del, esc, add_marker, group_clips, ungroup_clips, ins_space, del_space, consolidate, merge_clips, toggle_stretch, next_tool) =
            ctx.input(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.command;
                let shift = i.modifiers.shift;
                let alt = i.modifiers.alt;

                let undo = cmd && !shift && i.key_pressed(egui::Key::Z);
                let redo = (cmd && i.key_pressed(egui::Key::Y))
                    || (cmd && shift && i.key_pressed(egui::Key::Z));
                let dup = cmd && i.key_pressed(egui::Key::B);
                let del_space = cmd && shift && i.key_pressed(egui::Key::Delete);
                let del = !del_space
                    && (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
                let ins_space = cmd && i.key_pressed(egui::Key::Insert);
                let esc = i.key_pressed(egui::Key::Escape);
                let add_marker = alt && !cmd && i.key_pressed(egui::Key::T);
                let group_clips = shift && !cmd && !alt && i.key_pressed(egui::Key::G);
                let ungroup_clips = alt && !cmd && !shift && i.key_pressed(egui::Key::G);
                let consolidate = cmd && alt && i.key_pressed(egui::Key::C);
                let merge_clips = cmd && !shift && !alt && i.key_pressed(egui::Key::G);
                let toggle_stretch = shift && !cmd && !alt && i.key_pressed(egui::Key::M);

                let mut nt = None;
                if !cmd && !alt && !shift {
                    if i.key_pressed(egui::Key::P) {
                        nt = Some(PlaylistTool::Draw);
                    } else if i.key_pressed(egui::Key::B) {
                        nt = Some(PlaylistTool::Paint);
                    } else if i.key_pressed(egui::Key::C) {
                        nt = Some(PlaylistTool::Slice);
                    } else if i.key_pressed(egui::Key::E) {
                        nt = Some(PlaylistTool::Select);
                    } else if i.key_pressed(egui::Key::T) {
                        nt = Some(PlaylistTool::Mute);
                    } else if i.key_pressed(egui::Key::S) {
                        nt = Some(PlaylistTool::Slip);
                    }
                }
                (
                    undo,
                    redo,
                    dup,
                    del,
                    esc,
                    add_marker,
                    group_clips,
                    ungroup_clips,
                    ins_space,
                    del_space,
                    consolidate,
                    merge_clips,
                    toggle_stretch,
                    nt,
                )
            });

        if toggle_stretch {
            self.stretch_mode = !self.stretch_mode;
        }
        if merge_clips {
            if let Some(new_idx) = project.merge_selected_pattern_clips(&self.selected_clips) {
                self.selected_clips.clear();
                *merged_pat_idx = Some(new_idx);
                *dirty_playlist = true;
            }
        }

        if let Some(t) = next_tool {
            self.tool = t;
        }
        if esc {
            self.selected_clips.clear();
            self.renaming_track = None;
            self.clip_menu = None;
            self.marker_menu = None;
        }
        if consolidate {
            *consolidate_req = Some(self.build_consolidate_request(project, playhead_tick));
        } else if add_marker {
            self.add_marker_at_playhead(project, playhead_tick, lang);
        } else if group_clips && self.selected_clips.len() >= 2 {
            let ids: Vec<u64> = self.selected_clips.iter().copied().collect();
            self.push_undo(&project.playlist);
            project.playlist.group_clips(&ids);
        } else if ungroup_clips && !self.selected_clips.is_empty() {
            let ids: Vec<u64> = self.selected_clips.iter().copied().collect();
            let any_grouped = project
                .playlist
                .clips
                .iter()
                .any(|c| ids.contains(&c.id) && c.group_id.is_some());
            if any_grouped {
                self.push_undo(&project.playlist);
                project.playlist.ungroup_clips(&ids);
            }
        } else if ins_space {
            let (s, e) = Self::active_space_range(project, playhead_tick);
            self.push_undo(&project.playlist);
            if project.playlist.insert_space(s, e.saturating_sub(s)) {
                *dirty_playlist = true;
            }
        } else if del_space {
            let (s, e) = Self::active_space_range(project, playhead_tick);
            self.push_undo(&project.playlist);
            if project.playlist.delete_space(s, e) {
                self.selected_clips
                    .retain(|id| project.playlist.clips.iter().any(|c| c.id == *id));
                *dirty_playlist = true;
            }
        } else if undo && self.undo(project) {
            *dirty_playlist = true;
        } else if redo && self.redo(project) {
            *dirty_playlist = true;
        } else if dup && !self.selected_clips.is_empty() {
            let ids: Vec<u64> = self.selected_clips.iter().copied().collect();
            self.push_undo(&project.playlist);
            let created = project.playlist.duplicate_clips(&ids);
            if !created.is_empty() {
                self.selected_clips = created.into_iter().collect();
                *dirty_playlist = true;
            }
        } else if del && !self.selected_clips.is_empty() {
            self.push_undo(&project.playlist);
            let sel = &self.selected_clips;
            project.playlist.clips.retain(|c| !sel.contains(&c.id));
            self.selected_clips.clear();
            *dirty_playlist = true;
        }
    }

    fn build_consolidate_request(
        &self,
        project: &ProjectState,
        playhead_tick: f32,
    ) -> ConsolidateRequest {
        if !self.selected_clips.is_empty() {
            let sel: Vec<&PlaylistClip> = project
                .playlist
                .clips
                .iter()
                .filter(|c| self.selected_clips.contains(&c.id))
                .collect();
            let s = sel.iter().map(|c| c.start_tick).min().unwrap_or(0);
            let e = sel
                .iter()
                .map(|c| c.end_tick())
                .max()
                .unwrap_or(s + TICKS_PER_BAR);
            let first_tr = sel.first().map(|c| c.track_idx);
            let only_track = if sel.iter().all(|c| Some(c.track_idx) == first_tr) {
                first_tr
            } else {
                None
            };
            ConsolidateRequest {
                start_tick: s,
                end_tick: e.max(s + TICKS_PER_BAR / 4),
                only_track,
                mute_source_clips: true,
            }
        } else {
            let (s, e) = if project.playlist.loop_enabled
                && project.playlist.loop_end_tick > project.playlist.loop_start_tick
            {
                (project.playlist.loop_start_tick, project.playlist.loop_end_tick)
            } else {
                let start = (playhead_tick.max(0.0) as u32 / TICKS_PER_BAR) * TICKS_PER_BAR;
                (0.min(start), project.playlist.song_end_tick().max(TICKS_PER_BAR))
            };
            ConsolidateRequest {
                start_tick: s,
                end_tick: e.max(s + TICKS_PER_BAR),
                only_track: None,
                mute_source_clips: false,
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut ProjectState,
        audio: &mut AudioEngine,
        loaded_samples: &HashMap<usize, Arc<SampleData>>,
        sample_path_to_id: &HashMap<PathBuf, usize>,
        dragging_sample: Option<&Path>,
        lang: Lang,
    ) -> PlaylistOutput {
        let mut dirty_playlist = false;
        let mut drop_request: Option<PlaylistDropRequest> = None;
        let mut consolidate_request: Option<ConsolidateRequest> = None;
        let mut merged_pattern_idx: Option<usize> = None;
        let playhead_tick = audio.telemetry.playhead_tick();

        self.handle_shortcuts(
            ui.ctx(),
            project,
            playhead_tick,
            lang,
            &mut dirty_playlist,
            &mut consolidate_request,
            &mut merged_pattern_idx,
        );
        if let Some(m_idx) = merged_pattern_idx {
            audio.sync_pattern(m_idx, project);
            audio.send(AudioCommand::SetActivePattern(m_idx));
        }

        if let ClipBrush::Pattern(p_idx) = self.brush {
            if p_idx >= project.patterns.len() {
                self.brush = ClipBrush::Pattern(project.patterns.len().saturating_sub(1));
            }
        }

        // Keep selected_clips clean
        self.selected_clips
            .retain(|id| project.playlist.clips.iter().any(|c| c.id == *id));

        // Toolbar with FL-style vector tools, Undo/Redo, Snap selector, Loop & Zoom
        Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(lang.pick("PLAYLİST", "PLAYLIST"))
                            .size(13.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.separator();

                    // FL-style Tool Selector
                    for tool in [
                        PlaylistTool::Draw,
                        PlaylistTool::Paint,
                        PlaylistTool::Slice,
                        PlaylistTool::Select,
                        PlaylistTool::Mute,
                        PlaylistTool::Slip,
                    ] {
                        let active = self.tool == tool;
                        let bg = if active { ACCENT_ORANGE } else { BG_ELEVATED };
                        let border = if active { ACCENT_ORANGE } else { BORDER_SUBTLE };
                        let fg = if active { BG_DEEP } else { TEXT_PRIMARY };
                        if icon_button(
                            ui,
                            Vec2::new(26.0, 24.0),
                            bg,
                            border,
                            tool.tooltip(lang),
                            |p, r| match tool {
                                PlaylistTool::Draw => paint_pencil(p, r, fg),
                                PlaylistTool::Paint => paint_brush(p, r, fg),
                                PlaylistTool::Slice => paint_razor(p, r, fg),
                                PlaylistTool::Select => paint_marquee(p, r, fg),
                                PlaylistTool::Mute => paint_mute_clip(p, r, fg),
                                PlaylistTool::Slip => paint_slip_arrows(p, r, fg),
                            },
                        )
                        .clicked()
                        {
                            self.tool = tool;
                        }
                    }

                    ui.separator();

                    // Undo / Redo icon buttons
                    let can_undo = !self.undo_stack.is_empty();
                    let can_redo = !self.redo_stack.is_empty();
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick("Geri Al (Ctrl+Z)", "Undo (Ctrl+Z)"),
                        |p, r| paint_undo(p, r, if can_undo { TEXT_PRIMARY } else { TEXT_MUTED }),
                    )
                    .clicked()
                        && can_undo
                        && self.undo(project)
                    {
                        dirty_playlist = true;
                    }
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick("İleri Al (Ctrl+Y)", "Redo (Ctrl+Y)"),
                        |p, r| paint_redo(p, r, if can_redo { TEXT_PRIMARY } else { TEXT_MUTED }),
                    )
                    .clicked()
                        && can_redo
                        && self.redo(project)
                    {
                        dirty_playlist = true;
                    }

                    ui.separator();

                    // Snap selector
                    ui.label(
                        RichText::new(lang.pick("Kılavuz:", "Snap:"))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                    egui::ComboBox::from_id_salt("playlist_snap_combo")
                        .width(92.0)
                        .selected_text(self.snap.label(lang))
                        .show_ui(ui, |ui| {
                            for s in PlaylistSnap::ALL {
                                ui.selectable_value(&mut self.snap, s, s.label(lang));
                            }
                        })
                        .response
                        .on_hover_text(lang.pick(
                            "Alt basılıyken geçici olarak serbest hareket",
                            "Hold Alt to temporarily bypass snapping",
                        ));

                    // Auto Crossfade toggle button
                    let xf_active = project.playlist.auto_crossfade;
                    let xf_bg = if xf_active { ACCENT_TEAL } else { BG_ELEVATED };
                    let xf_border = if xf_active { ACCENT_TEAL } else { BORDER_SUBTLE };
                    let xf_fg = if xf_active { BG_DEEP } else { TEXT_PRIMARY };
                    if icon_button(
                        ui,
                        Vec2::new(26.0, 24.0),
                        xf_bg,
                        xf_border,
                        lang.pick(
                            "Oto Crossfade — Çakışan ses kliplerini otomatik yumuşat",
                            "Auto Crossfade — Smoothly blend overlapping audio clips",
                        ),
                        |p, r| paint_crossfade_icon(p, r, xf_fg),
                    )
                    .clicked()
                    {
                        self.push_undo(&project.playlist);
                        project.playlist.auto_crossfade = !project.playlist.auto_crossfade;
                        dirty_playlist = true;
                    }

                    // Stretch Audio Clips toggle button (Shift+M)
                    let st_active = self.stretch_mode;
                    let st_bg = if st_active { ACCENT_ORANGE } else { BG_ELEVATED };
                    let st_border = if st_active {
                        ACCENT_ORANGE
                    } else {
                        BORDER_SUBTLE
                    };
                    let st_fg = if st_active { BG_DEEP } else { TEXT_PRIMARY };
                    if icon_button(
                        ui,
                        Vec2::new(26.0, 24.0),
                        st_bg,
                        st_border,
                        lang.pick(
                            "Uzatma Modu / Stretch (Shift+M) — Ses kliplerini sol/sağ kenardan pitch koruyarak uzat/kısalt (Shift basılıyken de çalışır)",
                            "Stretch Mode (Shift+M) — Stretch audio clips from left/right edge preserving pitch (or hold Shift)",
                        ),
                        |p, r| paint_stretch_icon(p, r, st_fg),
                    )
                    .clicked()
                    {
                        self.stretch_mode = !self.stretch_mode;
                    }

                    // Marker add button (Alt+T)
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick(
                            "İşaretçi Ekle (Alt+T)",
                            "Add Time Marker (Alt+T)",
                        ),
                        |p, r| paint_marker_flag(p, r, ACCENT_ORANGE),
                    )
                    .clicked()
                    {
                        self.add_marker_at_playhead(project, playhead_tick, lang);
                    }

                    // Clip Group / Ungroup button (Shift+G / Alt+G)
                    let sel_grouped = self.selected_clips.iter().any(|id| {
                        project
                            .playlist
                            .clips
                            .iter()
                            .any(|c| c.id == *id && c.group_id.is_some())
                    });
                    let can_group = self.selected_clips.len() >= 2;
                    let grp_bg = if sel_grouped { ACCENT_TEAL } else { BG_ELEVATED };
                    let grp_fg = if sel_grouped {
                        BG_DEEP
                    } else if can_group {
                        TEXT_PRIMARY
                    } else {
                        TEXT_MUTED
                    };
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        grp_bg,
                        if sel_grouped { ACCENT_TEAL } else { BORDER_SUBTLE },
                        lang.pick(
                            "Klipleri Grupla (Shift+G) / Grubu Boz (Alt+G)",
                            "Group Clips (Shift+G) / Ungroup (Alt+G)",
                        ),
                        |p, r| paint_link_chain(p, r, grp_fg),
                    )
                    .clicked()
                    {
                        let ids: Vec<u64> = self.selected_clips.iter().copied().collect();
                        if can_group && !sel_grouped {
                            self.push_undo(&project.playlist);
                            project.playlist.group_clips(&ids);
                        } else if sel_grouped {
                            self.push_undo(&project.playlist);
                            project.playlist.ungroup_clips(&ids);
                        }
                    }

                    // Insert Space / Delete Space
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick(
                            "Boşluk Ekle (Ctrl+Ins) — Döngü aralığı veya 1 ölçü ileri kaydır",
                            "Insert Space (Ctrl+Ins) — Shift clips forward by loop or 1 bar",
                        ),
                        |p, r| paint_insert_space(p, r, TEXT_PRIMARY),
                    )
                    .clicked()
                    {
                        let (s, e) = Self::active_space_range(project, playhead_tick);
                        self.push_undo(&project.playlist);
                        if project.playlist.insert_space(s, e.saturating_sub(s)) {
                            dirty_playlist = true;
                        }
                    }
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick(
                            "Boşluk Sil (Ctrl+Shift+Del) — Döngü aralığını veya 1 ölçüyü kaldır",
                            "Delete Space (Ctrl+Shift+Del) — Remove loop region or 1 bar",
                        ),
                        |p, r| paint_delete_space(p, r, TEXT_PRIMARY),
                    )
                    .clicked()
                    {
                        let (s, e) = Self::active_space_range(project, playhead_tick);
                        self.push_undo(&project.playlist);
                        if project.playlist.delete_space(s, e) {
                            self.selected_clips
                                .retain(|id| project.playlist.clips.iter().any(|c| c.id == *id));
                            dirty_playlist = true;
                        }
                    }

                    // Consolidate / Freeze to Audio Clip (Ctrl+Alt+C)
                    if icon_button(
                        ui,
                        Vec2::new(24.0, 24.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick(
                            "Sese Dondur / Consolidate (Ctrl+Alt+C)",
                            "Consolidate to Audio Clip (Ctrl+Alt+C)",
                        ),
                        |p, r| paint_consolidate(p, r, ACCENT_TEAL),
                    )
                    .clicked()
                    {
                        consolidate_request =
                            Some(self.build_consolidate_request(project, playhead_tick));
                    }

                    ui.separator();

                    let song_mode = project.play_mode == PlayMode::Song;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(if song_mode {
                                    lang.pick("Şarkı Modu Aktif", "Song Mode Active")
                                } else {
                                    lang.pick("Şarkı Moduna Geç", "Switch to Song Mode")
                                })
                                .size(11.0)
                                .strong()
                                .color(if song_mode { BG_DEEP } else { TEXT_PRIMARY }),
                            )
                            .fill(if song_mode { ACCENT_TEAL } else { BG_ELEVATED }),
                        )
                        .clicked()
                    {
                        project.play_mode = PlayMode::Song;
                        audio.send(AudioCommand::SetPlayMode(PlayMode::Song));
                    }

                    ui.separator();

                    if ui
                        .checkbox(
                            &mut project.playlist.loop_enabled,
                            lang.pick("Döngü", "Loop"),
                        )
                        .changed()
                    {
                        dirty_playlist = true;
                    }
                    ui.label(
                        RichText::new(lang.fmt_loop_bars(
                            project.playlist.loop_start_tick / TICKS_PER_BAR + 1,
                            (project.playlist.loop_end_tick / TICKS_PER_BAR).max(1),
                        ))
                        .size(11.0)
                        .color(ACCENT_ORANGE),
                    )
                    .on_hover_text(lang.pick(
                        "Cetvelde sağ-sürükle veya Shift-sürükle ile döngü seç",
                        "Right-drag or Shift-drag on the timeline ruler to set loop",
                    ));

                    ui.separator();
                    ui.label(
                        RichText::new(lang.pick("Zoom", "Zoom"))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(68.0, 16.0),
                        egui::Slider::new(&mut self.px_per_bar, 36.0..=360.0).show_value(false),
                    )
                    .on_hover_text(lang.pick(
                        "Yatay Zoom (Ctrl+Tekerlek) • Dikey: Alt+Tekerlek • Kaydır: Orta Tuş / Shift+Tekerlek",
                        "H-Zoom (Ctrl+Wheel) • V-Zoom: Alt+Wheel • Pan: Middle Drag / Shift+Wheel",
                    ));
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("+4 Ölçü", "+4 Bars")).size(11.0),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        self.total_bars = self.total_bars.max(
                            (project.playlist.song_end_tick() / TICKS_PER_BAR) + 16,
                        );
                        self.total_bars = (self.total_bars + 4).min(512);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Temizle", "Clear")).size(11.0),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                        && !project.playlist.clips.is_empty()
                    {
                        self.push_undo(&project.playlist);
                        project.playlist.clips.clear();
                        self.selected_clips.clear();
                        dirty_playlist = true;
                    }

                    // Active tool badge + selection count
                    ui.separator();
                    if !self.selected_clips.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{} {} ({})",
                                self.selected_clips.len(),
                                lang.pick("seçili", "sel"),
                                "Ctrl+B / Del"
                            ))
                            .size(10.5)
                            .color(ACCENT_TEAL),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!("[{}] {}", self.tool.shortcut(), self.tool.tooltip(lang).split('—').next().unwrap_or("")))
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );
                    }
                });
            });

        ui.add_space(6.0);

        let body_h = (ui.available_height() - 4.0).max(260.0);
        let body_w = ui.available_width();
        let picker_w = PICKER_WIDTH;
        let timeline_w = (body_w - picker_w - 8.0).max(260.0);

        ui.horizontal(|ui| {
            // Left Clip Picker palette (explicit top_down layout!)
            ui.allocate_ui_with_layout(
                Vec2::new(picker_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    Frame::new()
                        .fill(BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(picker_w - 16.0, body_h - 16.0));
                            ui.label(
                                RichText::new(lang.pick("PATTERN'LER", "PATTERNS"))
                                    .size(11.0)
                                    .strong()
                                    .color(TEXT_SECONDARY),
                            );
                            egui::ScrollArea::vertical()
                                .id_salt("playlist_picker_scroll")
                                .max_height((body_h - 46.0).max(160.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (idx, pat) in project.patterns.iter().enumerate() {
                                        let selected = self.brush == ClipBrush::Pattern(idx);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(picker_w - 28.0, 26.0),
                                            Sense::click(),
                                        );
                                        let p = ui.painter();
                                        p.rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            if selected { ACCENT_ORANGE } else { BG_ELEVATED },
                                        );
                                        let icon_r = Rect::from_min_size(
                                            Pos2::new(rect.left() + 5.0, rect.top() + 5.0),
                                            Vec2::splat(16.0),
                                        );
                                        paint_pattern_grid(
                                            p,
                                            icon_r,
                                            if selected { BG_DEEP } else { ACCENT_ORANGE },
                                        );
                                        p.with_clip_rect(rect.shrink2(Vec2::new(4.0, 0.0))).text(
                                            Pos2::new(icon_r.right() + 5.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            &pat.name,
                                            egui::FontId::proportional(11.8),
                                            if selected { BG_DEEP } else { TEXT_PRIMARY },
                                        );
                                        if resp.clicked() {
                                            self.brush = ClipBrush::Pattern(idx);
                                        }
                                    }

                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new(lang.pick("SES ÖRNEKLERİ", "AUDIO SAMPLES"))
                                            .size(11.0)
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                    );
                                    let mut samples_list: Vec<(usize, Option<PathBuf>, String)> =
                                        loaded_samples
                                            .iter()
                                            .map(|(&sid, data)| {
                                                let path = sample_path_to_id
                                                    .iter()
                                                    .find(|(_, &id)| id == sid)
                                                    .map(|(p, _)| p.clone());
                                                (sid, path, data.name.clone())
                                            })
                                            .collect();
                                    samples_list.sort_by_key(|(sid, _, _)| *sid);

                                    if samples_list.is_empty() {
                                        ui.label(
                                            RichText::new(lang.pick(
                                                "Tarayıcıdan ses dosyası\n(.wav/.mp3/.flac/.ogg)\nsürükleyip bırakabilirsin.",
                                                "Drag audio straight\nfrom Browser or click\nto load samples.",
                                            ))
                                            .size(11.0)
                                            .color(TEXT_MUTED),
                                        );
                                    } else {
                                        for (sid, path, name) in samples_list {
                                            let selected = matches!(
                                                &self.brush,
                                                ClipBrush::Audio { sample_id, .. } if *sample_id == sid
                                            );
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(picker_w - 28.0, 26.0),
                                                Sense::click(),
                                            );
                                            let p = ui.painter();
                                            p.rect_filled(
                                                rect,
                                                CornerRadius::same(4),
                                                if selected { ACCENT_TEAL } else { BG_ELEVATED },
                                            );
                                            let icon_r = Rect::from_min_size(
                                                Pos2::new(rect.left() + 5.0, rect.top() + 5.0),
                                                Vec2::splat(16.0),
                                            );
                                            paint_wave(
                                                p,
                                                icon_r,
                                                if selected { BG_DEEP } else { ACCENT_TEAL },
                                            );
                                            p.with_clip_rect(rect.shrink2(Vec2::new(4.0, 0.0)))
                                                .text(
                                                    Pos2::new(icon_r.right() + 5.0, rect.center().y),
                                                    egui::Align2::LEFT_CENTER,
                                                    &name,
                                                    egui::FontId::proportional(11.5),
                                                    if selected { BG_DEEP } else { ACCENT_TEAL },
                                                );
                                            if resp.clicked() {
                                                self.brush = ClipBrush::Audio {
                                                    sample_id: sid,
                                                    path,
                                                    name,
                                                };
                                            }
                                        }
                                    }

                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new(lang.pick("OTOMASYON", "AUTOMATION"))
                                            .size(11.0)
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.menu_button(
                                        RichText::new(lang.pick(
                                            "+ Yeni Otomasyon",
                                            "+ New Automation",
                                        ))
                                        .size(11.0)
                                        .color(Color32::from_rgb(167, 139, 250)),
                                        |ui| {
                                            let quick_targets = [
                                                AutomationTarget::MixerVolume { track_idx: 0 },
                                                AutomationTarget::MixerPan { track_idx: 0 },
                                                AutomationTarget::MixerVolume { track_idx: 1 },
                                                AutomationTarget::MixerVolume { track_idx: 2 },
                                                AutomationTarget::MixerVolume { track_idx: 3 },
                                                AutomationTarget::MixerVolume { track_idx: 4 },
                                            ];
                                            for target in quick_targets {
                                                let lbl = project
                                                    .automation_target_label(target, lang == Lang::Tr);
                                                if ui.button(lbl).clicked() {
                                                    let init = project
                                                        .automation_target_current_norm(target);
                                                    let (st, len) = if project.playlist.loop_enabled
                                                        && project.playlist.loop_end_tick
                                                            > project.playlist.loop_start_tick
                                                    {
                                                        (
                                                            project.playlist.loop_start_tick,
                                                            project.playlist.loop_end_tick
                                                                - project.playlist.loop_start_tick,
                                                        )
                                                    } else {
                                                        (0, TICKS_PER_BAR * 4)
                                                    };
                                                    let tr = project
                                                        .playlist
                                                        .find_free_track_for_automation(
                                                            st,
                                                            st.saturating_add(len),
                                                        );
                                                    let name = project.automation_target_label(
                                                        target,
                                                        lang == Lang::Tr,
                                                    );
                                                    self.push_undo(&project.playlist);
                                                    project.playlist.add_automation_clip(
                                                        tr, st, len, target, name, init,
                                                    );
                                                    dirty_playlist = true;
                                                    ui.close_menu();
                                                }
                                            }
                                        },
                                    );
                                });
                        });
                },
            );

            ui.add_space(6.0);

            // Right Timeline Grid + Interactive Track Headers
            let visible_tracks = project.playlist.visible_tracks();
            let vis_count = visible_tracks.len().max(1);
            let mut track_to_vis_row: Vec<Option<usize>> = vec![None; project.playlist.tracks.len()];
            for (vr, &tr_idx) in visible_tracks.iter().enumerate() {
                if let Some(slot) = track_to_vis_row.get_mut(tr_idx) {
                    *slot = Some(vr);
                }
            }
            let track_count = project.playlist.tracks.len();

            // Cursor-centered Ctrl+Wheel horizontal zoom, Alt+Wheel vertical zoom & Middle-mouse pan
            let (zoom_delta, raw_scroll_y, alt_down, middle_pressed, middle_down, ptr_delta, pre_hover) =
                ui.input(|i| {
                    (
                        i.zoom_delta(),
                        i.raw_scroll_delta.y,
                        i.modifiers.alt,
                        i.pointer.button_pressed(egui::PointerButton::Middle),
                        i.pointer.button_down(egui::PointerButton::Middle),
                        i.pointer.delta(),
                        i.pointer.hover_pos(),
                    )
                });
            let mut scroll_override: Option<Vec2> = None;
            let menu_blocking = self.clip_menu.is_some() || self.marker_menu.is_some();
            if let Some(vp) = self.last_viewport_rect {
                let over_vp = pre_hover.map(|p| vp.contains(p)).unwrap_or(false);
                if middle_pressed && over_vp && !menu_blocking {
                    self.panning = true;
                }
                if !middle_down {
                    self.panning = false;
                }
                if self.panning {
                    scroll_override = Some((self.last_scroll_offset - ptr_delta).max(Vec2::ZERO));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                } else if over_vp && !menu_blocking {
                    if let Some(pos) = pre_hover {
                        if (zoom_delta - 1.0).abs() > 0.001 {
                            let old_ppt = self.px_per_bar / TICKS_PER_BAR as f32;
                            let local_x = (self.last_scroll_offset.x + (pos.x - vp.left())
                                - TRACK_HEADER_W)
                                .max(0.0);
                            let tick_at_cursor = local_x / old_ppt;
                            self.px_per_bar = (self.px_per_bar * zoom_delta).clamp(36.0, 360.0);
                            let new_ppt = self.px_per_bar / TICKS_PER_BAR as f32;
                            let new_sx = (tick_at_cursor * new_ppt + TRACK_HEADER_W
                                - (pos.x - vp.left()))
                            .max(0.0);
                            scroll_override = Some(Vec2::new(new_sx, self.last_scroll_offset.y));
                        } else if alt_down && raw_scroll_y.abs() > 0.01 {
                            let old_th = self.track_height;
                            let local_y = (self.last_scroll_offset.y + (pos.y - vp.top())
                                - TOP_HEADER_H)
                                .max(0.0);
                            let row_at_cursor = local_y / old_th;
                            self.track_height =
                                (self.track_height + raw_scroll_y * 0.14).clamp(36.0, 96.0);
                            let new_sy = (row_at_cursor * self.track_height + TOP_HEADER_H
                                - (pos.y - vp.top()))
                            .max(0.0);
                            scroll_override = Some(Vec2::new(self.last_scroll_offset.x, new_sy));
                        }
                    }
                }
            } else if !middle_down {
                self.panning = false;
            }
            let th = self.track_height;

            let min_vis_bars = ((timeline_w - TRACK_HEADER_W - 14.0) / self.px_per_bar)
                .ceil()
                .max(1.0) as u32;
            let song_end_bars = (project.playlist.song_end_tick() / TICKS_PER_BAR) + 16;
            let song_bars = song_end_bars
                .max(self.total_bars)
                .max(min_vis_bars)
                .min(1024);
            let px_per_tick = self.px_per_bar / TICKS_PER_BAR as f32;
            let grid_w = (song_bars as f32 * self.px_per_bar)
                .max((timeline_w - TRACK_HEADER_W - 10.0).max(400.0));
            let grid_h = vis_count as f32 * th;

            let is_playing = audio.telemetry.is_playing.load(Ordering::Relaxed);
            let is_song_mode = project.play_mode == PlayMode::Song;
            let snap_ticks = self.effective_snap_ticks(alt_down);

            ui.allocate_ui_with_layout(
                Vec2::new(timeline_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    Frame::new()
                        .fill(BG_DEEP)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(5))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            let v_scroll_sync = scroll_override
                                .map(|o| o.y)
                                .unwrap_or(self.last_scroll_offset.y);
                            let panel_h = (body_h - 4.0).max(200.0);
                            let right_w = (timeline_w - TRACK_HEADER_W - 6.0).max(200.0);
                            ui.horizontal_top(|ui| {
                                // === LEFT COLUMN (Pinned horizontally, full panel_h, synced vertically!) ===
                                ui.allocate_ui_with_layout(
                                    Vec2::new(TRACK_HEADER_W, panel_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("playlist_headers_vscroll")
                                            .max_width(TRACK_HEADER_W)
                                            .max_height(panel_h)
                                            .auto_shrink([false, false])
                                            .scroll_bar_visibility(
                                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                            )
                                            .vertical_scroll_offset(v_scroll_sync)
                                            .enable_scrolling(false)
                                            .show(ui, |ui| {
                                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(TRACK_HEADER_W, TOP_HEADER_H + grid_h),
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                // Marker Lane Corner with quick '+' add button
                                                let (mcorner_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(TRACK_HEADER_W, MARKER_LANE_H),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    mcorner_rect,
                                                    CornerRadius::ZERO,
                                                    Color32::from_rgb(24, 28, 35),
                                                );
                                                ui.painter().rect_stroke(
                                                    mcorner_rect,
                                                    CornerRadius::ZERO,
                                                    Stroke::new(0.8_f32, BORDER_SUBTLE),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    Pos2::new(mcorner_rect.left() + 8.0, mcorner_rect.center().y),
                                                    egui::Align2::LEFT_CENTER,
                                                    lang.pick("İŞARETÇİ", "MARKERS"),
                                                    egui::FontId::proportional(9.2),
                                                    TEXT_MUTED,
                                                );
                                                let add_m_rect = Rect::from_min_size(
                                                    Pos2::new(mcorner_rect.right() - 18.0, mcorner_rect.top() + 2.0),
                                                    Vec2::new(14.0, 14.0),
                                                );
                                                let add_m_resp = ui.interact(
                                                    add_m_rect,
                                                    ui.id().with("pl_add_marker_corner"),
                                                    Sense::click(),
                                                );
                                                if add_m_resp.hovered() {
                                                    ui.painter().rect_filled(
                                                        add_m_rect,
                                                        CornerRadius::same(2),
                                                        BG_ELEVATED,
                                                    );
                                                }
                                                paint_plus(
                                                    ui.painter(),
                                                    add_m_rect,
                                                    if add_m_resp.hovered() { ACCENT_ORANGE } else { TEXT_SECONDARY },
                                                );
                                                if add_m_resp
                                                    .on_hover_text(lang.pick("İşaretçi Ekle (Alt+T)", "Add Marker (Alt+T)"))
                                                    .clicked()
                                                {
                                                    self.add_marker_at_playhead(project, playhead_tick, lang);
                                                }

                                                // Ruler corner above track headers
                                                let (corner_rect, _) = ui.allocate_exact_size(
                                                    Vec2::new(TRACK_HEADER_W, RULER_HEIGHT),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    corner_rect,
                                                    CornerRadius::ZERO,
                                                    BG_PANEL,
                                                );
                                                ui.painter().rect_stroke(
                                                    corner_rect,
                                                    CornerRadius::ZERO,
                                                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    corner_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    lang.pick("KANALLAR", "TRACKS"),
                                                    egui::FontId::proportional(10.0),
                                                    TEXT_MUTED,
                                                );

                                                // Pre-snapshot track group & audibility metadata
                                                let audible_flags: Vec<bool> = (0..track_count)
                                                    .map(|i| project.playlist.is_track_audible(i))
                                                    .collect();
                                                let has_children_flags: Vec<bool> = (0..track_count)
                                                    .map(|i| project.playlist.track_has_children(i))
                                                    .collect();
                                                let child_counts: Vec<usize> = (0..track_count)
                                                    .map(|i| project.playlist.track_child_count(i))
                                                    .collect();
                                                let parent_colors: Vec<Option<Color32>> = (0..track_count)
                                                    .map(|i| {
                                                        project.playlist.track_group_parent(i).map(|p| {
                                                            let c = project.playlist.tracks[p].color;
                                                            Color32::from_rgb(c[0], c[1], c[2])
                                                        })
                                                    })
                                                    .collect();
                                                let header_shift_down = ui.input(|i| i.modifiers.shift);

                                                for &t in &visible_tracks {
                                                    let audible = audible_flags[t];
                                                    let is_parent = has_children_flags[t];
                                                    let child_count = child_counts[t];
                                                    let parent_col = parent_colors[t];
                                                    let is_child = parent_col.is_some();
                                                    let tr_color = {
                                                        let c = project.playlist.tracks[t].color;
                                                        Color32::from_rgb(c[0], c[1], c[2])
                                                    };
                                                    let (row_rect, _) = ui.allocate_exact_size(
                                                        Vec2::new(TRACK_HEADER_W, th),
                                                        Sense::hover(),
                                                    );
                                                    let hp = ui.painter();
                                                    hp.rect_filled(
                                                        row_rect,
                                                        CornerRadius::ZERO,
                                                        if audible {
                                                            BG_PANEL
                                                        } else {
                                                            Color32::from_rgb(24, 27, 34)
                                                        },
                                                    );
                                                    hp.rect_stroke(
                                                        row_rect,
                                                        CornerRadius::ZERO,
                                                        Stroke::new(0.8_f32, BORDER_SUBTLE),
                                                        StrokeKind::Inside,
                                                    );

                                                    // Grouped child vertical connector line
                                                    let indent_x = if is_child {
                                                        if let Some(pcol) = parent_col {
                                                            hp.line_segment(
                                                                [
                                                                    Pos2::new(row_rect.left() + 3.0, row_rect.top()),
                                                                    Pos2::new(row_rect.left() + 3.0, row_rect.bottom()),
                                                                ],
                                                                Stroke::new(2.0_f32, pcol),
                                                            );
                                                        }
                                                        8.0
                                                    } else {
                                                        0.0
                                                    };

                                                    // Clickable 6px color bar
                                                    let stripe_rect = Rect::from_min_max(
                                                        Pos2::new(row_rect.left() + indent_x, row_rect.top()),
                                                        Pos2::new(
                                                            row_rect.left() + indent_x + 6.0,
                                                            row_rect.bottom(),
                                                        ),
                                                    );
                                                    hp.rect_filled(
                                                        stripe_rect,
                                                        CornerRadius::ZERO,
                                                        if audible {
                                                            tr_color
                                                        } else {
                                                            Color32::from_rgba_unmultiplied(
                                                                tr_color.r(),
                                                                tr_color.g(),
                                                                tr_color.b(),
                                                                85,
                                                            )
                                                        },
                                                    );
                                                    let stripe_resp = ui.interact(
                                                        stripe_rect,
                                                        ui.id().with(("pl_tr_col", t)),
                                                        Sense::click(),
                                                    );
                                                    if stripe_resp
                                                        .on_hover_text(lang.pick(
                                                            "Rengi değiştirmek için tıkla",
                                                            "Click to cycle track color",
                                                        ))
                                                        .clicked()
                                                    {
                                                        project.playlist.tracks[t].cycle_color();
                                                    }

                                                    // Inner controls (two rows when th >= 46, compact single row otherwise)
                                                    let inner = Rect::from_min_max(
                                                        Pos2::new(
                                                            row_rect.left() + indent_x + 9.0,
                                                            row_rect.top() + if th >= 46.0 { 6.0 } else { 4.0 },
                                                        ),
                                                        Pos2::new(row_rect.right() - 4.0, row_rect.bottom() - 4.0),
                                                    );
                                                    ui.allocate_new_ui(
                                                        egui::UiBuilder::new().max_rect(inner),
                                                        |ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                Vec2::new(3.0, 2.0);
                                                            if th >= 46.0 {
                                                                ui.vertical(|ui| {
                                                                    // Row A: optional collapse chevron + Track Name (double-click rename)
                                                                    ui.horizontal(|ui| {
                                                                        if is_parent {
                                                                            let is_col = project.playlist.tracks[t].collapsed;
                                                                            let (cr, cresp) = ui.allocate_exact_size(
                                                                                Vec2::new(14.0, 16.0),
                                                                                Sense::click(),
                                                                            );
                                                                            paint_chevron(
                                                                                ui.painter(),
                                                                                cr,
                                                                                !is_col,
                                                                                if cresp.hovered() { ACCENT_ORANGE } else { TEXT_SECONDARY },
                                                                            );
                                                                            if cresp
                                                                                .on_hover_text(lang.pick(
                                                                                    "Alt kanalları daralt / genişlet",
                                                                                    "Collapse / expand child tracks",
                                                                                ))
                                                                                .clicked()
                                                                            {
                                                                                project.playlist.tracks[t].collapsed = !is_col;
                                                                            }
                                                                        }
                                                                        let name_w = (inner.width() - if is_parent { 18.0 } else { 2.0 }).max(40.0);
                                                                        if self.renaming_track == Some(t) {
                                                                            let te_resp = ui.add_sized(
                                                                                Vec2::new(name_w, 17.0),
                                                                                egui::TextEdit::singleline(
                                                                                    &mut project.playlist.tracks[t].name,
                                                                                ),
                                                                            );
                                                                            te_resp.request_focus();
                                                                            if te_resp.lost_focus()
                                                                                || ui.input(|i| i.key_pressed(egui::Key::Enter))
                                                                            {
                                                                                self.renaming_track = None;
                                                                            }
                                                                        } else {
                                                                            let display_name = if is_parent && project.playlist.tracks[t].collapsed {
                                                                                format!("{} (+{child_count})", project.playlist.tracks[t].name)
                                                                            } else {
                                                                                project.playlist.tracks[t].name.clone()
                                                                            };
                                                                            let name_resp = ui
                                                                                .allocate_exact_size(
                                                                                    Vec2::new(name_w, 17.0),
                                                                                    Sense::click(),
                                                                                )
                                                                                .1;
                                                                            let name_rect = name_resp.rect;
                                                                            ui.painter()
                                                                                .with_clip_rect(name_rect)
                                                                                .text(
                                                                                    name_rect.left_center(),
                                                                                    egui::Align2::LEFT_CENTER,
                                                                                    display_name,
                                                                                    egui::FontId::proportional(11.3),
                                                                                    if audible { TEXT_PRIMARY } else { TEXT_MUTED },
                                                                                );
                                                                            if name_resp
                                                                                .on_hover_text(lang.pick(
                                                                                    "Çift tık: Kanal adını değiştir",
                                                                                    "Double-click to rename track",
                                                                                ))
                                                                                .double_clicked()
                                                                            {
                                                                                self.renaming_track = Some(t);
                                                                            }
                                                                        }
                                                                    });

                                                                    // Row B: M (with Shift+Click Mute Lock) / S / Mix / Group-with-above
                                                                    ui.horizontal(|ui| {
                                                                        let tr = &mut project.playlist.tracks[t];
                                                                        let m_btn = ui
                                                                            .add_sized(
                                                                                Vec2::new(22.0, 17.0),
                                                                                egui::Button::new(
                                                                                    RichText::new("M")
                                                                                        .size(9.5)
                                                                                        .strong()
                                                                                        .color(if tr.mute { Color32::WHITE } else { TEXT_MUTED }),
                                                                                )
                                                                                .fill(if tr.mute { ACCENT_RED } else { BG_DEEP })
                                                                                .stroke(Stroke::new(
                                                                                    if tr.mute_locked { 1.3_f32 } else { 0.8_f32 },
                                                                                    if tr.mute_locked { ACCENT_ORANGE } else { BORDER_SUBTLE },
                                                                                )),
                                                                            )
                                                                            .on_hover_text(lang.pick(
                                                                                "Sol tık: Sustur • Shift+Tık: Mute Kilidi (Solo'dan koru)",
                                                                                "Click: Mute • Shift+Click: Mute Lock (immune to Solo)",
                                                                            ));
                                                                        if tr.mute_locked {
                                                                            let lr = Rect::from_min_size(
                                                                                Pos2::new(m_btn.rect.right() - 8.0, m_btn.rect.top() - 1.0),
                                                                                Vec2::splat(8.5),
                                                                            );
                                                                            paint_lock(ui.painter(), lr, ACCENT_ORANGE);
                                                                        }
                                                                        if m_btn.clicked() {
                                                                            if header_shift_down {
                                                                                tr.mute_locked = !tr.mute_locked;
                                                                                dirty_playlist = true;
                                                                            } else if !tr.mute_locked {
                                                                                tr.mute = !tr.mute;
                                                                                dirty_playlist = true;
                                                                            }
                                                                        }
                                                                        if ui
                                                                            .add_sized(
                                                                                Vec2::new(22.0, 17.0),
                                                                                egui::Button::new(
                                                                                    RichText::new("S")
                                                                                        .size(9.5)
                                                                                        .strong()
                                                                                        .color(if tr.solo { BG_DEEP } else { TEXT_MUTED }),
                                                                                )
                                                                                .fill(if tr.solo { ACCENT_GREEN } else { BG_DEEP }),
                                                                            )
                                                                            .on_hover_text(lang.pick("Solo", "Solo track"))
                                                                            .clicked()
                                                                        {
                                                                            tr.solo = !tr.solo;
                                                                            dirty_playlist = true;
                                                                        }

                                                                        let cur_mix = match tr.mixer_track {
                                                                            None => "Mix -".to_string(),
                                                                            Some(0) => "M".to_string(),
                                                                            Some(m) => format!("I{m:02}"),
                                                                        };
                                                                        let prev_mix = tr.mixer_track;
                                                                        egui::ComboBox::from_id_salt(("pl_tr_mix", t))
                                                                            .width(56.0)
                                                                            .height(160.0)
                                                                            .selected_text(RichText::new(cur_mix).size(9.5))
                                                                            .show_ui(ui, |ui| {
                                                                                ui.selectable_value(
                                                                                    &mut tr.mixer_track,
                                                                                    None,
                                                                                    lang.pick("Varsayılan", "Default"),
                                                                                );
                                                                                ui.selectable_value(
                                                                                    &mut tr.mixer_track,
                                                                                    Some(0),
                                                                                    "Master",
                                                                                );
                                                                                for m in 1..=MAX_MIXER_TRACKS {
                                                                                    ui.selectable_value(
                                                                                        &mut tr.mixer_track,
                                                                                        Some(m),
                                                                                        format!("Insert {m}"),
                                                                                    );
                                                                                }
                                                                            });
                                                                        if tr.mixer_track != prev_mix {
                                                                            dirty_playlist = true;
                                                                        }

                                                                        if t > 0 {
                                                                            let grouped = tr.grouped_with_above;
                                                                            let (gr, gresp) = ui.allocate_exact_size(
                                                                                Vec2::new(18.0, 17.0),
                                                                                Sense::click(),
                                                                            );
                                                                            ui.painter().rect_filled(
                                                                                gr,
                                                                                CornerRadius::same(3),
                                                                                if grouped { ACCENT_TEAL } else { BG_DEEP },
                                                                            );
                                                                            paint_group_indent(
                                                                                ui.painter(),
                                                                                gr,
                                                                                if grouped { BG_DEEP } else { TEXT_MUTED },
                                                                            );
                                                                            if gresp
                                                                                .on_hover_text(lang.pick(
                                                                                    "Üstteki kanalla grupla",
                                                                                    "Group with track above",
                                                                                ))
                                                                                .clicked()
                                                                            {
                                                                                tr.grouped_with_above = !grouped;
                                                                                dirty_playlist = true;
                                                                            }
                                                                        }
                                                                    });
                                                                });
                                                            } else {
                                                                // Compact single-row mode (vertical zoom out)
                                                                ui.horizontal(|ui| {
                                                                    if is_parent {
                                                                        let is_col = project.playlist.tracks[t].collapsed;
                                                                        let (cr, cresp) = ui.allocate_exact_size(
                                                                            Vec2::new(13.0, 18.0),
                                                                            Sense::click(),
                                                                        );
                                                                        paint_chevron(ui.painter(), cr, !is_col, TEXT_SECONDARY);
                                                                        if cresp.clicked() {
                                                                            project.playlist.tracks[t].collapsed = !is_col;
                                                                        }
                                                                    }
                                                                    let name_w = (inner.width() - if is_parent { 66.0 } else { 52.0 }).max(24.0);
                                                                    let (_, nr) = ui.allocate_exact_size(
                                                                        Vec2::new(name_w, 18.0),
                                                                        Sense::click(),
                                                                    );
                                                                    ui.painter().with_clip_rect(nr.rect).text(
                                                                        nr.rect.left_center(),
                                                                        egui::Align2::LEFT_CENTER,
                                                                        &project.playlist.tracks[t].name,
                                                                        egui::FontId::proportional(10.5),
                                                                        if audible { TEXT_PRIMARY } else { TEXT_MUTED },
                                                                    );
                                                                    let tr = &mut project.playlist.tracks[t];
                                                                    let mb = ui.add_sized(
                                                                        Vec2::new(20.0, 17.0),
                                                                        egui::Button::new(RichText::new("M").size(9.0).strong().color(if tr.mute { Color32::WHITE } else { TEXT_MUTED }))
                                                                            .fill(if tr.mute { ACCENT_RED } else { BG_DEEP })
                                                                            .stroke(Stroke::new(
                                                                                if tr.mute_locked { 1.2_f32 } else { 0.8_f32 },
                                                                                if tr.mute_locked { ACCENT_ORANGE } else { BORDER_SUBTLE },
                                                                            )),
                                                                    );
                                                                    if mb.clicked() {
                                                                        if header_shift_down {
                                                                            tr.mute_locked = !tr.mute_locked;
                                                                            dirty_playlist = true;
                                                                        } else if !tr.mute_locked {
                                                                            tr.mute = !tr.mute;
                                                                            dirty_playlist = true;
                                                                        }
                                                                    }
                                                                    if ui.add_sized(
                                                                        Vec2::new(20.0, 17.0),
                                                                        egui::Button::new(RichText::new("S").size(9.0).strong().color(if tr.solo { BG_DEEP } else { TEXT_MUTED }))
                                                                            .fill(if tr.solo { ACCENT_GREEN } else { BG_DEEP }),
                                                                    ).clicked() {
                                                                        tr.solo = !tr.solo;
                                                                        dirty_playlist = true;
                                                                    }
                                                                });
                                                            }
                                                        },
                                                    );
                                                }
                                            },
                                        );
                                    });
                                });

                                // === RIGHT COLUMN: Horizontally & Vertically Scrollable Timeline ===
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, panel_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        let mut sa = egui::ScrollArea::both()
                                            .id_salt("playlist_timeline_scroll")
                                            .max_width(right_w)
                                            .max_height(panel_h)
                                            .auto_shrink([false, false])
                                            .enable_scrolling(!alt_down && !self.panning);
                                        if let Some(off) = scroll_override {
                                            sa = sa.scroll_offset(off);
                                        }
                                        let scroll_out = sa.show(ui, |ui| {
                                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                                            // === RIGHT COLUMN: Marker Lane + Timeline Ruler + Clip Grid Canvas ===
                                        let total_canvas =
                                            Vec2::new(grid_w, TOP_HEADER_H + grid_h);
                                        let (outer_rect, response) = ui.allocate_exact_size(
                                            total_canvas,
                                            Sense::click_and_drag(),
                                        );
                                        let marker_rect = Rect::from_min_max(
                                            outer_rect.min,
                                            Pos2::new(
                                                outer_rect.right(),
                                                outer_rect.top() + MARKER_LANE_H,
                                            ),
                                        );
                                        let ruler_rect = Rect::from_min_max(
                                            Pos2::new(outer_rect.left(), marker_rect.bottom()),
                                            Pos2::new(
                                                outer_rect.right(),
                                                marker_rect.bottom() + RULER_HEIGHT,
                                            ),
                                        );
                                        let grid_rect = Rect::from_min_max(
                                            Pos2::new(outer_rect.left(), ruler_rect.bottom()),
                                            outer_rect.max,
                                        );

                                        let p = ui.painter();
                                        p.rect_filled(marker_rect, CornerRadius::ZERO, Color32::from_rgb(20, 24, 30));
                                        p.line_segment(
                                            [marker_rect.left_bottom(), marker_rect.right_bottom()],
                                            Stroke::new(0.8_f32, BORDER_SUBTLE),
                                        );
                                        p.rect_filled(ruler_rect, CornerRadius::ZERO, BG_PANEL);
                                        p.line_segment(
                                            [ruler_rect.left_bottom(), ruler_rect.right_bottom()],
                                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                                        );

                                        // Lane backgrounds (visible rows only)
                                        for vr in 0..vis_count {
                                            let y0 = grid_rect.top() + vr as f32 * th;
                                            let y1 = y0 + th;
                                            let bg = if vr % 2 == 0 {
                                                Color32::from_rgb(26, 30, 37)
                                            } else {
                                                Color32::from_rgb(22, 25, 31)
                                            };
                                            p.rect_filled(
                                                Rect::from_min_max(
                                                    Pos2::new(grid_rect.left(), y0),
                                                    Pos2::new(grid_rect.right(), y1),
                                                ),
                                                CornerRadius::ZERO,
                                                bg,
                                            );
                                            p.line_segment(
                                                [
                                                    Pos2::new(grid_rect.left(), y1),
                                                    Pos2::new(grid_rect.right(), y1),
                                                ],
                                                Stroke::new(0.8_f32, Color32::from_rgb(40, 46, 56)),
                                            );
                                        }

                                        // Bar & Beat grid lines + labels (continuous from ruler top to grid bottom)
                                        for bar in 0..=song_bars {
                                            let bx = (grid_rect.left()
                                                + (bar * TICKS_PER_BAR) as f32 * px_per_tick)
                                                .round()
                                                + 0.5;
                                            p.line_segment(
                                                [
                                                    Pos2::new(bx, ruler_rect.top()),
                                                    Pos2::new(bx, grid_rect.bottom()),
                                                ],
                                                Stroke::new(1.0_f32, Color32::from_rgb(72, 80, 96)),
                                            );
                                            if bar < song_bars {
                                                p.text(
                                                    Pos2::new(bx + 4.0, ruler_rect.center().y),
                                                    egui::Align2::LEFT_CENTER,
                                                    format!("{}", bar + 1),
                                                    egui::FontId::proportional(11.0),
                                                    TEXT_PRIMARY,
                                                );
                                                for beat in 1..4 {
                                                    let beat_tick =
                                                        bar * TICKS_PER_BAR + beat * PPQ;
                                                    let sx = (grid_rect.left()
                                                        + beat_tick as f32 * px_per_tick)
                                                        .round()
                                                        + 0.5;
                                                    p.line_segment(
                                                        [
                                                            Pos2::new(
                                                                sx,
                                                                ruler_rect.bottom() - 5.0,
                                                            ),
                                                            Pos2::new(sx, grid_rect.bottom()),
                                                        ],
                                                        Stroke::new(
                                                            0.6_f32,
                                                            Color32::from_rgb(38, 43, 52),
                                                        ),
                                                    );
                                                }
                                            }
                                        }

                                        // Highlight loop region
                                        if project.playlist.loop_enabled
                                            && project.playlist.loop_end_tick
                                                > project.playlist.loop_start_tick
                                        {
                                            let lx0 = grid_rect.left()
                                                + project.playlist.loop_start_tick as f32
                                                    * px_per_tick;
                                            let lx1 = grid_rect.left()
                                                + project.playlist.loop_end_tick as f32
                                                    * px_per_tick;
                                            p.rect_filled(
                                                Rect::from_min_max(
                                                    Pos2::new(lx0, ruler_rect.top() + 1.0),
                                                    Pos2::new(lx1, ruler_rect.bottom() - 1.0),
                                                ),
                                                CornerRadius::same(2),
                                                Color32::from_rgba_unmultiplied(255, 140, 42, 75),
                                            );
                                            p.rect_filled(
                                                Rect::from_min_max(
                                                    Pos2::new(lx0, grid_rect.top()),
                                                    Pos2::new(lx1, grid_rect.bottom()),
                                                ),
                                                CornerRadius::ZERO,
                                                Color32::from_rgba_unmultiplied(45, 212, 191, 14),
                                            );
                                        }

                                        // Render Time Markers (vertical guide lines + pointed flag pills on marker_rect)
                                        let mut marker_rects: Vec<(u64, u32, Rect)> =
                                            Vec::with_capacity(project.playlist.markers.len());
                                        for m in &project.playlist.markers {
                                            let mx = grid_rect.left() + m.tick as f32 * px_per_tick;
                                            let mcol = Color32::from_rgb(m.color[0], m.color[1], m.color[2]);
                                            p.line_segment(
                                                [Pos2::new(mx, marker_rect.bottom()), Pos2::new(mx, grid_rect.bottom())],
                                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(mcol.r(), mcol.g(), mcol.b(), 85)),
                                            );
                                            let pill_w = (m.name.len() as f32 * 6.2 + 16.0).clamp(32.0, 128.0);
                                            let mr = Rect::from_min_size(
                                                Pos2::new(mx, marker_rect.top() + 1.0),
                                                Vec2::new(pill_w, MARKER_LANE_H - 2.0),
                                            );
                                            p.rect_filled(mr, CornerRadius::same(2), mcol);
                                            p.add(egui::Shape::convex_polygon(
                                                vec![
                                                    Pos2::new(mr.left(), mr.top()),
                                                    Pos2::new(mr.left() + 6.0, mr.top() + 4.0),
                                                    Pos2::new(mr.left(), mr.bottom()),
                                                ],
                                                Color32::from_black_alpha(55),
                                                Stroke::NONE,
                                            ));
                                            p.with_clip_rect(mr.shrink2(Vec2::new(2.0, 0.0))).text(
                                                Pos2::new(mr.left() + 5.0, mr.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                &m.name,
                                                egui::FontId::proportional(9.5),
                                                BG_DEEP,
                                            );
                                            marker_rects.push((m.id, m.tick, mr));
                                        }

                                        // Draw clips
                                        let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                                        let mut hover_resize = false;
                                        let mut hover_slip = false;
                                        let mut hover_fade = false;
                                        let mut hover_gain = false;
                                        let mut hover_menu = false;
                                        let hover_marker = pointer_pos
                                            .map(|pp| marker_rects.iter().any(|(_, _, r)| r.contains(pp)))
                                            .unwrap_or(false);

                                        // Precompute effective fades outside clip loop to avoid borrow conflicts
                                        let eff_fades: Vec<(u32, u32)> = project
                                            .playlist
                                            .clips
                                            .iter()
                                            .map(|c| project.playlist.compute_clip_fades(c))
                                            .collect();

                                        for (c_idx, clip) in project.playlist.clips.iter().enumerate() {
                                            let Some(vis_row) = track_to_vis_row
                                                .get(clip.track_idx)
                                                .copied()
                                                .flatten()
                                            else {
                                                continue;
                                            };
                                            let crect = clip_rect(clip, grid_rect, px_per_tick, vis_row, th);
                                            let track_audible =
                                                project.playlist.is_track_audible(clip.track_idx);
                                            let is_muted = clip.muted || !track_audible;
                                            let is_selected = self.selected_clips.contains(&clip.id);
                                            let (eff_fi, eff_fo) = eff_fades[c_idx];
                                            let is_hovered_clip =
                                                pointer_pos.map(|pp| crect.contains(pp)).unwrap_or(false);

                                            let (base_fill, label) = match &clip.kind {
                                                PlaylistClipKind::Pattern { pattern_idx } => {
                                                    let name = project
                                                        .patterns
                                                        .get(*pattern_idx)
                                                        .map(|pat| pat.name.as_str())
                                                        .unwrap_or("Pattern");
                                                    let tc = project
                                                        .playlist
                                                        .tracks
                                                        .get(clip.track_idx)
                                                        .map(|t| t.color)
                                                        .unwrap_or([255, 140, 42]);
                                                    (Color32::from_rgb(tc[0], tc[1], tc[2]), name.to_string())
                                                }
                                                PlaylistClipKind::Audio { sample_name, .. } => {
                                                    (ACCENT_TEAL, sample_name.clone())
                                                }
                                                PlaylistClipKind::Automation { name, .. } => {
                                                    (Color32::from_rgb(167, 139, 250), name.clone())
                                                }
                                            };

                                            let fill = if is_muted {
                                                Color32::from_rgba_unmultiplied(
                                                    base_fill.r(),
                                                    base_fill.g(),
                                                    base_fill.b(),
                                                    62,
                                                )
                                            } else if matches!(
                                                clip.kind,
                                                PlaylistClipKind::Automation { .. }
                                            ) {
                                                Color32::from_rgba_unmultiplied(
                                                    base_fill.r(),
                                                    base_fill.g(),
                                                    base_fill.b(),
                                                    46,
                                                )
                                            } else {
                                                base_fill
                                            };

                                            p.rect_filled(crect, CornerRadius::same(4), fill);

                                            if let PlaylistClipKind::Pattern { pattern_idx } =
                                                &clip.kind
                                            {
                                                if let Some(pat) = project.patterns.get(*pattern_idx)
                                                {
                                                    let body_rect = clip_wave_rect(crect);
                                                    draw_clip_pattern_preview(
                                                        p,
                                                        body_rect,
                                                        pat,
                                                        clip.content_offset_ticks,
                                                        clip.length_ticks,
                                                        base_fill,
                                                        is_muted,
                                                    );
                                                }
                                            }

                                            if let PlaylistClipKind::Audio {
                                                sample_id,
                                                gain,
                                                fade_in_ticks,
                                                fade_out_ticks,
                                                pitch_semitones,
                                                reverse,
                                                stretch_rate,
                                                ..
                                            } = &clip.kind
                                            {
                                                let wave_rect = clip_wave_rect(crect);
                                                if let Some(sid) = sample_id {
                                                    if let Some(sample) = loaded_samples.get(sid) {
                                                        let need_build = self
                                                            .waveform_cache
                                                            .get(sid)
                                                            .map(|c| {
                                                                c.frame_count
                                                                    != sample.frame_count()
                                                            })
                                                            .unwrap_or(true);
                                                        if need_build {
                                                            self.waveform_cache.insert(
                                                                *sid,
                                                                WaveformPeaks::from_sample(sample),
                                                            );
                                                        }
                                                        if let Some(peaks) =
                                                            self.waveform_cache.get(sid)
                                                        {
                                                            draw_clip_waveform(
                                                                p,
                                                                wave_rect,
                                                                sample,
                                                                peaks,
                                                                clip.content_offset_ticks,
                                                                clip.length_ticks,
                                                                project.bpm,
                                                                *gain,
                                                                *pitch_semitones,
                                                                *reverse,
                                                                *stretch_rate,
                                                                eff_fi,
                                                                eff_fo,
                                                                is_muted,
                                                            );
                                                        }
                                                    }
                                                }

                                                // Draw shaded equal-power Fade-In / Fade-Out overlays + curves
                                                if eff_fi > 0 || eff_fo > 0 {
                                                    draw_clip_fades(
                                                        p,
                                                        wave_rect,
                                                        clip.length_ticks,
                                                        eff_fi,
                                                        eff_fo,
                                                        px_per_tick,
                                                        is_muted,
                                                    );
                                                }

                                                let dragging_this_gain = matches!(
                                                    self.drag,
                                                    Some(ClipDrag::ClipGain { clip_id, .. }) if clip_id == clip.id
                                                );
                                                let dragging_this_fi = matches!(
                                                    self.drag,
                                                    Some(ClipDrag::FadeIn { clip_id, .. }) if clip_id == clip.id
                                                );
                                                let dragging_this_fo = matches!(
                                                    self.drag,
                                                    Some(ClipDrag::FadeOut { clip_id, .. }) if clip_id == clip.id
                                                );

                                                // Clip Gain horizontal line & pill handle
                                                let show_gain = is_hovered_clip
                                                    || is_selected
                                                    || dragging_this_gain
                                                    || (*gain - 1.0).abs() > 0.01;
                                                if show_gain && crect.width() >= 28.0 {
                                                    let handle_rect =
                                                        clip_gain_handle_rect(crect, *gain);
                                                    let line_y = handle_rect.center().y;
                                                    let line_col = if (*gain - 1.0).abs() > 0.01 {
                                                        Color32::from_rgba_unmultiplied(
                                                            255, 224, 150, 210,
                                                        )
                                                    } else {
                                                        Color32::from_white_alpha(130)
                                                    };
                                                    p.line_segment(
                                                        [
                                                            Pos2::new(wave_rect.left(), line_y),
                                                            Pos2::new(wave_rect.right(), line_y),
                                                        ],
                                                        Stroke::new(1.0_f32, line_col),
                                                    );
                                                    let pill_fill = if dragging_this_gain {
                                                        ACCENT_ORANGE
                                                    } else if (*gain - 1.0).abs() > 0.01 {
                                                        Color32::from_rgb(255, 200, 100)
                                                    } else {
                                                        Color32::WHITE
                                                    };
                                                    p.rect_filled(
                                                        handle_rect,
                                                        CornerRadius::same(3),
                                                        pill_fill,
                                                    );
                                                    p.rect_stroke(
                                                        handle_rect,
                                                        CornerRadius::same(3),
                                                        Stroke::new(1.0_f32, BG_DEEP),
                                                        StrokeKind::Inside,
                                                    );
                                                }

                                                // Draggable Fade-In & Fade-Out diamond/dot handles
                                                if crect.width() >= 22.0 {
                                                    let show_fi = is_hovered_clip
                                                        || is_selected
                                                        || dragging_this_fi
                                                        || *fade_in_ticks > 0;
                                                    let show_fo = is_hovered_clip
                                                        || is_selected
                                                        || dragging_this_fo
                                                        || *fade_out_ticks > 0;
                                                    if show_fi {
                                                        let hpos = clip_fade_in_handle(
                                                            crect,
                                                            *fade_in_ticks,
                                                            px_per_tick,
                                                        );
                                                        draw_fade_handle(
                                                            p,
                                                            hpos,
                                                            dragging_this_fi || *fade_in_ticks > 0,
                                                        );
                                                    }
                                                    if show_fo {
                                                        let hpos = clip_fade_out_handle(
                                                            crect,
                                                            *fade_out_ticks,
                                                            px_per_tick,
                                                        );
                                                        draw_fade_handle(
                                                            p,
                                                            hpos,
                                                            dragging_this_fo || *fade_out_ticks > 0,
                                                        );
                                                    }
                                                }
                                            }

                                            if let PlaylistClipKind::Automation { points, .. } =
                                                &clip.kind
                                            {
                                                let body = clip_wave_rect(crect);
                                                let show_handles = is_hovered_clip
                                                    || is_selected
                                                    || matches!(
                                                        self.drag,
                                                        Some(
                                                            ClipDrag::AutoPoint { clip_id, .. }
                                                                | ClipDrag::AutoTension {
                                                                    clip_id,
                                                                    ..
                                                                }
                                                        ) if clip_id == clip.id
                                                    );
                                                draw_automation_curve(
                                                    p,
                                                    body,
                                                    points,
                                                    clip.content_offset_ticks,
                                                    clip.length_ticks,
                                                    is_muted,
                                                    show_handles,
                                                );
                                            }

                                            // Subtle diagonal stripe overlay when clip/track muted
                                            if is_muted {
                                                let mp = p.with_clip_rect(crect);
                                                let mut sx = crect.left() - crect.height();
                                                while sx < crect.right() {
                                                    mp.line_segment(
                                                        [
                                                            Pos2::new(sx, crect.bottom()),
                                                            Pos2::new(
                                                                sx + crect.height(),
                                                                crect.top(),
                                                            ),
                                                        ],
                                                        Stroke::new(
                                                            1.0_f32,
                                                            Color32::from_black_alpha(65),
                                                        ),
                                                    );
                                                    sx += 12.0;
                                                }
                                            }

                                            p.rect_filled(
                                                Rect::from_min_max(
                                                    crect.min,
                                                    Pos2::new(
                                                        crect.right(),
                                                        crect.top() + CLIP_HEADER_H,
                                                    ),
                                                ),
                                                CornerRadius::same(3),
                                                Color32::from_black_alpha(90),
                                            );
                                            let border_col = if is_selected {
                                                Color32::WHITE
                                            } else {
                                                BG_DEEP
                                            };
                                            p.rect_stroke(
                                                crect,
                                                CornerRadius::same(4),
                                                Stroke::new(
                                                    if is_selected { 1.8_f32 } else { 1.0_f32 },
                                                    border_col,
                                                ),
                                                StrokeKind::Inside,
                                            );

                                            // Top-left clickable clip menu chevron
                                            let show_menu_btn = crect.width() >= 24.0;
                                            let text_x = if show_menu_btn {
                                                let mb = clip_menu_btn_rect(crect);
                                                let hovered_mb = pointer_pos
                                                    .map(|pp| mb.contains(pp))
                                                    .unwrap_or(false);
                                                if hovered_mb {
                                                    p.rect_filled(
                                                        mb.shrink(1.0),
                                                        CornerRadius::same(2),
                                                        Color32::from_white_alpha(45),
                                                    );
                                                    hover_menu = true;
                                                }
                                                paint_clip_menu_icon(
                                                    p,
                                                    mb,
                                                    if is_muted {
                                                        TEXT_MUTED
                                                    } else {
                                                        Color32::WHITE
                                                    },
                                                );
                                                let mut next_x = mb.right() + 2.0;
                                                if matches!(
                                                    clip.kind,
                                                    PlaylistClipKind::Automation { .. }
                                                ) && crect.width() >= 38.0
                                                {
                                                    let ar = Rect::from_min_size(
                                                        Pos2::new(next_x, crect.top() + 2.0),
                                                        Vec2::new(12.0, CLIP_HEADER_H - 4.0),
                                                    );
                                                    paint_automation_curve(
                                                        p,
                                                        ar,
                                                        Color32::from_rgb(206, 189, 255),
                                                    );
                                                    next_x = ar.right() + 3.0;
                                                }
                                                if let Some(gid) = clip.group_id {
                                                    if crect.width() >= 40.0 {
                                                        let gc = TRACK_PALETTE[(gid as usize) % TRACK_PALETTE.len()];
                                                        let lr = Rect::from_min_size(
                                                            Pos2::new(next_x, crect.top() + 2.0),
                                                            Vec2::new(11.0, CLIP_HEADER_H - 4.0),
                                                        );
                                                        paint_link_chain(p, lr, Color32::from_rgb(gc[0], gc[1], gc[2]));
                                                        next_x = lr.right() + 3.0;
                                                    }
                                                }
                                                next_x
                                            } else {
                                                crect.left() + 4.0
                                            };

                                            // Right-aligned Audio Clip status badges (REV, +3st, +2.5dB)
                                            let mut badge_right = crect.right() - 4.0;
                                            if let PlaylistClipKind::Audio {
                                                gain,
                                                pitch_semitones,
                                                reverse,
                                                stretch_rate,
                                                ..
                                            } = &clip.kind
                                            {
                                                if crect.width() >= 92.0 {
                                                    let mut badges = Vec::new();
                                                    if *reverse {
                                                        badges.push("REV".to_string());
                                                    }
                                                    if (*stretch_rate - 1.0).abs() > 0.02 {
                                                        badges.push(format!("{stretch_rate:.2}x"));
                                                    }
                                                    if pitch_semitones.abs() >= 0.05 {
                                                        badges.push(format!(
                                                            "{pitch_semitones:+.1}st"
                                                        ));
                                                    }
                                                    if (*gain - 1.0).abs() > 0.02 {
                                                        badges.push(format_gain_db(*gain));
                                                    }
                                                    if !badges.is_empty() {
                                                        let btxt = badges.join(" ");
                                                        let approx_w =
                                                            (btxt.len() as f32 * 5.2).max(20.0);
                                                        if badge_right - approx_w > text_x + 24.0 {
                                                            p.with_clip_rect(crect).text(
                                                                Pos2::new(
                                                                    badge_right,
                                                                    crect.top()
                                                                        + CLIP_HEADER_H * 0.5,
                                                                ),
                                                                egui::Align2::RIGHT_CENTER,
                                                                btxt,
                                                                egui::FontId::proportional(9.0),
                                                                if is_muted {
                                                                    TEXT_MUTED
                                                                } else {
                                                                    ACCENT_ORANGE
                                                                },
                                                            );
                                                            badge_right -= approx_w + 4.0;
                                                        }
                                                    }
                                                }
                                            }

                                            let title_clip = Rect::from_min_max(
                                                Pos2::new(text_x, crect.top()),
                                                Pos2::new(
                                                    badge_right.max(text_x + 2.0),
                                                    crect.top() + CLIP_HEADER_H,
                                                ),
                                            );
                                            p.with_clip_rect(title_clip).text(
                                                Pos2::new(text_x, crect.top() + CLIP_HEADER_H * 0.5),
                                                egui::Align2::LEFT_CENTER,
                                                if clip.muted {
                                                    format!("[M] {label}")
                                                } else {
                                                    label
                                                },
                                                egui::FontId::proportional(10.2),
                                                if is_muted {
                                                    TEXT_MUTED
                                                } else {
                                                    Color32::WHITE
                                                },
                                            );

                                            if let Some(pos) = pointer_pos {
                                                if crect.contains(pos) {
                                                    if self.tool == PlaylistTool::Draw {
                                                        if let PlaylistClipKind::Audio {
                                                            gain,
                                                            fade_in_ticks,
                                                            fade_out_ticks,
                                                            ..
                                                        } = clip.kind
                                                        {
                                                            let fi_h = clip_fade_in_handle(
                                                                crect,
                                                                fade_in_ticks,
                                                                px_per_tick,
                                                            );
                                                            let fo_h = clip_fade_out_handle(
                                                                crect,
                                                                fade_out_ticks,
                                                                px_per_tick,
                                                            );
                                                            let g_r =
                                                                clip_gain_handle_rect(crect, gain)
                                                                    .expand(3.5);
                                                            if pos.distance(fi_h) <= 7.0
                                                                || pos.distance(fo_h) <= 7.0
                                                            {
                                                                hover_fade = true;
                                                            } else if crect.width() >= 28.0
                                                                && g_r.contains(pos)
                                                            {
                                                                hover_gain = true;
                                                            } else if (crect.right() - pos.x) <= 7.0
                                                                || (pos.x - crect.left()) <= 7.0
                                                            {
                                                                hover_resize = true;
                                                            }
                                                        } else if (crect.right() - pos.x) <= 7.0
                                                            || (pos.x - crect.left()) <= 7.0
                                                        {
                                                            hover_resize = true;
                                                        }
                                                    } else if self.tool == PlaylistTool::Slip {
                                                        hover_slip = true;
                                                    }
                                                }
                                            }
                                        }

                                        // Highlight Auto Crossfade X-curves across overlapping pairs
                                        if project.playlist.auto_crossfade {
                                            for (tr_idx, s_tick, e_tick) in
                                                project.playlist.auto_crossfade_regions()
                                            {
                                                if tr_idx >= track_count || e_tick <= s_tick {
                                                    continue;
                                                }
                                                let Some(vr) = track_to_vis_row
                                                    .get(tr_idx)
                                                    .copied()
                                                    .flatten()
                                                else {
                                                    continue;
                                                };
                                                let x0 =
                                                    grid_rect.left() + s_tick as f32 * px_per_tick;
                                                let x1 =
                                                    grid_rect.left() + e_tick as f32 * px_per_tick;
                                                let y0 = grid_rect.top()
                                                    + vr as f32 * th
                                                    + 3.0
                                                    + CLIP_HEADER_H;
                                                let y1 = grid_rect.top()
                                                    + (vr + 1) as f32 * th
                                                    - 5.0;
                                                let xrect = Rect::from_min_max(
                                                    Pos2::new(x0, y0),
                                                    Pos2::new(x1, y1),
                                                );
                                                if xrect.width() < 2.0 || xrect.height() < 4.0 {
                                                    continue;
                                                }
                                                p.rect_filled(
                                                    xrect,
                                                    CornerRadius::ZERO,
                                                    Color32::from_rgba_unmultiplied(
                                                        255, 165, 64, 34,
                                                    ),
                                                );
                                                let segs = ((xrect.width() / 4.0) as usize)
                                                    .clamp(8, 36);
                                                let mut rise = Vec::with_capacity(segs + 1);
                                                let mut fall = Vec::with_capacity(segs + 1);
                                                for i in 0..=segs {
                                                    let t = i as f32 / segs as f32;
                                                    let x = xrect.left() + t * xrect.width();
                                                    let e_in = (t * FRAC_PI_2).sin();
                                                    let e_out = (t * FRAC_PI_2).cos();
                                                    rise.push(Pos2::new(
                                                        x,
                                                        xrect.bottom() - e_in * xrect.height(),
                                                    ));
                                                    fall.push(Pos2::new(
                                                        x,
                                                        xrect.bottom() - e_out * xrect.height(),
                                                    ));
                                                }
                                                let xs = Stroke::new(
                                                    1.4_f32,
                                                    Color32::from_rgba_unmultiplied(
                                                        255, 220, 150, 225,
                                                    ),
                                                );
                                                p.add(egui::Shape::line(rise, xs));
                                                p.add(egui::Shape::line(fall, xs));
                                            }
                                        }

                                        // Cursor feedback
                                        if self.panning {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                        } else if hover_marker || self.dragging_marker.is_some() {
                                            ui.ctx().set_cursor_icon(if self.dragging_marker.is_some() {
                                                egui::CursorIcon::ResizeHorizontal
                                            } else {
                                                egui::CursorIcon::PointingHand
                                            });
                                        } else if hover_menu {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        } else if hover_gain
                                            || matches!(
                                                self.drag,
                                                Some(
                                                    ClipDrag::ClipGain { .. }
                                                        | ClipDrag::AutoTension { .. }
                                                )
                                            )
                                        {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::ResizeVertical);
                                        } else if matches!(
                                            self.drag,
                                            Some(ClipDrag::AutoPoint { .. })
                                        ) {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                                        } else if hover_fade
                                            || matches!(
                                                self.drag,
                                                Some(
                                                    ClipDrag::FadeIn { .. }
                                                        | ClipDrag::FadeOut { .. }
                                                )
                                            )
                                        {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                                        } else if hover_resize
                                            || matches!(
                                                self.drag,
                                                Some(
                                                    ClipDrag::ResizeRight { .. }
                                                        | ClipDrag::ResizeLeft { .. }
                                                )
                                            )
                                        {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                        } else if hover_slip
                                            || matches!(self.drag, Some(ClipDrag::Slip { .. }))
                                        {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                                        } else if self.tool == PlaylistTool::Slice {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                                        }

                                        // Browser sample drag-and-drop preview & drop detection
                                        let released = ui.input(|i| i.pointer.any_released());
                                        if let (Some(sample_path), Some(pos)) =
                                            (dragging_sample, pointer_pos)
                                        {
                                            if grid_rect.contains(pos) {
                                                let vis_row = ((pos.y - grid_rect.top()) / th)
                                                    .clamp(0.0, (vis_count - 1) as f32)
                                                    as usize;
                                                let track_idx = visible_tracks[vis_row];
                                                let raw_tick = ((pos.x - grid_rect.left())
                                                    / px_per_tick)
                                                    .max(0.0)
                                                    as u32;
                                                let start_tick =
                                                    Self::snap_floor(raw_tick, snap_ticks);
                                                let gx0 =
                                                    grid_rect.left() + start_tick as f32 * px_per_tick;
                                                let gy0 =
                                                    grid_rect.top() + vis_row as f32 * th + 3.0;
                                                let preview_rect = Rect::from_min_size(
                                                    Pos2::new(gx0, gy0),
                                                    Vec2::new(self.px_per_bar.max(48.0), th - 6.0),
                                                );
                                                p.rect_filled(
                                                    preview_rect,
                                                    CornerRadius::same(4),
                                                    Color32::from_rgba_unmultiplied(45, 212, 191, 68),
                                                );
                                                p.rect_stroke(
                                                    preview_rect,
                                                    CornerRadius::same(4),
                                                    Stroke::new(1.5_f32, ACCENT_TEAL),
                                                    StrokeKind::Inside,
                                                );
                                                if released {
                                                    drop_request = Some(PlaylistDropRequest {
                                                        path: sample_path.to_path_buf(),
                                                        track_idx,
                                                        start_tick,
                                                    });
                                                }
                                            }
                                        }

                                        // Main Canvas Interactions
                                        let shift_down = ui.input(|i| i.modifiers.shift);
                                        let primary_pressed =
                                            ui.input(|i| i.pointer.primary_pressed());
                                        let primary_down = ui.input(|i| i.pointer.primary_down());
                                        let primary_double = response.double_clicked();
                                        let secondary_pressed =
                                            ui.input(|i| i.pointer.secondary_pressed());
                                        let secondary_down =
                                            ui.input(|i| i.pointer.secondary_down());
                                        let secondary_click = response.secondary_clicked();

                                        // Popup & overlay guard: block click-through from any
                                        // floating Window / Area / popup / ScrollArea scrollbar!
                                        let canvas_hovered = response.hovered();
                                        let any_popup_open =
                                            ui.ctx().memory(|m| m.any_popup_open());
                                        let mut skip_canvas = self.panning || any_popup_open;
                                        if self.clip_menu.is_some() || self.marker_menu.is_some() {
                                            skip_canvas = true;
                                            let any_press = primary_pressed || secondary_pressed;
                                            if any_press && !any_popup_open {
                                                let over_clip_menu =
                                                    match (pointer_pos, self.last_menu_rect) {
                                                        (Some(pp), Some(mr)) => mr.contains(pp),
                                                        _ => false,
                                                    };
                                                let over_marker_menu = match (
                                                    pointer_pos,
                                                    self.last_marker_menu_rect,
                                                ) {
                                                    (Some(pp), Some(mr)) => mr.contains(pp),
                                                    _ => false,
                                                };
                                                if !over_clip_menu && !over_marker_menu {
                                                    self.clip_menu = None;
                                                    self.marker_menu = None;
                                                }
                                            }
                                        }
                                        // Only allow starting new presses when the canvas itself is
                                        // genuinely hovered (not covered by a Window, popup, or scrollbar).
                                        let press_allowed = canvas_hovered
                                            && pointer_pos
                                                .map(|pp| ui.clip_rect().contains(pp))
                                                .unwrap_or(false);
                                        let primary_pressed = primary_pressed && press_allowed;
                                        let secondary_pressed = secondary_pressed && press_allowed;

                                        if !skip_canvas {
                                        if let Some(pos) =
                                            response.interact_pointer_pos().or(pointer_pos)
                                        {
                                            // Marker lane interactions
                                            if marker_rect.contains(pos) {
                                                let hit_marker = marker_rects
                                                    .iter()
                                                    .rev()
                                                    .find(|(_, _, r)| r.contains(pos))
                                                    .map(|&(id, tick, _)| (id, tick));
                                                if secondary_click {
                                                    if let Some((mid, _)) = hit_marker {
                                                        self.marker_menu = Some((mid, pos, false));
                                                    }
                                                } else if primary_double {
                                                    if let Some((mid, _)) = hit_marker {
                                                        if let Some((s, e)) = project
                                                            .playlist
                                                            .marker_span_ticks(mid)
                                                        {
                                                            self.push_undo(&project.playlist);
                                                            project.playlist.loop_enabled = true;
                                                            project.playlist.loop_start_tick = s;
                                                            project.playlist.loop_end_tick = e;
                                                            audio.send(AudioCommand::SeekTick(
                                                                s as f64,
                                                            ));
                                                            dirty_playlist = true;
                                                        }
                                                    } else {
                                                        let tick_raw = ((pos.x - grid_rect.left())
                                                            / px_per_tick)
                                                            .max(0.0)
                                                            as u32;
                                                        let tick = Self::snap_floor(
                                                            tick_raw, snap_ticks,
                                                        );
                                                        let name = format!(
                                                            "{} {}",
                                                            lang.pick("Bölüm", "Section"),
                                                            project.playlist.markers.len() + 1
                                                        );
                                                        self.push_undo(&project.playlist);
                                                        let mid = project
                                                            .playlist
                                                            .add_marker(tick, name);
                                                        self.marker_menu = Some((mid, pos, true));
                                                    }
                                                } else if primary_pressed {
                                                    if let Some((mid, mtick)) = hit_marker {
                                                        if alt_down {
                                                            if let Some((s, e)) = project
                                                                .playlist
                                                                .marker_span_ticks(mid)
                                                            {
                                                                self.push_undo(&project.playlist);
                                                                project.playlist.loop_enabled =
                                                                    true;
                                                                project.playlist.loop_start_tick =
                                                                    s;
                                                                project.playlist.loop_end_tick = e;
                                                                audio.send(AudioCommand::SeekTick(
                                                                    s as f64,
                                                                ));
                                                                dirty_playlist = true;
                                                            }
                                                        } else {
                                                            audio.send(AudioCommand::SeekTick(
                                                                mtick as f64,
                                                            ));
                                                            self.dragging_marker =
                                                                Some((mid, false));
                                                        }
                                                    }
                                                }
                                            }

                                            // Active marker drag
                                            if primary_down {
                                                if let Some((mid, mut undo_pushed)) =
                                                    self.dragging_marker.take()
                                                {
                                                    let tick_raw = ((pos.x - grid_rect.left())
                                                        / px_per_tick)
                                                        .max(0.0)
                                                        as u32;
                                                    let new_tick =
                                                        Self::snap_round(tick_raw, snap_ticks);
                                                    let cur_tick = project
                                                        .playlist
                                                        .markers
                                                        .iter()
                                                        .find(|m| m.id == mid)
                                                        .map(|m| m.tick);
                                                    if cur_tick != Some(new_tick) {
                                                        if !undo_pushed {
                                                            self.push_undo(&project.playlist);
                                                            undo_pushed = true;
                                                        }
                                                        project
                                                            .playlist
                                                            .move_marker(mid, new_tick);
                                                    }
                                                    self.dragging_marker = Some((mid, undo_pushed));
                                                }
                                            }
                                            // Ruler interactions: left-click/drag scrubs playhead; right-drag or Shift-drag sets loop
                                            if ruler_rect.contains(pos) {
                                                let tick_raw = ((pos.x - grid_rect.left())
                                                    / px_per_tick)
                                                    .max(0.0)
                                                    as u32;
                                                let bar_tick =
                                                    (tick_raw / TICKS_PER_BAR) * TICKS_PER_BAR;

                                                if secondary_pressed
                                                    || (primary_pressed && shift_down)
                                                {
                                                    self.loop_drag_anchor = Some(bar_tick);
                                                    project.playlist.loop_enabled = true;
                                                    project.playlist.loop_start_tick = bar_tick;
                                                    project.playlist.loop_end_tick =
                                                        bar_tick + TICKS_PER_BAR;
                                                    dirty_playlist = true;
                                                } else if primary_pressed && !shift_down {
                                                    self.scrubbing_ruler = true;
                                                    self.last_scrub_tick = Some(tick_raw);
                                                    audio.send(AudioCommand::SeekTick(
                                                        tick_raw as f64,
                                                    ));
                                                }
                                            }

                                            if self.scrubbing_ruler && primary_down && !shift_down {
                                                let tick_raw = ((pos.x - grid_rect.left())
                                                    / px_per_tick)
                                                    .max(0.0)
                                                    as u32;
                                                if self.last_scrub_tick != Some(tick_raw) {
                                                    self.last_scrub_tick = Some(tick_raw);
                                                    audio.send(AudioCommand::SeekTick(
                                                        tick_raw as f64,
                                                    ));
                                                }
                                            }

                                            if let Some(anchor) = self.loop_drag_anchor {
                                                if secondary_down || (primary_down && shift_down) {
                                                    let tick_raw = ((pos.x - grid_rect.left())
                                                        / px_per_tick)
                                                        .max(0.0)
                                                        as u32;
                                                    let bar_tick = ((tick_raw / TICKS_PER_BAR) + 1)
                                                        * TICKS_PER_BAR;
                                                    let (s, e) = if bar_tick >= anchor {
                                                        (anchor, bar_tick.max(anchor + TICKS_PER_BAR))
                                                    } else {
                                                        (
                                                            bar_tick.saturating_sub(TICKS_PER_BAR),
                                                            anchor + TICKS_PER_BAR,
                                                        )
                                                    };
                                                    if s != project.playlist.loop_start_tick
                                                        || e != project.playlist.loop_end_tick
                                                    {
                                                        project.playlist.loop_start_tick = s;
                                                        project.playlist.loop_end_tick = e;
                                                        dirty_playlist = true;
                                                    }
                                                }
                                            }

                                            // Shift+Right-click opens Clip Context Menu; plain Right-click deletes immediately
                                            if secondary_click && grid_rect.contains(pos) {
                                                if let Some(pos_idx) = project
                                                    .playlist
                                                    .clips
                                                    .iter()
                                                    .rposition(|c| {
                                                        track_to_vis_row
                                                            .get(c.track_idx)
                                                            .copied()
                                                            .flatten()
                                                            .map(|vr| {
                                                                clip_rect(c, grid_rect, px_per_tick, vr, th)
                                                                    .contains(pos)
                                                            })
                                                            .unwrap_or(false)
                                                    })
                                                {
                                                    if shift_down {
                                                        let cid =
                                                            project.playlist.clips[pos_idx].id;
                                                        self.clip_menu = Some((cid, pos));
                                                        self.selected_clips.clear();
                                                        self.selected_clips.insert(cid);
                                                    } else if matches!(
                                                        project.playlist.clips[pos_idx].kind,
                                                        PlaylistClipKind::Automation { .. }
                                                    ) && {
                                                        let vr = track_to_vis_row
                                                            [project.playlist.clips[pos_idx].track_idx]
                                                            .unwrap_or(0);
                                                        let cr = clip_rect(
                                                            &project.playlist.clips[pos_idx],
                                                            grid_rect,
                                                            px_per_tick,
                                                            vr,
                                                            th,
                                                        );
                                                        pos.y > cr.top() + CLIP_HEADER_H
                                                    } {
                                                        let vr = track_to_vis_row
                                                            [project.playlist.clips[pos_idx].track_idx]
                                                            .unwrap_or(0);
                                                        let cr = clip_rect(
                                                            &project.playlist.clips[pos_idx],
                                                            grid_rect,
                                                            px_per_tick,
                                                            vr,
                                                            th,
                                                        );
                                                        let body = clip_wave_rect(cr);
                                                        let offset = project.playlist.clips[pos_idx]
                                                            .content_offset_ticks;
                                                        let len = project.playlist.clips[pos_idx]
                                                            .length_ticks;
                                                        let hit_pt = match &project.playlist.clips
                                                            [pos_idx]
                                                            .kind
                                                        {
                                                            PlaylistClipKind::Automation {
                                                                points,
                                                                ..
                                                            } => points.iter().position(|pt| {
                                                                let ppos = auto_point_pos(
                                                                    body,
                                                                    pt.tick,
                                                                    pt.value,
                                                                    offset,
                                                                    len,
                                                                );
                                                                pos.distance(ppos) <= 7.5
                                                            }),
                                                            _ => None,
                                                        };
                                                        if let Some(pidx) = hit_pt {
                                                            let can_del = matches!(
                                                                &project.playlist.clips[pos_idx].kind,
                                                                PlaylistClipKind::Automation { points, .. } if points.len() > 2
                                                            );
                                                            if can_del {
                                                                self.push_undo(&project.playlist);
                                                                if let PlaylistClipKind::Automation {
                                                                    points,
                                                                    ..
                                                                } = &mut project.playlist.clips
                                                                    [pos_idx]
                                                                    .kind
                                                                {
                                                                    points.remove(pidx);
                                                                }
                                                                dirty_playlist = true;
                                                            }
                                                        } else {
                                                            let frac_x = ((pos.x - body.left())
                                                                / body.width().max(1.0))
                                                            .clamp(0.0, 1.0);
                                                            let mut local_tick = (offset as f32
                                                                + frac_x * len.max(1) as f32)
                                                                .round()
                                                                as u32;
                                                            if !alt_down && snap_ticks > 1 {
                                                                local_tick = Self::snap_round(
                                                                    local_tick, snap_ticks,
                                                                )
                                                                .clamp(
                                                                    offset,
                                                                    offset.saturating_add(len),
                                                                );
                                                            }
                                                            let val = ((body.bottom() - pos.y)
                                                                / body.height().max(1.0))
                                                            .clamp(0.0, 1.0);
                                                            self.push_undo(&project.playlist);
                                                            if let PlaylistClipKind::Automation {
                                                                points,
                                                                ..
                                                            } = &mut project.playlist.clips[pos_idx]
                                                                .kind
                                                            {
                                                                points.push(AutomationPoint {
                                                                    tick: local_tick,
                                                                    value: val,
                                                                    tension: 0.0,
                                                                });
                                                                points.sort_by_key(|p| p.tick);
                                                            }
                                                            dirty_playlist = true;
                                                        }
                                                    } else {
                                                        self.push_undo(&project.playlist);
                                                        let removed = project
                                                            .playlist
                                                            .clips
                                                            .remove(pos_idx);
                                                        self.selected_clips.remove(&removed.id);
                                                        dirty_playlist = true;
                                                    }
                                                }
                                            }

                                            // Double-click resets Audio Clip Fade-In, Fade-Out, or Gain handle
                                            if primary_double && grid_rect.contains(pos) {
                                                if let Some(idx) = project
                                                    .playlist
                                                    .clips
                                                    .iter()
                                                    .rposition(|c| {
                                                        track_to_vis_row
                                                            .get(c.track_idx)
                                                            .copied()
                                                            .flatten()
                                                            .map(|vr| {
                                                                clip_rect(c, grid_rect, px_per_tick, vr, th)
                                                                    .contains(pos)
                                                            })
                                                            .unwrap_or(false)
                                                    })
                                                {
                                                    let vr = track_to_vis_row[project.playlist.clips[idx].track_idx].unwrap_or(0);
                                                    let cr = clip_rect(
                                                        &project.playlist.clips[idx],
                                                        grid_rect,
                                                        px_per_tick,
                                                        vr,
                                                        th,
                                                    );
                                                    if let PlaylistClipKind::Audio {
                                                        gain,
                                                        fade_in_ticks,
                                                        fade_out_ticks,
                                                        ..
                                                    } = project.playlist.clips[idx].kind
                                                    {
                                                        let fi_h = clip_fade_in_handle(
                                                            cr,
                                                            fade_in_ticks,
                                                            px_per_tick,
                                                        );
                                                        let fo_h = clip_fade_out_handle(
                                                            cr,
                                                            fade_out_ticks,
                                                            px_per_tick,
                                                        );
                                                        let g_r = clip_gain_handle_rect(cr, gain)
                                                            .expand(4.0);
                                                        if pos.distance(fi_h) <= 8.0
                                                            && fade_in_ticks > 0
                                                        {
                                                            self.push_undo(&project.playlist);
                                                            if let PlaylistClipKind::Audio {
                                                                fade_in_ticks,
                                                                ..
                                                            } = &mut project.playlist.clips[idx]
                                                                .kind
                                                            {
                                                                *fade_in_ticks = 0;
                                                            }
                                                            self.drag = None;
                                                            dirty_playlist = true;
                                                        } else if pos.distance(fo_h) <= 8.0
                                                            && fade_out_ticks > 0
                                                        {
                                                            self.push_undo(&project.playlist);
                                                            if let PlaylistClipKind::Audio {
                                                                fade_out_ticks,
                                                                ..
                                                            } = &mut project.playlist.clips[idx]
                                                                .kind
                                                            {
                                                                *fade_out_ticks = 0;
                                                            }
                                                            self.drag = None;
                                                            dirty_playlist = true;
                                                        } else if cr.width() >= 28.0
                                                            && g_r.contains(pos)
                                                            && (gain - 1.0).abs() > 0.005
                                                        {
                                                            self.push_undo(&project.playlist);
                                                            if let PlaylistClipKind::Audio {
                                                                gain,
                                                                ..
                                                            } = &mut project.playlist.clips[idx]
                                                                .kind
                                                            {
                                                                *gain = 1.0;
                                                            }
                                                            self.drag = None;
                                                            dirty_playlist = true;
                                                        }
                                                    } else if let PlaylistClipKind::Automation {
                                                        target,
                                                        points,
                                                        ..
                                                    } = &project.playlist.clips[idx].kind
                                                    {
                                                        let body = clip_wave_rect(cr);
                                                        let offset = project.playlist.clips[idx]
                                                            .content_offset_ticks;
                                                        let len = project.playlist.clips[idx]
                                                            .length_ticks;
                                                        let def_norm = target.default_norm();
                                                        let hit_pt = points.iter().position(|pt| {
                                                            pos.distance(auto_point_pos(
                                                                body, pt.tick, pt.value, offset,
                                                                len,
                                                            )) <= 7.5
                                                        });
                                                        let hit_seg = if hit_pt.is_none() {
                                                            (0..points.len().saturating_sub(1))
                                                                .find(|&si| {
                                                                    let mp = auto_tension_pos(
                                                                        body,
                                                                        &points[si],
                                                                        &points[si + 1],
                                                                        offset,
                                                                        len,
                                                                    );
                                                                    pos.distance(mp) <= 7.5
                                                                })
                                                        } else {
                                                            None
                                                        };
                                                        if let Some(pidx) = hit_pt {
                                                            self.push_undo(&project.playlist);
                                                            if let PlaylistClipKind::Automation {
                                                                points,
                                                                ..
                                                            } = &mut project.playlist.clips[idx]
                                                                .kind
                                                            {
                                                                points[pidx].value = def_norm;
                                                            }
                                                            self.drag = None;
                                                            dirty_playlist = true;
                                                        } else if let Some(sidx) = hit_seg {
                                                            self.push_undo(&project.playlist);
                                                            if let PlaylistClipKind::Automation {
                                                                points,
                                                                ..
                                                            } = &mut project.playlist.clips[idx]
                                                                .kind
                                                            {
                                                                points[sidx].tension = 0.0;
                                                            }
                                                            self.drag = None;
                                                            dirty_playlist = true;
                                                        }
                                                    }
                                                }
                                            }

                                            // Primary press on grid — check clip menu icon first, then dispatch by tool
                                            if primary_pressed
                                                && grid_rect.contains(pos)
                                                && dragging_sample.is_none()
                                            {
                                                let hit_idx = project
                                                    .playlist
                                                    .clips
                                                    .iter()
                                                    .rposition(|c| {
                                                        track_to_vis_row
                                                            .get(c.track_idx)
                                                            .copied()
                                                            .flatten()
                                                            .map(|vr| {
                                                                clip_rect(c, grid_rect, px_per_tick, vr, th)
                                                                    .contains(pos)
                                                            })
                                                            .unwrap_or(false)
                                                    });
                                                // Shift+click on empty grid is reserved; only allow Shift+click on clips (e.g. edge stretch).
                                                let mut opened_menu = shift_down && hit_idx.is_none();
                                                if !opened_menu {
                                                if let Some(idx) = hit_idx {
                                                    let vr = track_to_vis_row[project.playlist.clips[idx].track_idx].unwrap_or(0);
                                                    let cr = clip_rect(
                                                        &project.playlist.clips[idx],
                                                        grid_rect,
                                                        px_per_tick,
                                                        vr,
                                                        th,
                                                    );
                                                    if cr.width() >= 24.0
                                                        && clip_menu_btn_rect(cr).contains(pos)
                                                    {
                                                        let cid = project.playlist.clips[idx].id;
                                                        let anchor =
                                                            clip_menu_btn_rect(cr).left_bottom();
                                                        self.clip_menu = Some((cid, anchor));
                                                        self.selected_clips.clear();
                                                        self.selected_clips.insert(cid);
                                                        opened_menu = true;
                                                    }
                                                }
                                                }

                                                if !opened_menu {
                                                let ctrl_down = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                                                if ctrl_down {
                                                    self.marquee_start = Some(pos);
                                                    if !shift_down {
                                                        self.selected_clips.clear();
                                                    }
                                                } else {
                                                // FL Studio pick-up brush: clicking any Pattern or Audio clip selects it for Draw/Paint!
                                                if let Some(idx) = hit_idx {
                                                    match &project.playlist.clips[idx].kind {
                                                        PlaylistClipKind::Pattern { pattern_idx } => {
                                                            if *pattern_idx < project.patterns.len() {
                                                                self.brush = ClipBrush::Pattern(*pattern_idx);
                                                                project.active_pattern = *pattern_idx;
                                                                audio.send(AudioCommand::SetActivePattern(*pattern_idx));
                                                            }
                                                        }
                                                        PlaylistClipKind::Audio {
                                                            sample_id: Some(sid),
                                                            sample_path,
                                                            sample_name,
                                                            ..
                                                        } => {
                                                            self.brush = ClipBrush::Audio {
                                                                sample_id: *sid,
                                                                path: sample_path.clone(),
                                                                name: sample_name.clone(),
                                                            };
                                                        }
                                                        _ => {}
                                                    }
                                                }
                                                match self.tool {
                                                    PlaylistTool::Draw => {
                                                        if let Some(idx) = hit_idx {
                                                            let clip = &project.playlist.clips[idx];
                                                            let vr = track_to_vis_row[clip.track_idx].unwrap_or(0);
                                                            let cr = clip_rect(
                                                                clip,
                                                                grid_rect,
                                                                px_per_tick,
                                                                vr,
                                                                th,
                                                            );
                                                            let mut handled_audio = false;
                                                            if let PlaylistClipKind::Audio {
                                                                gain,
                                                                fade_in_ticks,
                                                                fade_out_ticks,
                                                                ..
                                                            } = clip.kind
                                                            {
                                                                let fi_h = clip_fade_in_handle(
                                                                    cr,
                                                                    fade_in_ticks,
                                                                    px_per_tick,
                                                                );
                                                                let fo_h = clip_fade_out_handle(
                                                                    cr,
                                                                    fade_out_ticks,
                                                                    px_per_tick,
                                                                );
                                                                let g_r =
                                                                    clip_gain_handle_rect(cr, gain)
                                                                        .expand(3.5);
                                                                if cr.width() >= 22.0
                                                                    && pos.distance(fi_h) <= 7.0
                                                                {
                                                                    self.drag =
                                                                        Some(ClipDrag::FadeIn {
                                                                            clip_id: clip.id,
                                                                            undo_pushed: false,
                                                                        });
                                                                    handled_audio = true;
                                                                } else if cr.width() >= 22.0
                                                                    && pos.distance(fo_h) <= 7.0
                                                                {
                                                                    self.drag =
                                                                        Some(ClipDrag::FadeOut {
                                                                            clip_id: clip.id,
                                                                            undo_pushed: false,
                                                                        });
                                                                    handled_audio = true;
                                                                } else if cr.width() >= 28.0
                                                                    && g_r.contains(pos)
                                                                {
                                                                    self.drag =
                                                                        Some(ClipDrag::ClipGain {
                                                                            clip_id: clip.id,
                                                                            grab_y: pos.y,
                                                                            orig_norm: gain_to_norm(
                                                                                gain,
                                                                            ),
                                                                            undo_pushed: false,
                                                                        });
                                                                    handled_audio = true;
                                                                }
                                                            } else if let PlaylistClipKind::Automation {
                                                                points,
                                                                ..
                                                            } = &clip.kind
                                                            {
                                                                let body = clip_wave_rect(cr);
                                                                let offset =
                                                                    clip.content_offset_ticks;
                                                                let len = clip.length_ticks;
                                                                if let Some(pidx) =
                                                                    points.iter().position(|pt| {
                                                                        pos.distance(auto_point_pos(
                                                                            body, pt.tick,
                                                                            pt.value, offset, len,
                                                                        )) <= 7.5
                                                                    })
                                                                {
                                                                    self.drag = Some(
                                                                        ClipDrag::AutoPoint {
                                                                            clip_id: clip.id,
                                                                            point_idx: pidx,
                                                                            undo_pushed: false,
                                                                        },
                                                                    );
                                                                    handled_audio = true;
                                                                } else if let Some(sidx) =
                                                                    (0..points
                                                                        .len()
                                                                        .saturating_sub(1))
                                                                        .find(|&si| {
                                                                            let mp = auto_tension_pos(
                                                                                body,
                                                                                &points[si],
                                                                                &points[si + 1],
                                                                                offset,
                                                                                len,
                                                                            );
                                                                            pos.distance(mp) <= 7.5
                                                                        })
                                                                {
                                                                    let sign = if points[sidx + 1]
                                                                        .value
                                                                        >= points[sidx].value
                                                                    {
                                                                        1.0_f32
                                                                    } else {
                                                                        -1.0_f32
                                                                    };
                                                                    self.drag = Some(
                                                                        ClipDrag::AutoTension {
                                                                            clip_id: clip.id,
                                                                            seg_idx: sidx,
                                                                            grab_y: pos.y,
                                                                            orig_tension: points
                                                                                [sidx]
                                                                                .tension,
                                                                            invert_sign: sign,
                                                                            undo_pushed: false,
                                                                        },
                                                                    );
                                                                    handled_audio = true;
                                                                }
                                                            }
                                                            if !handled_audio {
                                                                let orig_stretch = match &clip.kind {
                                                                    PlaylistClipKind::Audio {
                                                                        stretch_rate,
                                                                        ..
                                                                    } => Some(*stretch_rate),
                                                                    _ => None,
                                                                };
                                                                let do_stretch = orig_stretch.is_some()
                                                                    && (self.stretch_mode
                                                                        || shift_down);
                                                                if (cr.right() - pos.x) <= 7.0 {
                                                                    self.drag =
                                                                        Some(ClipDrag::ResizeRight {
                                                                            clip_id: clip.id,
                                                                            stretch: do_stretch,
                                                                            orig_len: clip
                                                                                .length_ticks,
                                                                            orig_offset: clip
                                                                                .content_offset_ticks,
                                                                            orig_stretch: orig_stretch
                                                                                .unwrap_or(1.0),
                                                                            undo_pushed: false,
                                                                        });
                                                                } else if (pos.x - cr.left()) <= 7.0
                                                                {
                                                                    self.drag =
                                                                        Some(ClipDrag::ResizeLeft {
                                                                            clip_id: clip.id,
                                                                            stretch: do_stretch,
                                                                            orig_start: clip
                                                                                .start_tick,
                                                                            orig_len: clip
                                                                                .length_ticks,
                                                                            orig_offset: clip
                                                                                .content_offset_ticks,
                                                                            orig_stretch: orig_stretch
                                                                                .unwrap_or(1.0),
                                                                            undo_pushed: false,
                                                                        });
                                                                } else {
                                                                    if !self
                                                                        .selected_clips
                                                                        .contains(&clip.id)
                                                                    {
                                                                        self.selected_clips.clear();
                                                                        self.selected_clips
                                                                            .insert(clip.id);
                                                                        if !alt_down {
                                                                            self.selected_clips = project
                                                                                .playlist
                                                                                .expand_selection_with_groups(&self.selected_clips);
                                                                        }
                                                                    } else if !alt_down {
                                                                        self.selected_clips = project
                                                                            .playlist
                                                                            .expand_selection_with_groups(&self.selected_clips);
                                                                    }
                                                                    let grab_tick = ((pos.x
                                                                        - grid_rect.left())
                                                                        / px_per_tick)
                                                                        .max(0.0)
                                                                        as i64;
                                                                    let grab_vis_row = ((pos.y
                                                                        - grid_rect.top())
                                                                        / th)
                                                                        .floor()
                                                                        as i32;
                                                                    let originals = project
                                                                        .playlist
                                                                        .clips
                                                                        .iter()
                                                                        .filter(|c| {
                                                                            self.selected_clips
                                                                                .contains(&c.id)
                                                                        })
                                                                        .map(|c| {
                                                                            let vr = track_to_vis_row
                                                                                .get(c.track_idx)
                                                                                .copied()
                                                                                .flatten()
                                                                                .unwrap_or(0);
                                                                            (
                                                                                c.id,
                                                                                c.start_tick,
                                                                                vr,
                                                                            )
                                                                        })
                                                                        .collect();
                                                                    self.drag =
                                                                        Some(ClipDrag::Move {
                                                                            grab_tick,
                                                                            grab_track: grab_vis_row,
                                                                            originals,
                                                                            undo_pushed: false,
                                                                        });
                                                                }
                                                            }
                                                        } else {
                                                            let vis_row = ((pos.y
                                                                - grid_rect.top())
                                                                / th)
                                                                .clamp(
                                                                    0.0,
                                                                    (vis_count - 1) as f32,
                                                                )
                                                                as usize;
                                                            let track_idx = visible_tracks[vis_row];
                                                            let raw_tick = ((pos.x
                                                                - grid_rect.left())
                                                                / px_per_tick)
                                                                .max(0.0)
                                                                as u32;
                                                            let start_tick = Self::snap_floor(
                                                                raw_tick, snap_ticks,
                                                            );
                                                            self.push_undo(&project.playlist);
                                                            let new_id = paint_clip_with_brush(
                                                                project,
                                                                &self.brush,
                                                                loaded_samples,
                                                                track_idx,
                                                                start_tick,
                                                            );
                                                            self.selected_clips.clear();
                                                            self.selected_clips.insert(new_id);
                                                            dirty_playlist = true;
                                                        }
                                                    }
                                                    PlaylistTool::Paint => {
                                                        self.paint_last_cell = None;
                                                        self.paint_undo_pushed = false;
                                                    }
                                                    PlaylistTool::Slice => {
                                                        self.slice_line = Some((pos, pos));
                                                    }
                                                    PlaylistTool::Select => {
                                                        self.marquee_start = Some(pos);
                                                        self.selected_clips.clear();
                                                    }
                                                    PlaylistTool::Mute => {
                                                        if let Some(idx) = hit_idx {
                                                            let cid =
                                                                project.playlist.clips[idx].id;
                                                            self.push_undo(&project.playlist);
                                                            if project
                                                                .playlist
                                                                .toggle_mute_clip(cid)
                                                            {
                                                                dirty_playlist = true;
                                                            }
                                                        }
                                                    }
                                                    PlaylistTool::Slip => {
                                                        if let Some(idx) = hit_idx {
                                                            let clip = &project.playlist.clips[idx];
                                                            self.drag = Some(ClipDrag::Slip {
                                                                clip_id: clip.id,
                                                                grab_x: pos.x,
                                                                orig_offset: clip
                                                                    .content_offset_ticks,
                                                                undo_pushed: false,
                                                            });
                                                        }
                                                    }
                                                }
                                                }
                                                }
                                            }

                                            // Continuous Paint tool drag
                                            if primary_down
                                                && self.tool == PlaylistTool::Paint
                                                && grid_rect.contains(pos)
                                                && !shift_down
                                                && self.marquee_start.is_none()
                                                && !self.scrubbing_ruler
                                                && dragging_sample.is_none()
                                            {
                                                let vis_row = ((pos.y - grid_rect.top()) / th)
                                                    .clamp(0.0, (vis_count - 1) as f32)
                                                    as usize;
                                                let track_idx = visible_tracks[vis_row];
                                                let raw_tick = ((pos.x - grid_rect.left())
                                                    / px_per_tick)
                                                    .max(0.0)
                                                    as u32;
                                                let brush_len = brush_length_ticks(
                                                    project,
                                                    &self.brush,
                                                    loaded_samples,
                                                );
                                                let step = if alt_down {
                                                    brush_len.max(24)
                                                } else {
                                                    snap_ticks.max(24)
                                                };
                                                let start_tick = (raw_tick / step) * step;
                                                let cell = (track_idx, start_tick);
                                                if self.paint_last_cell != Some(cell) {
                                                    let overlaps =
                                                        project.playlist.clips.iter().any(|c| {
                                                            c.track_idx == track_idx
                                                                && start_tick < c.end_tick()
                                                                && start_tick + brush_len
                                                                    > c.start_tick
                                                        });
                                                    if !overlaps {
                                                        if !self.paint_undo_pushed {
                                                            self.push_undo(&project.playlist);
                                                            self.paint_undo_pushed = true;
                                                        }
                                                        paint_clip_with_brush(
                                                            project,
                                                            &self.brush,
                                                            loaded_samples,
                                                            track_idx,
                                                            start_tick,
                                                        );
                                                        dirty_playlist = true;
                                                    }
                                                    self.paint_last_cell = Some(cell);
                                                }
                                            }

                                            // Active Slice drag line
                                            if primary_down {
                                                if let Some((start, _)) = self.slice_line {
                                                    let raw_tick = ((pos.x - grid_rect.left())
                                                        / px_per_tick)
                                                        .max(0.0)
                                                        as u32;
                                                    let snapped =
                                                        Self::snap_round(raw_tick, snap_ticks);
                                                    let sx = grid_rect.left()
                                                        + snapped as f32 * px_per_tick;
                                                    self.slice_line = Some((
                                                        Pos2::new(sx, start.y),
                                                        Pos2::new(sx, pos.y),
                                                    ));
                                                }
                                            }

                                            // Active Marquee box selection
                                            if primary_down {
                                                if let Some(m_start) = self.marquee_start {
                                                    let sel_rect =
                                                        Rect::from_two_pos(m_start, pos);
                                                    p.rect_filled(
                                                        sel_rect,
                                                        CornerRadius::same(2),
                                                        Color32::from_rgba_unmultiplied(
                                                            45, 212, 191, 36,
                                                        ),
                                                    );
                                                    p.rect_stroke(
                                                        sel_rect,
                                                        CornerRadius::same(2),
                                                        Stroke::new(1.2_f32, ACCENT_TEAL),
                                                        StrokeKind::Inside,
                                                    );
                                                    self.selected_clips.clear();
                                                    for clip in &project.playlist.clips {
                                                        let Some(vr) = track_to_vis_row
                                                            .get(clip.track_idx)
                                                            .copied()
                                                            .flatten()
                                                        else {
                                                            continue;
                                                        };
                                                        if sel_rect.intersects(clip_rect(
                                                            clip,
                                                            grid_rect,
                                                            px_per_tick,
                                                            vr,
                                                            th,
                                                        )) {
                                                            self.selected_clips.insert(clip.id);
                                                        }
                                                    }
                                                    self.selected_clips = project
                                                        .playlist
                                                        .expand_selection_with_groups(
                                                            &self.selected_clips,
                                                        );
                                                }
                                            }

                                            // Active Clip Drag (Move / ResizeRight / ResizeLeft / Slip)
                                            if primary_down {
                                                if let Some(mut drag) = self.drag.take() {
                                                    match &mut drag {
                                                        ClipDrag::Move {
                                                            grab_tick,
                                                            grab_track,
                                                            originals,
                                                            undo_pushed,
                                                        } => {
                                                            let cur_tick = ((pos.x
                                                                - grid_rect.left())
                                                                / px_per_tick)
                                                                .max(0.0)
                                                                as i64;
                                                            let cur_vis_row = ((pos.y
                                                                - grid_rect.top())
                                                                / th)
                                                                .floor()
                                                                as i32;
                                                            let delta_t_raw = cur_tick - *grab_tick;
                                                            let delta_t = if snap_ticks <= 1 {
                                                                delta_t_raw
                                                            } else {
                                                                let st = snap_ticks as i64;
                                                                ((delta_t_raw
                                                                    + (st / 2)
                                                                        * delta_t_raw.signum())
                                                                    / st)
                                                                    * st
                                                            };
                                                            let delta_vr = cur_vis_row - *grab_track;
                                                            let mut any_changed = false;
                                                            for &(cid, orig_st, orig_vr) in
                                                                originals.iter()
                                                            {
                                                                if let Some(clip) = project
                                                                    .playlist
                                                                    .clips
                                                                    .iter()
                                                                    .find(|c| c.id == cid)
                                                                {
                                                                    let ns = (orig_st as i64
                                                                        + delta_t)
                                                                        .max(0)
                                                                        as u32;
                                                                    let nvr = (orig_vr as i32
                                                                        + delta_vr)
                                                                        .clamp(
                                                                            0,
                                                                            (vis_count - 1) as i32,
                                                                        )
                                                                        as usize;
                                                                    let nt = visible_tracks[nvr];
                                                                    if ns != clip.start_tick
                                                                        || nt != clip.track_idx
                                                                    {
                                                                        any_changed = true;
                                                                        break;
                                                                    }
                                                                }
                                                            }
                                                            if any_changed {
                                                                if !*undo_pushed {
                                                                    self.push_undo(
                                                                        &project.playlist,
                                                                    );
                                                                    *undo_pushed = true;
                                                                }
                                                                for &(cid, orig_st, orig_vr) in
                                                                    originals.iter()
                                                                {
                                                                    if let Some(clip) = project
                                                                        .playlist
                                                                        .clips
                                                                        .iter_mut()
                                                                        .find(|c| c.id == cid)
                                                                    {
                                                                        clip.start_tick = (orig_st
                                                                            as i64
                                                                            + delta_t)
                                                                            .max(0)
                                                                            as u32;
                                                                        let nvr = (orig_vr as i32
                                                                            + delta_vr)
                                                                            .clamp(
                                                                                0,
                                                                                (vis_count - 1)
                                                                                    as i32,
                                                                            )
                                                                            as usize;
                                                                        clip.track_idx =
                                                                            visible_tracks[nvr];
                                                                    }
                                                                }
                                                                dirty_playlist = true;
                                                            }
                                                        }
                                                        ClipDrag::ResizeRight {
                                                            clip_id,
                                                            stretch,
                                                            orig_len,
                                                            orig_offset,
                                                            orig_stretch,
                                                            undo_pushed,
                                                        } => {
                                                            let raw_end = ((pos.x
                                                                - grid_rect.left())
                                                                / px_per_tick)
                                                                .max(0.0)
                                                                as u32;
                                                            let snapped_end = Self::snap_round(
                                                                raw_end, snap_ticks,
                                                            );
                                                            let min_len = if snap_ticks <= 1 {
                                                                12
                                                            } else {
                                                                snap_ticks.max(12)
                                                            };
                                                            let target = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .map(|idx| {
                                                                    let c = &project.playlist.clips[idx];
                                                                    let raw_nl = snapped_end
                                                                        .saturating_sub(c.start_tick)
                                                                        .max(min_len);
                                                                    if *stretch {
                                                                        let (nl, ns) =
                                                                            compute_edge_stretch(
                                                                                *orig_len,
                                                                                *orig_stretch,
                                                                                raw_nl,
                                                                                min_len,
                                                                            );
                                                                        let cur_sr = match &c.kind {
                                                                            PlaylistClipKind::Audio {
                                                                                stretch_rate,
                                                                                ..
                                                                            } => *stretch_rate,
                                                                            _ => 1.0,
                                                                        };
                                                                        (
                                                                            idx,
                                                                            nl,
                                                                            Some(ns),
                                                                            nl != c.length_ticks
                                                                                || (ns - cur_sr)
                                                                                    .abs()
                                                                                    > 1e-4,
                                                                        )
                                                                    } else {
                                                                        (
                                                                            idx,
                                                                            raw_nl,
                                                                            None,
                                                                            raw_nl
                                                                                != c.length_ticks,
                                                                        )
                                                                    }
                                                                });
                                                            if let Some((
                                                                idx,
                                                                new_len,
                                                                new_stretch,
                                                                changed,
                                                            )) = target
                                                            {
                                                                if let Some(ns) = new_stretch {
                                                                    draw_stretch_tooltip(
                                                                        ui.painter(),
                                                                        pos,
                                                                        ns,
                                                                    );
                                                                }
                                                                if changed {
                                                                    if !*undo_pushed {
                                                                        self.push_undo(
                                                                            &project.playlist,
                                                                        );
                                                                        *undo_pushed = true;
                                                                    }
                                                                    let clip = &mut project
                                                                        .playlist
                                                                        .clips[idx];
                                                                    clip.length_ticks = new_len;
                                                                    if let Some(ns) = new_stretch {
                                                                        clip.content_offset_ticks =
                                                                            rescale_content_offset(
                                                                                *orig_offset,
                                                                                *orig_stretch,
                                                                                ns,
                                                                            );
                                                                    }
                                                                    if let PlaylistClipKind::Audio {
                                                                        fade_in_ticks,
                                                                        fade_out_ticks,
                                                                        stretch_rate,
                                                                        ..
                                                                    } = &mut clip.kind
                                                                    {
                                                                        if let Some(ns) =
                                                                            new_stretch
                                                                        {
                                                                            *stretch_rate = ns;
                                                                        }
                                                                        *fade_in_ticks =
                                                                            (*fade_in_ticks)
                                                                                .min(new_len);
                                                                        *fade_out_ticks =
                                                                            (*fade_out_ticks)
                                                                                .min(new_len);
                                                                    }
                                                                    dirty_playlist = true;
                                                                }
                                                            }
                                                        }
                                                        ClipDrag::ResizeLeft {
                                                            clip_id,
                                                            stretch,
                                                            orig_start,
                                                            orig_len,
                                                            orig_offset,
                                                            orig_stretch,
                                                            undo_pushed,
                                                        } => {
                                                            let raw_start = ((pos.x
                                                                - grid_rect.left())
                                                                / px_per_tick)
                                                                .max(0.0)
                                                                as u32;
                                                            let snapped_start = Self::snap_round(
                                                                raw_start, snap_ticks,
                                                            );
                                                            let orig_end = orig_start
                                                                .saturating_add(*orig_len);
                                                            let min_len = if snap_ticks <= 1 {
                                                                12
                                                            } else {
                                                                snap_ticks.max(12)
                                                            };
                                                            let max_start =
                                                                orig_end.saturating_sub(min_len);
                                                            let new_start =
                                                                snapped_start.min(max_start);
                                                            let (eff_start, new_len, new_offset, new_stretch) =
                                                                if *stretch {
                                                                    let raw_len = orig_end
                                                                        .saturating_sub(new_start)
                                                                        .max(min_len);
                                                                    let (nl, ns) =
                                                                        compute_edge_stretch(
                                                                            *orig_len,
                                                                            *orig_stretch,
                                                                            raw_len,
                                                                            min_len,
                                                                        );
                                                                    let es = orig_end
                                                                        .saturating_sub(nl);
                                                                    let no = rescale_content_offset(
                                                                        *orig_offset,
                                                                        *orig_stretch,
                                                                        ns,
                                                                    );
                                                                    (es, nl, no, Some(ns))
                                                                } else {
                                                                    let delta = new_start as i64
                                                                        - *orig_start as i64;
                                                                    let no = (*orig_offset as i64
                                                                        + delta)
                                                                        .max(0)
                                                                        as u32;
                                                                    let es = (*orig_start as i64
                                                                        + (no as i64
                                                                            - *orig_offset as i64))
                                                                        .max(0)
                                                                        as u32;
                                                                    let nl = orig_end
                                                                        .saturating_sub(es)
                                                                        .max(min_len);
                                                                    (es, nl, no, None)
                                                                };
                                                            let target = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .map(|idx| {
                                                                    let c = &project.playlist.clips[idx];
                                                                    let cur_sr = match &c.kind {
                                                                        PlaylistClipKind::Audio {
                                                                            stretch_rate,
                                                                            ..
                                                                        } => *stretch_rate,
                                                                        _ => 1.0,
                                                                    };
                                                                    let sr_diff = new_stretch
                                                                        .map(|ns| {
                                                                            (ns - cur_sr).abs()
                                                                                > 1e-4
                                                                        })
                                                                        .unwrap_or(false);
                                                                    let diff = eff_start
                                                                        != c.start_tick
                                                                        || new_len != c.length_ticks
                                                                        || new_offset
                                                                            != c.content_offset_ticks
                                                                        || sr_diff;
                                                                    (idx, diff)
                                                                });
                                                            if let Some((idx, changed)) = target {
                                                                if let Some(ns) = new_stretch {
                                                                    draw_stretch_tooltip(
                                                                        ui.painter(),
                                                                        pos,
                                                                        ns,
                                                                    );
                                                                }
                                                                if changed {
                                                                    if !*undo_pushed {
                                                                        self.push_undo(
                                                                            &project.playlist,
                                                                        );
                                                                        *undo_pushed = true;
                                                                    }
                                                                    let clip = &mut project
                                                                        .playlist
                                                                        .clips[idx];
                                                                    clip.start_tick = eff_start;
                                                                    clip.length_ticks = new_len;
                                                                    clip.content_offset_ticks =
                                                                        new_offset;
                                                                    if let PlaylistClipKind::Audio {
                                                                        fade_in_ticks,
                                                                        fade_out_ticks,
                                                                        stretch_rate,
                                                                        ..
                                                                    } = &mut clip.kind
                                                                    {
                                                                        if let Some(ns) =
                                                                            new_stretch
                                                                        {
                                                                            *stretch_rate = ns;
                                                                        }
                                                                        *fade_in_ticks =
                                                                            (*fade_in_ticks)
                                                                                .min(new_len);
                                                                        *fade_out_ticks =
                                                                            (*fade_out_ticks)
                                                                                .min(new_len);
                                                                    }
                                                                    dirty_playlist = true;
                                                                }
                                                            }
                                                        }
                                                        ClipDrag::Slip {
                                                            clip_id,
                                                            grab_x,
                                                            orig_offset,
                                                            undo_pushed,
                                                        } => {
                                                            let dx = pos.x - *grab_x;
                                                            let d_ticks = (-dx / px_per_tick)
                                                                .round()
                                                                as i64;
                                                            let new_offset = (*orig_offset as i64
                                                                + d_ticks)
                                                                .max(0)
                                                                as u32;
                                                            let target = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .map(|idx| {
                                                                    let diff = new_offset
                                                                        != project.playlist.clips[idx]
                                                                            .content_offset_ticks;
                                                                    (idx, diff)
                                                                });
                                                            if let Some((idx, true)) = target {
                                                                if !*undo_pushed {
                                                                    self.push_undo(&project.playlist);
                                                                    *undo_pushed = true;
                                                                }
                                                                project.playlist.clips[idx]
                                                                    .content_offset_ticks =
                                                                    new_offset;
                                                                dirty_playlist = true;
                                                            }
                                                        }
                                                        ClipDrag::FadeIn {
                                                            clip_id,
                                                            undo_pushed,
                                                        } => {
                                                            let target = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .and_then(|idx| {
                                                                    let c = &project.playlist.clips[idx];
                                                                    let PlaylistClipKind::Audio {
                                                                        fade_in_ticks,
                                                                        ..
                                                                    } = c.kind
                                                                    else {
                                                                        return None;
                                                                    };
                                                                    let raw_tick = ((pos.x
                                                                        - grid_rect.left())
                                                                        / px_per_tick)
                                                                        .max(0.0);
                                                                    let mut fi = (raw_tick
                                                                        - c.start_tick as f32)
                                                                        .max(0.0)
                                                                        .round()
                                                                        as u32;
                                                                    if shift_down
                                                                        && snap_ticks > 1
                                                                    {
                                                                        fi = Self::snap_round(
                                                                            fi, snap_ticks,
                                                                        );
                                                                    }
                                                                    let fi = fi.min(c.length_ticks);
                                                                    Some((idx, fi, fi != fade_in_ticks))
                                                                });
                                                            if let Some((idx, fi, true)) = target {
                                                                if !*undo_pushed {
                                                                    self.push_undo(
                                                                        &project.playlist,
                                                                    );
                                                                    *undo_pushed = true;
                                                                }
                                                                if let PlaylistClipKind::Audio {
                                                                    fade_in_ticks,
                                                                    ..
                                                                } = &mut project.playlist.clips[idx]
                                                                    .kind
                                                                {
                                                                    *fade_in_ticks = fi;
                                                                }
                                                                dirty_playlist = true;
                                                            }
                                                        }
                                                        ClipDrag::FadeOut {
                                                            clip_id,
                                                            undo_pushed,
                                                        } => {
                                                            let target = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .and_then(|idx| {
                                                                    let c = &project.playlist.clips[idx];
                                                                    let PlaylistClipKind::Audio {
                                                                        fade_out_ticks,
                                                                        ..
                                                                    } = c.kind
                                                                    else {
                                                                        return None;
                                                                    };
                                                                    let raw_tick = ((pos.x
                                                                        - grid_rect.left())
                                                                        / px_per_tick)
                                                                        .max(0.0);
                                                                    let end = c.end_tick() as f32;
                                                                    let mut fo = (end - raw_tick)
                                                                        .max(0.0)
                                                                        .round()
                                                                        as u32;
                                                                    if shift_down
                                                                        && snap_ticks > 1
                                                                    {
                                                                        fo = Self::snap_round(
                                                                            fo, snap_ticks,
                                                                        );
                                                                    }
                                                                    let fo = fo.min(c.length_ticks);
                                                                    Some((
                                                                        idx,
                                                                        fo,
                                                                        fo != fade_out_ticks,
                                                                    ))
                                                                });
                                                            if let Some((idx, fo, true)) = target {
                                                                if !*undo_pushed {
                                                                    self.push_undo(
                                                                        &project.playlist,
                                                                    );
                                                                    *undo_pushed = true;
                                                                }
                                                                if let PlaylistClipKind::Audio {
                                                                    fade_out_ticks,
                                                                    ..
                                                                } = &mut project.playlist.clips[idx]
                                                                    .kind
                                                                {
                                                                    *fade_out_ticks = fo;
                                                                }
                                                                dirty_playlist = true;
                                                            }
                                                        }
                                                        ClipDrag::ClipGain {
                                                            clip_id,
                                                            grab_y,
                                                            orig_norm,
                                                            undo_pushed,
                                                        } => {
                                                            let dy = *grab_y - pos.y;
                                                            let mut norm = (*orig_norm
                                                                + dy / 110.0)
                                                                .clamp(0.0, 1.0);
                                                            // Soft magnet around unity gain (0.0 dB -> norm 0.5)
                                                            if (norm - 0.5).abs() < 0.025 {
                                                                norm = 0.5;
                                                            }
                                                            let new_gain = norm_to_gain(norm);
                                                            let target = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .and_then(|idx| {
                                                                    if let PlaylistClipKind::Audio {
                                                                        gain,
                                                                        ..
                                                                    } = project.playlist.clips[idx]
                                                                        .kind
                                                                    {
                                                                        Some((
                                                                            idx,
                                                                            (new_gain - gain).abs()
                                                                                > 0.002,
                                                                        ))
                                                                    } else {
                                                                        None
                                                                    }
                                                                });
                                                            if let Some((idx, true)) = target {
                                                                if !*undo_pushed {
                                                                    self.push_undo(
                                                                        &project.playlist,
                                                                    );
                                                                    *undo_pushed = true;
                                                                }
                                                                if let PlaylistClipKind::Audio {
                                                                    gain,
                                                                    ..
                                                                } = &mut project.playlist.clips[idx]
                                                                    .kind
                                                                {
                                                                    *gain = new_gain;
                                                                }
                                                                dirty_playlist = true;
                                                            }
                                                            // Live floating gain dB badge near cursor
                                                            let badge_rect = Rect::from_min_size(
                                                                Pos2::new(
                                                                    pos.x + 12.0,
                                                                    pos.y - 22.0,
                                                                ),
                                                                Vec2::new(66.0, 18.0),
                                                            );
                                                            p.rect_filled(
                                                                badge_rect,
                                                                CornerRadius::same(4),
                                                                Color32::from_black_alpha(220),
                                                            );
                                                            p.rect_stroke(
                                                                badge_rect,
                                                                CornerRadius::same(4),
                                                                Stroke::new(1.0_f32, ACCENT_ORANGE),
                                                                StrokeKind::Inside,
                                                            );
                                                            p.text(
                                                                badge_rect.center(),
                                                                egui::Align2::CENTER_CENTER,
                                                                format_gain_db(new_gain),
                                                                egui::FontId::proportional(10.5),
                                                                ACCENT_ORANGE,
                                                            );
                                                        }
                                                        ClipDrag::AutoPoint {
                                                            clip_id,
                                                            point_idx,
                                                            undo_pushed,
                                                        } => {
                                                            let info = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .and_then(|idx| {
                                                                    let c = &project.playlist.clips[idx];
                                                                    let vr = track_to_vis_row
                                                                        .get(c.track_idx)
                                                                        .copied()
                                                                        .flatten()?;
                                                                    let PlaylistClipKind::Automation {
                                                                        target,
                                                                        points,
                                                                        ..
                                                                    } = &c.kind
                                                                    else {
                                                                        return None;
                                                                    };
                                                                    if *point_idx >= points.len() {
                                                                        return None;
                                                                    }
                                                                    let cr = clip_rect(
                                                                        c,
                                                                        grid_rect,
                                                                        px_per_tick,
                                                                        vr,
                                                                        th,
                                                                    );
                                                                    let body = clip_wave_rect(cr);
                                                                    let offset =
                                                                        c.content_offset_ticks;
                                                                    let len = c.length_ticks.max(1);
                                                                    let min_t = if *point_idx == 0 {
                                                                        points[0].tick
                                                                    } else {
                                                                        points[*point_idx - 1]
                                                                            .tick
                                                                            .saturating_add(1)
                                                                    };
                                                                    let max_t = if *point_idx
                                                                        == points.len() - 1
                                                                    {
                                                                        points[*point_idx].tick
                                                                    } else {
                                                                        points[*point_idx + 1]
                                                                            .tick
                                                                            .saturating_sub(1)
                                                                    };
                                                                    let frac_x =
                                                                        ((pos.x - body.left())
                                                                            / body.width().max(1.0))
                                                                        .clamp(0.0, 1.0);
                                                                    let mut new_t = (offset as f32
                                                                        + frac_x * len as f32)
                                                                        .round()
                                                                        as u32;
                                                                    if !alt_down && snap_ticks > 1 {
                                                                        new_t = Self::snap_round(
                                                                            new_t, snap_ticks,
                                                                        );
                                                                    }
                                                                    let new_t =
                                                                        new_t.clamp(min_t, max_t);
                                                                    let new_v =
                                                                        ((body.bottom() - pos.y)
                                                                            / body
                                                                                .height()
                                                                                .max(1.0))
                                                                        .clamp(0.0, 1.0);
                                                                    let cur = points[*point_idx];
                                                                    let changed = new_t != cur.tick
                                                                        || (new_v - cur.value)
                                                                            .abs()
                                                                            > 0.001;
                                                                    Some((
                                                                        idx, *target, new_t, new_v,
                                                                        changed,
                                                                    ))
                                                                });
                                                            if let Some((
                                                                idx,
                                                                target,
                                                                new_t,
                                                                new_v,
                                                                changed,
                                                            )) = info
                                                            {
                                                                if changed {
                                                                    if !*undo_pushed {
                                                                        self.push_undo(
                                                                            &project.playlist,
                                                                        );
                                                                        *undo_pushed = true;
                                                                    }
                                                                    if let PlaylistClipKind::Automation {
                                                                        points,
                                                                        ..
                                                                    } = &mut project.playlist.clips
                                                                        [idx]
                                                                        .kind
                                                                    {
                                                                        points[*point_idx].tick =
                                                                            new_t;
                                                                        points[*point_idx].value =
                                                                            new_v;
                                                                    }
                                                                    dirty_playlist = true;
                                                                }
                                                                let badge_rect =
                                                                    Rect::from_min_size(
                                                                        Pos2::new(
                                                                            pos.x + 12.0,
                                                                            pos.y - 22.0,
                                                                        ),
                                                                        Vec2::new(74.0, 18.0),
                                                                    );
                                                                p.rect_filled(
                                                                    badge_rect,
                                                                    CornerRadius::same(4),
                                                                    Color32::from_black_alpha(220),
                                                                );
                                                                p.rect_stroke(
                                                                    badge_rect,
                                                                    CornerRadius::same(4),
                                                                    Stroke::new(
                                                                        1.0_f32,
                                                                        Color32::from_rgb(
                                                                            167, 139, 250,
                                                                        ),
                                                                    ),
                                                                    StrokeKind::Inside,
                                                                );
                                                                p.text(
                                                                    badge_rect.center(),
                                                                    egui::Align2::CENTER_CENTER,
                                                                    target.format_value(new_v),
                                                                    egui::FontId::proportional(
                                                                        10.5,
                                                                    ),
                                                                    Color32::from_rgb(
                                                                        216, 200, 255,
                                                                    ),
                                                                );
                                                            }
                                                        }
                                                        ClipDrag::AutoTension {
                                                            clip_id,
                                                            seg_idx,
                                                            grab_y,
                                                            orig_tension,
                                                            invert_sign,
                                                            undo_pushed,
                                                        } => {
                                                            let dy = pos.y - *grab_y;
                                                            let new_t = (*orig_tension
                                                                + (dy / 64.0) * *invert_sign)
                                                                .clamp(-1.0, 1.0);
                                                            let info = project
                                                                .playlist
                                                                .clips
                                                                .iter()
                                                                .position(|c| c.id == *clip_id)
                                                                .and_then(|idx| {
                                                                    if let PlaylistClipKind::Automation {
                                                                        points,
                                                                        ..
                                                                    } = &project.playlist.clips[idx]
                                                                        .kind
                                                                    {
                                                                        if *seg_idx < points.len() {
                                                                            return Some((
                                                                                idx,
                                                                                (new_t
                                                                                    - points
                                                                                        [*seg_idx]
                                                                                        .tension)
                                                                                    .abs()
                                                                                    > 0.005,
                                                                            ));
                                                                        }
                                                                    }
                                                                    None
                                                                });
                                                            if let Some((idx, true)) = info {
                                                                if !*undo_pushed {
                                                                    self.push_undo(
                                                                        &project.playlist,
                                                                    );
                                                                    *undo_pushed = true;
                                                                }
                                                                if let PlaylistClipKind::Automation {
                                                                    points,
                                                                    ..
                                                                } = &mut project.playlist.clips[idx]
                                                                    .kind
                                                                {
                                                                    points[*seg_idx].tension =
                                                                        new_t;
                                                                }
                                                                dirty_playlist = true;
                                                            }
                                                        }
                                                    }
                                                    self.drag = Some(drag);
                                                }
                                            }
                                        }
                                        }

                                        // Render active razor slice line
                                        if let Some((s, e)) = self.slice_line {
                                            let y0 = s.y.min(e.y);
                                            let y1 = s.y.max(e.y).max(y0 + 16.0);
                                            p.line_segment(
                                                [Pos2::new(s.x, y0), Pos2::new(s.x, y1)],
                                                Stroke::new(
                                                    4.0_f32,
                                                    Color32::from_rgba_unmultiplied(
                                                        255, 140, 42, 85,
                                                    ),
                                                ),
                                            );
                                            p.line_segment(
                                                [Pos2::new(s.x, y0), Pos2::new(s.x, y1)],
                                                Stroke::new(1.8_f32, ACCENT_ORANGE),
                                            );
                                        }

                                        // Commit Slice on release & reset transient drag states
                                        if released {
                                            if let Some((s, e)) = self.slice_line.take() {
                                                let cut_tick = ((s.x - grid_rect.left())
                                                    / px_per_tick)
                                                    .round()
                                                    .max(0.0)
                                                    as u32;
                                                let y_min = s.y.min(e.y);
                                                let y_max = s.y.max(e.y);
                                                let targets: Vec<u64> = project
                                                    .playlist
                                                    .clips
                                                    .iter()
                                                    .filter(|c| {
                                                        let Some(vr) = track_to_vis_row
                                                            .get(c.track_idx)
                                                            .copied()
                                                            .flatten()
                                                        else {
                                                            return false;
                                                        };
                                                        let r = clip_rect(
                                                            c,
                                                            grid_rect,
                                                            px_per_tick,
                                                            vr,
                                                            th,
                                                        );
                                                        r.bottom() >= y_min
                                                            && r.top() <= y_max
                                                            && cut_tick
                                                                >= c.start_tick.saturating_add(6)
                                                            && cut_tick.saturating_add(6)
                                                                <= c.end_tick()
                                                    })
                                                    .map(|c| c.id)
                                                    .collect();
                                                if !targets.is_empty() {
                                                    self.push_undo(&project.playlist);
                                                    for cid in targets {
                                                        let _ = project
                                                            .playlist
                                                            .slice_clip(cid, cut_tick);
                                                    }
                                                    dirty_playlist = true;
                                                }
                                            }
                                            self.drag = None;
                                            self.dragging_marker = None;
                                            self.marquee_start = None;
                                            self.paint_last_cell = None;
                                            self.paint_undo_pushed = false;
                                            self.loop_drag_anchor = None;
                                            self.scrubbing_ruler = false;
                                            self.last_scrub_tick = None;
                                        }

                                        // Playhead vertical line
                                        let px =
                                            grid_rect.left() + playhead_tick.max(0.0) * px_per_tick;
                                        let col = if is_song_mode && is_playing {
                                            ACCENT_ORANGE
                                        } else if is_song_mode {
                                            ACCENT_TEAL
                                        } else {
                                            Color32::from_rgba_unmultiplied(165, 177, 196, 80)
                                        };
                                        p.line_segment(
                                            [
                                                Pos2::new(px, ruler_rect.top()),
                                                Pos2::new(px, grid_rect.bottom()),
                                            ],
                                            Stroke::new(2.0_f32, col),
                                        );
                                        p.circle_filled(
                                            Pos2::new(px, ruler_rect.bottom() - 3.0),
                                            4.0,
                                            col,
                                        );
                                });
                                        self.last_viewport_rect = Some(scroll_out.inner_rect);
                                        self.last_scroll_offset = scroll_out.state.offset;
                                    });
                            });
                        });
                },
            );
        });

        // Clip Context Menu popup (anchored foreground Area)
        if let Some((menu_clip_id, anchor_pos)) = self.clip_menu {
            let clip_info = project
                .playlist
                .clips
                .iter()
                .position(|c| c.id == menu_clip_id)
                .map(|idx| {
                    let c = &project.playlist.clips[idx];
                    let track_override = project
                        .playlist
                        .tracks
                        .get(c.track_idx)
                        .and_then(|t| t.mixer_track);
                    let title = match &c.kind {
                        PlaylistClipKind::Pattern { pattern_idx } => project
                            .patterns
                            .get(*pattern_idx)
                            .map(|pat| pat.name.clone())
                            .unwrap_or_else(|| "Pattern".to_string()),
                        PlaylistClipKind::Audio { sample_name, .. } => sample_name.clone(),
                        PlaylistClipKind::Automation { name, .. } => name.clone(),
                    };
                    let is_audio = matches!(c.kind, PlaylistClipKind::Audio { .. });
                    let is_auto = matches!(c.kind, PlaylistClipKind::Automation { .. });
                    (
                        idx,
                        c.track_idx,
                        c.muted,
                        title,
                        is_audio,
                        is_auto,
                        track_override,
                    )
                });

            if let Some((
                clip_idx,
                clip_track_idx,
                is_muted,
                title,
                is_audio,
                is_auto,
                track_override,
            )) = clip_info
            {
                let mut close_menu = false;
                let area_resp = egui::Area::new(egui::Id::new("playlist_clip_context_menu"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(anchor_pos)
                    .constrain(true)
                    .show(ui.ctx(), |ui| {
                        Frame::new()
                            .fill(BG_PANEL)
                            .stroke(Stroke::new(1.2_f32, ACCENT_ORANGE))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(214.0);
                                ui.set_max_width(236.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&title)
                                            .size(11.5)
                                            .strong()
                                            .color(if is_audio {
                                                ACCENT_TEAL
                                            } else if is_auto {
                                                Color32::from_rgb(167, 139, 250)
                                            } else {
                                                ACCENT_ORANGE
                                            }),
                                    );
                                });
                                ui.separator();

                                // Make Unique (Pattern & Audio clips)
                                if !is_auto {
                                    let unique_label = if is_audio {
                                        lang.pick(
                                            "Benzersiz Yap (Etiket)",
                                            "Make Unique (Label)",
                                        )
                                    } else {
                                        lang.pick("Benzersiz Yap", "Make Unique")
                                    };
                                    if ui
                                        .add_sized(
                                            Vec2::new(ui.available_width(), 22.0),
                                            egui::Button::new(
                                                RichText::new(unique_label).size(11.0),
                                            )
                                            .fill(BG_ELEVATED),
                                        )
                                        .clicked()
                                    {
                                        self.push_undo(&project.playlist);
                                        if is_audio {
                                            if project.playlist.make_unique_audio_clip(menu_clip_id)
                                            {
                                                dirty_playlist = true;
                                            }
                                        } else if let Some(new_pat) =
                                            project.make_unique_pattern_clip(menu_clip_id)
                                        {
                                            audio.sync_pattern(new_pat, project);
                                            self.brush = ClipBrush::Pattern(new_pat);
                                            dirty_playlist = true;
                                        }
                                        close_menu = true;
                                    }
                                } else {
                                    if ui
                                        .add_sized(
                                            Vec2::new(ui.available_width(), 22.0),
                                            egui::Button::new(
                                                RichText::new(lang.pick(
                                                    "Düzleştir (Varsayılan)",
                                                    "Reset Flat (Default)",
                                                ))
                                                .size(11.0),
                                            )
                                            .fill(BG_ELEVATED),
                                        )
                                        .clicked()
                                    {
                                        self.push_undo(&project.playlist);
                                        let len = project.playlist.clips[clip_idx]
                                            .length_ticks
                                            .max(24);
                                        if let PlaylistClipKind::Automation {
                                            target,
                                            points,
                                            ..
                                        } = &mut project.playlist.clips[clip_idx].kind
                                        {
                                            let d = target.default_norm();
                                            *points = vec![
                                                AutomationPoint {
                                                    tick: 0,
                                                    value: d,
                                                    tension: 0.0,
                                                },
                                                AutomationPoint {
                                                    tick: len,
                                                    value: d,
                                                    tension: 0.0,
                                                },
                                            ];
                                        }
                                        dirty_playlist = true;
                                        close_menu = true;
                                    }
                                    if ui
                                        .add_sized(
                                            Vec2::new(ui.available_width(), 22.0),
                                            egui::Button::new(
                                                RichText::new(lang.pick(
                                                    "Dikey Çevir",
                                                    "Invert Curve",
                                                ))
                                                .size(11.0),
                                            )
                                            .fill(BG_ELEVATED),
                                        )
                                        .clicked()
                                    {
                                        self.push_undo(&project.playlist);
                                        if let PlaylistClipKind::Automation { points, .. } =
                                            &mut project.playlist.clips[clip_idx].kind
                                        {
                                            for pt in points.iter_mut() {
                                                pt.value = (1.0 - pt.value).clamp(0.0, 1.0);
                                            }
                                        }
                                        dirty_playlist = true;
                                        close_menu = true;
                                    }
                                }

                                // Audio Clip live controls (menu stays open while adjusting)
                                if is_audio {
                                    ui.add_space(4.0);
                                    ui.separator();

                                    // Snapshot current audio fields before any push_undo
                                    let (
                                        mut cur_mix,
                                        cur_gain,
                                        cur_pitch,
                                        cur_rev,
                                        cur_fi,
                                        cur_fo,
                                        cur_stretch,
                                        cur_stretch_mode,
                                        cur_sample_id,
                                    ) = match &project.playlist.clips[clip_idx].kind {
                                        PlaylistClipKind::Audio {
                                            mixer_track,
                                            gain,
                                            pitch_semitones,
                                            reverse,
                                            fade_in_ticks,
                                            fade_out_ticks,
                                            stretch_rate,
                                            stretch_mode,
                                            sample_id,
                                            ..
                                        } => (
                                            *mixer_track,
                                            *gain,
                                            *pitch_semitones,
                                            *reverse,
                                            *fade_in_ticks,
                                            *fade_out_ticks,
                                            *stretch_rate,
                                            *stretch_mode,
                                            *sample_id,
                                        ),
                                        _ => (
                                            0,
                                            1.0,
                                            0.0,
                                            false,
                                            0,
                                            0,
                                            1.0,
                                            crate::model::StretchMode::Resample,
                                            None,
                                        ),
                                    };

                                    // Mixer Track
                                    let prev_mix = cur_mix;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lang.pick("Mikser:", "Mixer:"))
                                                .size(11.0)
                                                .color(TEXT_SECONDARY),
                                        );
                                        let mix_txt = if cur_mix == 0 {
                                            "Master".to_string()
                                        } else {
                                            format!("Insert {cur_mix}")
                                        };
                                        egui::ComboBox::from_id_salt("pl_clip_menu_mixer")
                                            .width(105.0)
                                            .height(170.0)
                                            .selected_text(RichText::new(mix_txt).size(10.5))
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(&mut cur_mix, 0, "Master");
                                                for m in 1..=MAX_MIXER_TRACKS {
                                                    ui.selectable_value(
                                                        &mut cur_mix,
                                                        m,
                                                        format!("Insert {m}"),
                                                    );
                                                }
                                            });
                                    });
                                    if cur_mix != prev_mix {
                                        self.push_undo(&project.playlist);
                                        if let PlaylistClipKind::Audio { mixer_track, .. } =
                                            &mut project.playlist.clips[clip_idx].kind
                                        {
                                            *mixer_track = cur_mix;
                                        }
                                        dirty_playlist = true;
                                    }
                                    if let Some(ov) = track_override {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lang.pick(
                                                    "Kanal yönlendirme aktif",
                                                    "Track override active",
                                                ))
                                                .size(9.5)
                                                .color(ACCENT_ORANGE),
                                            );
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(format!(
                                                            "{} (I{ov})",
                                                            lang.pick("Kaldır", "Clear")
                                                        ))
                                                        .size(9.0),
                                                    )
                                                    .fill(BG_ELEVATED),
                                                )
                                                .clicked()
                                            {
                                                self.push_undo(&project.playlist);
                                                if let Some(tr) =
                                                    project.playlist.tracks.get_mut(clip_track_idx)
                                                {
                                                    tr.mixer_track = None;
                                                }
                                                dirty_playlist = true;
                                            }
                                        });
                                    }

                                    // Gain dB slider
                                    let mut gain_db = if cur_gain <= 1e-4 {
                                        -48.0
                                    } else {
                                        linear_to_db(cur_gain).clamp(-48.0, 12.0)
                                    };
                                    let prev_db = gain_db;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lang.pick("Kazanç:", "Gain:"))
                                                .size(11.0)
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_sized(
                                            Vec2::new(102.0, 16.0),
                                            egui::Slider::new(&mut gain_db, -48.0..=12.0)
                                                .suffix(" dB")
                                                .fixed_decimals(1),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("0").size(9.5))
                                                    .fill(BG_ELEVATED),
                                            )
                                            .on_hover_text(lang.pick("0 dB sıfırla", "Reset to 0 dB"))
                                            .clicked()
                                        {
                                            gain_db = 0.0;
                                        }
                                    });
                                    if (gain_db - prev_db).abs() > 0.01 {
                                        let new_gain = if gain_db <= -47.9 {
                                            0.0
                                        } else {
                                            10.0_f32.powf(gain_db / 20.0).clamp(0.0, 4.0)
                                        };
                                        self.push_undo(&project.playlist);
                                        if let PlaylistClipKind::Audio { gain, .. } =
                                            &mut project.playlist.clips[clip_idx].kind
                                        {
                                            *gain = new_gain;
                                        }
                                        dirty_playlist = true;
                                    }

                                    // Pitch slider (-24..+24 semitones)
                                    let mut pitch_val = cur_pitch;
                                    let prev_pitch = pitch_val;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lang.pick("Perde:", "Pitch:"))
                                                .size(11.0)
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_sized(
                                            Vec2::new(106.0, 16.0),
                                            egui::Slider::new(&mut pitch_val, -24.0..=24.0)
                                                .step_by(0.5)
                                                .suffix(" st")
                                                .fixed_decimals(1),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("0").size(9.5))
                                                    .fill(BG_ELEVATED),
                                            )
                                            .on_hover_text(lang.pick("Sıfırla", "Reset pitch"))
                                            .clicked()
                                        {
                                            pitch_val = 0.0;
                                        }
                                    });
                                    if (pitch_val - prev_pitch).abs() > 0.01 {
                                        self.push_undo(&project.playlist);
                                        if let PlaylistClipKind::Audio { pitch_semitones, .. } =
                                            &mut project.playlist.clips[clip_idx].kind
                                        {
                                            *pitch_semitones = pitch_val.clamp(-24.0, 24.0);
                                        }
                                        dirty_playlist = true;
                                    }

                                    // Stretch Mode selector: Resample (zero-artifact tape/vinyl) vs WSOLA (pitch-preserving)
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lang.pick("Mod:", "Mode:"))
                                                .size(10.0)
                                                .color(TEXT_MUTED),
                                        );
                                        for (mode, lbl, tip) in [
                                            (
                                                crate::model::StretchMode::Resample,
                                                "Resample",
                                                lang.pick(
                                                    "Klasik plak/kaset modu — sıfır bozulma, pitch tempo ile değişir",
                                                    "Classic tape/vinyl mode — zero artifacts, pitch shifts with speed",
                                                ),
                                            ),
                                            (
                                                crate::model::StretchMode::Wsola,
                                                "WSOLA",
                                                lang.pick(
                                                    "Pitch koruyan granular time-stretch",
                                                    "Pitch-preserving granular time-stretch",
                                                ),
                                            ),
                                        ] {
                                            let active = cur_stretch_mode == mode;
                                            let bg = if active { ACCENT_ORANGE } else { BG_ELEVATED };
                                            let fg = if active { BG_DEEP } else { TEXT_SECONDARY };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lbl).size(9.5).color(fg),
                                                    )
                                                    .fill(bg),
                                                )
                                                .on_hover_text(tip)
                                                .clicked()
                                                && !active
                                            {
                                                self.push_undo(&project.playlist);
                                                if let PlaylistClipKind::Audio {
                                                    stretch_mode,
                                                    ..
                                                } = &mut project.playlist.clips[clip_idx].kind
                                                {
                                                    *stretch_mode = mode;
                                                }
                                                dirty_playlist = true;
                                            }
                                        }
                                    });

                                    // Time-Stretch slider & quick BPM bar-fit buttons
                                    let mut stretch_val = cur_stretch;
                                    let prev_stretch = stretch_val;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lang.pick("Hız:", "Stretch:"))
                                                .size(11.0)
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_sized(
                                            Vec2::new(100.0, 16.0),
                                            egui::Slider::new(&mut stretch_val, 0.25..=4.0)
                                                .suffix("x")
                                                .fixed_decimals(2),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("1x").size(9.5))
                                                    .fill(BG_ELEVATED),
                                            )
                                            .clicked()
                                        {
                                            stretch_val = 1.0;
                                        }
                                    });
                                    if (stretch_val - prev_stretch).abs() > 0.005 {
                                        self.push_undo(&project.playlist);
                                        let new_sr = stretch_val.clamp(0.25, 4.0);
                                        let old_off = project.playlist.clips[clip_idx]
                                            .content_offset_ticks;
                                        project.playlist.clips[clip_idx].content_offset_ticks =
                                            rescale_content_offset(old_off, prev_stretch, new_sr);
                                        if let PlaylistClipKind::Audio { stretch_rate, .. } =
                                            &mut project.playlist.clips[clip_idx].kind
                                        {
                                            *stretch_rate = new_sr;
                                        }
                                        dirty_playlist = true;
                                    }
                                    if let Some(sample) =
                                        cur_sample_id.and_then(|sid| loaded_samples.get(&sid))
                                    {
                                        let sample_secs = sample.duration_seconds();
                                        if sample_secs > 0.05 {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(lang.pick("Sığdır:", "Fit:"))
                                                        .size(9.5)
                                                        .color(TEXT_MUTED),
                                                );
                                                for bars in [1u32, 2, 4, 8] {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(format!("{bars}B"))
                                                                    .size(9.5),
                                                            )
                                                            .fill(BG_ELEVATED),
                                                        )
                                                        .on_hover_text(lang.fmt_bars(bars))
                                                        .clicked()
                                                    {
                                                        let target_secs =
                                                            (bars as f32 * 4.0) * 60.0
                                                                / project.bpm.max(40.0);
                                                        let rate = (sample_secs / target_secs)
                                                            .clamp(0.25, 4.0);
                                                        self.push_undo(&project.playlist);
                                                        let old_off = project.playlist.clips
                                                            [clip_idx]
                                                            .content_offset_ticks;
                                                        project.playlist.clips[clip_idx]
                                                            .content_offset_ticks =
                                                            rescale_content_offset(
                                                                old_off,
                                                                cur_stretch,
                                                                rate,
                                                            );
                                                        project.playlist.clips[clip_idx]
                                                            .length_ticks = bars * TICKS_PER_BAR;
                                                        if let PlaylistClipKind::Audio {
                                                            stretch_rate,
                                                            ..
                                                        } = &mut project.playlist.clips[clip_idx]
                                                            .kind
                                                        {
                                                            *stretch_rate = rate;
                                                        }
                                                        dirty_playlist = true;
                                                    }
                                                }
                                            });
                                            // Detect Tempo & Auto Fit to Project BPM (Phase E2)
                                            if let Some(sid) = cur_sample_id {
                                                let detected = self
                                                    .bpm_cache
                                                    .get(&sid)
                                                    .copied()
                                                    .flatten();
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(
                                                                    lang.pick("BPM Bul", "Detect BPM"),
                                                                )
                                                                .size(9.5)
                                                                .color(ACCENT_TEAL),
                                                            )
                                                            .fill(BG_ELEVATED),
                                                        )
                                                        .clicked()
                                                    {
                                                        let est = crate::audio::analysis::estimate_bpm(sample);
                                                        self.bpm_cache.insert(sid, est);
                                                    }
                                                    if let Some(bpm_est) = detected {
                                                        ui.label(
                                                            RichText::new(format!("{bpm_est:.1}"))
                                                                .size(10.0)
                                                                .color(ACCENT_ORANGE),
                                                        );
                                                        let apply_bpm =
                                                            |src_bpm: f32,
                                                             proj: &mut ProjectState,
                                                             cidx: usize,
                                                             s_secs: f32| {
                                                                let rate = crate::audio::analysis::stretch_rate_for_bpm(
                                                                    src_bpm,
                                                                    proj.bpm,
                                                                );
                                                                let ticks_per_sec =
                                                                    (proj.bpm.max(40.0) / 60.0)
                                                                        * PPQ as f32;
                                                                let new_len = ((s_secs / rate)
                                                                    * ticks_per_sec)
                                                                    .round()
                                                                    .max(12.0)
                                                                    as u32;
                                                                let old_off = proj.playlist.clips
                                                                    [cidx]
                                                                    .content_offset_ticks;
                                                                let old_sr = match &proj.playlist.clips[cidx].kind {
                                                                    PlaylistClipKind::Audio { stretch_rate, .. } => *stretch_rate,
                                                                    _ => 1.0,
                                                                };
                                                                proj.playlist.clips[cidx]
                                                                    .content_offset_ticks =
                                                                    rescale_content_offset(
                                                                        old_off, old_sr, rate,
                                                                    );
                                                                proj.playlist.clips[cidx]
                                                                    .length_ticks = new_len;
                                                                if let PlaylistClipKind::Audio {
                                                                    stretch_rate,
                                                                    ..
                                                                } = &mut proj.playlist.clips[cidx]
                                                                    .kind
                                                                {
                                                                    *stretch_rate = rate;
                                                                }
                                                            };
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(
                                                                        lang.pick("Uydur", "Fit"),
                                                                    )
                                                                    .size(9.5),
                                                                )
                                                                .fill(BG_ELEVATED),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.push_undo(&project.playlist);
                                                            apply_bpm(
                                                                bpm_est,
                                                                project,
                                                                clip_idx,
                                                                sample_secs,
                                                            );
                                                            dirty_playlist = true;
                                                        }
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new("/2").size(9.5),
                                                                )
                                                                .fill(BG_ELEVATED),
                                                            )
                                                            .clicked()
                                                        {
                                                            let half = (bpm_est * 0.5).max(30.0);
                                                            self.bpm_cache.insert(sid, Some(half));
                                                        }
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new("x2").size(9.5),
                                                                )
                                                                .fill(BG_ELEVATED),
                                                            )
                                                            .clicked()
                                                        {
                                                            let dbl = (bpm_est * 2.0).min(300.0);
                                                            self.bpm_cache.insert(sid, Some(dbl));
                                                        }
                                                    } else if self.bpm_cache.contains_key(&sid) {
                                                        ui.label(
                                                            RichText::new(
                                                                lang.pick("Bulunamadı", "N/A"),
                                                            )
                                                            .size(9.5)
                                                            .color(TEXT_MUTED),
                                                        );
                                                    }
                                                });
                                            }
                                            // Transient Detection & Auto-Slice (Phase E6)
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lang.pick(
                                                            "Transient'ten Otomatik Kes",
                                                            "Auto-Slice at Transients",
                                                        ))
                                                        .size(9.5)
                                                        .color(TEXT_PRIMARY),
                                                    )
                                                    .fill(BG_ELEVATED),
                                                )
                                                .clicked()
                                            {
                                                let hits = crate::audio::analysis::detect_transients(
                                                    sample, 0.55,
                                                );
                                                let c_start = project.playlist.clips[clip_idx].start_tick;
                                                let c_end = project.playlist.clips[clip_idx].end_tick();
                                                let c_off = project.playlist.clips[clip_idx]
                                                    .content_offset_ticks;
                                                let pitch_ratio = 2.0_f32
                                                    .powf(cur_pitch.clamp(-24.0, 24.0) / 12.0);
                                                let time_scale =
                                                    pitch_ratio * cur_stretch.clamp(0.25, 4.0);
                                                let ticks_per_sec =
                                                    (project.bpm.clamp(40.0, 240.0) / 60.0)
                                                        * PPQ as f32;
                                                let sr_f = sample.sample_rate.max(1) as f32;
                                                let mut cut_ticks: Vec<u32> = hits
                                                    .into_iter()
                                                    .filter_map(|frame| {
                                                        let secs = frame as f32 / (sr_f * time_scale);
                                                        let rel_t = (secs * ticks_per_sec).round() as u32;
                                                        if rel_t <= c_off {
                                                            return None;
                                                        }
                                                        let abs_t = c_start + (rel_t - c_off);
                                                        if abs_t > c_start + 12 && abs_t + 12 < c_end {
                                                            Some(abs_t)
                                                        } else {
                                                            None
                                                        }
                                                    })
                                                    .collect();
                                                cut_ticks.sort_unstable();
                                                cut_ticks.dedup();
                                                if !cut_ticks.is_empty() {
                                                    self.push_undo(&project.playlist);
                                                    let mut target_id = project.playlist.clips[clip_idx].id;
                                                    for ct in cut_ticks.into_iter().take(64) {
                                                        if let Some(right_id) =
                                                            project.playlist.slice_clip(target_id, ct)
                                                        {
                                                            target_id = right_id;
                                                        }
                                                    }
                                                    self.clip_menu = None;
                                                    dirty_playlist = true;
                                                }
                                            }
                                            // Edison-style quick non-destructive Normalize & Trim Silence (Phase H2)
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("Normalize")
                                                                .size(9.5)
                                                                .color(ACCENT_TEAL),
                                                        )
                                                        .fill(BG_ELEVATED),
                                                    )
                                                    .on_hover_text(lang.pick(
                                                        "Klip kazancını 0 dBFS seviyesine normalize et",
                                                        "Normalize clip gain to peak ~0 dBFS",
                                                    ))
                                                    .clicked()
                                                {
                                                    let peak = sample
                                                        .samples_l
                                                        .iter()
                                                        .chain(sample.samples_r.iter())
                                                        .fold(0.0_f32, |m, &s| m.max(s.abs()));
                                                    if peak > 1e-4 {
                                                        self.push_undo(&project.playlist);
                                                        if let PlaylistClipKind::Audio {
                                                            gain,
                                                            ..
                                                        } = &mut project.playlist.clips[clip_idx]
                                                            .kind
                                                        {
                                                            *gain = (0.98 / peak).clamp(0.05, 4.0);
                                                        }
                                                        dirty_playlist = true;
                                                    }
                                                }
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(lang.pick(
                                                                "Sessizliği Kırp",
                                                                "Trim Silence",
                                                            ))
                                                            .size(9.5)
                                                            .color(TEXT_SECONDARY),
                                                        )
                                                        .fill(BG_ELEVATED),
                                                    )
                                                    .clicked()
                                                {
                                                    let thr = 0.015_f32;
                                                    let frames = sample.frame_count();
                                                    let first = (0..frames).find(|&i| {
                                                        sample.samples_l[i].abs().max(
                                                            sample.samples_r[i].abs(),
                                                        ) > thr
                                                    });
                                                    let last = (0..frames).rev().find(|&i| {
                                                        sample.samples_l[i].abs().max(
                                                            sample.samples_r[i].abs(),
                                                        ) > thr
                                                    });
                                                    if let (Some(f0), Some(f1)) = (first, last) {
                                                        if f1 > f0 + 64 {
                                                            let pitch_ratio = 2.0_f32.powf(
                                                                cur_pitch.clamp(-24.0, 24.0) / 12.0,
                                                            );
                                                            let time_scale = pitch_ratio
                                                                * cur_stretch.clamp(0.25, 4.0);
                                                            let ticks_per_sec =
                                                                (project.bpm.clamp(40.0, 240.0)
                                                                    / 60.0)
                                                                    * PPQ as f32;
                                                            let sr_f =
                                                                sample.sample_rate.max(1) as f32;
                                                            let start_t = (f0 as f32
                                                                / (sr_f * time_scale)
                                                                * ticks_per_sec)
                                                                .round()
                                                                as u32;
                                                            let len_t = (((f1 - f0) as f32)
                                                                / (sr_f * time_scale)
                                                                * ticks_per_sec)
                                                                .round()
                                                                .max(24.0)
                                                                as u32;
                                                            self.push_undo(&project.playlist);
                                                            project.playlist.clips[clip_idx]
                                                                .content_offset_ticks = start_t;
                                                            project.playlist.clips[clip_idx]
                                                                .length_ticks = len_t;
                                                            dirty_playlist = true;
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    }

                                    // Reverse toggle
                                    let mut rev_val = cur_rev;
                                    if ui
                                        .checkbox(
                                            &mut rev_val,
                                            RichText::new(lang.pick("Ters Çevir", "Reverse"))
                                                .size(11.0),
                                        )
                                        .changed()
                                    {
                                        self.push_undo(&project.playlist);
                                        if let PlaylistClipKind::Audio { reverse, .. } =
                                            &mut project.playlist.clips[clip_idx].kind
                                        {
                                            *reverse = rev_val;
                                        }
                                        dirty_playlist = true;
                                    }

                                    // Reset Fades button
                                    if (cur_fi > 0 || cur_fo > 0)
                                        && ui
                                            .add_sized(
                                                Vec2::new(ui.available_width(), 20.0),
                                                egui::Button::new(
                                                    RichText::new(lang.pick(
                                                        "Fade Sıfırla",
                                                        "Reset Fades",
                                                    ))
                                                    .size(10.5),
                                                )
                                                .fill(BG_ELEVATED),
                                            )
                                            .clicked()
                                    {
                                        self.push_undo(&project.playlist);
                                        if let PlaylistClipKind::Audio {
                                            fade_in_ticks,
                                            fade_out_ticks,
                                            ..
                                        } = &mut project.playlist.clips[clip_idx].kind
                                        {
                                            *fade_in_ticks = 0;
                                            *fade_out_ticks = 0;
                                        }
                                        dirty_playlist = true;
                                    }
                                }

                                ui.add_space(4.0);
                                ui.separator();

                                // Mute / Unmute
                                let mute_lbl = if is_muted {
                                    lang.pick("Sesi Aç", "Unmute")
                                } else {
                                    lang.pick("Sustur", "Mute")
                                };
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(RichText::new(mute_lbl).size(11.0))
                                            .fill(BG_ELEVATED),
                                    )
                                    .clicked()
                                {
                                    self.push_undo(&project.playlist);
                                    project.playlist.toggle_mute_clip(menu_clip_id);
                                    dirty_playlist = true;
                                    close_menu = true;
                                }

                                // Duplicate
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(
                                            RichText::new(lang.pick(
                                                "Çoğalt (Ctrl+B)",
                                                "Duplicate (Ctrl+B)",
                                            ))
                                            .size(11.0),
                                        )
                                        .fill(BG_ELEVATED),
                                    )
                                    .clicked()
                                {
                                    self.push_undo(&project.playlist);
                                    let created = project.playlist.duplicate_clips(&[menu_clip_id]);
                                    if !created.is_empty() {
                                        self.selected_clips = created.into_iter().collect();
                                        dirty_playlist = true;
                                    }
                                    close_menu = true;
                                }

                                // Ungroup (if part of a clip group)
                                let in_group = project.playlist.clips[clip_idx].group_id.is_some();
                                if in_group
                                    && ui
                                        .add_sized(
                                            Vec2::new(ui.available_width(), 22.0),
                                            egui::Button::new(
                                                RichText::new(lang.pick(
                                                    "Grubu Boz (Alt+G)",
                                                    "Ungroup (Alt+G)",
                                                ))
                                                .size(11.0),
                                            )
                                            .fill(BG_ELEVATED),
                                        )
                                        .clicked()
                                {
                                    self.push_undo(&project.playlist);
                                    project.playlist.ungroup_clips(&[menu_clip_id]);
                                    close_menu = true;
                                }

                                // Delete
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(
                                            RichText::new(lang.pick("Sil", "Delete"))
                                                .size(11.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(ACCENT_RED),
                                    )
                                    .clicked()
                                {
                                    self.push_undo(&project.playlist);
                                    project.playlist.clips.retain(|c| c.id != menu_clip_id);
                                    self.selected_clips.remove(&menu_clip_id);
                                    dirty_playlist = true;
                                    close_menu = true;
                                }
                            });
                    });
                self.last_menu_rect = Some(area_resp.response.rect);
                if close_menu {
                    self.clip_menu = None;
                }
            } else {
                self.clip_menu = None;
                self.last_menu_rect = None;
            }
        } else {
            self.last_menu_rect = None;
        }

        // Marker Context Menu popup
        if let Some((mid, anchor_pos, focus_name)) = self.marker_menu {
            let m_idx = project.playlist.markers.iter().position(|m| m.id == mid);
            if let Some(idx) = m_idx {
                let mut close_marker_menu = false;
                let mut clear_focus = false;
                let area_resp = egui::Area::new(egui::Id::new("playlist_marker_context_menu"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(anchor_pos)
                    .constrain(true)
                    .show(ui.ctx(), |ui| {
                        Frame::new()
                            .fill(BG_PANEL)
                            .stroke(Stroke::new(1.2_f32, ACCENT_TEAL))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_min_width(188.0);
                                ui.set_max_width(214.0);
                                ui.label(
                                    RichText::new(lang.pick("ZAMAN İŞARETÇİSİ", "TIME MARKER"))
                                        .size(10.0)
                                        .strong()
                                        .color(ACCENT_TEAL),
                                );
                                let te = ui.add_sized(
                                    Vec2::new(ui.available_width(), 22.0),
                                    egui::TextEdit::singleline(
                                        &mut project.playlist.markers[idx].name,
                                    ),
                                );
                                if focus_name {
                                    te.request_focus();
                                    clear_focus = true;
                                }
                                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    close_marker_menu = true;
                                }
                                ui.separator();

                                let mtick = project.playlist.markers[idx].tick;
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(
                                            RichText::new(lang.pick(
                                                "Bu Bölümü Döngüye Al",
                                                "Loop This Section",
                                            ))
                                            .size(11.0),
                                        )
                                        .fill(BG_ELEVATED),
                                    )
                                    .clicked()
                                {
                                    if let Some((s, e)) = project.playlist.marker_span_ticks(mid) {
                                        self.push_undo(&project.playlist);
                                        project.playlist.loop_enabled = true;
                                        project.playlist.loop_start_tick = s;
                                        project.playlist.loop_end_tick = e;
                                        audio.send(AudioCommand::SeekTick(s as f64));
                                        dirty_playlist = true;
                                    }
                                    close_marker_menu = true;
                                }
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(
                                            RichText::new(lang.pick("Buraya Atla", "Jump Here"))
                                                .size(11.0),
                                        )
                                        .fill(BG_ELEVATED),
                                    )
                                    .clicked()
                                {
                                    audio.send(AudioCommand::SeekTick(mtick as f64));
                                    close_marker_menu = true;
                                }
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(
                                            RichText::new(lang.pick(
                                                "Rengi Değiştir",
                                                "Cycle Color",
                                            ))
                                            .size(11.0),
                                        )
                                        .fill(BG_ELEVATED),
                                    )
                                    .clicked()
                                {
                                    project.playlist.markers[idx].cycle_color();
                                }
                                if ui
                                    .add_sized(
                                        Vec2::new(ui.available_width(), 22.0),
                                        egui::Button::new(
                                            RichText::new(lang.pick("Sil", "Delete"))
                                                .size(11.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(ACCENT_RED),
                                    )
                                    .clicked()
                                {
                                    self.push_undo(&project.playlist);
                                    project.playlist.remove_marker(mid);
                                    close_marker_menu = true;
                                }
                            });
                    });
                self.last_marker_menu_rect = Some(area_resp.response.rect);
                if close_marker_menu {
                    self.marker_menu = None;
                } else if clear_focus {
                    self.marker_menu = Some((mid, anchor_pos, false));
                }
            } else {
                self.marker_menu = None;
                self.last_marker_menu_rect = None;
            }
        } else {
            self.last_marker_menu_rect = None;
        }

        if dirty_playlist {
            audio.sync_playlist(project);
        }
        PlaylistOutput {
            drop_request,
            consolidate_request,
        }
    }
}

impl Default for PlaylistState {
    fn default() -> Self {
        Self::new()
    }
}

fn brush_length_ticks(
    project: &ProjectState,
    brush: &ClipBrush,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
) -> u32 {
    match brush {
        ClipBrush::Pattern(pat_idx) => project
            .patterns
            .get(*pat_idx)
            .map(|pt| pt.length_ticks())
            .unwrap_or(TICKS_PER_BAR),
        ClipBrush::Audio { sample_id, .. } => loaded_samples
            .get(sample_id)
            .map(|s| {
                let secs = s.duration_seconds();
                let beats = secs * (project.bpm / 60.0);
                (beats * PPQ as f32).round().max(48.0) as u32
            })
            .unwrap_or(TICKS_PER_BAR),
    }
}

fn paint_clip_with_brush(
    project: &mut ProjectState,
    brush: &ClipBrush,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    track_idx: usize,
    start_tick: u32,
) -> u64 {
    let len = brush_length_ticks(project, brush, loaded_samples);
    match brush {
        ClipBrush::Pattern(pat_idx) => {
            project
                .playlist
                .add_pattern_clip(track_idx, start_tick, len, *pat_idx)
        }
        ClipBrush::Audio {
            sample_id,
            path,
            name,
        } => {
            let mixer_tr = project
                .playlist
                .tracks
                .get(track_idx)
                .and_then(|t| t.mixer_track)
                .unwrap_or(0);
            project.playlist.add_audio_clip(
                track_idx,
                start_tick,
                len,
                path.clone(),
                Some(*sample_id),
                name.clone(),
                mixer_tr,
            )
        }
    }
}

fn gain_to_norm(gain: f32) -> f32 {
    (gain.clamp(0.0, 4.0) / 4.0).sqrt()
}

fn norm_to_gain(norm: f32) -> f32 {
    4.0 * norm.clamp(0.0, 1.0).powi(2)
}

fn format_gain_db(gain: f32) -> String {
    if gain <= 1e-4 {
        "-inf dB".to_string()
    } else {
        let db = linear_to_db(gain);
        format!("{db:+.1} dB")
    }
}

fn clip_rect(
    clip: &PlaylistClip,
    grid_rect: Rect,
    px_per_tick: f32,
    vis_row: usize,
    track_height: f32,
) -> Rect {
    let x0 = grid_rect.left() + clip.start_tick as f32 * px_per_tick;
    let x1 = x0 + (clip.length_ticks.max(24) as f32 * px_per_tick).max(16.0);
    let y0 = grid_rect.top() + vis_row as f32 * track_height + 3.0;
    let y1 = y0 + track_height - 6.0;
    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
}

fn clip_menu_btn_rect(crect: Rect) -> Rect {
    Rect::from_min_size(crect.min, Vec2::new(14.0, CLIP_HEADER_H))
}

fn clip_wave_rect(crect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(crect.left() + 2.0, crect.top() + CLIP_HEADER_H),
        Pos2::new(crect.right() - 2.0, crect.bottom() - 2.0),
    )
}

fn auto_point_pos(
    body: Rect,
    tick: u32,
    value: f32,
    content_offset_ticks: u32,
    length_ticks: u32,
) -> Pos2 {
    let frac_x = (tick as f32 - content_offset_ticks as f32) / length_ticks.max(1) as f32;
    Pos2::new(
        body.left() + frac_x * body.width(),
        body.bottom() - value.clamp(0.0, 1.0) * body.height(),
    )
}

fn auto_tension_pos(
    body: Rect,
    a: &AutomationPoint,
    b: &AutomationPoint,
    content_offset_ticks: u32,
    length_ticks: u32,
) -> Pos2 {
    let mid_tick = (a.tick as f64 + b.tick as f64) * 0.5;
    let tens = a.tension.clamp(-1.0, 1.0);
    let curved_t = if tens.abs() < 1e-4 {
        0.5_f32
    } else {
        0.5_f32.powf(2.0_f32.powf(tens * 3.0))
    };
    let mid_val = (a.value + (b.value - a.value) * curved_t).clamp(0.0, 1.0);
    let frac_x = (mid_tick as f32 - content_offset_ticks as f32) / length_ticks.max(1) as f32;
    Pos2::new(
        body.left() + frac_x * body.width(),
        body.bottom() - mid_val * body.height(),
    )
}

fn draw_automation_curve(
    p: &egui::Painter,
    body: Rect,
    points: &[AutomationPoint],
    content_offset_ticks: u32,
    length_ticks: u32,
    dimmed: bool,
    show_handles: bool,
) {
    if body.width() < 4.0 || body.height() < 4.0 || points.is_empty() {
        return;
    }
    let ap = p.with_clip_rect(body);
    let cols = ((body.width() / 3.0) as usize).clamp(8, 180);
    let len_f = length_ticks.max(1) as f64;
    let off_f = content_offset_ticks as f64;

    let shade = if dimmed {
        Color32::from_rgba_unmultiplied(167, 139, 250, 22)
    } else {
        Color32::from_rgba_unmultiplied(167, 139, 250, 56)
    };
    let line_col = if dimmed {
        Color32::from_rgba_unmultiplied(210, 195, 255, 110)
    } else {
        Color32::from_rgb(220, 206, 255)
    };

    let mut curve = Vec::with_capacity(cols + 1);
    let mut prev: Option<Pos2> = None;
    for i in 0..=cols {
        let frac = i as f32 / cols as f32;
        let tick = off_f + frac as f64 * len_f;
        let val = eval_automation_curve(points, tick);
        let pt = Pos2::new(body.left() + frac * body.width(), body.bottom() - val * body.height());
        if let Some(pp) = prev {
            // Shaded quad beneath each curve segment
            ap.add(egui::Shape::convex_polygon(
                vec![pp, pt, Pos2::new(pt.x, body.bottom()), Pos2::new(pp.x, body.bottom())],
                shade,
                Stroke::NONE,
            ));
        }
        prev = Some(pt);
        curve.push(pt);
    }
    ap.add(egui::Shape::line(curve, Stroke::new(1.8_f32, line_col)));

    // Breakpoint circles + optional midpoint tension handles
    for pt in points {
        let pos = auto_point_pos(body, pt.tick, pt.value, content_offset_ticks, length_ticks);
        if pos.x >= body.left() - 6.0 && pos.x <= body.right() + 6.0 {
            ap.circle_filled(
                pos,
                if show_handles { 4.0 } else { 2.8 },
                if show_handles { ACCENT_ORANGE } else { line_col },
            );
            ap.circle_stroke(pos, if show_handles { 4.0 } else { 2.8 }, Stroke::new(1.0_f32, BG_DEEP));
        }
    }
    if show_handles && points.len() >= 2 {
        for si in 0..points.len() - 1 {
            let mp = auto_tension_pos(
                body,
                &points[si],
                &points[si + 1],
                content_offset_ticks,
                length_ticks,
            );
            if mp.x >= body.left() - 6.0 && mp.x <= body.right() + 6.0 {
                ap.circle_filled(mp, 3.0, BG_DEEP);
                ap.circle_stroke(mp, 3.0, Stroke::new(1.2_f32, Color32::WHITE));
            }
        }
    }
}

fn clip_fade_in_handle(crect: Rect, manual_fi_ticks: u32, px_per_tick: f32) -> Pos2 {
    let wr = clip_wave_rect(crect);
    let x = (wr.left() + manual_fi_ticks as f32 * px_per_tick).clamp(wr.left() + 4.0, wr.right() - 4.0);
    Pos2::new(x, wr.top() + 5.0)
}

fn clip_fade_out_handle(crect: Rect, manual_fo_ticks: u32, px_per_tick: f32) -> Pos2 {
    let wr = clip_wave_rect(crect);
    let x = (wr.right() - manual_fo_ticks as f32 * px_per_tick).clamp(wr.left() + 4.0, wr.right() - 4.0);
    Pos2::new(x, wr.top() + 5.0)
}

fn clip_gain_handle_rect(crect: Rect, gain: f32) -> Rect {
    let wr = clip_wave_rect(crect);
    let norm = gain_to_norm(gain);
    let y = wr.bottom() - norm * wr.height();
    let cx = wr.center().x;
    Rect::from_center_size(Pos2::new(cx, y.clamp(wr.top() + 3.0, wr.bottom() - 3.0)), Vec2::new(14.0, 6.0))
}

fn draw_fade_handle(p: &egui::Painter, center: Pos2, active: bool) {
    let r = 4.2_f32;
    let pts = vec![
        Pos2::new(center.x, center.y - r),
        Pos2::new(center.x + r, center.y),
        Pos2::new(center.x, center.y + r),
        Pos2::new(center.x - r, center.y),
    ];
    let fill = if active { ACCENT_ORANGE } else { Color32::WHITE };
    p.add(egui::Shape::convex_polygon(pts, fill, Stroke::new(1.0_f32, BG_DEEP)));
}

fn draw_clip_fades(
    p: &egui::Painter,
    wave_rect: Rect,
    clip_length_ticks: u32,
    eff_fade_in_ticks: u32,
    eff_fade_out_ticks: u32,
    px_per_tick: f32,
    dimmed: bool,
) {
    let shade = if dimmed {
        Color32::from_black_alpha(60)
    } else {
        Color32::from_black_alpha(115)
    };
    let curve_col = if dimmed {
        Color32::from_white_alpha(110)
    } else {
        Color32::WHITE
    };
    let fp = p.with_clip_rect(wave_rect);
    let len_px = (clip_length_ticks.max(1) as f32 * px_per_tick).max(1.0);
    let w_scale = wave_rect.width() / len_px;

    if eff_fade_in_ticks > 0 {
        let fi_w = (eff_fade_in_ticks as f32 * px_per_tick * w_scale).clamp(1.0, wave_rect.width());
        let segs = ((fi_w / 4.0) as usize).clamp(8, 36);
        let mut curve = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let x = wave_rect.left() + t * fi_w;
            let env = (t * FRAC_PI_2).sin();
            curve.push(Pos2::new(x, wave_rect.bottom() - env * wave_rect.height()));
        }
        // Shade region above fade-in curve
        let mut poly = Vec::with_capacity(curve.len() + 2);
        poly.push(wave_rect.left_top());
        poly.extend_from_slice(&curve);
        poly.push(Pos2::new(wave_rect.left() + fi_w, wave_rect.top()));
        fp.add(egui::Shape::convex_polygon(poly, shade, Stroke::NONE));
        fp.add(egui::Shape::line(curve, Stroke::new(1.3_f32, curve_col)));
    }

    if eff_fade_out_ticks > 0 {
        let fo_w = (eff_fade_out_ticks as f32 * px_per_tick * w_scale).clamp(1.0, wave_rect.width());
        let start_x = wave_rect.right() - fo_w;
        let segs = ((fo_w / 4.0) as usize).clamp(8, 36);
        let mut curve = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let x = start_x + t * fo_w;
            let env = ((1.0 - t) * FRAC_PI_2).sin();
            curve.push(Pos2::new(x, wave_rect.bottom() - env * wave_rect.height()));
        }
        let mut poly = Vec::with_capacity(curve.len() + 2);
        poly.push(Pos2::new(start_x, wave_rect.top()));
        poly.extend_from_slice(&curve);
        poly.push(wave_rect.right_top());
        fp.add(egui::Shape::convex_polygon(poly, shade, Stroke::NONE));
        fp.add(egui::Shape::line(curve, Stroke::new(1.3_f32, curve_col)));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clip_pattern_preview(
    p: &egui::Painter,
    rect: Rect,
    pattern: &crate::model::Pattern,
    content_offset_ticks: u32,
    clip_length_ticks: u32,
    base_color: Color32,
    dimmed: bool,
) {
    if rect.width() < 6.0 || rect.height() < 6.0 || clip_length_ticks == 0 {
        return;
    }
    let pat_len = pattern.length_ticks().max(TICKS_PER_STEP);
    let body_bg = if dimmed {
        Color32::from_rgba_unmultiplied(12, 16, 22, 110)
    } else {
        Color32::from_rgba_unmultiplied(10, 14, 20, 148)
    };
    p.rect_filled(rect, CornerRadius::same(2), body_bg);

    let vis = p.clip_rect().intersect(rect);
    if vis.width() <= 0.0 || vis.height() <= 0.0 {
        return;
    }
    let pp = p.with_clip_rect(vis);
    let px_per_tick = rect.width() / clip_length_ticks.max(1) as f32;

    // Subtle loop-boundary separators inside extended pattern clips.
    let mut first_loop = (content_offset_ticks / pat_len) * pat_len + pat_len;
    while first_loop < content_offset_ticks.saturating_add(clip_length_ticks) {
        let x = rect.left() + (first_loop - content_offset_ticks) as f32 * px_per_tick;
        if x >= vis.left() && x <= vis.right() {
            pp.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0_f32, Color32::from_white_alpha(if dimmed { 22 } else { 48 })),
            );
        }
        first_loop = first_loop.saturating_add(pat_len);
    }

    // Collect active step lanes and piano-roll pitch range.
    let active_lanes: Vec<usize> = pattern
        .step_lanes
        .iter()
        .enumerate()
        .filter(|(_, lane)| lane.steps.iter().any(|&s| s))
        .map(|(idx, _)| idx)
        .collect();

    let mut min_midi = u8::MAX;
    let mut max_midi = 0u8;
    let mut has_notes = false;
    for notes in &pattern.piano_roll {
        for n in notes {
            min_midi = min_midi.min(n.midi_note);
            max_midi = max_midi.max(n.midi_note);
            has_notes = true;
        }
    }

    if active_lanes.is_empty() && !has_notes {
        return;
    }

    let hit_fill = if dimmed {
        Color32::from_rgba_unmultiplied(base_color.r(), base_color.g(), base_color.b(), 105)
    } else {
        Color32::from_rgba_unmultiplied(
            base_color.r().saturating_add(55),
            base_color.g().saturating_add(55),
            base_color.b().saturating_add(55),
            230,
        )
    };
    let note_fill = if dimmed {
        Color32::from_rgba_unmultiplied(220, 232, 244, 95)
    } else {
        Color32::from_rgba_unmultiplied(238, 244, 250, 220)
    };

    let inner_top = rect.top() + 2.0;
    let inner_h = (rect.height() - 4.0).max(2.0);
    let end_abs = content_offset_ticks.saturating_add(clip_length_ticks);
    let loop_start_idx = content_offset_ticks / pat_len;
    let loop_end_idx = end_abs.saturating_sub(1) / pat_len;

    // 1. Step sequencer hits (drum/pattern blocks).
    if !active_lanes.is_empty() {
        let lane_count = active_lanes.len().max(1);
        let lane_h = inner_h / lane_count as f32;
        let bar_h = (lane_h - 1.5).clamp(2.0, 6.0);
        let step_px = (TICKS_PER_STEP as f32 * px_per_tick).max(2.0);
        let bar_w = (step_px * 0.78).clamp(1.8, 12.0);

        for (row, &ch_idx) in active_lanes.iter().enumerate() {
            let lane = &pattern.step_lanes[ch_idx];
            let y_center = inner_top + (row as f32 + 0.5) * lane_h;
            for loop_idx in loop_start_idx..=loop_end_idx {
                let base_tick = loop_idx.saturating_mul(pat_len);
                for (s_idx, &active) in lane.steps.iter().enumerate() {
                    if !active {
                        continue;
                    }
                    let tick = base_tick.saturating_add(s_idx as u32 * TICKS_PER_STEP);
                    if tick < content_offset_ticks || tick >= end_abs {
                        continue;
                    }
                    let x = rect.left() + (tick - content_offset_ticks) as f32 * px_per_tick;
                    if x + bar_w < vis.left() || x > vis.right() {
                        continue;
                    }
                    let r = Rect::from_min_size(
                        Pos2::new(x, y_center - bar_h * 0.5),
                        Vec2::new(bar_w, bar_h),
                    );
                    pp.rect_filled(r, CornerRadius::same(1), hit_fill);
                }
            }
        }
    }

    // 2. Piano roll note bars.
    if has_notes {
        let pitch_span = (max_midi.saturating_sub(min_midi)).max(1) as f32;
        let note_h = (inner_h / (pitch_span + 2.0)).clamp(2.0, 5.0);
        for loop_idx in loop_start_idx..=loop_end_idx {
            let base_tick = loop_idx.saturating_mul(pat_len);
            for notes in &pattern.piano_roll {
                for n in notes {
                    let ns = base_tick.saturating_add(n.start_tick);
                    let ne = base_tick.saturating_add(n.end_tick());
                    if ne <= content_offset_ticks || ns >= end_abs {
                        continue;
                    }
                    let vis_s = ns.max(content_offset_ticks);
                    let vis_e = ne.min(end_abs);
                    let x0 = rect.left() + (vis_s - content_offset_ticks) as f32 * px_per_tick;
                    let x1 = rect.left() + (vis_e - content_offset_ticks) as f32 * px_per_tick;
                    if x1 < vis.left() || x0 > vis.right() {
                        continue;
                    }
                    let norm_p = if max_midi == min_midi {
                        0.5
                    } else {
                        (n.midi_note - min_midi) as f32 / pitch_span
                    };
                    let y = inner_top + (1.0 - norm_p) * (inner_h - note_h).max(0.0);
                    let r = Rect::from_min_max(
                        Pos2::new(x0, y),
                        Pos2::new((x1 - 0.5).max(x0 + 1.5), y + note_h),
                    );
                    pp.rect_filled(r, CornerRadius::same(1), note_fill);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clip_waveform(
    p: &egui::Painter,
    rect: Rect,
    sample: &SampleData,
    peaks: &WaveformPeaks,
    content_offset_ticks: u32,
    clip_length_ticks: u32,
    bpm: f32,
    gain: f32,
    pitch_semitones: f32,
    reverse: bool,
    stretch_rate: f32,
    eff_fade_in_ticks: u32,
    eff_fade_out_ticks: u32,
    dimmed: bool,
) {
    let frames = sample.frame_count();
    if frames < 2 || rect.width() < 4.0 || rect.height() < 4.0 || sample.sample_rate == 0 {
        return;
    }
    let vis = p.clip_rect().intersect(rect);
    if vis.width() <= 0.0 || vis.height() <= 0.0 {
        return;
    }

    // Dark translucent backdrop inside the clip body so the waveform pops clearly.
    let bg_col = if dimmed {
        Color32::from_rgba_unmultiplied(10, 18, 24, 95)
    } else {
        Color32::from_rgba_unmultiplied(10, 20, 26, 138)
    };
    p.rect_filled(rect, CornerRadius::same(2), bg_col);

    let mid_y = rect.center().y;
    let wp = p.with_clip_rect(vis);
    wp.line_segment(
        [Pos2::new(vis.left(), mid_y), Pos2::new(vis.right(), mid_y)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(if dimmed { 20 } else { 38 })),
    );

    let pitch_ratio = 2.0_f32.powf(pitch_semitones.clamp(-24.0, 24.0) / 12.0);
    let time_scale = pitch_ratio * stretch_rate.clamp(0.25, 4.0);
    let ticks_per_sec = (bpm.clamp(40.0, 240.0) / 60.0) * PPQ as f32;
    let offset_secs = content_offset_ticks as f32 / ticks_per_sec;
    let clip_secs = clip_length_ticks.max(1) as f32 / ticks_per_sec;
    let start_frame = offset_secs * sample.sample_rate as f32 * time_scale;
    if start_frame >= frames as f32 {
        return;
    }
    let visible_frames = clip_secs * sample.sample_rate as f32 * time_scale;
    let half_h = rect.height() * 0.45;
    let wave_col = if dimmed {
        Color32::from_rgba_unmultiplied(180, 232, 224, 95)
    } else {
        Color32::from_rgba_unmultiplied(195, 255, 245, 215)
    };
    let clip_warn_col = if dimmed {
        Color32::from_rgba_unmultiplied(238, 120, 60, 110)
    } else {
        Color32::from_rgba_unmultiplied(255, 118, 52, 230)
    };

    let clip_len_f = clip_length_ticks.max(1) as f32;
    let fi_f = eff_fade_in_ticks as f32;
    let fo_f = eff_fade_out_ticks as f32;
    let total_w = rect.width().max(1.0);
    let start_px = (vis.left() - rect.left()).floor().max(0.0) as usize;
    let end_px = (vis.right() - rect.left()).ceil().min(total_w) as usize;
    let gain_clamped = gain.clamp(0.0, 4.0);

    for px_i in start_px..end_px {
        let frac0 = px_i as f32 / total_w;
        let frac1 = (px_i + 1) as f32 / total_w;
        let i0 = (start_frame + frac0 * visible_frames) as usize;
        if i0 >= frames {
            break;
        }
        let i1 = ((start_frame + frac1 * visible_frames).ceil() as usize)
            .min(frames)
            .max(i0 + 1);
        let peak = peaks.peak_in_range(sample, i0, i1, reverse);

        // Apply clip gain + equal-power fade envelope visually
        let col_tick = frac0 * clip_len_f;
        let mut env = 1.0_f32;
        if fi_f > 0.0 && col_tick < fi_f {
            env *= ((col_tick / fi_f).clamp(0.0, 1.0) * FRAC_PI_2).sin();
        }
        if fo_f > 0.0 && col_tick > clip_len_f - fo_f {
            env *= (((clip_len_f - col_tick) / fo_f).clamp(0.0, 1.0) * FRAC_PI_2).sin();
        }
        let scaled = peak * gain_clamped * env;
        let col = if scaled > 1.0 { clip_warn_col } else { wave_col };
        let draw_peak = scaled.min(1.0);
        let px = rect.left() + px_i as f32 + 0.5;
        let dy = (draw_peak * half_h).max(0.5);
        wp.line_segment(
            [Pos2::new(px, mid_y - dy), Pos2::new(px, mid_y + dy)],
            Stroke::new(1.0_f32, col),
        );
    }
}

/// Rescales `content_offset_ticks` inversely with `stretch_rate` so that
/// `content_offset_ticks * stretch_rate` (the exact source sample frame where a
/// sliced clip begins) stays locked when stretching a chopped clip.
fn rescale_content_offset(offset_ticks: u32, old_stretch: f32, new_stretch: f32) -> u32 {
    if offset_ticks == 0 {
        return 0;
    }
    let os = if old_stretch.is_finite() {
        old_stretch.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let ns = if new_stretch.is_finite() {
        new_stretch.clamp(0.25, 4.0)
    } else {
        1.0
    };
    ((offset_ticks as f64) * (os as f64 / ns as f64))
        .round()
        .max(0.0) as u32
}

fn compute_edge_stretch(
    orig_len: u32,
    orig_stretch: f32,
    desired_len: u32,
    min_len: u32,
) -> (u32, f32) {
    let ol = orig_len.max(1) as f32;
    let os = if orig_stretch.is_finite() {
        orig_stretch.clamp(0.25, 4.0)
    } else {
        1.0
    };
    let dl = desired_len.max(min_len.max(1)) as f32;
    let new_stretch = (os * (ol / dl)).clamp(0.25, 4.0);
    let clamped_len = ((ol * (os / new_stretch)).round() as u32).max(min_len.max(1));
    (clamped_len, new_stretch)
}

fn draw_stretch_tooltip(p: &egui::Painter, pos: Pos2, stretch_rate: f32) {
    let label = format!("{stretch_rate:.2}x");
    let anchor = Pos2::new(pos.x + 12.0, pos.y - 24.0);
    let rect = Rect::from_min_size(anchor, Vec2::new(46.0, 20.0));
    p.rect_filled(
        rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(18, 22, 28, 235),
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, ACCENT_ORANGE),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(10.5),
        ACCENT_ORANGE,
    );
}

#[cfg(test)]
mod tests {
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
}
