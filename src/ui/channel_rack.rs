use crate::audio::command::{AudioCommand, SampleData};
use crate::audio::AudioEngine;
use crate::i18n::Lang;
use crate::model::{
    AutomationTarget, Channel, InstrumentKind, ProjectState, SynthWaveform, MAX_CHANNELS,
    MAX_MIXER_TRACKS,
};
use crate::ui::icons::paint_led_dot;
use crate::ui::theme::{
    draw_adsr_preview, labeled_knob, rotary_knob_ex_resp, ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED,
    ACCENT_TEAL, BG_DEEP, BG_ELEVATED, BG_PANEL, BORDER_SUBTLE, STEP_GROUP_A, STEP_GROUP_B,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Exact width allocated to left-side channel controls (must match LED playhead header offset!).
const LEFT_COLS_W: f32 = 342.0;
const PAD_GAP: f32 = 4.0;
const GROUP_GAP: f32 = 8.0;
const PAD_H: f32 = 30.0;

#[derive(Clone, Copy, Debug)]
struct StepPaintState {
    channel_idx: usize,
    target_on: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ChannelRackAction {
    pub open_piano_roll: Option<usize>,
    pub create_automation: Option<AutomationTarget>,
    pub updated_sample: Option<(usize, Arc<SampleData>)>,
}

#[allow(clippy::too_many_arguments)]
pub fn show_channel_rack(
    ui: &mut egui::Ui,
    project: &mut ProjectState,
    audio: &mut AudioEngine,
    selected_channel: &mut usize,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    is_dragging_sample: bool,
    lang: Lang,
) -> ChannelRackAction {
    let mut open_piano_roll: Option<usize> = None;
    let mut create_automation: Option<AutomationTarget> = None;
    let mut updated_sample: Option<(usize, Arc<SampleData>)> = None;
    let is_playing = audio.telemetry.is_playing.load(Ordering::Relaxed);
    let current_step = audio.telemetry.current_step.load(Ordering::Relaxed);
    let active_pat_idx = project.active_pattern;
    let step_count = project.active_pattern().step_count;

    // Track continuous left-drag step painting via egui temporary memory
    let paint_id = ui.id().with("step_paint_state");
    let mut paint_state: Option<StepPaintState> =
        ui.ctx().memory(|m| m.data.get_temp(paint_id)).flatten();
    if ui.input(|i| i.pointer.any_released()) {
        paint_state = None;
    }

    // Header Card
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang.pick("KANAL RAFI", "CHANNEL RACK"))
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                if is_dragging_sample {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(lang.pick(
                            "Örneği buraya bırak: Sampler kanalı olarak ekle",
                            "Drop sample here to add Sampler channel",
                        ))
                        .size(12.0)
                        .strong()
                        .color(ACCENT_TEAL),
                    );
                }
                ui.separator();

                ui.label(
                    RichText::new(lang.pick("Adım:", "Steps:"))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
                for count in [16usize, 32usize] {
                    let selected = step_count == count;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{count}"))
                                    .size(11.5)
                                    .strong()
                                    .color(if selected { BG_DEEP } else { TEXT_PRIMARY }),
                            )
                            .fill(if selected { ACCENT_ORANGE } else { BG_ELEVATED }),
                        )
                        .clicked()
                        && !selected
                    {
                        project.active_pattern_mut().set_step_count(count);
                        audio.sync_pattern(active_pat_idx, project);
                    }
                }

                ui.separator();

                if project.channels.len() < MAX_CHANNELS {
                    ui.menu_button(
                        RichText::new(lang.pick("+ Kanal Ekle", "+ Add Channel"))
                            .size(12.0)
                            .strong()
                            .color(ACCENT_TEAL),
                        |ui| {
                            let next_num = project.channels.len() + 1;
                            let track = next_num.min(MAX_MIXER_TRACKS);
                            if ui
                                .button(lang.pick("Kick (Vuruşlu Sinüs)", "Kick (Pitch-Swept Sine)"))
                                .clicked()
                            {
                                let ch = Channel::new_kick(&format!("Kick {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Snare (Gürültü + Üçgen)", "Snare (Noise + Triangle)"))
                                .clicked()
                            {
                                let ch = Channel::new_snare(&format!("Snare {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Hi-Hat (Yüksek Geçişli)", "Hi-Hat (HP Noise + Metal)"))
                                .clicked()
                            {
                                let ch = Channel::new_hihat(&format!("Hi-Hat {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("PolySynth (Çok Sesli Synth)", "PolySynth (Saw/Sq/Sin/Tri)"))
                                .clicked()
                            {
                                let ch =
                                    Channel::new_poly_synth(&format!("Synth {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("808 Bass (Sub + Drive)", "808 Bass (Sub + Drive)"))
                                .clicked()
                            {
                                let ch = Channel::new_bass808(&format!("808 {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("FM Synth (2-Op Faz Mod.)", "FM Synth (2-Op Phase Mod)"))
                                .clicked()
                            {
                                let ch = Channel::new_fm_synth(&format!("FM {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Clap (808/909 El Çırpma)", "Clap (808/909 Multi-Burst)"))
                                .clicked()
                            {
                                let ch = Channel::new_clap(&format!("Clap {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Pluck / Arp (Karplus-Strong)", "Pluck / Harp (Karplus-Strong)"))
                                .clicked()
                            {
                                let ch = Channel::new_pluck(&format!("Pluck {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Organ / E-Piano (Drawbar)", "Organ / E-Piano (Drawbar)"))
                                .clicked()
                            {
                                let ch = Channel::new_organ(&format!("Organ {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui
                                .button(lang.pick("Cowbell (TR-808 Phonk Bell)", "Cowbell (TR-808 Phonk Bell)"))
                                .clicked()
                            {
                                let ch = Channel::new_cowbell(&format!("Cowbell {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Shaker / Maraca", "Shaker / Maraca"))
                                .clicked()
                            {
                                let ch = Channel::new_shaker(&format!("Shaker {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Tom (Analog Davul)", "Tom (Analog Drum)"))
                                .clicked()
                            {
                                let ch = Channel::new_tom(&format!("Tom {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            if ui
                                .button(lang.pick("Brass / Pad (3-Saw Analog)", "Brass / Pad (3-Saw Analog)"))
                                .clicked()
                            {
                                let ch = Channel::new_brass(&format!("Brass {next_num}"), track);
                                let idx = project.add_channel(ch);
                                *selected_channel = idx;
                                audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                audio.sync_channel(idx, project);
                                audio.sync_pattern(active_pat_idx, project);
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.menu_button(
                                lang.pick("Diğer Enstrümanlar (+19)", "More Instruments (+19)"),
                                |ui| {
                                    for kind in crate::model::channel::ExtraInstrumentKind::ALL {
                                        if ui.button(format!("[{}] {}", kind.short_tag(), kind.display_name())).clicked() {
                                            let ch = Channel::new_extra(kind, track);
                                            let idx = project.add_channel(ch);
                                            *selected_channel = idx;
                                            audio.send(AudioCommand::SetChannelCount(project.channels.len()));
                                            audio.sync_channel(idx, project);
                                            audio.sync_pattern(active_pat_idx, project);
                                            ui.close_menu();
                                        }
                                    }
                                },
                            );
                        },
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(lang.pick(
                            "Sol tık/sürükle: Adım aç-kapa  •  Sağ tık kanal: Sil",
                            "Click/drag: Paint steps  •  Right-click channel: Delete",
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                });
            });
        });

    ui.add_space(6.0);

    // Dynamic pad width so 16 steps fill widescreen cleanly edge-to-edge!
    let group_count = (step_count / 4).saturating_sub(1);
    let total_gaps = (step_count as f32 - 1.0) * PAD_GAP + (group_count as f32) * GROUP_GAP;
    let avail_for_grid = (ui.available_width() - LEFT_COLS_W - 44.0).max(step_count as f32 * 20.0);
    let raw_pad_w = (avail_for_grid - total_gaps) / step_count as f32;
    let pad_w = if step_count <= 16 {
        raw_pad_w.clamp(24.0, 72.0)
    } else {
        raw_pad_w.clamp(18.0, 36.0)
    };
    let total_grid_w = step_count as f32 * pad_w + total_gaps;

    let mut dirty_pattern = false;
    let mut dirty_channels: Vec<usize> = Vec::new();
    let mut trigger_audition: Option<usize> = None;
    let mut remove_channel_idx: Option<usize> = None;

    let list_max_h = (ui.available_height() - 150.0).clamp(130.0, 480.0);
    let primary_down = ui.input(|i| i.pointer.primary_down());

    Frame::new()
        .fill(BG_DEEP)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_salt("channel_rack_scroll")
                .auto_shrink([false, true])
                .max_height(list_max_h)
                .show(ui, |ui| {
                    // Mathematically exact LED Playhead Strip (same Frame margin/stroke/spacer as rows!)
                    Frame::new()
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, Color32::TRANSPARENT))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.allocate_exact_size(Vec2::new(LEFT_COLS_W, 14.0), Sense::hover());
                                let (led_grid_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(total_grid_w, 16.0),
                                    Sense::hover(),
                                );
                                let p = ui.painter();
                                for s in 0..step_count {
                                    let gx = led_grid_rect.left() + step_x_offset(s, pad_w);
                                    let is_now = is_playing && (current_step % step_count) == s;
                                    let is_beat = s % 4 == 0;
                                    let led_r = Rect::from_min_size(
                                        Pos2::new(gx, led_grid_rect.top() + 7.0),
                                        Vec2::new(pad_w, 6.0),
                                    );
                                    if is_now {
                                        p.rect_filled(
                                            led_r.expand2(Vec2::new(1.0, 1.5)),
                                            CornerRadius::same(3),
                                            Color32::from_rgba_unmultiplied(255, 140, 42, 70),
                                        );
                                        p.rect_filled(led_r, CornerRadius::same(3), ACCENT_ORANGE);
                                    } else {
                                        let col = if is_beat {
                                            Color32::from_rgb(84, 96, 118)
                                        } else {
                                            Color32::from_rgb(38, 44, 56)
                                        };
                                        p.rect_filled(led_r, CornerRadius::same(2), col);
                                    }
                                    if is_beat {
                                        p.text(
                                            Pos2::new(gx + 2.0, led_grid_rect.top() + 2.0),
                                            egui::Align2::LEFT_CENTER,
                                            format!("{}", s / 4 + 1),
                                            egui::FontId::proportional(9.5),
                                            TEXT_MUTED,
                                        );
                                    }
                                }
                            });
                        });

                    ui.add_space(4.0);

                    let ch_len = project.channels.len();
                    for ch_idx in 0..ch_len {
                        let is_selected = *selected_channel == ch_idx;
                        let row_bg = if is_selected {
                            Color32::from_rgb(39, 45, 57)
                        } else {
                            BG_PANEL
                        };
                        let ch_color = {
                            let c = project.channels[ch_idx].color;
                            Color32::from_rgb(c[0], c[1], c[2])
                        };
                        let has_pr_notes =
                            !project.patterns[active_pat_idx].piano_roll[ch_idx].is_empty();

                        Frame::new()
                            .fill(row_bg)
                            .stroke(Stroke::new(
                                if is_selected { 1.3_f32 } else { 1.0_f32 },
                                if is_selected { ACCENT_ORANGE } else { BORDER_SUBTLE },
                            ))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(6, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    // Fixed-width left column block so step grid ALWAYS aligns vertically
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(LEFT_COLS_W, PAD_H),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let ch = &mut project.channels[ch_idx];

                                            // Mute LED button
                                            if ui
                                                .add_sized(
                                                    Vec2::new(22.0, 26.0),
                                                    egui::Button::new(
                                                        RichText::new("M").size(10.5).strong().color(
                                                            if ch.mute {
                                                                Color32::WHITE
                                                            } else {
                                                                TEXT_MUTED
                                                            },
                                                        ),
                                                    )
                                                    .fill(if ch.mute { ACCENT_RED } else { BG_DEEP }),
                                                )
                                                .on_hover_text(lang.pick("Sustur", "Mute"))
                                                .clicked()
                                            {
                                                ch.mute = !ch.mute;
                                                dirty_channels.push(ch_idx);
                                            }

                                            // Solo LED button
                                            if ui
                                                .add_sized(
                                                    Vec2::new(22.0, 26.0),
                                                    egui::Button::new(
                                                        RichText::new("S").size(10.5).strong().color(
                                                            if ch.solo {
                                                                BG_DEEP
                                                            } else {
                                                                TEXT_MUTED
                                                            },
                                                        ),
                                                    )
                                                    .fill(if ch.solo {
                                                        ACCENT_GREEN
                                                    } else {
                                                        BG_DEEP
                                                    }),
                                                )
                                                .on_hover_text(lang.pick("Solo", "Solo"))
                                                .clicked()
                                            {
                                                ch.solo = !ch.solo;
                                                dirty_channels.push(ch_idx);
                                            }

                                            // Pan bipolar arc knob
                                            let pan_tip = lang.fmt_pan_tooltip(ch.pan);
                                            let (pan_changed, pan_resp) = rotary_knob_ex_resp(
                                                ui,
                                                &mut ch.pan,
                                                -1.0..=1.0,
                                                0.0,
                                                26.0,
                                                true,
                                                ACCENT_TEAL,
                                                &pan_tip,
                                            );
                                            if pan_changed {
                                                dirty_channels.push(ch_idx);
                                            }
                                            pan_resp.context_menu(|ui| {
                                                if ui
                                                    .button(lang.pick(
                                                        "Otomasyon Klibi Oluştur",
                                                        "Create Automation Clip",
                                                    ))
                                                    .clicked()
                                                {
                                                    create_automation = Some(
                                                        AutomationTarget::ChannelPan {
                                                            channel_idx: ch_idx,
                                                        },
                                                    );
                                                    ui.close_menu();
                                                }
                                            });

                                            // Volume arc knob
                                            let vol_tip = lang.fmt_vol_tooltip(ch.volume * 100.0);
                                            let (vol_changed, vol_resp) = rotary_knob_ex_resp(
                                                ui,
                                                &mut ch.volume,
                                                0.0..=1.25,
                                                0.85,
                                                26.0,
                                                false,
                                                ACCENT_ORANGE,
                                                &vol_tip,
                                            );
                                            if vol_changed {
                                                dirty_channels.push(ch_idx);
                                            }
                                            vol_resp.context_menu(|ui| {
                                                if ui
                                                    .button(lang.pick(
                                                        "Otomasyon Klibi Oluştur",
                                                        "Create Automation Clip",
                                                    ))
                                                    .clicked()
                                                {
                                                    create_automation = Some(
                                                        AutomationTarget::ChannelVolume {
                                                            channel_idx: ch_idx,
                                                        },
                                                    );
                                                    ui.close_menu();
                                                }
                                            });

                                            // Mixer route selector
                                            let route_label = if ch.mixer_track == 0 {
                                                "M".to_string()
                                            } else {
                                                format!("{:02}", ch.mixer_track)
                                            };
                                            egui::ComboBox::from_id_salt(("mixer_route", ch_idx))
                                                .width(42.0)
                                                .selected_text(route_label)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_value(
                                                            &mut ch.mixer_track,
                                                            0,
                                                            "M (Master)",
                                                        )
                                                        .changed()
                                                    {
                                                        dirty_channels.push(ch_idx);
                                                    }
                                                    for t in 1..=MAX_MIXER_TRACKS {
                                                        if ui
                                                            .selectable_value(
                                                                &mut ch.mixer_track,
                                                                t,
                                                                format!("Insert {t}"),
                                                            )
                                                            .changed()
                                                        {
                                                            dirty_channels.push(ch_idx);
                                                        }
                                                    }
                                                });

                                            // Sleek FL-style channel selector pill with left color bar
                                            let tag = ch.instrument.short_tag();
                                            let name_w = 138.0;
                                            let (n_rect, n_resp) = ui.allocate_exact_size(
                                                Vec2::new(name_w, 28.0),
                                                Sense::click(),
                                            );
                                            let np = ui.painter();
                                            let n_bg = if n_resp.hovered() {
                                                Color32::from_rgb(50, 58, 74)
                                            } else {
                                                BG_ELEVATED
                                            };
                                            np.rect_filled(n_rect, CornerRadius::same(4), n_bg);
                                            let stripe = Rect::from_min_max(
                                                n_rect.min,
                                                Pos2::new(n_rect.left() + 5.0, n_rect.bottom()),
                                            );
                                            np.rect_filled(stripe, CornerRadius::same(3), ch_color);
                                            np.rect_stroke(
                                                n_rect,
                                                CornerRadius::same(4),
                                                Stroke::new(
                                                    1.0_f32,
                                                    if is_selected { ch_color } else { BORDER_SUBTLE },
                                                ),
                                                StrokeKind::Inside,
                                            );
                                            np.text(
                                                Pos2::new(n_rect.left() + 10.0, n_rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                tag,
                                                egui::FontId::monospace(9.5),
                                                ch_color,
                                            );
                                            np.with_clip_rect(n_rect.shrink2(Vec2::new(4.0, 2.0)))
                                                .text(
                                                    Pos2::new(n_rect.left() + 37.0, n_rect.center().y),
                                                    egui::Align2::LEFT_CENTER,
                                                    &ch.name,
                                                    egui::FontId::proportional(12.0),
                                                    TEXT_PRIMARY,
                                                );
                                            if n_resp.clicked() {
                                                *selected_channel = ch_idx;
                                                trigger_audition = Some(ch_idx);
                                            }
                                            n_resp.context_menu(|ui| {
                                                if ui
                                                    .button(lang.pick("Notayı Dinle", "Audition Note"))
                                                    .clicked()
                                                {
                                                    trigger_audition = Some(ch_idx);
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                for (every, label_tr, label_en) in [
                                                    (2usize, "Her 2 Adımda Doldur", "Fill Each 2 Steps"),
                                                    (4usize, "Her 4 Adımda Doldur", "Fill Each 4 Steps"),
                                                    (8usize, "Her 8 Adımda Doldur", "Fill Each 8 Steps"),
                                                ] {
                                                    if ui.button(lang.pick(label_tr, label_en)).clicked() {
                                                        let pat_idx = project.active_pattern;
                                                        let lane = &mut project.patterns[pat_idx]
                                                            .step_lanes[ch_idx];
                                                        for (s, active) in lane.steps.iter_mut().enumerate() {
                                                            *active = s % every == 0;
                                                        }
                                                        dirty_pattern = true;
                                                        ui.close_menu();
                                                    }
                                                }
                                                if ui
                                                    .button(lang.pick("Adımları Temizle", "Clear Steps"))
                                                    .clicked()
                                                {
                                                    let pat_idx = project.active_pattern;
                                                    for active in &mut project.patterns[pat_idx]
                                                        .step_lanes[ch_idx]
                                                        .steps
                                                    {
                                                        *active = false;
                                                    }
                                                    dirty_pattern = true;
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                let ch_mut = &mut project.channels[ch_idx];
                                                let mut cut_changed = false;
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(lang.pick("Kes:", "Cut:"))
                                                            .size(10.5)
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                    cut_changed |= ui
                                                        .add(egui::DragValue::new(&mut ch_mut.cut_group).range(0..=8))
                                                        .changed();
                                                    ui.label(
                                                        RichText::new(lang.pick("Kesildiği:", "By:"))
                                                            .size(10.5)
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                    cut_changed |= ui
                                                        .add(egui::DragValue::new(&mut ch_mut.cut_by).range(0..=8))
                                                        .changed();
                                                });
                                                if cut_changed {
                                                    dirty_channels.push(ch_idx);
                                                }
                                                ui.separator();
                                                if ch_len > 1
                                                    && ui
                                                        .button(lang.pick("Kanalı Sil", "Delete Channel"))
                                                        .clicked()
                                                {
                                                    remove_channel_idx = Some(ch_idx);
                                                    ui.close_menu();
                                                }
                                            });

                                            // PR button
                                            if ui
                                                .add_sized(
                                                    Vec2::new(28.0, 26.0),
                                                    egui::Button::new(
                                                        RichText::new("PR").size(10.0).strong().color(
                                                            if has_pr_notes {
                                                                BG_DEEP
                                                            } else {
                                                                TEXT_SECONDARY
                                                            },
                                                        ),
                                                    )
                                                    .fill(if has_pr_notes {
                                                        ACCENT_TEAL
                                                    } else {
                                                        BG_DEEP
                                                    }),
                                                )
                                                .on_hover_text(lang.pick(
                                                    "Bu kanal için Piano Roll'u aç",
                                                    "Open Piano Roll for this channel",
                                                ))
                                                .clicked()
                                            {
                                                *selected_channel = ch_idx;
                                                open_piano_roll = Some(ch_idx);
                                            }
                                        },
                                    );

                                    // Step Sequencer Pads OR Piano Roll mini-overview
                                    if has_pr_notes {
                                        let clear_btn_w = 56.0;
                                        let bar_w = (total_grid_w - clear_btn_w - 6.0).max(80.0);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(bar_w, PAD_H),
                                            Sense::click(),
                                        );
                                        let bp = ui.painter();
                                        bp.rect_filled(rect, CornerRadius::same(4), BG_DEEP);
                                        bp.rect_stroke(
                                            rect,
                                            CornerRadius::same(4),
                                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                                            StrokeKind::Inside,
                                        );
                                        let pat_len =
                                            project.patterns[active_pat_idx].length_ticks().max(1);
                                        for n in &project.patterns[active_pat_idx].piano_roll[ch_idx]
                                        {
                                            let x0 = rect.left()
                                                + (n.start_tick as f32 / pat_len as f32)
                                                    * rect.width();
                                            let x1 = rect.left()
                                                + (n.end_tick() as f32 / pat_len as f32)
                                                    * rect.width();
                                            let norm_pitch =
                                                ((n.midi_note as f32 - 36.0) / 48.0).clamp(0.0, 1.0);
                                            let ny = rect.bottom()
                                                - 5.0
                                                - norm_pitch * (rect.height() - 10.0);
                                            let note_rect = Rect::from_min_max(
                                                Pos2::new(x0, ny - 2.5),
                                                Pos2::new(x1.max(x0 + 5.0), ny + 2.5),
                                            );
                                            bp.rect_filled(
                                                note_rect,
                                                CornerRadius::same(2),
                                                ch_color,
                                            );
                                        }
                                        if resp
                                            .on_hover_text(lang.pick(
                                                "Piano Roll'da düzenlemek için tıkla",
                                                "Click to edit in Piano Roll",
                                            ))
                                            .clicked()
                                        {
                                            *selected_channel = ch_idx;
                                            open_piano_roll = Some(ch_idx);
                                        }
                                        if ui
                                            .add_sized(
                                                Vec2::new(clear_btn_w, 26.0),
                                                egui::Button::new(
                                                    RichText::new(lang.pick("Temizle", "Clear"))
                                                        .size(10.5)
                                                        .color(TEXT_SECONDARY),
                                                )
                                                .fill(BG_ELEVATED),
                                            )
                                            .on_hover_text(lang.pick(
                                                "Adım butonlarına dönmek için notaları temizle",
                                                "Clear Piano Roll notes to use step buttons",
                                            ))
                                            .clicked()
                                        {
                                            project.patterns[active_pat_idx].piano_roll[ch_idx]
                                                .clear();
                                            dirty_pattern = true;
                                        }
                                    } else {
                                        let (pads_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(total_grid_w, PAD_H),
                                            Sense::hover(),
                                        );
                                        let lane =
                                            &mut project.patterns[active_pat_idx].step_lanes[ch_idx];
                                        let sp = ui.painter();
                                        let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                                        let primary_pressed =
                                            ui.input(|i| i.pointer.primary_pressed());
                                        let secondary_pressed =
                                            ui.input(|i| i.pointer.secondary_pressed());

                                        for s in 0..step_count {
                                            let sx = pads_rect.left() + step_x_offset(s, pad_w);
                                            let rect = Rect::from_min_size(
                                                Pos2::new(sx, pads_rect.top()),
                                                Vec2::new(pad_w, PAD_H),
                                            );
                                            let on = lane.is_active(s);
                                            let hovered = pointer_pos
                                                .map(|pos| rect.contains(pos))
                                                .unwrap_or(false);
                                            let is_playhead =
                                                is_playing && (current_step % step_count) == s;
                                            let group_even = (s / 4) % 2 == 0;

                                            let base = if on {
                                                ch_color
                                            } else if group_even {
                                                STEP_GROUP_A
                                            } else {
                                                STEP_GROUP_B
                                            };
                                            sp.rect_filled(rect, CornerRadius::same(4), base);
                                            // Tactile top bevel highlight on lit pads
                                            if on {
                                                let bevel = Rect::from_min_max(
                                                    Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                                                    Pos2::new(rect.right() - 2.0, rect.top() + 6.0),
                                                );
                                                sp.rect_filled(
                                                    bevel,
                                                    CornerRadius::same(2),
                                                    Color32::from_white_alpha(65),
                                                );
                                            } else if hovered {
                                                sp.rect_filled(
                                                    rect,
                                                    CornerRadius::same(4),
                                                    Color32::from_white_alpha(18),
                                                );
                                            }

                                            let border_col = if is_playhead {
                                                ACCENT_ORANGE
                                            } else if hovered {
                                                Color32::from_white_alpha(110)
                                            } else if on {
                                                Color32::from_black_alpha(110)
                                            } else {
                                                BORDER_SUBTLE
                                            };
                                            sp.rect_stroke(
                                                rect,
                                                CornerRadius::same(4),
                                                Stroke::new(
                                                    if is_playhead { 1.6_f32 } else { 1.0_f32 },
                                                    border_col,
                                                ),
                                                StrokeKind::Inside,
                                            );

                                            if hovered {
                                                if primary_pressed {
                                                    let target = !on;
                                                    lane.set_step(s, target);
                                                    paint_state = Some(StepPaintState {
                                                        channel_idx: ch_idx,
                                                        target_on: target,
                                                    });
                                                    dirty_pattern = true;
                                                } else if secondary_pressed && on {
                                                    lane.set_step(s, false);
                                                    dirty_pattern = true;
                                                } else if primary_down {
                                                    if let Some(ps) = paint_state {
                                                        if ps.channel_idx == ch_idx
                                                            && on != ps.target_on
                                                        {
                                                            lane.set_step(s, ps.target_on);
                                                            dirty_pattern = true;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
        });

    ui.ctx()
        .memory_mut(|m| m.data.insert_temp(paint_id, paint_state));

    if let Some(rm_idx) = remove_channel_idx {
        project.remove_channel(rm_idx);
        if *selected_channel >= project.channels.len() {
            *selected_channel = project.channels.len().saturating_sub(1);
        }
        audio.sync_full_project(project);
    } else {
        for idx in dirty_channels {
            audio.sync_channel(idx, project);
        }
        if dirty_pattern {
            audio.sync_pattern(active_pat_idx, project);
        }
    }

    if let Some(ch_idx) = trigger_audition {
        audio.send(AudioCommand::TriggerNote {
            channel_idx: ch_idx,
            midi_note: 60,
            velocity: 0.88,
            duration_ticks: Some(48),
        });
    }

    ui.add_space(10.0);

    // Inline Hardware Inspector right beneath the channel list (no empty void!)
    if *selected_channel < project.channels.len() {
        updated_sample = show_channel_inspector(ui, project, audio, *selected_channel, loaded_samples, lang);
    }

    ChannelRackAction {
        open_piano_roll,
        create_automation,
        updated_sample,
    }
}

fn step_x_offset(step_idx: usize, pad_w: f32) -> f32 {
    let groups_before = step_idx / 4;
    step_idx as f32 * (pad_w + PAD_GAP) + groups_before as f32 * GROUP_GAP
}

fn show_channel_inspector(
    ui: &mut egui::Ui,
    project: &mut ProjectState,
    audio: &mut AudioEngine,
    ch_idx: usize,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    lang: Lang,
) -> Option<(usize, Arc<SampleData>)> {
    let mut changed = false;
    let mut audition = false;
    let mut quick_fill: Option<u8> = None; // 0=4/4, 1=each2, 2=offbeat, 3=clear
    let mut slicex_count: Option<usize> = None;
    let mut detected_bpm_sync: Option<f32> = None;
    let mut updated_sample: Option<(usize, Arc<SampleData>)> = None;
    let inspector_min_w = (ui.available_width() - 28.0).max(320.0);

    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(inspector_min_w);
            let ch = &mut project.channels[ch_idx];
            let ch_color = Color32::from_rgb(ch.color[0], ch.color[1], ch.color[2]);

            ui.horizontal(|ui| {
                let (led_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                paint_led_dot(ui.painter(), led_rect.center(), 4.5, true, ch_color);
                ui.label(
                    RichText::new(lang.fmt_inspector_title(&ch.name))
                        .strong()
                        .size(12.5)
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(10.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(lang.pick("Test Notası", "Test Note"))
                                .size(11.5)
                                .strong()
                                .color(BG_DEEP),
                        )
                        .fill(ACCENT_TEAL),
                    )
                    .clicked()
                {
                    audition = true;
                }

                // FL-style quick step-fill actions on the right
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Temizle", "Clear"))
                                    .size(11.0)
                                    .color(ACCENT_RED),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick(
                            "Bu kanalın adım ve notalarını temizle",
                            "Clear steps and notes for this channel",
                        ))
                        .clicked()
                    {
                        quick_fill = Some(3);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Offbeat").size(11.0))
                                .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Her 3. adımda (2, 6, 10, 14…)", "Fill off-beats (2, 6, 10, 14…)"))
                        .clicked()
                    {
                        quick_fill = Some(2);
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("2'şer", "Each 2")).size(11.0),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Her 2 adımda bir doldur", "Fill every 2 steps"))
                        .clicked()
                    {
                        quick_fill = Some(1);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("4/4").size(11.0))
                                .fill(BG_ELEVATED),
                        )
                        .on_hover_text(lang.pick("Her vuruşta doldur (0, 4, 8, 12…)", "Fill every 4 steps (0, 4, 8, 12…)"))
                        .clicked()
                    {
                        quick_fill = Some(0);
                    }
                    ui.label(
                        RichText::new(lang.pick("Hızlı Doldur:", "Quick Fill:"))
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                });
            });

            ui.add_space(8.0);

            match &mut ch.instrument {
                InstrumentKind::Kick(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Taban Hz", "Base Hz"),
                            &mut p.base_freq,
                            30.0..=110.0,
                            48.0,
                            false,
                            ch_color,
                            |v| format!("{v:.0}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Vuruş Hz", "Punch Hz"),
                            &mut p.punch_freq,
                            90.0..=380.0,
                            175.0,
                            false,
                            ch_color,
                            |v| format!("{v:.0}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Pitch Sön.", "Pitch Dec"),
                            &mut p.pitch_decay,
                            0.01..=0.2,
                            0.045,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.3}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Ses Sön.", "Amp Dec"),
                            &mut p.amp_decay,
                            0.08..=1.2,
                            0.36,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.2}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Doygunluk", "Drive"),
                            &mut p.drive,
                            0.8..=3.5,
                            1.35,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.2}x"),
                        );
                    });
                }
                InstrumentKind::Snare(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Gövde Hz", "Tone Hz"),
                            &mut p.tone_freq,
                            100.0..=320.0,
                            185.0,
                            false,
                            ch_color,
                            |v| format!("{v:.0}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Çıtırtı", "Snappy"),
                            &mut p.snappy,
                            0.0..=1.0,
                            0.72,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Sönüm", "Decay"),
                            &mut p.decay,
                            0.05..=0.8,
                            0.18,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.2}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Gürültü HP", "Noise HP"),
                            &mut p.noise_hp,
                            400.0..=6000.0,
                            1400.0,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.0} Hz"),
                        );
                    });
                }
                InstrumentKind::HiHat(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Kesim Hz", "Cutoff Hz"),
                            &mut p.cutoff,
                            2000.0..=13000.0,
                            7200.0,
                            false,
                            ch_color,
                            |v| format!("{v:.0}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Sönüm", "Decay"),
                            &mut p.decay,
                            0.02..=0.45,
                            0.065,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.3}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Metalik", "Metallic"),
                            &mut p.metallic,
                            0.0..=1.0,
                            0.35,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                    });
                }
                InstrumentKind::PolySynth(p) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(lang.pick("Dalga", "Wave"))
                                    .size(10.5)
                                    .color(TEXT_SECONDARY),
                            );
                            egui::ComboBox::from_id_salt("synth_waveform")
                                .width(92.0)
                                .selected_text(lang.waveform_label(p.waveform))
                                .show_ui(ui, |ui| {
                                    for wf in SynthWaveform::ALL {
                                        if ui
                                            .selectable_value(
                                                &mut p.waveform,
                                                wf,
                                                lang.waveform_label(wf),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    }
                                });
                            ui.add_space(4.0);
                            egui::ComboBox::from_id_salt("synth_preset")
                                .width(104.0)
                                .selected_text(lang.pick("Preset Seç…", "Presets…"))
                                .show_ui(ui, |ui| {
                                    for preset in crate::model::channel::SynthPreset::ALL {
                                        if ui.button(preset.name()).clicked() {
                                            *p = preset.params();
                                            changed = true;
                                            ui.close_menu();
                                        }
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        draw_adsr_preview(
                            ui,
                            p.attack,
                            p.decay,
                            p.sustain,
                            p.release,
                            Vec2::new(112.0, 60.0),
                        );
                        ui.add_space(6.0);
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Atak", "Attack"),
                            &mut p.attack,
                            0.002..=0.8,
                            0.008,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.3}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Azalma", "Decay"),
                            &mut p.decay,
                            0.01..=1.5,
                            0.18,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.2}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Sürdür", "Sustain"),
                            &mut p.sustain,
                            0.0..=1.0,
                            0.45,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Bırak", "Release"),
                            &mut p.release,
                            0.02..=2.0,
                            0.22,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.2}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Kesim Hz", "Cutoff"),
                            &mut p.filter_cutoff,
                            120.0..=12000.0,
                            2200.0,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.0}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Rezonans", "Res"),
                            &mut p.filter_res,
                            0.0..=0.88,
                            0.28,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.2}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Zarf", "Env Amt"),
                            &mut p.filter_env_amt,
                            0.0..=1.0,
                            0.45,
                            false,
                            ch_color,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Unison")
                                    .size(10.0)
                                    .color(TEXT_SECONDARY),
                            );
                            let is_super = p.unison_voices >= 3;
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(if is_super { "3x SUP" } else { "1x MONO" })
                                            .size(9.5)
                                            .strong()
                                            .color(if is_super { BG_DEEP } else { TEXT_PRIMARY }),
                                    )
                                    .fill(if is_super { ACCENT_ORANGE } else { BG_ELEVATED }),
                                )
                                .clicked()
                            {
                                p.unison_voices = if is_super { 1 } else { 3 };
                                changed = true;
                            }
                        });
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Detune", "Detune"),
                            &mut p.detune_cents,
                            0.0..=45.0,
                            12.0,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.0}ct"),
                        );
                        changed |= labeled_knob(
                            ui,
                            "Sub",
                            &mut p.sub_level,
                            0.0..=1.0,
                            0.0,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            "LFO Hz",
                            &mut p.lfo_rate_hz,
                            0.2..=14.0,
                            4.5,
                            false,
                            ch_color,
                            |v| format!("{v:.1}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("LFO→Flt", "LFO→Flt"),
                            &mut p.lfo_filter_amt,
                            0.0..=1.0,
                            0.0,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("LFO→Ptch", "LFO→Ptch"),
                            &mut p.lfo_pitch_amt,
                            0.0..=1.0,
                            0.0,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                    });
                }
                InstrumentKind::Clap(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, lang.pick("Ton Hz", "Tone Hz"), &mut p.tone_hz, 400.0..=3200.0, 1150.0, false, ch_color, |v| format!("{v:.0}"));
                        changed |= labeled_knob(ui, lang.pick("Yayılım", "Spread"), &mut p.spread_ms, 3.0..=28.0, 11.0, false, ACCENT_ORANGE, |v| format!("{v:.1}ms"));
                        changed |= labeled_knob(ui, lang.pick("Sönüm", "Decay"), &mut p.decay, 0.06..=1.0, 0.22, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                        changed |= labeled_knob(ui, lang.pick("Keskinlik", "Snappy"), &mut p.snappy, 0.1..=1.0, 0.85, false, ACCENT_ORANGE, |v| format!("{:.0}%", v * 100.0));
                    });
                }
                InstrumentKind::Pluck(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, lang.pick("Sönümleme", "Damping"), &mut p.damping, 0.05..=0.95, 0.45, false, ch_color, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, lang.pick("Parlaklık", "Bright"), &mut p.brightness, 0.1..=1.0, 0.75, false, ACCENT_ORANGE, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, lang.pick("Uzama", "Decay"), &mut p.decay, 0.92..=0.998, 0.992, false, ACCENT_TEAL, |v| format!("{v:.3}"));
                    });
                }
                InstrumentKind::Organ(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, "8' Fund.", &mut p.drawbar_8, 0.0..=1.0, 0.85, false, ch_color, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, "4' Oct.", &mut p.drawbar_4, 0.0..=1.0, 0.55, false, ACCENT_ORANGE, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, "2' High", &mut p.drawbar_2, 0.0..=1.0, 0.28, false, ACCENT_ORANGE, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, lang.pick("Trem Hız", "Trem Hz"), &mut p.tremolo_rate, 0.5..=12.0, 4.5, false, ACCENT_TEAL, |v| format!("{v:.1}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Trem Der.", "Trem Dpt"), &mut p.tremolo_depth, 0.0..=0.8, 0.22, false, ACCENT_TEAL, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, lang.pick("Bırakma", "Release"), &mut p.release, 0.02..=2.5, 0.18, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                    });
                }
                InstrumentKind::Cowbell(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, "Freq A", &mut p.freq_a, 280.0..=900.0, 540.0, false, ch_color, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, "Freq B", &mut p.freq_b, 420.0..=1400.0, 800.0, false, ch_color, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Ton Hz", "Tone Hz"), &mut p.tone_hz, 500.0..=3200.0, 1100.0, false, ACCENT_ORANGE, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Sönüm", "Decay"), &mut p.decay, 0.05..=1.2, 0.28, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                    });
                }
                InstrumentKind::Shaker(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, lang.pick("Kesim Hz", "Cutoff"), &mut p.cutoff, 1800.0..=12000.0, 4500.0, false, ch_color, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Atak", "Attack"), &mut p.attack, 0.002..=0.09, 0.018, false, ACCENT_ORANGE, |v| format!("{:.0}ms", v * 1000.0));
                        changed |= labeled_knob(ui, lang.pick("Sönüm", "Decay"), &mut p.decay, 0.02..=0.45, 0.085, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                    });
                }
                InstrumentKind::Tom(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, lang.pick("Taban Hz", "Base Hz"), &mut p.base_freq, 55.0..=260.0, 110.0, false, ch_color, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, "Sweep", &mut p.sweep_hz, 15.0..=260.0, 90.0, false, ACCENT_ORANGE, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Sönüm", "Decay"), &mut p.decay, 0.06..=1.2, 0.26, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                        changed |= labeled_knob(ui, "Drive", &mut p.drive, 0.8..=3.2, 1.15, false, ACCENT_ORANGE, |v| format!("{v:.2}x"));
                    });
                }
                InstrumentKind::Brass(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, "Detune", &mut p.detune_cents, 1.0..=35.0, 14.0, false, ch_color, |v| format!("{v:.0}c"));
                        changed |= labeled_knob(ui, lang.pick("Kesim Hz", "Cutoff"), &mut p.cutoff, 400.0..=8000.0, 2400.0, false, ACCENT_ORANGE, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Atak", "Atk"), &mut p.attack, 0.005..=1.5, 0.065, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                        changed |= labeled_knob(ui, lang.pick("Düşüş", "Dec"), &mut p.decay, 0.02..=2.0, 0.28, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                        changed |= labeled_knob(ui, lang.pick("Tutma", "Sus"), &mut p.sustain, 0.1..=1.0, 0.72, false, ACCENT_TEAL, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, lang.pick("Bırakma", "Rel"), &mut p.release, 0.02..=3.0, 0.35, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                    });
                }
                InstrumentKind::Extra(p) => {
                    let def = crate::model::channel::ExtraSynthParams::default_for(p.kind);
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(ui, lang.pick("Ton Hz", "Tone Hz"), &mut p.tone_hz, 120.0..=9000.0, def.tone_hz, false, ch_color, |v| format!("{v:.0}Hz"));
                        changed |= labeled_knob(ui, lang.pick("Sönüm", "Decay"), &mut p.decay, 0.04..=3.5, def.decay, false, ACCENT_TEAL, |v| format!("{:.0}ms", v * 1000.0));
                        changed |= labeled_knob(ui, lang.pick("Karakter", "Shape"), &mut p.param, 0.0..=1.0, def.param, false, ACCENT_ORANGE, |v| format!("{:.0}%", v * 100.0));
                        changed |= labeled_knob(ui, "Drive", &mut p.drive, 0.6..=4.5, def.drive, false, ACCENT_ORANGE, |v| format!("{v:.2}x"));
                    });
                }
                InstrumentKind::Bass808(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Taban Hz", "Base Hz"),
                            &mut p.base_freq,
                            28.0..=90.0,
                            41.2,
                            false,
                            ch_color,
                            |v| format!("{v:.1}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Vuruş Hz", "Punch Hz"),
                            &mut p.punch_freq,
                            60.0..=320.0,
                            145.0,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.0}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Pitch Sön.", "P.Decay"),
                            &mut p.pitch_decay,
                            0.01..=0.25,
                            0.055,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Ses Sön.", "Decay"),
                            &mut p.amp_decay,
                            0.1..=3.5,
                            0.95,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.2}s"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Drive", "Drive"),
                            &mut p.drive,
                            0.8..=4.5,
                            1.8,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.2}x"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Ton LP", "Tone LP"),
                            &mut p.tone_cutoff,
                            120.0..=4500.0,
                            900.0,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{v:.0}Hz"),
                        );
                    });
                }
                InstrumentKind::FmSynth(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Mod Oran", "Ratio"),
                            &mut p.mod_ratio,
                            0.5..=8.0,
                            2.0,
                            false,
                            ch_color,
                            |v| format!("{v:.2}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Mod Derin", "Index"),
                            &mut p.mod_index,
                            0.0..=10.0,
                            2.4,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{v:.2}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Geri B.", "Feedback"),
                            &mut p.feedback,
                            0.0..=1.2,
                            0.15,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Atak", "Atk"),
                            &mut p.attack,
                            0.001..=2.0,
                            0.005,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Düşüş", "Dec"),
                            &mut p.decay,
                            0.01..=3.0,
                            0.35,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Tutma", "Sus"),
                            &mut p.sustain,
                            0.0..=1.0,
                            0.45,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Bırakma", "Rel"),
                            &mut p.release,
                            0.01..=4.0,
                            0.25,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                    });
                }
                InstrumentKind::Sampler(p) => {
                    ui.horizontal_wrapped(|ui| {
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Perde (yt)", "Pitch (st)"),
                            &mut p.pitch_semitones,
                            -24.0..=24.0,
                            0.0,
                            true,
                            ch_color,
                            |v| format!("{v:+.1}"),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Başlangıç", "Start"),
                            &mut p.trim_start,
                            0.0..=0.98,
                            0.0,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Bitiş", "End"),
                            &mut p.trim_end,
                            0.02..=1.0,
                            1.0,
                            false,
                            ACCENT_ORANGE,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        if p.trim_end < p.trim_start + 0.02 {
                            p.trim_end = (p.trim_start + 0.02).min(1.0);
                        }
                        // Interactive Trim Window Bar (drag left/right handles to set Start/End)
                        let (tw_r, tw_resp) =
                            ui.allocate_exact_size(Vec2::new(150.0, 42.0), Sense::click_and_drag());
                        if tw_resp.dragged() || tw_resp.clicked() {
                            if let Some(pos) = tw_resp.interact_pointer_pos() {
                                let u = ((pos.x - tw_r.left()) / tw_r.width().max(1.0)).clamp(0.0, 1.0);
                                let d_start = (u - p.trim_start).abs();
                                let d_end = (u - p.trim_end).abs();
                                if d_start <= d_end {
                                    p.trim_start = u.min((p.trim_end - 0.02).max(0.0));
                                } else {
                                    p.trim_end = u.max((p.trim_start + 0.02).min(1.0));
                                }
                                changed = true;
                            }
                        }
                        let tp = ui.painter();
                        tp.rect_filled(tw_r, CornerRadius::same(3), BG_DEEP);
                        tp.rect_stroke(
                            tw_r,
                            CornerRadius::same(3),
                            Stroke::new(0.8_f32, BORDER_SUBTLE),
                            StrokeKind::Inside,
                        );
                        let sx = tw_r.left() + p.trim_start * tw_r.width();
                        let ex = tw_r.left() + p.trim_end * tw_r.width();
                        tp.rect_filled(
                            Rect::from_min_max(Pos2::new(sx, tw_r.top() + 2.0), Pos2::new(ex, tw_r.bottom() - 2.0)),
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(45, 212, 191, 48),
                        );
                        // Center reference line & stylized envelope preview
                        tp.line_segment(
                            [Pos2::new(tw_r.left() + 2.0, tw_r.center().y), Pos2::new(tw_r.right() - 2.0, tw_r.center().y)],
                            Stroke::new(0.8_f32, Color32::from_white_alpha(28)),
                        );
                        for (hx, col) in [(sx, ACCENT_ORANGE), (ex, ACCENT_TEAL)] {
                            tp.line_segment(
                                [Pos2::new(hx, tw_r.top() + 1.0), Pos2::new(hx, tw_r.bottom() - 1.0)],
                                Stroke::new(2.0_f32, col),
                            );
                        }
                        tp.text(
                            tw_r.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{:.0}% – {:.0}%", p.trim_start * 100.0, p.trim_end * 100.0),
                            egui::FontId::monospace(9.5),
                            TEXT_PRIMARY,
                        );
                        tw_resp.on_hover_text(lang.pick(
                            "Kesim aralığı: Başlangıç/Bitiş çizgilerini sürükleyin",
                            "Trim window: drag Start/End handles",
                        ));
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}",
                                    lang.pick("Örnek", "Sample"),
                                    p.sample_name
                                ))
                                .size(11.5)
                                .color(ACCENT_TEAL),
                            );
                            if ui
                                .checkbox(&mut p.reverse, lang.pick("Ters Çevir", "Reverse"))
                                .changed()
                            {
                                changed = true;
                            }
                            if ui
                                .checkbox(&mut p.loop_enabled, lang.pick("Döngü (Loop)", "Sustain Loop"))
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Atak", "Atk"),
                            &mut p.attack,
                            0.001..=2.0,
                            0.002,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Düşüş", "Dec"),
                            &mut p.decay,
                            0.005..=2.0,
                            0.05,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Tutma", "Sus"),
                            &mut p.sustain,
                            0.0..=1.0,
                            1.0,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}%", v * 100.0),
                        );
                        changed |= labeled_knob(
                            ui,
                            lang.pick("Bırakma", "Rel"),
                            &mut p.release,
                            0.005..=3.0,
                            0.02,
                            false,
                            ACCENT_TEAL,
                            |v| format!("{:.0}ms", v * 1000.0),
                        );
                        if p.loop_enabled {
                            changed |= labeled_knob(
                                ui,
                                lang.pick("Loop Baş", "Loop In"),
                                &mut p.loop_start,
                                0.0..=0.95,
                                0.0,
                                false,
                                ACCENT_ORANGE,
                                |v| format!("{:.0}%", v * 100.0),
                            );
                            changed |= labeled_knob(
                                ui,
                                lang.pick("Loop Bit", "Loop Out"),
                                &mut p.loop_end,
                                0.05..=1.0,
                                1.0,
                                false,
                                ACCENT_ORANGE,
                                |v| format!("{:.0}%", v * 100.0),
                            );
                            if p.loop_end < p.loop_start + 0.02 {
                                p.loop_end = (p.loop_start + 0.02).min(1.0);
                            }
                        }
                        if let Some(sid) = p.sample_id {
                            if let Some(sample) = loaded_samples.get(&sid) {
                                draw_waveform_preview(
                                    ui,
                                    sample,
                                    p.trim_start,
                                    p.trim_end,
                                    p.reverse,
                                );
                                // MPC / Slicer 8-Pad Chop row
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("CHOPS:")
                                            .size(9.5)
                                            .strong()
                                            .color(TEXT_MUTED),
                                    );
                                    for pad in 0..8usize {
                                        let s_norm = pad as f32 / 8.0;
                                        let e_norm = (pad + 1) as f32 / 8.0;
                                        let is_cur = (p.trim_start - s_norm).abs() < 0.02
                                            && (p.trim_end - e_norm).abs() < 0.02;
                                        let bg = if is_cur { ACCENT_ORANGE } else { BG_ELEVATED };
                                        let fg = if is_cur { BG_DEEP } else { TEXT_PRIMARY };
                                        if ui
                                            .add_sized(
                                                Vec2::new(26.0, 22.0),
                                                egui::Button::new(
                                                    RichText::new(format!("{}", pad + 1))
                                                        .size(10.0)
                                                        .strong()
                                                        .color(fg),
                                                )
                                                .fill(bg),
                                            )
                                            .on_hover_text(lang.pick(
                                                "Bu dilimi seç ve çal",
                                                "Select & trigger this chop slice",
                                            ))
                                            .clicked()
                                        {
                                            p.trim_start = s_norm;
                                            p.trim_end = e_norm;
                                            changed = true;
                                            audition = true;
                                        }
                                    }
                                    if ui
                                        .add_sized(
                                            Vec2::new(38.0, 22.0),
                                            egui::Button::new(
                                                RichText::new(lang.pick("Tümü", "Full"))
                                                    .size(9.5)
                                                    .color(TEXT_SECONDARY),
                                            )
                                            .fill(BG_ELEVATED),
                                        )
                                        .clicked()
                                    {
                                        p.trim_start = 0.0;
                                        p.trim_end = 1.0;
                                        changed = true;
                                    }
                                    // Slicex-style Auto-Slice transients to Piano Roll
                                    if ui
                                        .add_sized(
                                            Vec2::new(76.0, 22.0),
                                            egui::Button::new(
                                                RichText::new("Slicex → PR")
                                                    .size(9.5)
                                                    .strong()
                                                    .color(BG_DEEP),
                                            )
                                            .fill(ACCENT_TEAL),
                                        )
                                        .on_hover_text(lang.pick(
                                            "Transient'leri algılayıp Piano Roll'a otomatik dilimle (Slicex)",
                                            "Detect transients and auto-slice onto Piano Roll (Slicex)",
                                        ))
                                        .clicked()
                                    {
                                        let onsets = crate::audio::analysis::detect_transients(sample, 0.55);
                                        slicex_count = Some(onsets.len().clamp(4, 16));
                                    }
                                    // Edison-lite BPM detection button
                                    if let Some(est_bpm) = crate::audio::analysis::estimate_bpm(sample) {
                                        if ui
                                            .add_sized(
                                                Vec2::new(78.0, 22.0),
                                                egui::Button::new(
                                                    RichText::new(format!("~{est_bpm:.0} BPM"))
                                                        .size(9.5)
                                                        .color(ACCENT_ORANGE),
                                                )
                                                .fill(BG_ELEVATED),
                                            )
                                            .on_hover_text(lang.pick(
                                                "Edison Analizi: Proje temposunu bu sample'ın BPM'ine eşitle",
                                                "Edison Analysis: Sync project tempo to detected sample BPM",
                                            ))
                                            .clicked()
                                        {
                                            detected_bpm_sync = Some(est_bpm);
                                        }
                                    }
                                });
                                // Edison-lite destructive waveform DSP toolbar
                                ui.add_space(3.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("EDISON:")
                                            .size(9.5)
                                            .strong()
                                            .color(TEXT_MUTED),
                                    );
                                    let apply_edison = |op: u8, src: &SampleData| -> SampleData {
                                        let mut l = src.samples_l.clone();
                                        let mut r = src.samples_r.clone();
                                        let sr = src.sample_rate.max(8000) as usize;
                                        match op {
                                            0 => {
                                                // Normalize to 0.98 peak
                                                let peak = l.iter().chain(r.iter()).fold(0.0_f32, |a, &b| a.max(b.abs()));
                                                if peak > 1e-5 {
                                                    let g = 0.98 / peak;
                                                    for v in l.iter_mut().chain(r.iter_mut()) { *v *= g; }
                                                }
                                            }
                                            1 => {
                                                // Remove DC offset
                                                let n = l.len().max(1) as f32;
                                                let ml = l.iter().sum::<f32>() / n;
                                                let mr = r.iter().sum::<f32>() / n;
                                                for v in &mut l { *v -= ml; }
                                                for v in &mut r { *v -= mr; }
                                            }
                                            2 => {
                                                l.reverse();
                                                r.reverse();
                                            }
                                            3 => {
                                                // Fade-In 10 ms
                                                let k = (sr / 100).min(l.len()).max(1);
                                                for i in 0..k {
                                                    let t = i as f32 / k as f32;
                                                    l[i] *= t;
                                                    r[i] *= t;
                                                }
                                            }
                                            4 => {
                                                // Fade-Out 50 ms
                                                let k = (sr / 20).min(l.len()).max(1);
                                                let start = l.len() - k;
                                                for i in 0..k {
                                                    let t = 1.0 - (i as f32 / k as f32);
                                                    l[start + i] *= t;
                                                    r[start + i] *= t;
                                                }
                                            }
                                            5 => {
                                                // +3 dB
                                                let g = 1.4125_f32;
                                                for v in l.iter_mut().chain(r.iter_mut()) { *v = (*v * g).clamp(-1.0, 1.0); }
                                            }
                                            _ => {
                                                // -3 dB
                                                let g = 0.7079_f32;
                                                for v in l.iter_mut().chain(r.iter_mut()) { *v *= g; }
                                            }
                                        }
                                        SampleData {
                                            name: src.name.clone(),
                                            samples_l: l,
                                            samples_r: r,
                                            sample_rate: src.sample_rate,
                                        }
                                    };
                                    for (op, lbl_tr, lbl_en) in [
                                        (0u8, "Normalize", "Normalize"),
                                        (1, "DC Sil", "DC Fix"),
                                        (2, "Ters", "Flip"),
                                        (3, "Fade In", "Fade In"),
                                        (4, "Fade Out", "Fade Out"),
                                        (5, "+3 dB", "+3 dB"),
                                        (6, "-3 dB", "-3 dB"),
                                    ] {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(lang.pick(lbl_tr, lbl_en))
                                                        .size(9.5)
                                                        .color(TEXT_PRIMARY),
                                                )
                                                .fill(BG_ELEVATED),
                                            )
                                            .clicked()
                                        {
                                            let edited = Arc::new(apply_edison(op, sample));
                                            updated_sample = Some((sid, edited));
                                        }
                                    }
                                });
                            }
                        }
                    });
                }
            }
        });

    if changed {
        audio.sync_channel(ch_idx, project);
    }
    if let Some(count) = slicex_count {
        let pat_idx = project.active_pattern;
        let notes = &mut project.patterns[pat_idx].piano_roll[ch_idx];
        notes.clear();
        let step_ticks = crate::model::TICKS_PER_STEP * 2;
        for i in 0..count {
            notes.push(crate::model::Note {
                midi_note: (48 + i as u8).min(84),
                start_tick: (i as u32) * step_ticks,
                duration_ticks: step_ticks.saturating_sub(4).max(12),
                velocity: 0.85,
                slide: false,
            });
        }
        if project.patterns[pat_idx].step_count < count * 2 {
            project.patterns[pat_idx].step_count = (count * 2).min(64);
        }
        audio.sync_pattern(pat_idx, project);
    }
    if let Some(est_bpm) = detected_bpm_sync {
        project.bpm = est_bpm.clamp(crate::model::MIN_BPM, crate::model::MAX_BPM);
        audio.send(AudioCommand::SetBpm(project.bpm));
    }
    if let Some(fill_mode) = quick_fill {
        let pat_idx = project.active_pattern;
        let step_count = project.patterns[pat_idx].step_count;
        project.patterns[pat_idx].piano_roll[ch_idx].clear();
        let lane = &mut project.patterns[pat_idx].step_lanes[ch_idx];
        for s in 0..step_count {
            let active = match fill_mode {
                0 => s % 4 == 0,
                1 => s % 2 == 0,
                2 => s % 4 == 2,
                _ => false,
            };
            lane.set_step(s, active);
        }
        audio.sync_pattern(pat_idx, project);
    }
    if audition {
        audio.send(AudioCommand::TriggerNote {
            channel_idx: ch_idx,
            midi_note: 60,
            velocity: 0.88,
            duration_ticks: Some(96),
        });
    }
    updated_sample
}

fn draw_waveform_preview(
    ui: &mut egui::Ui,
    sample: &SampleData,
    trim_start: f32,
    trim_end: f32,
    reverse: bool,
) {
    let w = ui.available_width().clamp(180.0, 560.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), BG_DEEP);

    let frames = sample.frame_count();
    if frames > 1 {
        let mid_y = rect.center().y;
        let half_h = rect.height() * 0.42;
        let cols = (rect.width() as usize).max(1);
        for x in 0..cols {
            let norm = x as f32 / cols as f32;
            let src_norm = if reverse { 1.0 - norm } else { norm };
            let i0 = (src_norm * frames as f32) as usize;
            let i1 = (((x + 1) as f32 / cols as f32) * frames as f32).ceil() as usize;
            let (lo, hi) = if reverse {
                let a = ((1.0 - (x + 1) as f32 / cols as f32).max(0.0) * frames as f32) as usize;
                (a.min(frames - 1), i0.min(frames).max(a + 1))
            } else {
                (i0.min(frames - 1), i1.min(frames).max(i0 + 1))
            };
            let mut peak = 0.0_f32;
            let step = ((hi - lo) / 16).max(1);
            let mut idx = lo;
            while idx < hi {
                let v = (sample.samples_l[idx].abs() + sample.samples_r[idx].abs()) * 0.5;
                if v > peak {
                    peak = v;
                }
                idx += step;
            }
            let in_trim = src_norm >= trim_start && src_norm <= trim_end;
            let col = if in_trim {
                ACCENT_TEAL
            } else {
                Color32::from_rgb(65, 72, 86)
            };
            let px = rect.left() + x as f32;
            p.line_segment(
                [Pos2::new(px, mid_y - peak * half_h), Pos2::new(px, mid_y + peak * half_h)],
                Stroke::new(1.0_f32, col),
            );
        }

        let x_start = rect.left()
            + (if reverse { 1.0 - trim_end } else { trim_start }) * rect.width();
        let x_end = rect.left()
            + (if reverse { 1.0 - trim_start } else { trim_end }) * rect.width();
        p.line_segment(
            [Pos2::new(x_start, rect.top()), Pos2::new(x_start, rect.bottom())],
            Stroke::new(1.6_f32, ACCENT_ORANGE),
        );
        p.line_segment(
            [Pos2::new(x_end, rect.top()), Pos2::new(x_end, rect.bottom())],
            Stroke::new(1.6_f32, ACCENT_ORANGE),
        );
    }

    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
}
