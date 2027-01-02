use crate::audio::command::AudioCommand;
use crate::audio::AudioEngine;
use crate::i18n::Lang;
use crate::model::{Note, ProjectState, PPQ, TICKS_PER_BAR, TICKS_PER_STEP};
use crate::ui::theme::{
    ACCENT_ORANGE, ACCENT_TEAL, BG_DEEP, BG_ELEVATED, BG_PANEL, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::sync::atomic::Ordering;

pub const MIN_MIDI: u8 = 36; // C2
pub const MAX_MIDI: u8 = 84; // C6
pub const KEY_COUNT: usize = (MAX_MIDI - MIN_MIDI + 1) as usize; // 49 keys
const PIANO_KEY_WIDTH: f32 = 58.0;
const VELOCITY_LANE_HEIGHT: f32 = 76.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapMode {
    Quarter,
    Eighth,
    Sixteenth,
    None,
}

impl SnapMode {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            SnapMode::Quarter => "1/4",
            SnapMode::Eighth => "1/8",
            SnapMode::Sixteenth => "1/16",
            SnapMode::None => lang.pick("Yok", "None"),
        }
    }

    pub fn ticks(self) -> u32 {
        match self {
            SnapMode::Quarter => PPQ,
            SnapMode::Eighth => PPQ / 2,
            SnapMode::Sixteenth => TICKS_PER_STEP,
            SnapMode::None => 1,
        }
    }

    pub const ALL: [SnapMode; 4] = [
        SnapMode::Quarter,
        SnapMode::Eighth,
        SnapMode::Sixteenth,
        SnapMode::None,
    ];
}

pub fn snap_tick(tick: u32, snap: SnapMode) -> u32 {
    let step = snap.ticks();
    if step <= 1 {
        tick
    } else {
        (tick / step) * step
    }
}

pub fn snap_tick_round(tick: u32, snap: SnapMode) -> u32 {
    let step = snap.ticks();
    if step <= 1 {
        tick
    } else {
        ((tick + step / 2) / step) * step
    }
}

#[derive(Clone, Copy, Debug)]
enum NoteDragMode {
    Move {
        note_idx: usize,
        grab_tick_offset: i64,
        last_tick: u32,
        last_pitch: u8,
    },
    Resize {
        note_idx: usize,
    },
    Marquee {
        start: Pos2,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleGuide {
    None,
    Major,
    Minor,
    HarmonicMinor,
    PentatonicMinor,
    Dorian,
}

impl ScaleGuide {
    pub const ALL: [ScaleGuide; 6] = [
        ScaleGuide::None,
        ScaleGuide::Major,
        ScaleGuide::Minor,
        ScaleGuide::HarmonicMinor,
        ScaleGuide::PentatonicMinor,
        ScaleGuide::Dorian,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            ScaleGuide::None => lang.pick("Yok", "Off"),
            ScaleGuide::Major => lang.pick("Majör", "Major"),
            ScaleGuide::Minor => lang.pick("Minör", "Minor"),
            ScaleGuide::HarmonicMinor => lang.pick("Harm. Minör", "Harm. Minor"),
            ScaleGuide::PentatonicMinor => lang.pick("Pentatonik", "Pentatonic"),
            ScaleGuide::Dorian => "Dorian",
        }
    }

    pub fn intervals(self) -> &'static [u8] {
        match self {
            ScaleGuide::None => &[],
            ScaleGuide::Major => &[0, 2, 4, 5, 7, 9, 11],
            ScaleGuide::Minor => &[0, 2, 3, 5, 7, 8, 10],
            ScaleGuide::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            ScaleGuide::PentatonicMinor => &[0, 3, 5, 7, 10],
            ScaleGuide::Dorian => &[0, 2, 3, 5, 7, 9, 10],
        }
    }

    pub fn contains_midi(self, root: u8, midi: u8) -> bool {
        if self == ScaleGuide::None {
            return false;
        }
        let pc = ((midi as i32 - root as i32).rem_euclid(12)) as u8;
        self.intervals().contains(&pc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordStamp {
    Single,
    Major,
    Minor,
    Maj7,
    Min7,
    Sus2,
    Sus4,
}

impl ChordStamp {
    pub const ALL: [ChordStamp; 7] = [
        ChordStamp::Single,
        ChordStamp::Major,
        ChordStamp::Minor,
        ChordStamp::Maj7,
        ChordStamp::Min7,
        ChordStamp::Sus2,
        ChordStamp::Sus4,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            ChordStamp::Single => lang.pick("Tek", "Single"),
            ChordStamp::Major => lang.pick("Majör", "Major"),
            ChordStamp::Minor => lang.pick("Minör", "Minor"),
            ChordStamp::Maj7 => "Maj7",
            ChordStamp::Min7 => "Min7",
            ChordStamp::Sus2 => "Sus2",
            ChordStamp::Sus4 => "Sus4",
        }
    }

    pub fn intervals(self) -> &'static [u8] {
        match self {
            ChordStamp::Single => &[0],
            ChordStamp::Major => &[0, 4, 7],
            ChordStamp::Minor => &[0, 3, 7],
            ChordStamp::Maj7 => &[0, 4, 7, 11],
            ChordStamp::Min7 => &[0, 3, 7, 10],
            ChordStamp::Sus2 => &[0, 2, 7],
            ChordStamp::Sus4 => &[0, 5, 7],
        }
    }
}

const ROOT_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub struct PianoRollState {
    pub snap: SnapMode,
    pub px_per_beat: f32,
    pub row_height: f32,
    pub last_duration_ticks: u32,
    pub min_bars: u32,
    pub ghost_notes: bool,
    pub scale_guide: ScaleGuide,
    pub scale_root: u8,
    pub chord_stamp: ChordStamp,
    pub slide_mode: bool,
    drag_mode: Option<NoteDragMode>,
    dragging_velocity_idx: Option<usize>,
    pub selected_notes: Vec<usize>,
    scroll_x: f32,
}

impl PianoRollState {
    pub fn new() -> Self {
        Self {
            snap: SnapMode::Sixteenth,
            px_per_beat: 120.0,
            row_height: 15.0,
            last_duration_ticks: TICKS_PER_STEP * 2,
            min_bars: 2,
            ghost_notes: true,
            scale_guide: ScaleGuide::None,
            scale_root: 0,
            chord_stamp: ChordStamp::Single,
            slide_mode: false,
            drag_mode: None,
            dragging_velocity_idx: None,
            selected_notes: Vec::new(),
            scroll_x: 0.0,
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut ProjectState,
        audio: &mut AudioEngine,
        selected_channel: &mut usize,
        lang: Lang,
    ) {
        if project.channels.is_empty() {
            return;
        }
        *selected_channel = (*selected_channel).min(project.channels.len() - 1);
        let ch_idx = *selected_channel;
        let pat_idx = project.active_pattern;
        let mut dirty_pattern = false;

        // Clamp stale selection indices if pattern/channel changed
        let note_count = project.patterns[pat_idx].piano_roll[ch_idx].len();
        self.selected_notes.retain(|&idx| idx < note_count);

        // Keyboard shortcuts for selection, duplicate, delete, and transpose (when no text box has focus)
        if !ui.ctx().wants_keyboard_input() {
            let (ctrl, up, down, del, esc, dup_d) = ui.input(|i| {
                (
                    i.modifiers.ctrl || i.modifiers.command,
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    i.key_pressed(egui::Key::Escape),
                    (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::D),
                )
            });
            if esc {
                self.selected_notes.clear();
            }
            if del && !self.selected_notes.is_empty() {
                let mut to_rm = self.selected_notes.clone();
                to_rm.sort_unstable();
                to_rm.dedup();
                let notes = &mut project.patterns[pat_idx].piano_roll[ch_idx];
                for idx in to_rm.into_iter().rev() {
                    if idx < notes.len() {
                        notes.remove(idx);
                    }
                }
                self.selected_notes.clear();
                dirty_pattern = true;
            } else if dup_d && !self.selected_notes.is_empty() {
                let notes = &mut project.patterns[pat_idx].piano_roll[ch_idx];
                let mut min_t = u32::MAX;
                let mut max_t = 0_u32;
                for &idx in &self.selected_notes {
                    if let Some(n) = notes.get(idx) {
                        min_t = min_t.min(n.start_tick);
                        max_t = max_t.max(n.start_tick.saturating_add(n.duration_ticks));
                    }
                }
                let span = max_t.saturating_sub(min_t).max(TICKS_PER_STEP * 4);
                let mut new_sel = Vec::with_capacity(self.selected_notes.len());
                for &idx in &self.selected_notes {
                    if let Some(n) = notes.get(idx).copied() {
                        let new_idx = notes.len();
                        notes.push(Note {
                            start_tick: n.start_tick.saturating_add(span),
                            ..n
                        });
                        new_sel.push(new_idx);
                    }
                }
                self.selected_notes = new_sel;
                dirty_pattern = true;
            }
            let shift_semi: i32 = if up {
                if ctrl { 12 } else { 1 }
            } else if down {
                if ctrl { -12 } else { -1 }
            } else {
                0
            };
            if shift_semi != 0 {
                let notes = &mut project.patterns[pat_idx].piano_roll[ch_idx];
                if self.selected_notes.is_empty() {
                    for n in notes.iter_mut() {
                        n.midi_note = (n.midi_note as i32 + shift_semi).clamp(24, 108) as u8;
                    }
                } else {
                    for &idx in &self.selected_notes {
                        if let Some(n) = notes.get_mut(idx) {
                            n.midi_note = (n.midi_note as i32 + shift_semi).clamp(24, 108) as u8;
                        }
                    }
                }
                dirty_pattern = true;
            }
        }

        let pat_len_ticks = project.patterns[pat_idx].length_ticks();
        let pat_bars = pat_len_ticks.div_ceil(TICKS_PER_BAR).max(1);
        let viewport_grid_w = (ui.available_width() - PIANO_KEY_WIDTH - 14.0).max(400.0);
        let min_fill_bars = (viewport_grid_w / (4.0 * self.px_per_beat))
            .ceil()
            .max(1.0) as u32;
        let display_bars = pat_bars.max(self.min_bars).max(min_fill_bars);
        let total_ticks = display_bars * TICKS_PER_BAR;

        // Toolbar
        Frame::new()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(lang.pick("PİANO ROLL", "PIANO ROLL"))
                            .size(13.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.separator();

                    // Channel selector
                    let current_name = project.channels[ch_idx].name.clone();
                    egui::ComboBox::from_id_salt("pr_channel_select")
                        .width(136.0)
                        .selected_text(current_name)
                        .show_ui(ui, |ui| {
                            for (i, ch) in project.channels.iter().enumerate() {
                                ui.selectable_value(
                                    selected_channel,
                                    i,
                                    format!("[{}] {}", ch.instrument.short_tag(), ch.name),
                                );
                            }
                        });

                    ui.separator();

                    // Snap selector
                    ui.label(
                        RichText::new(lang.pick("Kılavuz:", "Snap:"))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                    for mode in SnapMode::ALL {
                        let active = self.snap == mode;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(mode.label(lang))
                                        .size(11.0)
                                        .color(if active { BG_DEEP } else { TEXT_PRIMARY }),
                                )
                                .fill(if active { ACCENT_ORANGE } else { BG_ELEVATED }),
                            )
                            .clicked()
                        {
                            self.snap = mode;
                        }
                    }

                    ui.separator();

                    // Bars control
                    ui.label(
                        RichText::new(lang.fmt_bars(display_bars))
                            .size(11.5)
                            .color(ACCENT_TEAL),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("+1 Ölçü", "+1 Bar")).size(11.0),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        self.min_bars = (display_bars + 1).min(32);
                    }
                    if self.min_bars > 1
                        && ui
                            .add(
                                egui::Button::new(RichText::new("-1").size(11.0))
                                    .fill(BG_ELEVATED),
                            )
                            .clicked()
                    {
                        self.min_bars = (display_bars.saturating_sub(1)).max(1);
                    }

                    ui.separator();

                    // Zoom sliders
                    ui.label(
                        RichText::new(lang.pick("Yatay", "H-Zoom"))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(66.0, 16.0),
                        egui::Slider::new(&mut self.px_per_beat, 60.0..=260.0).show_value(false),
                    );
                    ui.label(
                        RichText::new(lang.pick("Dikey", "V-Zoom"))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_sized(
                        Vec2::new(54.0, 16.0),
                        egui::Slider::new(&mut self.row_height, 12.0..=26.0).show_value(false),
                    );

                    ui.separator();
                    // Ghost notes toggle
                    let gh_bg = if self.ghost_notes { ACCENT_TEAL } else { BG_ELEVATED };
                    let gh_fg = if self.ghost_notes { BG_DEEP } else { TEXT_SECONDARY };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Hayalet", "Ghost"))
                                    .size(10.5)
                                    .color(gh_fg),
                            )
                            .fill(gh_bg),
                        )
                        .on_hover_text(lang.pick(
                            "Aynı patterndeki diğer kanalların notalarını silik göster",
                            "Show ghost notes from other channels in this pattern",
                        ))
                        .clicked()
                    {
                        self.ghost_notes = !self.ghost_notes;
                    }
                    // Scale highlight selector
                    egui::ComboBox::from_id_salt("pr_scale_root")
                        .selected_text(ROOT_NAMES[(self.scale_root % 12) as usize])
                        .width(38.0)
                        .show_ui(ui, |ui| {
                            for (i, &rname) in ROOT_NAMES.iter().enumerate() {
                                ui.selectable_value(&mut self.scale_root, i as u8, rname);
                            }
                        });
                    egui::ComboBox::from_id_salt("pr_scale_guide")
                        .selected_text(self.scale_guide.label(lang))
                        .width(74.0)
                        .show_ui(ui, |ui| {
                            for sc in ScaleGuide::ALL {
                                ui.selectable_value(&mut self.scale_guide, sc, sc.label(lang));
                            }
                        });
                    // Scale Snap (NewTone-style pitch quantizer to active scale)
                    if self.scale_guide != ScaleGuide::None {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lang.pick("Gam'a Kilitle", "Scale Snap"))
                                        .size(10.5)
                                        .color(BG_DEEP),
                                )
                                .fill(ACCENT_TEAL),
                            )
                            .on_hover_text(lang.pick(
                                "Tüm notaları seçili gamdaki en yakın perdeye hizalar (NewTone tarzı)",
                                "Snaps all notes to the nearest pitch in the active scale (NewTone-style)",
                            ))
                            .clicked()
                        {
                            let notes = &mut project.patterns[pat_idx].piano_roll[*selected_channel];
                            let root = self.scale_root;
                            let sc = self.scale_guide;
                            for n in notes.iter_mut() {
                                if !sc.contains_midi(root, n.midi_note) {
                                    for delta in 1..=6_i32 {
                                        let up = (n.midi_note as i32 + delta).clamp(MIN_MIDI as i32, MAX_MIDI as i32) as u8;
                                        let dn = (n.midi_note as i32 - delta).clamp(MIN_MIDI as i32, MAX_MIDI as i32) as u8;
                                        if sc.contains_midi(root, up) {
                                            n.midi_note = up;
                                            break;
                                        }
                                        if sc.contains_midi(root, dn) {
                                            n.midi_note = dn;
                                            break;
                                        }
                                    }
                                }
                            }
                            dirty_pattern = true;
                        }
                    }
                    // Humanize button
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Doğallaştır", "Humanize"))
                                    .size(10.5)
                                    .color(TEXT_SECONDARY),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        let notes = &mut project.patterns[pat_idx].piano_roll[*selected_channel];
                        humanize_notes(notes);
                        dirty_pattern = true;
                    }
                    // Strum button
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Strum")
                                    .size(10.5)
                                    .color(TEXT_SECONDARY),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        let notes = &mut project.patterns[pat_idx].piano_roll[*selected_channel];
                        strum_chords(notes, 8);
                        dirty_pattern = true;
                    }
                    // Chord Progression Generator (CPT-style)
                    ui.menu_button(
                        RichText::new(lang.pick("Akor Üret", "Chords"))
                            .size(10.5)
                            .color(ACCENT_ORANGE),
                        |ui| {
                            let presets: [(&str, &str, [[u8; 4]; 4]); 6] = [
                                (
                                    "Pop / Synthwave (i–VI–III–VII)",
                                    "Pop / Synthwave (i–VI–III–VII)",
                                    [[0, 3, 7, 10], [8, 12, 15, 19], [3, 7, 10, 14], [10, 14, 17, 22]],
                                ),
                                (
                                    "Lo-Fi Chill (ii7–V7–Imaj7–vi7)",
                                    "Lo-Fi Chill (ii7–V7–Imaj7–vi7)",
                                    [[2, 5, 9, 12], [7, 11, 14, 17], [0, 4, 7, 11], [9, 12, 16, 19]],
                                ),
                                (
                                    "Dark Trap (i–VI–i–V)",
                                    "Dark Trap (i–VI–i–V)",
                                    [[0, 3, 7, 12], [8, 12, 15, 19], [0, 3, 7, 10], [7, 10, 14, 19]],
                                ),
                                (
                                    "Deep House (i7–iv7–v7–i7)",
                                    "Deep House (i7–iv7–v7–i7)",
                                    [[0, 3, 7, 10], [5, 8, 12, 15], [7, 10, 14, 17], [0, 3, 7, 10]],
                                ),
                                (
                                    "Epic Emotional (vi–IV–I–V)",
                                    "Epic Emotional (vi–IV–I–V)",
                                    [[9, 12, 16, 21], [5, 9, 12, 17], [0, 4, 7, 12], [7, 11, 14, 19]],
                                ),
                                (
                                    "Neo-Soul / R&B (Imaj9–vi9–ii9–V13)",
                                    "Neo-Soul / R&B (Imaj9–vi9–ii9–V13)",
                                    [[0, 4, 7, 11], [9, 12, 16, 19], [2, 5, 9, 12], [7, 11, 14, 17]],
                                ),
                            ];
                            let root_base = 48u8 + (self.scale_root % 12); // C3..B3
                            for (tr_lbl, en_lbl, prog) in presets {
                                if ui.button(lang.pick(tr_lbl, en_lbl)).clicked() {
                                    let pat = &mut project.patterns[pat_idx];
                                    let target_steps = 64usize; // 4 bars
                                    if pat.step_count < target_steps {
                                        pat.step_count = target_steps;
                                    }
                                    let notes = &mut pat.piano_roll[*selected_channel];
                                    notes.clear();
                                    for (bar_i, chord) in prog.iter().enumerate() {
                                        let start = (bar_i as u32) * TICKS_PER_BAR;
                                        for &iv in chord {
                                            let m = root_base.saturating_add(iv).min(MAX_MIDI);
                                            notes.push(Note {
                                                midi_note: m,
                                                start_tick: start,
                                                duration_ticks: TICKS_PER_BAR - 12,
                                                velocity: 0.78,
                                                slide: false,
                                            });
                                        }
                                    }
                                    dirty_pattern = true;
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                    // Arpeggiator menu (Up / Down / Up-Down)
                    ui.menu_button(
                        RichText::new("Arp").size(10.5).color(ACCENT_TEAL),
                        |ui| {
                            for (label, mode) in [
                                (lang.pick("Yukarı (Up)", "Up"), 0u8),
                                (lang.pick("Aşağı (Down)", "Down"), 1u8),
                                (lang.pick("Yukarı-Aşağı (Up-Down)", "Up-Down"), 2u8),
                            ] {
                                if ui.button(label).clicked() {
                                    let notes = &mut project.patterns[pat_idx].piano_roll
                                        [*selected_channel];
                                    arpeggiate_notes(notes, 24, mode);
                                    dirty_pattern = true;
                                    ui.close_menu();
                                }
                            }
                        },
                    );
                    // Velocity Ramp / Crescendo button
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Ramp", "Ramp"))
                                    .size(10.5)
                                    .color(ACCENT_ORANGE),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick(
                            "Notaların şiddetini yumuşak şekilde yükselt (crescendo)",
                            "Ramp note velocities smoothly (0.28 -> 0.96)",
                        ))
                        .clicked()
                    {
                        let notes = &mut project.patterns[pat_idx].piano_roll[*selected_channel];
                        ramp_note_velocities(notes, 0.28, 0.96);
                        dirty_pattern = true;
                    }
                    // Quick Octave -/+ buttons
                    for (lbl, delta) in [("-8ve", -12i32), ("+8ve", 12i32)] {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lbl).size(10.0).color(TEXT_SECONDARY),
                                )
                                .fill(BG_ELEVATED),
                            )
                            .on_hover_text(lang.pick(
                                "Tüm notaları oktav kaydır (Ctrl+↑/↓)",
                                "Shift notes by 1 octave (Ctrl+↑/↓)",
                            ))
                            .clicked()
                        {
                            let notes = &mut project.patterns[pat_idx].piano_roll[*selected_channel];
                            for n in notes.iter_mut() {
                                n.midi_note = (n.midi_note as i32 + delta).clamp(24, 108) as u8;
                            }
                            dirty_pattern = true;
                        }
                    }
                    // Chord Stamp selector
                    egui::ComboBox::from_id_salt("pr_chord_stamp")
                        .selected_text(self.chord_stamp.label(lang))
                        .width(62.0)
                        .show_ui(ui, |ui| {
                            for cs in ChordStamp::ALL {
                                ui.selectable_value(&mut self.chord_stamp, cs, cs.label(lang));
                            }
                        });
                    // FL Studio Slide / Portamento note mode toggle
                    let sl_bg = if self.slide_mode { ACCENT_ORANGE } else { BG_ELEVATED };
                    let sl_fg = if self.slide_mode { BG_DEEP } else { TEXT_SECONDARY };
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Slide").size(10.0).color(sl_fg))
                                .fill(sl_bg),
                        )
                        .on_hover_text(lang.pick(
                            "Slide (Portamento) Modu — Yeni notalar aktif sesi hedef notaya kaydırır (808/lead glide)",
                            "Slide (Portamento) Mode — New notes glide active voices to target pitch",
                        ))
                        .clicked()
                    {
                        self.slide_mode = !self.slide_mode;
                    }
                    // Legato / Chop / Flip / Quantize
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Legato").size(10.0).color(TEXT_SECONDARY))
                                .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Notaları birbirine uzat (Ctrl+L)", "Extend notes legato (Ctrl+L)"))
                        .clicked()
                    {
                        legato_notes(&mut project.patterns[pat_idx].piano_roll[*selected_channel]);
                        dirty_pattern = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Chop").size(10.0).color(TEXT_SECONDARY))
                                .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Izgaraya göre böl (Alt+U)", "Chop notes to snap grid (Alt+U)"))
                        .clicked()
                    {
                        let step = self.snap.ticks().max(TICKS_PER_STEP);
                        chop_notes(&mut project.patterns[pat_idx].piano_roll[*selected_channel], step);
                        dirty_pattern = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Flip").size(10.0).color(TEXT_SECONDARY))
                                .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Dikey çevir (Alt+Y)", "Flip notes vertically (Alt+Y)"))
                        .clicked()
                    {
                        flip_notes(&mut project.patterns[pat_idx].piano_roll[*selected_channel]);
                        dirty_pattern = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Q").size(10.0).color(ACCENT_TEAL))
                                .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Kuantize et (Alt+Q)", "Quantize note starts (Alt+Q)"))
                        .clicked()
                    {
                        quantize_notes(
                            &mut project.patterns[pat_idx].piano_roll[*selected_channel],
                            self.snap,
                        );
                        dirty_pattern = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("MID Aç", "MID In"))
                                    .size(9.5)
                                    .color(TEXT_SECONDARY),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("MIDI (.mid) dosyasından nota içe aktar", "Import notes from .mid file"))
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("MIDI", &["mid", "midi"])
                            .pick_file()
                        {
                            if let Ok(imported) = crate::model::midi_io::import_notes_from_midi(&path)
                            {
                                project.patterns[pat_idx].piano_roll[*selected_channel] = imported;
                                dirty_pattern = true;
                            }
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("MID Kaydet", "MID Out"))
                                    .size(9.5)
                                    .color(TEXT_SECONDARY),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Aktif kanalı .mid olarak dışa aktar", "Export active channel to .mid file"))
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("MIDI", &["mid"])
                            .set_file_name("pattern.mid")
                            .save_file()
                        {
                            let _ = crate::model::midi_io::export_notes_to_midi(
                                &project.patterns[pat_idx].piano_roll[*selected_channel],
                                project.bpm,
                                &path,
                            );
                        }
                    }
                    ui.separator();
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Temizle", "Clear Notes"))
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        project.patterns[pat_idx].piano_roll[*selected_channel].clear();
                        dirty_pattern = true;
                    }

                    ui.separator();
                    ui.label(
                        RichText::new(lang.pick(
                            "Sol tık: Ekle • Sağ tık: Sil • Sağ kenar: Uzat • Sürükle: Taşı",
                            "Click: Add • Right-click: Delete • Edge: Resize • Drag: Move",
                        ))
                        .size(10.5)
                        .color(TEXT_MUTED),
                    );
                });
            });

        ui.add_space(5.0);

        let active_ch = *selected_channel;
        let ch_color = {
            let c = project.channels[active_ch].color;
            Color32::from_rgb(c[0], c[1], c[2])
        };

        let px_per_tick = self.px_per_beat / PPQ as f32;
        let grid_w = (display_bars as f32 * 4.0 * self.px_per_beat).max(viewport_grid_w);
        let grid_h = KEY_COUNT as f32 * self.row_height;
        let is_playing = audio.telemetry.is_playing.load(Ordering::Relaxed);
        let playhead_tick = audio.telemetry.playhead_tick();
        let grid_area_h = (ui.available_height() - VELOCITY_LANE_HEIGHT - 22.0).max(160.0);

        // Main scrollable Piano Roll body: left keyboard + right note grid
        let mut preview_note: Option<u8> = None;

        Frame::new()
            .fill(BG_DEEP)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(5))
            .show(ui, |ui| {
                let scroll_out = egui::ScrollArea::both()
                    .id_salt("piano_roll_main_scroll")
                    .auto_shrink([false, false])
                    .max_height(grid_area_h)
                    .show(ui, |ui| {
                        let total_size = Vec2::new(PIANO_KEY_WIDTH + grid_w, grid_h + 22.0);
                        let (outer_rect, response) =
                            ui.allocate_exact_size(total_size, Sense::click_and_drag());

                        let ruler_h = 22.0;
                        let key_rect = Rect::from_min_max(
                            Pos2::new(outer_rect.left(), outer_rect.top() + ruler_h),
                            Pos2::new(outer_rect.left() + PIANO_KEY_WIDTH, outer_rect.bottom()),
                        );
                        let grid_rect = Rect::from_min_max(
                            Pos2::new(outer_rect.left() + PIANO_KEY_WIDTH, outer_rect.top() + ruler_h),
                            outer_rect.max,
                        );
                        let ruler_rect = Rect::from_min_max(
                            Pos2::new(grid_rect.left(), outer_rect.top()),
                            Pos2::new(grid_rect.right(), outer_rect.top() + ruler_h),
                        );

                        let p = ui.painter();

                        // Top-left corner above piano keys
                        let corner_rect = Rect::from_min_max(
                            outer_rect.min,
                            Pos2::new(key_rect.right(), ruler_rect.bottom()),
                        );
                        p.rect_filled(corner_rect, CornerRadius::ZERO, BG_PANEL);
                        p.rect_stroke(
                            corner_rect,
                            CornerRadius::ZERO,
                            Stroke::new(0.8_f32, BORDER_SUBTLE),
                            StrokeKind::Inside,
                        );

                        // Ruler background & bar/beat labels
                        p.rect_filled(ruler_rect, CornerRadius::ZERO, BG_PANEL);
                        p.line_segment(
                            [ruler_rect.left_bottom(), ruler_rect.right_bottom()],
                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                        );
                        let total_beats = display_bars * 4;
                        for beat in 0..=total_beats {
                            let x = grid_rect.left() + (beat as f32 * PPQ as f32) * px_per_tick;
                            let is_bar = beat % 4 == 0;
                            let line_col = if is_bar {
                                Color32::from_rgb(82, 92, 110)
                            } else {
                                Color32::from_rgb(44, 50, 62)
                            };
                            p.line_segment(
                                [Pos2::new(x, grid_rect.top()), Pos2::new(x, grid_rect.bottom())],
                                Stroke::new(if is_bar { 1.2_f32 } else { 0.8_f32 }, line_col),
                            );
                            if is_bar && beat < total_beats {
                                let bar_num = beat / 4 + 1;
                                p.text(
                                    Pos2::new(x + 5.0, ruler_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{bar_num}"),
                                    egui::FontId::proportional(11.0),
                                    TEXT_PRIMARY,
                                );
                            } else if beat < total_beats {
                                p.line_segment(
                                    [Pos2::new(x, ruler_rect.bottom() - 6.0), Pos2::new(x, ruler_rect.bottom())],
                                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                                );
                            }
                        }

                        // Sub-beat grid lines based on snap
                        let sub_step = match self.snap {
                            SnapMode::Quarter => PPQ,
                            SnapMode::Eighth => PPQ / 2,
                            SnapMode::Sixteenth | SnapMode::None => TICKS_PER_STEP,
                        };
                        let mut t = 0u32;
                        while t < total_ticks {
                            if t % PPQ != 0 {
                                let x = grid_rect.left() + t as f32 * px_per_tick;
                                p.line_segment(
                                    [Pos2::new(x, grid_rect.top()), Pos2::new(x, grid_rect.bottom())],
                                    Stroke::new(0.5_f32, Color32::from_rgb(33, 37, 46)),
                                );
                            }
                            t += sub_step;
                        }

                        // Row backgrounds & left Piano Keys
                        for row in 0..KEY_COUNT {
                            let midi = MAX_MIDI - row as u8;
                            let y0 = grid_rect.top() + row as f32 * self.row_height;
                            let y1 = y0 + self.row_height;
                            let black = is_black_key(midi);

                            // Grid row shading (with optional Scale Highlighting)
                            let in_scale = self.scale_guide.contains_midi(self.scale_root, midi);
                            let is_root = self.scale_guide != ScaleGuide::None
                                && ((midi as i32 - self.scale_root as i32).rem_euclid(12) == 0);
                            let row_bg = if is_root {
                                Color32::from_rgb(44, 52, 62)
                            } else if in_scale {
                                if black {
                                    Color32::from_rgb(28, 36, 44)
                                } else {
                                    Color32::from_rgb(35, 44, 52)
                                }
                            } else if black {
                                Color32::from_rgb(21, 24, 30)
                            } else if midi % 12 == 0 {
                                Color32::from_rgb(33, 38, 47)
                            } else {
                                Color32::from_rgb(27, 31, 38)
                            };
                            p.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(grid_rect.left(), y0),
                                    Pos2::new(grid_rect.right(), y1),
                                ),
                                CornerRadius::ZERO,
                                row_bg,
                            );
                            p.line_segment(
                                [Pos2::new(grid_rect.left(), y1), Pos2::new(grid_rect.right(), y1)],
                                Stroke::new(
                                    if midi % 12 == 0 { 1.0_f32 } else { 0.5_f32 },
                                    if midi % 12 == 0 {
                                        Color32::from_rgb(56, 64, 80)
                                    } else {
                                        Color32::from_rgb(36, 40, 49)
                                    },
                                ),
                            );

                            // Piano key
                            let k_rect = Rect::from_min_max(
                                Pos2::new(key_rect.left(), y0),
                                Pos2::new(key_rect.right(), y1),
                            );
                            let k_fill = if black {
                                Color32::from_rgb(28, 32, 39)
                            } else {
                                Color32::from_rgb(220, 224, 232)
                            };
                            p.rect_filled(k_rect, CornerRadius::same(1), k_fill);
                            p.rect_stroke(
                                k_rect,
                                CornerRadius::same(1),
                                Stroke::new(0.8_f32, Color32::from_rgb(50, 56, 68)),
                                StrokeKind::Inside,
                            );
                            if midi % 12 == 0 || (self.row_height >= 16.0 && !black) {
                                let label = midi_note_name(midi);
                                p.text(
                                    Pos2::new(k_rect.right() - 5.0, k_rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    label,
                                    egui::FontId::proportional(10.5),
                                    if black {
                                        TEXT_MUTED
                                    } else {
                                        Color32::from_rgb(38, 42, 50)
                                    },
                                );
                            }
                        }

                        // Draw ghost notes from other channels in the same pattern
                        if self.ghost_notes {
                            let ghost_fill = Color32::from_rgba_unmultiplied(150, 175, 200, 42);
                            let ghost_stroke = Color32::from_rgba_unmultiplied(170, 195, 220, 68);
                            for (other_ch, other_notes) in
                                project.patterns[pat_idx].piano_roll.iter().enumerate()
                            {
                                if other_ch == active_ch {
                                    continue;
                                }
                                for gn in other_notes {
                                    if gn.midi_note < MIN_MIDI || gn.midi_note > MAX_MIDI {
                                        continue;
                                    }
                                    let gr =
                                        note_rect(gn, grid_rect, px_per_tick, self.row_height);
                                    p.rect_filled(gr, CornerRadius::same(2), ghost_fill);
                                    p.rect_stroke(
                                        gr,
                                        CornerRadius::same(2),
                                        Stroke::new(0.8_f32, ghost_stroke),
                                        StrokeKind::Inside,
                                    );
                                }
                            }
                        }

                        // Draw notes
                        let notes = &mut project.patterns[pat_idx].piano_roll[active_ch];
                        let mut hover_resize = false;
                        let pointer_pos = ui.input(|i| i.pointer.hover_pos());

                        for (note_idx, note) in notes.iter().enumerate() {
                            if note.midi_note < MIN_MIDI || note.midi_note > MAX_MIDI {
                                continue;
                            }
                            let is_sel = self.selected_notes.contains(&note_idx);
                            let rect = note_rect(note, grid_rect, px_per_tick, self.row_height);
                            let vel_alpha = (110.0 + note.velocity.clamp(0.05, 1.0) * 145.0) as u8;
                            let fill = Color32::from_rgba_unmultiplied(
                                ch_color.r(),
                                ch_color.g(),
                                ch_color.b(),
                                vel_alpha,
                            );
                            p.rect_filled(rect, CornerRadius::same(2), fill);
                            p.rect_stroke(
                                rect,
                                CornerRadius::same(2),
                                if is_sel {
                                    Stroke::new(1.8_f32, Color32::WHITE)
                                } else {
                                    Stroke::new(1.0_f32, BG_DEEP)
                                },
                                StrokeKind::Inside,
                            );
                            if rect.width() >= 26.0 && self.row_height >= 13.0 {
                                p.with_clip_rect(rect.shrink2(Vec2::new(3.0, 0.0))).text(
                                    Pos2::new(rect.left() + 4.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    midi_note_name(note.midi_note),
                                    egui::FontId::proportional(9.5),
                                    BG_DEEP,
                                );
                            }
                            // Right resize handle indicator + FL Slide triangle
                            if note.slide && rect.width() >= 10.0 {
                                let tri = vec![
                                    Pos2::new(rect.right() - 2.0, rect.top() + 2.0),
                                    Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                                    Pos2::new((rect.right() - 10.0).max(rect.left() + 2.0), rect.center().y),
                                ];
                                p.add(egui::Shape::convex_polygon(
                                    tri,
                                    Color32::WHITE,
                                    Stroke::new(0.8_f32, BG_DEEP),
                                ));
                            } else if rect.width() > 14.0 {
                                let handle_x = rect.right() - 3.0;
                                p.line_segment(
                                    [
                                        Pos2::new(handle_x, rect.top() + 3.0),
                                        Pos2::new(handle_x, rect.bottom() - 3.0),
                                    ],
                                    Stroke::new(1.0_f32, Color32::from_black_alpha(110)),
                                );
                            }
                            if let Some(pos) = pointer_pos {
                                if rect.contains(pos) && (rect.right() - pos.x) <= 8.0 {
                                    hover_resize = true;
                                }
                            }
                        }

                        if hover_resize || matches!(self.drag_mode, Some(NoteDragMode::Resize { .. }))
                        {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }

                        // Interactions
                        let secondary_click = response.secondary_clicked();
                        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
                        let primary_down = ui.input(|i| i.pointer.primary_down());
                        let primary_released = ui.input(|i| i.pointer.any_released());

                        if let Some(pos) = response.interact_pointer_pos().or(pointer_pos) {
                            // Piano key preview click
                            if primary_pressed && key_rect.contains(pos) {
                                let row = ((pos.y - grid_rect.top()) / self.row_height)
                                    .clamp(0.0, (KEY_COUNT - 1) as f32)
                                    as u8;
                                preview_note = Some(MAX_MIDI - row);
                            }

                            // Right-click deletes note under cursor
                            if secondary_click && grid_rect.contains(pos) {
                                if let Some(idx) = find_note_at(notes, pos, grid_rect, px_per_tick, self.row_height) {
                                    notes.remove(idx);
                                    self.selected_notes.clear();
                                    dirty_pattern = true;
                                }
                            }

                            let ctrl_held = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);

                            // Left press on grid: marquee select (Ctrl), resize edge, drag body, or create new note
                            if primary_pressed && grid_rect.contains(pos) {
                                if ctrl_held {
                                    self.drag_mode = Some(NoteDragMode::Marquee { start: pos });
                                    self.selected_notes.clear();
                                } else if let Some(idx) = find_note_at(notes, pos, grid_rect, px_per_tick, self.row_height) {
                                    if !self.selected_notes.contains(&idx) {
                                        self.selected_notes = vec![idx];
                                    }
                                    let nr = note_rect(&notes[idx], grid_rect, px_per_tick, self.row_height);
                                    if (nr.right() - pos.x) <= 8.0 {
                                        self.drag_mode = Some(NoteDragMode::Resize { note_idx: idx });
                                    } else {
                                        let cursor_tick = ((pos.x - grid_rect.left()) / px_per_tick).max(0.0) as i64;
                                        self.drag_mode = Some(NoteDragMode::Move {
                                            note_idx: idx,
                                            grab_tick_offset: cursor_tick - notes[idx].start_tick as i64,
                                            last_tick: notes[idx].start_tick,
                                            last_pitch: notes[idx].midi_note,
                                        });
                                        preview_note = Some(notes[idx].midi_note);
                                    }
                                } else {
                                    self.selected_notes.clear();
                                    // Place new note snapped to grid
                                    let raw_tick = ((pos.x - grid_rect.left()) / px_per_tick).max(0.0) as u32;
                                    let start_tick = snap_tick(raw_tick, self.snap).min(total_ticks.saturating_sub(6));
                                    let row = ((pos.y - grid_rect.top()) / self.row_height)
                                        .clamp(0.0, (KEY_COUNT - 1) as f32)
                                        as u8;
                                    let midi_note = MAX_MIDI - row;
                                    let dur = if self.snap == SnapMode::None {
                                        self.last_duration_ticks.max(12)
                                    } else {
                                        self.last_duration_ticks.max(self.snap.ticks())
                                    };
                                    for &iv in self.chord_stamp.intervals() {
                                        let m = midi_note.saturating_add(iv);
                                        if m <= MAX_MIDI {
                                            notes.push(Note {
                                                midi_note: m,
                                                start_tick,
                                                duration_ticks: dur,
                                                velocity: 0.82,
                                                slide: self.slide_mode,
                                            });
                                        }
                                    }
                                    preview_note = Some(midi_note);
                                    dirty_pattern = true;
                                }
                            }

                            // Active drag
                            if primary_down {
                                if let Some(mode) = self.drag_mode {
                                    match mode {
                                        NoteDragMode::Marquee { start } => {
                                            let mrect = Rect::from_two_pos(start, pos);
                                            p.rect_filled(
                                                mrect,
                                                CornerRadius::same(2),
                                                Color32::from_rgba_unmultiplied(45, 212, 191, 42),
                                            );
                                            p.rect_stroke(
                                                mrect,
                                                CornerRadius::same(2),
                                                Stroke::new(1.2_f32, ACCENT_TEAL),
                                                StrokeKind::Inside,
                                            );
                                            self.selected_notes.clear();
                                            for (idx, n) in notes.iter().enumerate() {
                                                let nr = note_rect(n, grid_rect, px_per_tick, self.row_height);
                                                if nr.intersects(mrect) {
                                                    self.selected_notes.push(idx);
                                                }
                                            }
                                        }
                                        NoteDragMode::Resize { note_idx } => {
                                            if let Some(n) = notes.get_mut(note_idx) {
                                                let end_raw = ((pos.x - grid_rect.left()) / px_per_tick).max(0.0) as u32;
                                                let snapped_end = snap_tick_round(end_raw, self.snap);
                                                let min_dur = if self.snap == SnapMode::None {
                                                    6
                                                } else {
                                                    self.snap.ticks().max(6)
                                                };
                                                let new_dur = snapped_end
                                                    .saturating_sub(n.start_tick)
                                                    .max(min_dur);
                                                if new_dur != n.duration_ticks {
                                                    n.duration_ticks = new_dur;
                                                    self.last_duration_ticks = new_dur;
                                                    dirty_pattern = true;
                                                }
                                            }
                                        }
                                        NoteDragMode::Move {
                                            note_idx,
                                            grab_tick_offset,
                                            last_tick,
                                            last_pitch,
                                        } => {
                                            let cursor_tick = ((pos.x - grid_rect.left()) / px_per_tick).max(0.0) as i64;
                                            let raw_start = (cursor_tick - grab_tick_offset).max(0) as u32;
                                            let new_start = snap_tick_round(raw_start, self.snap)
                                                .min(total_ticks.saturating_sub(6));
                                            let row = ((pos.y - grid_rect.top()) / self.row_height)
                                                .clamp(0.0, (KEY_COUNT - 1) as f32)
                                                as u8;
                                            let new_pitch = MAX_MIDI - row;
                                            let dt = new_start as i64 - last_tick as i64;
                                            let dp = new_pitch as i32 - last_pitch as i32;
                                            if dt != 0 || dp != 0 {
                                                if dp != 0 {
                                                    preview_note = Some(new_pitch);
                                                }
                                                if self.selected_notes.len() > 1 && self.selected_notes.contains(&note_idx) {
                                                    for &sidx in &self.selected_notes {
                                                        if let Some(sn) = notes.get_mut(sidx) {
                                                            sn.start_tick = (sn.start_tick as i64 + dt).max(0) as u32;
                                                            sn.midi_note = (sn.midi_note as i32 + dp).clamp(MIN_MIDI as i32, MAX_MIDI as i32) as u8;
                                                        }
                                                    }
                                                } else if let Some(n) = notes.get_mut(note_idx) {
                                                    n.start_tick = new_start;
                                                    n.midi_note = new_pitch;
                                                }
                                                self.drag_mode = Some(NoteDragMode::Move {
                                                    note_idx,
                                                    grab_tick_offset,
                                                    last_tick: new_start,
                                                    last_pitch: new_pitch,
                                                });
                                                dirty_pattern = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if primary_released {
                            self.drag_mode = None;
                        }

                        // Subtle teal pattern loop-end boundary when viewport shows extra bars
                        if display_bars > pat_bars {
                            let loop_x = grid_rect.left() + pat_len_ticks as f32 * px_per_tick;
                            p.line_segment(
                                [Pos2::new(loop_x, ruler_rect.top()), Pos2::new(loop_x, grid_rect.bottom())],
                                Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(45, 212, 191, 140)),
                            );
                        }

                        // Moving orange playhead line
                        if is_playing {
                            let pat_len = project.patterns[pat_idx].length_ticks().max(1) as f32;
                            let local_tick = playhead_tick % pat_len;
                            let px = grid_rect.left() + local_tick * px_per_tick;
                            p.line_segment(
                                [Pos2::new(px, outer_rect.top()), Pos2::new(px, grid_rect.bottom())],
                                Stroke::new(2.0_f32, ACCENT_ORANGE),
                            );
                        }
                    });
                self.scroll_x = scroll_out.state.offset.x;
            });

        ui.add_space(4.0);

        // Bottom Velocity Lane aligned with horizontal scroll offset
        Frame::new()
            .fill(BG_DEEP)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(5))
            .show(ui, |ui| {
                let (rect, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), VELOCITY_LANE_HEIGHT),
                    Sense::click_and_drag(),
                );
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(4), BG_DEEP);
                p.text(
                    Pos2::new(rect.left() + 8.0, rect.top() + 10.0),
                    egui::Align2::LEFT_CENTER,
                    lang.pick("HIZ", "VEL"),
                    egui::FontId::proportional(10.5),
                    TEXT_MUTED,
                );

                let lane_left = rect.left() + PIANO_KEY_WIDTH;
                let lane_rect = Rect::from_min_max(
                    Pos2::new(lane_left, rect.top() + 6.0),
                    Pos2::new(rect.right() - 4.0, rect.bottom() - 4.0),
                );
                p.line_segment(
                    [Pos2::new(lane_left, rect.top()), Pos2::new(lane_left, rect.bottom())],
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                );

                let notes = &mut project.patterns[pat_idx].piano_roll[active_ch];
                let clip_p = p.with_clip_rect(lane_rect);

                for note in notes.iter() {
                    let x = lane_left + note.start_tick as f32 * px_per_tick - self.scroll_x;
                    if x < lane_left - 8.0 || x > lane_rect.right() + 8.0 {
                        continue;
                    }
                    let vel = note.velocity.clamp(0.05, 1.0);
                    let top_y = lane_rect.bottom() - vel * lane_rect.height();
                    clip_p.line_segment(
                        [Pos2::new(x, lane_rect.bottom()), Pos2::new(x, top_y)],
                        Stroke::new(3.0_f32, ch_color),
                    );
                    clip_p.circle_filled(Pos2::new(x, top_y), 4.0, ACCENT_ORANGE);
                }

                // Velocity editing via click/drag
                let pointer_pos = resp.interact_pointer_pos();
                let pressed = ui.input(|i| i.pointer.primary_pressed());
                let released = ui.input(|i| i.pointer.any_released());

                if pressed {
                    if let Some(pos) = pointer_pos {
                        if lane_rect.contains(pos) {
                            let mut best: Option<(usize, f32)> = None;
                            for (idx, note) in notes.iter().enumerate() {
                                let x = lane_left + note.start_tick as f32 * px_per_tick - self.scroll_x;
                                let d = (x - pos.x).abs();
                                if d <= 10.0 && best.map(|b| d < b.1).unwrap_or(true) {
                                    best = Some((idx, d));
                                }
                            }
                            self.dragging_velocity_idx = best.map(|b| b.0);
                        }
                    }
                }
                if let (Some(idx), Some(pos)) = (self.dragging_velocity_idx, pointer_pos) {
                    if let Some(n) = notes.get_mut(idx) {
                        let norm = ((lane_rect.bottom() - pos.y) / lane_rect.height()).clamp(0.05, 1.0);
                        if (norm - n.velocity).abs() > 0.005 {
                            n.velocity = norm;
                            dirty_pattern = true;
                        }
                    }
                }
                if released {
                    self.dragging_velocity_idx = None;
                }
            });

        if let Some(midi) = preview_note {
            audio.send(AudioCommand::TriggerNote {
                channel_idx: active_ch,
                midi_note: midi,
                velocity: 0.85,
                duration_ticks: Some(48),
            });
        }
        if dirty_pattern {
            audio.sync_pattern(pat_idx, project);
        }
    }
}

impl Default for PianoRollState {
    fn default() -> Self {
        Self::new()
    }
}

fn note_rect(note: &Note, grid_rect: Rect, px_per_tick: f32, row_height: f32) -> Rect {
    let row = (MAX_MIDI.saturating_sub(note.midi_note)) as f32;
    let x0 = grid_rect.left() + note.start_tick as f32 * px_per_tick;
    let x1 = x0 + (note.duration_ticks.max(6) as f32 * px_per_tick).max(6.0);
    let y0 = grid_rect.top() + row * row_height + 1.0;
    let y1 = y0 + row_height - 2.0;
    Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
}

fn find_note_at(
    notes: &[Note],
    pos: Pos2,
    grid_rect: Rect,
    px_per_tick: f32,
    row_height: f32,
) -> Option<usize> {
    for (i, note) in notes.iter().enumerate().rev() {
        if note.midi_note < MIN_MIDI || note.midi_note > MAX_MIDI {
            continue;
        }
        if note_rect(note, grid_rect, px_per_tick, row_height).contains(pos) {
            return Some(i);
        }
    }
    None
}

fn is_black_key(midi: u8) -> bool {
    matches!(midi % 12, 1 | 3 | 6 | 8 | 10)
}

fn midi_note_name(midi: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = (midi as i32 / 12) - 1;
    format!("{}{octave}", NAMES[(midi % 12) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::command::{AudioChannelConfig, AudioInstrumentConfig, AudioPatternData};
    use crate::audio::engine::AudioEngineState;
    use crate::model::ProjectState;

    #[test]
    fn snap_quantization_matches_grid_divisions() {
        assert_eq!(snap_tick(50, SnapMode::Quarter), 0);
        assert_eq!(snap_tick(100, SnapMode::Quarter), 96);
        assert_eq!(snap_tick(60, SnapMode::Eighth), 48);
        assert_eq!(snap_tick(30, SnapMode::Sixteenth), 24);
        assert_eq!(snap_tick(37, SnapMode::None), 37);
    }

    #[test]
    fn pattern_add_clone_and_rename() {
        let mut p = ProjectState::default_starter();
        let orig_notes = p.patterns[0].piano_roll[3].len();
        let cloned_idx = p.clone_active_pattern();
        assert_eq!(cloned_idx, 1);
        assert_eq!(p.patterns[1].piano_roll[3].len(), orig_notes);
        p.patterns[1].name = "Chorus".to_string();
        assert_eq!(p.active_pattern().name, "Chorus");

        let new_idx = p.add_pattern(Some("Bridge".to_string()));
        assert_eq!(new_idx, 2);
        assert!(p.patterns[2].piano_roll[3].is_empty());
        assert!(p.remove_active_pattern());
        assert_eq!(p.patterns.len(), 2);
    }

    #[test]
    fn piano_roll_notes_trigger_and_release_in_engine() {
        let mut engine = AudioEngineState::new_offline(48000.0);
        engine.apply_command(AudioCommand::SetBpm(120.0));
        engine.apply_command(AudioCommand::SetChannelCount(1));
        engine.apply_command(AudioCommand::SetChannelConfig {
            channel_idx: 0,
            config: AudioChannelConfig {
                active: true,
                instrument: AudioInstrumentConfig::default_synth(),
                volume: 1.0,
                pan: 0.0,
                mute: false,
                solo: false,
                mixer_track: 1,
                cut_group: 0,
                cut_by: 0,
            },
        });
        let mut pat = crate::model::Pattern::new("PR Test", 1, 16);
        pat.piano_roll[0].push(Note {
            midi_note: 64,
            start_tick: 0,
            duration_ticks: 24,
            velocity: 0.9,
            slide: false,
        });
        engine.apply_command(AudioCommand::UpdatePatternSnapshot {
            pattern_idx: 0,
            data: Box::new(AudioPatternData::from_pattern(&pat)),
        });
        engine.apply_command(AudioCommand::Play);

        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        let mut early_peak = 0.0_f32;
        for _ in 0..8 {
            engine.process_block(&mut l, &mut r);
            early_peak = l.iter().fold(early_peak, |a, &b| a.max(b.abs()));
        }
        assert!(early_peak > 0.02, "Piano roll note should sound, peak={early_peak}");
    }

    #[test]
    fn scale_guide_humanize_and_strum_behave_cleanly() {
        assert!(ScaleGuide::Minor.contains_midi(0, 60)); // C
        assert!(ScaleGuide::Minor.contains_midi(0, 63)); // Eb
        assert!(!ScaleGuide::Minor.contains_midi(0, 64)); // E natural

        let mut notes = vec![
            Note { midi_note: 60, start_tick: 0, duration_ticks: 96, velocity: 0.8, slide: false },
            Note { midi_note: 63, start_tick: 0, duration_ticks: 96, velocity: 0.8, slide: false },
            Note { midi_note: 67, start_tick: 0, duration_ticks: 96, velocity: 0.8, slide: false },
        ];
        strum_chords(&mut notes, 8);
        assert_eq!(notes[0].start_tick, 0);
        assert_eq!(notes[1].start_tick, 8);
        assert_eq!(notes[2].start_tick, 16);

        humanize_notes(&mut notes);
        for n in &notes {
            assert!((0.15..=1.0).contains(&n.velocity));
        }
    }
}

fn legato_notes(notes: &mut [Note]) {
    if notes.len() < 2 {
        return;
    }
    notes.sort_by_key(|n| (n.start_tick, n.midi_note));
    for i in 0..notes.len() - 1 {
        let next_start = notes[i + 1].start_tick;
        if next_start > notes[i].start_tick {
            notes[i].duration_ticks = (next_start - notes[i].start_tick).max(12);
        }
    }
}

fn chop_notes(notes: &mut Vec<Note>, step_ticks: u32) {
    let step = step_ticks.max(12);
    let mut out = Vec::with_capacity(notes.len() * 2);
    for n in notes.drain(..) {
        let end = n.end_tick();
        let mut t = n.start_tick;
        while t < end {
            let dur = (end - t).min(step).max(12);
            out.push(Note {
                midi_note: n.midi_note,
                start_tick: t,
                duration_ticks: dur,
                velocity: n.velocity,
                slide: n.slide,
            });
            t = t.saturating_add(step);
        }
    }
    *notes = out;
}

fn flip_notes(notes: &mut [Note]) {
    let Some((min_m, max_m)) = notes
        .iter()
        .map(|n| n.midi_note)
        .fold(None, |acc: Option<(u8, u8)>, m| match acc {
            None => Some((m, m)),
            Some((lo, hi)) => Some((lo.min(m), hi.max(m))),
        })
    else {
        return;
    };
    let sum = min_m as u16 + max_m as u16;
    for n in notes.iter_mut() {
        let flipped = (sum.saturating_sub(n.midi_note as u16)).clamp(MIN_MIDI as u16, MAX_MIDI as u16);
        n.midi_note = flipped as u8;
    }
}

fn quantize_notes(notes: &mut [Note], snap: SnapMode) {
    for n in notes.iter_mut() {
        n.start_tick = snap_tick_round(n.start_tick, snap);
    }
}

fn arpeggiate_notes(notes: &mut Vec<Note>, step_ticks: u32, mode: u8) {
    if notes.len() < 2 {
        return;
    }
    let step = step_ticks.max(6);
    notes.sort_by_key(|n| (n.start_tick, n.midi_note));
    let mut groups: Vec<(u32, u32, Vec<(u8, f32)>)> = Vec::new();
    for n in notes.iter() {
        if let Some(last) = groups.last_mut() {
            if n.start_tick.abs_diff(last.0) <= 6 {
                last.1 = last.1.max(n.duration_ticks);
                last.2.push((n.midi_note, n.velocity));
                continue;
            }
        }
        groups.push((n.start_tick, n.duration_ticks, vec![(n.midi_note, n.velocity)]));
    }
    let mut out = Vec::new();
    for (start, dur, mut chord) in groups {
        if chord.len() < 2 || dur <= step {
            for (midi, vel) in chord {
                out.push(Note {
                    midi_note: midi,
                    start_tick: start,
                    duration_ticks: dur,
                    velocity: vel,
                    slide: false,
                });
            }
            continue;
        }
        chord.sort_by_key(|&(m, _)| m);
        let mut seq: Vec<(u8, f32)> = match mode {
            1 => chord.iter().copied().rev().collect(),
            2 => {
                let mut v = chord.clone();
                if chord.len() > 2 {
                    for &item in chord.iter().rev().skip(1).take(chord.len() - 2) {
                        v.push(item);
                    }
                }
                v
            }
            _ => chord,
        };
        if seq.is_empty() {
            seq.push((60, 0.8));
        }
        let mut t = 0u32;
        let mut i = 0usize;
        while t < dur {
            let (midi, vel) = seq[i % seq.len()];
            let nd = step.min(dur - t).max(1);
            out.push(Note {
                midi_note: midi,
                start_tick: start + t,
                duration_ticks: nd,
                velocity: vel,
                slide: false,
            });
            t += step;
            i += 1;
        }
    }
    *notes = out;
}

fn ramp_note_velocities(notes: &mut [Note], from: f32, to: f32) {
    if notes.is_empty() {
        return;
    }
    notes.sort_by_key(|n| (n.start_tick, n.midi_note));
    let denom = (notes.len().saturating_sub(1)).max(1) as f32;
    for (i, n) in notes.iter_mut().enumerate() {
        let u = i as f32 / denom;
        n.velocity = (from + (to - from) * u).clamp(0.05, 1.0);
    }
}

fn humanize_notes(notes: &mut [Note]) {
    for (i, n) in notes.iter_mut().enumerate() {
        // Deterministic subtle hash so repeated clicks feel organic without external RNG deps.
        let h = ((i as u32).wrapping_mul(2654435761) ^ (n.midi_note as u32).wrapping_mul(97))
            .wrapping_add(n.start_tick);
        let dv = (((h & 0xFF) as f32 / 255.0) - 0.5) * 0.16;
        let dt = (((h >> 8) & 0x7) as i32) - 3;
        n.velocity = (n.velocity + dv).clamp(0.15, 1.0);
        n.start_tick = (n.start_tick as i32 + dt).max(0) as u32;
    }
}

fn strum_chords(notes: &mut [Note], step_ticks: u32) {
    if notes.len() < 2 || step_ticks == 0 {
        return;
    }
    notes.sort_by_key(|n| (n.start_tick, n.midi_note));
    let mut i = 0;
    while i < notes.len() {
        let base_tick = notes[i].start_tick;
        let mut j = i + 1;
        while j < notes.len() && notes[j].start_tick.saturating_sub(base_tick) <= 2 {
            j += 1;
        }
        if j - i >= 2 {
            for (k, n) in notes[i..j].iter_mut().enumerate() {
                let offset = (k as u32) * step_ticks;
                n.start_tick = base_tick.saturating_add(offset);
                if n.duration_ticks > offset + 12 {
                    n.duration_ticks = n.duration_ticks.saturating_sub(offset);
                }
            }
        }
        i = j;
    }
}
