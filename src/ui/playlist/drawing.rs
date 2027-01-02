use super::*;

pub(super) fn brush_length_ticks(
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

pub(super) fn paint_clip_with_brush(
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

pub(super) fn gain_to_norm(gain: f32) -> f32 {
    (gain.clamp(0.0, 4.0) / 4.0).sqrt()
}

pub(super) fn norm_to_gain(norm: f32) -> f32 {
    4.0 * norm.clamp(0.0, 1.0).powi(2)
}

pub(super) fn format_gain_db(gain: f32) -> String {
    if gain <= 1e-4 {
        "-inf dB".to_string()
    } else {
        let db = linear_to_db(gain);
        format!("{db:+.1} dB")
    }
}

pub(super) fn clip_rect(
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

pub(super) fn clip_menu_btn_rect(crect: Rect) -> Rect {
    Rect::from_min_size(crect.min, Vec2::new(14.0, CLIP_HEADER_H))
}

pub(super) fn clip_wave_rect(crect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(crect.left() + 2.0, crect.top() + CLIP_HEADER_H),
        Pos2::new(crect.right() - 2.0, crect.bottom() - 2.0),
    )
}

pub(super) fn auto_point_pos(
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

pub(super) fn auto_tension_pos(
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

pub(super) fn draw_automation_curve(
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

pub(super) fn clip_fade_in_handle(crect: Rect, manual_fi_ticks: u32, px_per_tick: f32) -> Pos2 {
    let wr = clip_wave_rect(crect);
    let x = (wr.left() + manual_fi_ticks as f32 * px_per_tick).clamp(wr.left() + 4.0, wr.right() - 4.0);
    Pos2::new(x, wr.top() + 5.0)
}

pub(super) fn clip_fade_out_handle(crect: Rect, manual_fo_ticks: u32, px_per_tick: f32) -> Pos2 {
    let wr = clip_wave_rect(crect);
    let x = (wr.right() - manual_fo_ticks as f32 * px_per_tick).clamp(wr.left() + 4.0, wr.right() - 4.0);
    Pos2::new(x, wr.top() + 5.0)
}

pub(super) fn clip_gain_handle_rect(crect: Rect, gain: f32) -> Rect {
    let wr = clip_wave_rect(crect);
    let norm = gain_to_norm(gain);
    let y = wr.bottom() - norm * wr.height();
    let cx = wr.center().x;
    Rect::from_center_size(Pos2::new(cx, y.clamp(wr.top() + 3.0, wr.bottom() - 3.0)), Vec2::new(14.0, 6.0))
}

pub(super) fn draw_fade_handle(p: &egui::Painter, center: Pos2, active: bool) {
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

pub(super) fn draw_clip_fades(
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
pub(super) fn draw_clip_pattern_preview(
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
pub(super) fn draw_clip_waveform(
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
pub(super) fn rescale_content_offset(offset_ticks: u32, old_stretch: f32, new_stretch: f32) -> u32 {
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

pub(super) fn compute_edge_stretch(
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

pub(super) fn draw_stretch_tooltip(p: &egui::Painter, pos: Pos2, stretch_rate: f32) {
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

