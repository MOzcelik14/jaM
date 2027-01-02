use crate::audio::command::AudioCommand;
use crate::audio::AudioEngine;
use crate::dsp::{linear_to_db, FxProcessor};
use crate::i18n::Lang;
use crate::model::{
    AutomationTarget, DelaySync, FilterMode, FxType, ProjectState, FX_SLOTS_PER_TRACK,
    TOTAL_MIXER_TRACKS,
};
use crate::ui::icons::paint_led_dot;
use crate::ui::theme::{
    draw_vertical_peak_meter, rotary_knob_ex_resp, ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED,
    ACCENT_TEAL, BG_DEEP, BG_ELEVATED, BG_PANEL, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};

pub fn show_mixer(
    ui: &mut egui::Ui,
    project: &mut ProjectState,
    audio: &mut AudioEngine,
    selected_track: &mut usize,
    meter_l: &[f32; TOTAL_MIXER_TRACKS],
    meter_r: &[f32; TOTAL_MIXER_TRACKS],
    lang: Lang,
) -> Option<AutomationTarget> {
    *selected_track = (*selected_track).min(TOTAL_MIXER_TRACKS - 1);
    let mut create_auto: Option<AutomationTarget> = None;

    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang.pick("MİKSER", "MIXER"))
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.separator();
                ui.label(
                    RichText::new(lang.fmt_mixer_summary(&project.mixer.tracks[*selected_track].name))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
                // Live 16-band logarithmic Master Spectrum Analyzer
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let spec_w = 196.0;
                    let spec_h = 24.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(spec_w, spec_h), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, CornerRadius::same(4), BG_DEEP);
                    p.rect_stroke(
                        rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                        egui::StrokeKind::Inside,
                    );
                    let bands = crate::audio::command::SPECTRUM_BANDS;
                    let inner = rect.shrink2(Vec2::new(4.0, 3.0));
                    let gap = 2.0_f32;
                    let bar_w = ((inner.width() - gap * (bands as f32 - 1.0)) / bands as f32).max(2.0);
                    for b in 0..bands {
                        let raw = audio.telemetry.spectrum_band(b).clamp(0.0, 1.5);
                        // Gentle perceptual log boost so quiet highs stay legible.
                        let norm = (raw * 4.5).ln_1p() / (1.0_f32 + 4.5_f32).ln();
                        let h = (norm.clamp(0.0, 1.0) * inner.height()).max(1.5);
                        let x = inner.left() + b as f32 * (bar_w + gap);
                        let bar = egui::Rect::from_min_max(
                            egui::Pos2::new(x, inner.bottom() - h),
                            egui::Pos2::new(x + bar_w, inner.bottom()),
                        );
                        let col = if norm > 0.85 {
                            ACCENT_ORANGE
                        } else if b < 5 {
                            ACCENT_TEAL
                        } else {
                            Color32::from_rgb(76, 201, 148)
                        };
                        p.rect_filled(bar, CornerRadius::same(1), col);
                    }
                    ui.add_space(6.0);
                    // Live Master Waveform Oscilloscope (Phase H3)
                    let (osc_r, _) =
                        ui.allocate_exact_size(Vec2::new(108.0, 24.0), Sense::hover());
                    let op = ui.painter();
                    op.rect_filled(osc_r, CornerRadius::same(4), BG_DEEP);
                    op.rect_stroke(
                        osc_r,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, BORDER_SUBTLE),
                        egui::StrokeKind::Inside,
                    );
                    let osc_n = crate::audio::command::SCOPE_SAMPLES;
                    let oi = osc_r.shrink2(Vec2::new(3.0, 2.0));
                    let mut opts = Vec::with_capacity(osc_n);
                    for s in 0..osc_n {
                        let v = audio.telemetry.scope_sample(s).clamp(-1.0, 1.0);
                        let x = oi.left() + (s as f32 / (osc_n - 1) as f32) * oi.width();
                        let y = oi.center().y - v * (oi.height() * 0.45);
                        opts.push(egui::Pos2::new(x, y));
                    }
                    op.add(egui::Shape::line(opts, Stroke::new(1.2_f32, ACCENT_TEAL)));
                    ui.add_space(6.0);
                    // Live momentary LUFS loudness readout + Master Safety Limiter toggle
                    let lufs = audio.telemetry.lufs_db();
                    let lufs_col = if lufs > -6.0 {
                        ACCENT_RED
                    } else if lufs > -14.0 {
                        ACCENT_ORANGE
                    } else {
                        ACCENT_TEAL
                    };
                    let lufs_txt = if lufs <= -59.5 {
                        "-inf LUFS".to_string()
                    } else {
                        format!("{lufs:+.1} LUFS")
                    };
                    Frame::new()
                        .fill(BG_DEEP)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(6, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(lufs_txt)
                                    .monospace()
                                    .size(10.5)
                                    .strong()
                                    .color(lufs_col),
                            );
                        });
                    ui.add_space(4.0);
                    let lim_id = egui::Id::new("master_limiter_toggle_state");
                    let mut lim_on = ui.ctx().data(|d| d.get_temp::<bool>(lim_id).unwrap_or(true));
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(if lim_on { "LIM -0.3dB" } else { "LIM OFF" })
                                    .size(9.5)
                                    .strong()
                                    .color(if lim_on { BG_DEEP } else { TEXT_MUTED }),
                            )
                            .fill(if lim_on { ACCENT_ORANGE } else { BG_DEEP }),
                        )
                        .on_hover_text(lang.pick(
                            "Ana çıkış güvenlik limiter'ı (-0.3 dB tavan)",
                            "Master safety limiter (-0.3 dB ceiling)",
                        ))
                        .clicked()
                    {
                        lim_on = !lim_on;
                        ui.ctx().data_mut(|d| d.insert_temp(lim_id, lim_on));
                        audio.send(AudioCommand::SetMasterLimiter {
                            enabled: lim_on,
                            ceiling_db: -0.3,
                        });
                    }
                });
            });
        });

    ui.add_space(6.0);

    let fx_inspector_w = 304.0;
    let total_h = (ui.available_height() - 4.0).max(160.0);

    ui.horizontal(|ui| {
        // Pinned Master strip on the left (explicit top_down layout!)
        ui.allocate_ui_with_layout(
            Vec2::new(82.0, total_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                if let Some(t) = show_track_strip(
                    ui,
                    0,
                    project,
                    audio,
                    selected_track,
                    meter_l[0],
                    meter_r[0],
                    true,
                    total_h,
                    lang,
                ) {
                    create_auto = Some(t);
                }
            },
        );

        ui.add_space(4.0);

        // Scrollable 16 Insert tracks
        let insert_area_w = (ui.available_width() - fx_inspector_w - 14.0).max(220.0);
        ui.allocate_ui_with_layout(
            Vec2::new(insert_area_w, total_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("mixer_inserts_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for t in 1..TOTAL_MIXER_TRACKS {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(82.0, total_h - 16.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        if let Some(target) = show_track_strip(
                                            ui,
                                            t,
                                            project,
                                            audio,
                                            selected_track,
                                            meter_l[t],
                                            meter_r[t],
                                            false,
                                            total_h - 16.0,
                                            lang,
                                        ) {
                                            create_auto = Some(target);
                                        }
                                    },
                                );
                            }
                        });
                    });
            },
        );

        ui.add_space(6.0);

        // Right-side 4-slot FX Rack Inspector (explicit top_down layout!)
        ui.allocate_ui_with_layout(
            Vec2::new(fx_inspector_w, total_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                if let Some(target) = show_fx_rack_inspector(
                    ui,
                    project,
                    audio,
                    *selected_track,
                    fx_inspector_w,
                    total_h,
                    lang,
                ) {
                    create_auto = Some(target);
                }
            },
        );
    });
    create_auto
}

#[allow(clippy::too_many_arguments)]
fn show_track_strip(
    ui: &mut egui::Ui,
    track_idx: usize,
    project: &mut ProjectState,
    audio: &mut AudioEngine,
    selected_track: &mut usize,
    ml: f32,
    mr: f32,
    is_master: bool,
    height: f32,
    lang: Lang,
) -> Option<AutomationTarget> {
    let mut create_auto: Option<AutomationTarget> = None;
    let selected = *selected_track == track_idx;
    let bg = if selected {
        Color32::from_rgb(44, 51, 65)
    } else if is_master {
        Color32::from_rgb(31, 37, 48)
    } else {
        BG_PANEL
    };
    let custom_col = project.mixer.tracks[track_idx]
        .color
        .map(|c| Color32::from_rgb(c[0], c[1], c[2]));
    let border_col = if selected {
        ACCENT_ORANGE
    } else if let Some(c) = custom_col {
        c
    } else if is_master {
        ACCENT_TEAL
    } else {
        BORDER_SUBTLE
    };

    let mut dirty = false;

    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, border_col))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 7))
        .show(ui, |ui| {
            ui.set_width(66.0);
            ui.set_min_height((height - 14.0).max(140.0));
            ui.vertical_centered(|ui| {
                let track = &mut project.mixer.tracks[track_idx];
                let short_name = if is_master {
                    "MASTER".to_string()
                } else {
                    track.name.clone()
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(short_name)
                                .size(10.5)
                                .strong()
                                .color(if is_master {
                                    ACCENT_TEAL
                                } else if selected {
                                    ACCENT_ORANGE
                                } else {
                                    TEXT_PRIMARY
                                }),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    *selected_track = track_idx;
                }

                // Active FX indicator LED dots (8 slots arranged in a compact 2x4 grid)
                for row in 0..2 {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let start = row * 4;
                        let end = (start + 4).min(FX_SLOTS_PER_TRACK);
                        for s in start..end {
                            let slot = &track.fx_slots[s];
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            if slot.fx_type != FxType::None && slot.enabled {
                                paint_led_dot(ui.painter(), dr.center(), 2.5, true, ACCENT_TEAL);
                            } else if slot.fx_type != FxType::None {
                                paint_led_dot(ui.painter(), dr.center(), 2.5, false, TEXT_MUTED);
                            } else {
                                paint_led_dot(ui.painter(), dr.center(), 2.3, false, BG_DEEP);
                            }
                        }
                    });
                }

                let peak_db = linear_to_db(ml.max(mr));
                ui.label(
                    RichText::new(if peak_db <= -59.5 {
                        "-∞".to_string()
                    } else {
                        format!("{peak_db:+.1}")
                    })
                    .monospace()
                    .size(10.0)
                    .color(if peak_db > -1.0 {
                        ACCENT_RED
                    } else {
                        TEXT_MUTED
                    }),
                );

                // Segmented Vertical LED Meter + Vertical Fader side by side
                let fader_h = (height - 178.0).clamp(54.0, 260.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    draw_vertical_peak_meter(ui, ml, mr, Vec2::new(18.0, fader_h));
                    ui.add_space(6.0);
                    let fader_resp = ui.add(
                        egui::Slider::new(&mut track.volume, 0.0..=1.5)
                            .vertical()
                            .show_value(false)
                            .trailing_fill(true),
                    );
                    if fader_resp.double_clicked() {
                        track.volume = if is_master { 0.9 } else { 1.0 };
                        dirty = true;
                    } else if fader_resp.changed() {
                        dirty = true;
                    }
                    let tip = lang.fmt_vol_tooltip(track.volume * 100.0);
                    let fader_resp = fader_resp.on_hover_text(tip);
                    fader_resp.context_menu(|ui| {
                        if ui
                            .button(lang.pick(
                                "Otomasyon Klibi Oluştur",
                                "Create Automation Clip",
                            ))
                            .clicked()
                        {
                            create_auto = Some(AutomationTarget::MixerVolume { track_idx });
                            ui.close_menu();
                        }
                    });
                });

                ui.label(
                    RichText::new(format!("{:.0}%", track.volume * 100.0))
                        .monospace()
                        .size(10.0)
                        .color(TEXT_SECONDARY),
                );

                // Bipolar Pan arc knob
                let pan_tip = lang.fmt_pan_tooltip(track.pan);
                let (pan_changed, pan_resp) = rotary_knob_ex_resp(
                    ui,
                    &mut track.pan,
                    -1.0..=1.0,
                    0.0,
                    30.0,
                    true,
                    ACCENT_TEAL,
                    &pan_tip,
                );
                if pan_changed {
                    dirty = true;
                }
                pan_resp.context_menu(|ui| {
                    if ui
                        .button(lang.pick(
                            "Otomasyon Klibi Oluştur",
                            "Create Automation Clip",
                        ))
                        .clicked()
                    {
                        create_auto = Some(AutomationTarget::MixerPan { track_idx });
                        ui.close_menu();
                    }
                });

                // Mute / Solo buttons
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    if ui
                        .add_sized(
                            Vec2::new(26.0, 22.0),
                            egui::Button::new(
                                RichText::new("M")
                                    .size(10.5)
                                    .strong()
                                    .color(if track.mute { Color32::WHITE } else { TEXT_MUTED }),
                            )
                            .fill(if track.mute { ACCENT_RED } else { BG_DEEP }),
                        )
                        .on_hover_text(lang.pick("Sustur", "Mute"))
                        .clicked()
                    {
                        track.mute = !track.mute;
                        dirty = true;
                    }
                    if !is_master
                        && ui
                            .add_sized(
                                Vec2::new(26.0, 22.0),
                                egui::Button::new(
                                    RichText::new("S")
                                        .size(10.5)
                                        .strong()
                                        .color(if track.solo { BG_DEEP } else { TEXT_MUTED }),
                                )
                                .fill(if track.solo { ACCENT_GREEN } else { BG_DEEP }),
                            )
                            .on_hover_text(lang.pick("Solo", "Solo"))
                            .clicked()
                    {
                        track.solo = !track.solo;
                        dirty = true;
                    }
                });
            });
        });

    if dirty {
        let t = &project.mixer.tracks[track_idx];
        audio.send(AudioCommand::SetMixerTrack {
            track_idx,
            volume: t.volume,
            pan: t.pan,
            mute: t.mute,
            solo: t.solo,
        });
    }
    create_auto
}

fn show_fx_rack_inspector(
    ui: &mut egui::Ui,
    project: &mut ProjectState,
    audio: &mut AudioEngine,
    track_idx: usize,
    width: f32,
    height: f32,
    lang: Lang,
) -> Option<AutomationTarget> {
    let mut create_auto: Option<AutomationTarget> = None;
    let sample_rate = audio.sample_rate;
    let track = &mut project.mixer.tracks[track_idx];

    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(width - 20.0);
            ui.set_min_height((height - 20.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang.fmt_fx_rack_title(&track.name))
                        .size(12.0)
                        .strong()
                        .color(ACCENT_ORANGE),
                );
            });
            if track_idx >= 1 {
                // Inline Mixer Insert rename + color accent swatch selector
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        Vec2::new(118.0, 18.0),
                        egui::TextEdit::singleline(&mut track.name)
                            .hint_text(lang.pick("İz adı…", "Track name…")),
                    );
                    const PALETTE: [[u8; 3]; 6] = [
                        [255, 140, 42],  // Orange
                        [45, 212, 191],  // Teal
                        [168, 108, 255], // Purple
                        [255, 76, 172],  // Synth Pink
                        [72, 218, 142],  // Green
                        [96, 165, 250],  // Blue
                    ];
                    for rgb in PALETTE {
                        let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                        let active = track.color == Some(rgb);
                        let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::click());
                        ui.painter().rect_filled(sr, CornerRadius::same(3), col);
                        if active {
                            ui.painter().rect_stroke(
                                sr,
                                CornerRadius::same(3),
                                Stroke::new(1.5_f32, Color32::WHITE),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if sresp.clicked() {
                            track.color = if active { None } else { Some(rgb) };
                        }
                    }
                });
                let mut routing_changed = false;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(lang.pick("SC:", "SC:"))
                            .size(9.5)
                            .color(ACCENT_TEAL),
                    );
                    let sc_lbl = track
                        .sidechain_source
                        .map(|i| format!("Ins {i}"))
                        .unwrap_or_else(|| lang.pick("Yok", "Off").to_string());
                    egui::ComboBox::from_id_salt(("mixer_sc", track_idx))
                        .selected_text(sc_lbl)
                        .width(56.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut track.sidechain_source,
                                    None,
                                    lang.pick("Yok", "Off"),
                                )
                                .changed()
                            {
                                routing_changed = true;
                            }
                            for i in 1..TOTAL_MIXER_TRACKS {
                                if i == track_idx {
                                    continue;
                                }
                                if ui
                                    .selectable_value(
                                        &mut track.sidechain_source,
                                        Some(i),
                                        format!("Ins {i}"),
                                    )
                                    .changed()
                                {
                                    if track.sidechain_amount < 0.05 {
                                        track.sidechain_amount = 0.65;
                                    }
                                    routing_changed = true;
                                }
                            }
                        });
                    routing_changed |= ui
                        .add_sized(
                            Vec2::new(72.0, 14.0),
                            egui::Slider::new(&mut track.sidechain_amount, 0.0..=1.0)
                                .show_value(false),
                        )
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(lang.pick("Gönd:", "Send:"))
                            .size(9.5)
                            .color(TEXT_MUTED),
                    );
                    let snd_lbl = track
                        .send_target
                        .map(|i| format!("Ins {i}"))
                        .unwrap_or_else(|| lang.pick("Yok", "Off").to_string());
                    egui::ComboBox::from_id_salt(("mixer_send", track_idx))
                        .selected_text(snd_lbl)
                        .width(56.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut track.send_target,
                                    None,
                                    lang.pick("Yok", "Off"),
                                )
                                .changed()
                            {
                                routing_changed = true;
                            }
                            for i in 1..TOTAL_MIXER_TRACKS {
                                if i == track_idx {
                                    continue;
                                }
                                if ui
                                    .selectable_value(
                                        &mut track.send_target,
                                        Some(i),
                                        format!("Ins {i}"),
                                    )
                                    .changed()
                                {
                                    if track.send_amount < 0.05 {
                                        track.send_amount = 0.35;
                                    }
                                    routing_changed = true;
                                }
                            }
                        });
                    routing_changed |= ui
                        .add_sized(
                            Vec2::new(72.0, 14.0),
                            egui::Slider::new(&mut track.send_amount, 0.0..=1.0)
                                .show_value(false),
                        )
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(lang.pick("Gönd2:", "Send2:"))
                            .size(9.5)
                            .color(TEXT_MUTED),
                    );
                    let snd2_lbl = track
                        .send2_target
                        .map(|i| format!("Ins {i}"))
                        .unwrap_or_else(|| lang.pick("Yok", "Off").to_string());
                    egui::ComboBox::from_id_salt(("mixer_send2", track_idx))
                        .selected_text(snd2_lbl)
                        .width(56.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut track.send2_target,
                                    None,
                                    lang.pick("Yok", "Off"),
                                )
                                .changed()
                            {
                                routing_changed = true;
                            }
                            for i in 1..TOTAL_MIXER_TRACKS {
                                if i == track_idx {
                                    continue;
                                }
                                if ui
                                    .selectable_value(
                                        &mut track.send2_target,
                                        Some(i),
                                        format!("Ins {i}"),
                                    )
                                    .changed()
                                {
                                    if track.send2_amount < 0.05 {
                                        track.send2_amount = 0.35;
                                    }
                                    routing_changed = true;
                                }
                            }
                        });
                    routing_changed |= ui
                        .add_sized(
                            Vec2::new(72.0, 14.0),
                            egui::Slider::new(&mut track.send2_amount, 0.0..=1.0)
                                .show_value(false),
                        )
                        .changed();
                });
                if routing_changed {
                    audio.send(AudioCommand::SetMixerRouting {
                        track_idx,
                        sidechain_source: track.sidechain_source,
                        sidechain_amount: track.sidechain_amount,
                        send_target: track.send_target,
                        send_amount: track.send_amount,
                        send2_target: track.send2_target,
                        send2_amount: track.send2_amount,
                    });
                }
            }
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("fx_rack_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut swap_slots: Option<(usize, usize)> = None;
                    for slot_idx in 0..FX_SLOTS_PER_TRACK {
                        let slot = &mut track.fx_slots[slot_idx];
                        let prev_type = slot.fx_type;
                        let prev_enabled = slot.enabled;

                        Frame::new()
                            .fill(BG_ELEVATED)
                            .stroke(Stroke::new(
                                1.0_f32,
                                if slot.fx_type != FxType::None && slot.enabled {
                                    ACCENT_TEAL
                                } else {
                                    BORDER_SUBTLE
                                },
                            ))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    let (led_rect, led_resp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    let active = slot.enabled && slot.fx_type != FxType::None;
                                    ui.painter()
                                        .rect_filled(led_rect, CornerRadius::same(4), BG_DEEP);
                                    paint_led_dot(
                                        ui.painter(),
                                        led_rect.center(),
                                        4.2,
                                        active,
                                        if active { ACCENT_GREEN } else { TEXT_MUTED },
                                    );
                                    if led_resp
                                        .on_hover_text(lang.pick("Efekti aç / baypas et", "Bypass / Enable FX"))
                                        .clicked()
                                    {
                                        slot.enabled = !slot.enabled;
                                    }

                                    ui.label(
                                        RichText::new(format!("S{}", slot_idx + 1))
                                            .size(11.0)
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                    );

                                    egui::ComboBox::from_id_salt(("fx_slot_type", track_idx, slot_idx))
                                        .width(132.0)
                                        .selected_text(lang.fx_label(slot.fx_type))
                                        .show_ui(ui, |ui| {
                                            for ft in FxType::ALL {
                                                ui.selectable_value(
                                                    &mut slot.fx_type,
                                                    ft,
                                                    lang.fx_label(ft),
                                                );
                                            }
                                        });
                                    if slot_idx > 0
                                        && ui
                                            .add_sized(
                                                Vec2::new(16.0, 18.0),
                                                egui::Button::new(
                                                    RichText::new("^").size(9.5).color(TEXT_MUTED),
                                                )
                                                .fill(BG_DEEP),
                                            )
                                            .on_hover_text(lang.pick("Yukarı taşı", "Move slot up"))
                                            .clicked()
                                    {
                                        swap_slots = Some((slot_idx, slot_idx - 1));
                                    }
                                    if slot_idx + 1 < FX_SLOTS_PER_TRACK
                                        && ui
                                            .add_sized(
                                                Vec2::new(16.0, 18.0),
                                                egui::Button::new(
                                                    RichText::new("v").size(9.5).color(TEXT_MUTED),
                                                )
                                                .fill(BG_DEEP),
                                            )
                                            .on_hover_text(lang.pick("Aşağı taşı", "Move slot down"))
                                            .clicked()
                                    {
                                        swap_slots = Some((slot_idx, slot_idx + 1));
                                    }
                                });

                                if slot.fx_type != prev_type {
                                    let proc = FxProcessor::from_config(slot, sample_rate);
                                    audio.send(AudioCommand::SetFxProcessor {
                                        track_idx,
                                        slot_idx,
                                        enabled: slot.enabled,
                                        processor: Box::new(proc),
                                    });
                                } else if slot.enabled != prev_enabled {
                                    audio.send(AudioCommand::SetFxSlotEnabled {
                                        track_idx,
                                        slot_idx,
                                        enabled: slot.enabled,
                                    });
                                }

                                match slot.fx_type {
                                    FxType::None => {}
                                    FxType::Eq3Band => {
                                        ui.add_space(4.0);
                                        // Interactive 5-band Parametric EQ curve (drag nodes vertically!)
                                        let (eq_r, eq_resp) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width().max(160.0), 54.0),
                                            Sense::click_and_drag(),
                                        );
                                        let mut ch = false;
                                        let band_us = [0.10_f32, 0.30, 0.50, 0.70, 0.90];
                                        if eq_resp.dragged() || eq_resp.clicked() {
                                            if let Some(pos) = eq_resp.interact_pointer_pos() {
                                                let u = ((pos.x - eq_r.left()) / eq_r.width().max(1.0)).clamp(0.0, 1.0);
                                                let db = (((eq_r.center().y - pos.y) / (eq_r.height() * 0.42)) * 18.0).clamp(-15.0, 15.0);
                                                let mut nearest = 0usize;
                                                let mut best_d = f32::MAX;
                                                for (idx, &bu) in band_us.iter().enumerate() {
                                                    let d = (u - bu).abs();
                                                    if d < best_d {
                                                        best_d = d;
                                                        nearest = idx;
                                                    }
                                                }
                                                match nearest {
                                                    0 => slot.eq.low_gain_db = db,
                                                    1 => slot.eq.low_mid_gain_db = db,
                                                    2 => slot.eq.mid_gain_db = db,
                                                    3 => slot.eq.high_mid_gain_db = db,
                                                    _ => slot.eq.high_gain_db = db,
                                                }
                                                ch = true;
                                            }
                                        }
                                        let ep = ui.painter();
                                        ep.rect_filled(eq_r, CornerRadius::same(3), BG_DEEP);
                                        ep.rect_stroke(
                                            eq_r,
                                            CornerRadius::same(3),
                                            Stroke::new(1.0_f32, BORDER_SUBTLE),
                                            egui::StrokeKind::Inside,
                                        );
                                        let mid_y = eq_r.center().y;
                                        ep.line_segment(
                                            [
                                                egui::Pos2::new(eq_r.left() + 2.0, mid_y),
                                                egui::Pos2::new(eq_r.right() - 2.0, mid_y),
                                            ],
                                            Stroke::new(0.7_f32, Color32::from_white_alpha(32)),
                                        );
                                        let steps = 48usize;
                                        let mut pts = Vec::with_capacity(steps + 1);
                                        for i in 0..=steps {
                                            let u = i as f32 / steps as f32;
                                            let w_lo = (1.0 - (u * 2.5)).clamp(0.0, 1.0).powi(2);
                                            let w_hi = ((u - 0.60) * 2.5).clamp(0.0, 1.0).powi(2);
                                            let d_lm = (u - 0.30) * 4.5;
                                            let d_m = (u - 0.50) * 4.5;
                                            let d_hm = (u - 0.70) * 4.5;
                                            let db = slot.eq.low_gain_db * w_lo
                                                + slot.eq.low_mid_gain_db * (-d_lm * d_lm).exp()
                                                + slot.eq.mid_gain_db * (-d_m * d_m).exp()
                                                + slot.eq.high_mid_gain_db * (-d_hm * d_hm).exp()
                                                + slot.eq.high_gain_db * w_hi;
                                            let y = (mid_y - (db / 18.0) * (eq_r.height() * 0.42))
                                                .clamp(eq_r.top() + 3.0, eq_r.bottom() - 3.0);
                                            pts.push(egui::Pos2::new(
                                                eq_r.left() + 3.0 + u * (eq_r.width() - 6.0),
                                                y,
                                            ));
                                        }
                                        ep.add(egui::Shape::line(
                                            pts,
                                            Stroke::new(1.8_f32, ACCENT_TEAL),
                                        ));
                                        for (u, db, col) in [
                                            (0.10_f32, slot.eq.low_gain_db, ACCENT_ORANGE),
                                            (0.30_f32, slot.eq.low_mid_gain_db, Color32::from_rgb(250, 204, 21)),
                                            (0.50_f32, slot.eq.mid_gain_db, ACCENT_TEAL),
                                            (0.70_f32, slot.eq.high_mid_gain_db, Color32::from_rgb(96, 165, 250)),
                                            (0.90_f32, slot.eq.high_gain_db, Color32::from_rgb(167, 139, 250)),
                                        ] {
                                            let px = eq_r.left() + 3.0 + u * (eq_r.width() - 6.0);
                                            let py = (mid_y - (db / 18.0) * (eq_r.height() * 0.42))
                                                .clamp(eq_r.top() + 4.0, eq_r.bottom() - 4.0);
                                            ep.circle_filled(egui::Pos2::new(px, py), 3.6, col);
                                        }
                                        eq_resp.on_hover_text(lang.pick(
                                            "5-Bant EQ: Düğümleri yukarı/aşağı sürükleyin",
                                            "5-Band EQ: Drag nodes up/down",
                                        ));
                                        ui.add_space(2.0);
                                        ch |= fx_slider(ui, lang.pick("Bas dB", "Low dB"), &mut slot.eq.low_gain_db, -15.0..=15.0, AutomationTarget::FxEqLow { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Alt-Orta dB", "Low-Mid dB"), &mut slot.eq.low_mid_gain_db, -15.0..=15.0, AutomationTarget::FxEqLowMid { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Orta dB", "Mid dB"), &mut slot.eq.mid_gain_db, -15.0..=15.0, AutomationTarget::FxEqMid { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Üst-Orta dB", "High-Mid dB"), &mut slot.eq.high_mid_gain_db, -15.0..=15.0, AutomationTarget::FxEqHighMid { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Tiz dB", "High dB"), &mut slot.eq.high_gain_db, -15.0..=15.0, AutomationTarget::FxEqHigh { track_idx, slot_idx }, lang, &mut create_auto);
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxEq {
                                                track_idx,
                                                slot_idx,
                                                params: slot.eq,
                                            });
                                        }
                                    }
                                    FxType::BiquadFilter => {
                                        ui.add_space(4.0);
                                        // Live LP/HP frequency response curve preview
                                        let (fr, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width().max(160.0), 34.0),
                                            Sense::hover(),
                                        );
                                        let fp = ui.painter();
                                        fp.rect_filled(fr, CornerRadius::same(3), BG_DEEP);
                                        fp.rect_stroke(
                                            fr,
                                            CornerRadius::same(3),
                                            Stroke::new(0.8_f32, BORDER_SUBTLE),
                                            egui::StrokeKind::Inside,
                                        );
                                        let u_cut = ((slot.filter.cutoff.clamp(40.0, 14000.0) / 40.0).ln()
                                            / (14000.0_f32 / 40.0).ln())
                                            .clamp(0.05, 0.95);
                                        let res_bump = ((slot.filter.resonance - 0.5) / 7.5).clamp(0.0, 1.0);
                                        let steps = 40usize;
                                        let mut pts = Vec::with_capacity(steps + 1);
                                        for i in 0..=steps {
                                            let u = i as f32 / steps as f32;
                                            let d = (u - u_cut) * 10.0;
                                            let pass = match slot.filter.mode {
                                                FilterMode::LowPass => 1.0 / (1.0 + d.max(-3.0).exp()),
                                                FilterMode::HighPass => 1.0 / (1.0 + (-d).max(-3.0).exp()),
                                            };
                                            let bump = res_bump * 0.45 * (-(d * d) * 0.65).exp();
                                            let level = (pass + bump).clamp(0.0, 1.25);
                                            let y = (fr.bottom() - 4.0 - level * (fr.height() - 10.0) * 0.80)
                                                .clamp(fr.top() + 2.0, fr.bottom() - 2.0);
                                            pts.push(egui::Pos2::new(fr.left() + 3.0 + u * (fr.width() - 6.0), y));
                                        }
                                        fp.add(egui::Shape::line(pts, Stroke::new(1.7_f32, ACCENT_ORANGE)));
                                        let mut ch = false;
                                        ui.horizontal(|ui| {
                                            if ui
                                                .selectable_value(
                                                    &mut slot.filter.mode,
                                                    FilterMode::LowPass,
                                                    lang.filter_mode_label(FilterMode::LowPass),
                                                )
                                                .changed()
                                            {
                                                ch = true;
                                            }
                                            if ui
                                                .selectable_value(
                                                    &mut slot.filter.mode,
                                                    FilterMode::HighPass,
                                                    lang.filter_mode_label(FilterMode::HighPass),
                                                )
                                                .changed()
                                            {
                                                ch = true;
                                            }
                                        });
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Kesim", "Cutoff"),
                                            &mut slot.filter.cutoff,
                                            40.0..=14000.0,
                                            AutomationTarget::FxFilterCutoff { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Rez Q", "Res Q"),
                                            &mut slot.filter.resonance,
                                            0.5..=8.0,
                                            AutomationTarget::FxFilterRes { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxFilter {
                                                track_idx,
                                                slot_idx,
                                                params: slot.filter,
                                            });
                                        }
                                    }
                                    FxType::StereoDelay => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lang.pick("Süre", "Time"))
                                                    .size(10.5)
                                                    .color(TEXT_SECONDARY),
                                            );
                                            egui::ComboBox::from_id_salt((
                                                "delay_sync",
                                                track_idx,
                                                slot_idx,
                                            ))
                                            .width(68.0)
                                            .selected_text(slot.delay.sync.label())
                                            .show_ui(ui, |ui| {
                                                for ds in DelaySync::ALL {
                                                    if ui
                                                        .selectable_value(
                                                            &mut slot.delay.sync,
                                                            ds,
                                                            ds.label(),
                                                        )
                                                        .changed()
                                                    {
                                                        ch = true;
                                                    }
                                                }
                                            });
                                            if ui
                                                .checkbox(&mut slot.delay.ping_pong, "Ping-Pong")
                                                .changed()
                                            {
                                                ch = true;
                                            }
                                        });
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Geri Bes.", "Feedback"),
                                            &mut slot.delay.feedback,
                                            0.0..=0.9,
                                            AutomationTarget::FxDelayFeedback { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Islak", "Wet/Dry"),
                                            &mut slot.delay.mix,
                                            0.0..=1.0,
                                            AutomationTarget::FxDelayMix { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxDelay {
                                                track_idx,
                                                slot_idx,
                                                params: slot.delay,
                                            });
                                        }
                                    }
                                    FxType::Reverb => {
                                        ui.add_space(4.0);
                                        // Mini room decay tail envelope preview
                                        let (rr, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width().max(160.0), 28.0),
                                            Sense::hover(),
                                        );
                                        let rp = ui.painter();
                                        rp.rect_filled(rr, CornerRadius::same(3), BG_DEEP);
                                        rp.rect_stroke(
                                            rr,
                                            CornerRadius::same(3),
                                            Stroke::new(0.8_f32, BORDER_SUBTLE),
                                            egui::StrokeKind::Inside,
                                        );
                                        let decay_rate = 1.6 + (1.0 - slot.reverb.room_size.clamp(0.05, 0.95)) * 4.5
                                            + slot.reverb.damping.clamp(0.0, 0.92) * 1.8;
                                        let wet = slot.reverb.mix.clamp(0.0, 1.0);
                                        let mut pts = Vec::with_capacity(28);
                                        for i in 0..28 {
                                            let u = i as f32 / 27.0;
                                            let env = (-u * decay_rate).exp() * (0.25 + wet * 0.75);
                                            let x = rr.left() + 3.0 + u * (rr.width() - 6.0);
                                            let y = rr.bottom() - 3.0 - env * (rr.height() - 6.0);
                                            pts.push(egui::Pos2::new(x, y));
                                        }
                                        rp.add(egui::Shape::line(pts, Stroke::new(1.5_f32, ACCENT_TEAL)));
                                        let mut ch = false;
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Oda", "Room"),
                                            &mut slot.reverb.room_size,
                                            0.05..=0.95,
                                            AutomationTarget::FxReverbRoom { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Sönüm", "Damp"),
                                            &mut slot.reverb.damping,
                                            0.0..=0.92,
                                            AutomationTarget::FxReverbDamp { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        ch |= fx_slider(
                                            ui,
                                            lang.pick("Islak", "Wet/Dry"),
                                            &mut slot.reverb.mix,
                                            0.0..=1.0,
                                            AutomationTarget::FxReverbMix { track_idx, slot_idx },
                                            lang,
                                            &mut create_auto,
                                        );
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxReverb {
                                                track_idx,
                                                slot_idx,
                                                params: slot.reverb,
                                            });
                                        }
                                    }
                                    FxType::Compressor => {
                                        ui.add_space(4.0);
                                        // Live estimated Gain Reduction (GR) meter bar
                                        let (ml, mr) = audio.telemetry.track_peak(track_idx);
                                        let pk = ml.max(mr).max(1e-5);
                                        let pk_db = 20.0 * pk.log10();
                                        let over = (pk_db - slot.compressor.threshold_db).max(0.0);
                                        let gr_db = over * (1.0 - 1.0 / slot.compressor.ratio.max(1.0));
                                        let gr_norm = (gr_db / 18.0).clamp(0.0, 1.0);
                                        let (gr_r, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width().max(160.0), 14.0),
                                            Sense::hover(),
                                        );
                                        let gp = ui.painter();
                                        gp.rect_filled(gr_r, CornerRadius::same(2), BG_DEEP);
                                        if gr_norm > 0.01 {
                                            let gw = gr_norm * (gr_r.width() - 2.0);
                                            gp.rect_filled(
                                                egui::Rect::from_min_size(
                                                    egui::Pos2::new(gr_r.right() - 1.0 - gw, gr_r.top() + 1.0),
                                                    Vec2::new(gw, gr_r.height() - 2.0),
                                                ),
                                                CornerRadius::same(2),
                                                if gr_norm > 0.6 { ACCENT_RED } else { ACCENT_ORANGE },
                                            );
                                        }
                                        gp.text(
                                            gr_r.left_center() + egui::vec2(4.0, 0.0),
                                            egui::Align2::LEFT_CENTER,
                                            format!("GR -{gr_db:.1} dB"),
                                            egui::FontId::monospace(9.5),
                                            TEXT_PRIMARY,
                                        );
                                        let mut ch = false;
                                        ch |= fx_slider(ui, lang.pick("Eşik dB", "Thresh dB"), &mut slot.compressor.threshold_db, -48.0..=0.0, AutomationTarget::FxCompThreshold { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Oran", "Ratio"), &mut slot.compressor.ratio, 1.0..=20.0, AutomationTarget::FxCompRatio { track_idx, slot_idx }, lang, &mut create_auto);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lang.pick("Atak", "Attack"))
                                                    .size(9.5)
                                                    .color(TEXT_MUTED),
                                            );
                                            ch |= ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut slot.compressor.attack_ms,
                                                        0.5..=100.0,
                                                    )
                                                    .suffix(" ms")
                                                    .fixed_decimals(1),
                                                )
                                                .changed();
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lang.pick("Bırakma", "Release"))
                                                    .size(9.5)
                                                    .color(TEXT_MUTED),
                                            );
                                            ch |= ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut slot.compressor.release_ms,
                                                        10.0..=1000.0,
                                                    )
                                                    .suffix(" ms")
                                                    .fixed_decimals(0),
                                                )
                                                .changed();
                                        });
                                        ch |= fx_slider(ui, lang.pick("Kazanç dB", "Makeup dB"), &mut slot.compressor.makeup_db, -12.0..=24.0, AutomationTarget::FxCompMakeup { track_idx, slot_idx }, lang, &mut create_auto);
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxCompressor {
                                                track_idx,
                                                slot_idx,
                                                params: slot.compressor,
                                            });
                                        }
                                    }
                                    FxType::Saturation => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= fx_slider(ui, "Drive", &mut slot.saturation.drive, 1.0..=10.0, AutomationTarget::FxSatDrive { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Islak", "Mix"), &mut slot.saturation.mix, 0.0..=1.0, AutomationTarget::FxSatMix { track_idx, slot_idx }, lang, &mut create_auto);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lang.pick("Çıkış", "Out"))
                                                    .size(9.5)
                                                    .color(TEXT_MUTED),
                                            );
                                            ch |= ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut slot.saturation.output,
                                                        0.2..=1.5,
                                                    )
                                                    .fixed_decimals(2),
                                                )
                                                .changed();
                                        });
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxSaturation {
                                                track_idx,
                                                slot_idx,
                                                params: slot.saturation,
                                            });
                                        }
                                    }
                                    FxType::Bitcrusher => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= fx_slider(ui, "Bits", &mut slot.bitcrusher.bits, 2.0..=16.0, AutomationTarget::FxCrushBits { track_idx, slot_idx }, lang, &mut create_auto);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(lang.pick("Bölüm", "Down"))
                                                    .size(9.5)
                                                    .color(TEXT_MUTED),
                                            );
                                            ch |= ui
                                                .add(egui::Slider::new(
                                                    &mut slot.bitcrusher.downsample,
                                                    1..=32,
                                                ))
                                                .changed();
                                        });
                                        ch |= fx_slider(ui, lang.pick("Islak", "Mix"), &mut slot.bitcrusher.mix, 0.0..=1.0, AutomationTarget::FxCrushMix { track_idx, slot_idx }, lang, &mut create_auto);
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxBitcrusher {
                                                track_idx,
                                                slot_idx,
                                                params: slot.bitcrusher,
                                            });
                                        }
                                    }
                                    FxType::Chorus => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= fx_slider(ui, lang.pick("Hız Hz", "Rate Hz"), &mut slot.chorus.rate_hz, 0.1..=6.0, AutomationTarget::FxChorusRate { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Derin", "Depth"), &mut slot.chorus.depth, 0.0..=1.0, AutomationTarget::FxChorusDepth { track_idx, slot_idx }, lang, &mut create_auto);
                                        ch |= fx_slider(ui, lang.pick("Islak", "Mix"), &mut slot.chorus.mix, 0.0..=1.0, AutomationTarget::FxChorusMix { track_idx, slot_idx }, lang, &mut create_auto);
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxChorus {
                                                track_idx,
                                                slot_idx,
                                                params: slot.chorus,
                                            });
                                        }
                                    }
                                    FxType::Widener => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= fx_slider(ui, lang.pick("Genişlik", "Width"), &mut slot.widener.width, 0.0..=2.5, AutomationTarget::FxWidenerWidth { track_idx, slot_idx }, lang, &mut create_auto);
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxWidener {
                                                track_idx,
                                                slot_idx,
                                                params: slot.widener,
                                            });
                                        }
                                    }
                                    FxType::NoiseGate => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.gate.threshold_db, -60.0..=0.0).text(lang.pick("Eşik dB", "Thresh dB"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.gate.attack_ms, 0.5..=50.0).text(lang.pick("Atak ms", "Attack ms"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.gate.hold_ms, 0.0..=300.0).text(lang.pick("Tutma ms", "Hold ms"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.gate.release_ms, 10.0..=800.0).text(lang.pick("Bırakma ms", "Release ms"))).changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxGate {
                                                track_idx,
                                                slot_idx,
                                                params: slot.gate,
                                            });
                                        }
                                    }
                                    FxType::TransientShaper => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.transient.attack, -1.0..=1.0).text(lang.pick("Atak", "Attack"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.transient.sustain, -1.0..=1.0).text(lang.pick("Sustain", "Sustain"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.transient.output_gain, 0.2..=2.0).text(lang.pick("Çıkış", "Output"))).changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxTransient {
                                                track_idx,
                                                slot_idx,
                                                params: slot.transient,
                                            });
                                        }
                                    }
                                    FxType::GrossBeat => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ui.horizontal(|ui| {
                                            for (m, lbl) in [
                                                (0u8, lang.pick("Half-Time", "Half-Time")),
                                                (1u8, lang.pick("Trance Gate", "Trance Gate")),
                                                (2u8, lang.pick("Stutter", "Stutter")),
                                            ] {
                                                if ui
                                                    .selectable_label(slot.gross_beat.mode == m, lbl)
                                                    .clicked()
                                                {
                                                    slot.gross_beat.mode = m;
                                                    ch = true;
                                                }
                                            }
                                        });
                                        ch |= ui
                                            .add(
                                                egui::Slider::new(&mut slot.gross_beat.mix, 0.0..=1.0)
                                                    .text(lang.pick("Islak", "Mix")),
                                            )
                                            .changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxGrossBeat {
                                                track_idx,
                                                slot_idx,
                                                params: slot.gross_beat,
                                            });
                                        }
                                    }
                                    FxType::Phaser => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.phaser.rate_hz, 0.05..=8.0).text(lang.pick("Hız Hz", "Rate Hz"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.phaser.depth, 0.0..=1.0).text(lang.pick("Derinlik", "Depth"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.phaser.feedback, 0.0..=0.9).text(lang.pick("Geri B.", "Feedback"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.phaser.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxPhaser {
                                                track_idx,
                                                slot_idx,
                                                params: slot.phaser,
                                            });
                                        }
                                    }
                                    FxType::Flanger => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.flanger.rate_hz, 0.05..=6.0).text(lang.pick("Hız Hz", "Rate Hz"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.flanger.depth, 0.0..=1.0).text(lang.pick("Derinlik", "Depth"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.flanger.feedback, 0.0..=0.88).text(lang.pick("Geri B.", "Feedback"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.flanger.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxFlanger {
                                                track_idx,
                                                slot_idx,
                                                params: slot.flanger,
                                            });
                                        }
                                    }
                                    FxType::AutoPan => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= ui.checkbox(&mut slot.auto_pan.pan_mode, lang.pick("Pan Modu (kapalı=Tremolo)", "Pan Mode (off=Tremolo)")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.auto_pan.rate_hz, 0.1..=16.0).text(lang.pick("Hız Hz", "Rate Hz"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.auto_pan.depth, 0.0..=1.0).text(lang.pick("Derinlik", "Depth"))).changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxAutoPan {
                                                track_idx,
                                                slot_idx,
                                                params: slot.auto_pan,
                                            });
                                        }
                                    }
                                    FxType::RingMod => {
                                        ui.add_space(4.0);
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.ring_mod.freq_hz, 20.0..=4000.0).logarithmic(true).text(lang.pick("Frekans Hz", "Freq Hz"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.ring_mod.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch {
                                            audio.send(AudioCommand::UpdateFxRingMod {
                                                track_idx,
                                                slot_idx,
                                                params: slot.ring_mod,
                                            });
                                        }
                                    }
                                    FxType::SoftClipper => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.soft_clip.drive, 1.0..=8.0).text("Drive")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.soft_clip.ceiling, 0.2..=1.0).text(lang.pick("Tavan", "Ceiling"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.soft_clip.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::HardDistortion => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.hard_dist.drive, 1.0..=16.0).text("Drive")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.hard_dist.tone_hz, 400.0..=12000.0).logarithmic(true).text("Tone Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.hard_dist.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::SubHarmonic => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.sub_harm.amount, 0.0..=1.5).text(lang.pick("Miktar", "Amount"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.sub_harm.cutoff_hz, 40.0..=260.0).text("Cutoff Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.sub_harm.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::Exciter => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.exciter.freq_hz, 1500.0..=12000.0).logarithmic(true).text("Freq Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.exciter.amount, 0.0..=2.0).text(lang.pick("Miktar", "Amount"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.exciter.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::AutoFilter => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.auto_filter.sensitivity, 0.0..=2.0).text(lang.pick("Hassasiyet", "Sens"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.auto_filter.freq_hz, 80.0..=3000.0).logarithmic(true).text("Base Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.auto_filter.res, 0.6..=6.0).text("Res")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.auto_filter.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::FormantFilter => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.formant.vowel, 0.0..=4.0).text(lang.pick("Ünlü (A-E-I-O-U)", "Vowel (A-U)"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.formant.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::StereoPan => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.stereo_pan.pan, -1.0..=1.0).text("Pan")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.stereo_pan.mono_bass_hz, 20.0..=320.0).text("Mono Bass Hz")).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::HaasDelay => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.haas.delay_ms, 0.5..=40.0).text("Delay ms")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.haas.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::FreqShifter => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.freq_shift.shift_hz, -500.0..=500.0).text("Shift Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.freq_shift.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::LoFiVinyl => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.vinyl.wobble, 0.0..=1.0).text("Wobble")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.vinyl.crackle, 0.0..=1.0).text(lang.pick("Çıtırtı", "Crackle"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.vinyl.tone_hz, 800.0..=12000.0).logarithmic(true).text("Tone Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.vinyl.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::DeEsser => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.de_esser.freq_hz, 2500.0..=10000.0).text("Freq Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.de_esser.threshold_db, -40.0..=0.0).text("Thresh dB")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.de_esser.ratio, 1.0..=10.0).text("Ratio")).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::CombFilter => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.comb.freq_hz, 40.0..=2000.0).logarithmic(true).text("Freq Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.comb.feedback, -0.92..=0.92).text("Feedback")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.comb.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::Waveshaper => {
                                        let mut ch = false;
                                        ui.horizontal(|ui| {
                                            for (m, lbl) in [(0u8, "Tanh"), (1u8, "Fold"), (2u8, "Cubic")] {
                                                if ui.selectable_label(slot.waveshaper.mode == m, lbl).clicked() {
                                                    slot.waveshaper.mode = m; ch = true;
                                                }
                                            }
                                        });
                                        ch |= ui.add(egui::Slider::new(&mut slot.waveshaper.drive, 1.0..=10.0).text("Drive")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.waveshaper.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::TiltEq => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.tilt_eq.tilt_db, -12.0..=12.0).text("Tilt dB")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.tilt_eq.pivot_hz, 200.0..=4000.0).logarithmic(true).text("Pivot Hz")).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::MultibandComp => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.mb_comp.low_thresh_db, -40.0..=0.0).text("Low dB")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.mb_comp.mid_thresh_db, -40.0..=0.0).text("Mid dB")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.mb_comp.high_thresh_db, -40.0..=0.0).text("High dB")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.mb_comp.ratio, 1.0..=12.0).text("Ratio")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.mb_comp.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::PitchShifter => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.pitch_shift.semitones, -12.0..=12.0).text(lang.pick("Yarım Ton", "Semitones"))).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.pitch_shift.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::AmpSim => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.amp_sim.gain, 1.0..=12.0).text("Gain")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.amp_sim.cab_hz, 1200.0..=7500.0).logarithmic(true).text("Cab Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.amp_sim.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                    FxType::Vocoder => {
                                        let mut ch = false;
                                        ch |= ui.add(egui::Slider::new(&mut slot.vocoder.carrier_hz, 55.0..=440.0).logarithmic(true).text("Carrier Hz")).changed();
                                        ch |= ui.add(egui::Slider::new(&mut slot.vocoder.mix, 0.0..=1.0).text(lang.pick("Islak", "Mix"))).changed();
                                        if ch { audio.send(AudioCommand::UpdateFxConfig { track_idx, slot_idx, config: Box::new(*slot) }); }
                                    }
                                }
                                });
                            });
                        ui.add_space(5.0);
                    }
                    if let Some((a, b)) = swap_slots {
                        track.fx_slots.swap(a, b);
                        for s in [a, b] {
                            let cfg = &track.fx_slots[s];
                            audio.send(AudioCommand::SetFxProcessor {
                                track_idx,
                                slot_idx: s,
                                enabled: cfg.enabled,
                                processor: Box::new(FxProcessor::from_config(cfg, sample_rate)),
                            });
                        }
                    }
                });
        });
    create_auto
}

fn fx_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    target: AutomationTarget,
    lang: Lang,
    create_auto: &mut Option<AutomationTarget>,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{label:>9}"))
                .monospace()
                .size(10.0)
                .color(TEXT_SECONDARY),
        );
        let resp = ui.add_sized(
            Vec2::new(150.0, 16.0),
            egui::Slider::new(value, range).trailing_fill(true),
        );
        if resp.changed() {
            changed = true;
        }
        resp.context_menu(|ui| {
            if ui
                .button(lang.pick(
                    "Otomasyon Klibi Oluştur",
                    "Create Automation Clip",
                ))
                .clicked()
            {
                *create_auto = Some(target);
                ui.close_menu();
            }
        });
    });
    changed
}
