use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::f32::consts::{PI, TAU};

pub fn paint_play(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.22, rect.height() * 0.16));
    let pts = vec![
        Pos2::new(r.left() + r.width() * 0.12, r.top()),
        Pos2::new(r.right(), r.center().y),
        Pos2::new(r.left() + r.width() * 0.12, r.bottom()),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn paint_stop(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.25, rect.height() * 0.25));
    p.rect_filled(r, CornerRadius::same(1), color);
}

pub fn paint_folder(p: &Painter, rect: Rect, open: bool, color: Color32) {
    let r = rect.shrink2(Vec2::new(1.5, 2.5));
    let tab = Rect::from_min_size(r.min, Vec2::new(r.width() * 0.44, r.height() * 0.28));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * 0.22), r.max);
    let fill = if open {
        color
    } else {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 190)
    };
    p.rect_filled(tab, CornerRadius::same(1), fill);
    p.rect_filled(body, CornerRadius::same(2), fill);
    if open {
        let flap = Rect::from_min_max(
            Pos2::new(body.left() + 1.5, body.center().y - 1.0),
            Pos2::new(body.right() - 1.0, body.bottom() - 1.0),
        );
        p.rect_filled(flap, CornerRadius::same(1), Color32::from_white_alpha(45));
    }
}

pub fn paint_chevron(p: &Painter, rect: Rect, open: bool, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.24;
    let stroke = Stroke::new(1.5_f32, color);
    if open {
        p.line_segment([Pos2::new(c.x - s, c.y - s * 0.45), Pos2::new(c.x, c.y + s * 0.65)], stroke);
        p.line_segment([Pos2::new(c.x, c.y + s * 0.65), Pos2::new(c.x + s, c.y - s * 0.45)], stroke);
    } else {
        p.line_segment([Pos2::new(c.x - s * 0.45, c.y - s), Pos2::new(c.x + s * 0.65, c.y)], stroke);
        p.line_segment([Pos2::new(c.x + s * 0.65, c.y), Pos2::new(c.x - s * 0.45, c.y + s)], stroke);
    }
}

pub fn paint_wave(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(2.0, 2.5));
    let heights = [0.42_f32, 0.92, 0.64, 0.34];
    let step = r.width() / 4.0;
    let stroke = Stroke::new(1.6_f32, color);
    for (i, &h) in heights.iter().enumerate() {
        let x = r.left() + step * (i as f32 + 0.5);
        let half = r.height() * h * 0.5;
        p.line_segment(
            [Pos2::new(x, r.center().y - half), Pos2::new(x, r.center().y + half)],
            stroke,
        );
    }
}

pub fn paint_pattern_grid(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(2.5, 2.5));
    let cell_w = (r.width() - 2.0) * 0.5;
    let cell_h = (r.height() - 2.0) * 0.5;
    for gy in 0..2 {
        for gx in 0..2 {
            let cell = Rect::from_min_size(
                Pos2::new(
                    r.left() + gx as f32 * (cell_w + 2.0),
                    r.top() + gy as f32 * (cell_h + 2.0),
                ),
                Vec2::new(cell_w, cell_h),
            );
            p.rect_filled(cell, CornerRadius::same(1), color);
        }
    }
}

pub fn paint_close_x(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::splat(rect.width().min(rect.height()) * 0.28));
    let stroke = Stroke::new(1.8_f32, color);
    p.line_segment([r.left_top(), r.right_bottom()], stroke);
    p.line_segment([r.right_top(), r.left_bottom()], stroke);
}

pub fn paint_plus(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let arm = rect.width().min(rect.height()) * 0.28;
    let stroke = Stroke::new(1.8_f32, color);
    p.line_segment([Pos2::new(c.x - arm, c.y), Pos2::new(c.x + arm, c.y)], stroke);
    p.line_segment([Pos2::new(c.x, c.y - arm), Pos2::new(c.x, c.y + arm)], stroke);
}

pub fn paint_refresh(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let radius = rect.width().min(rect.height()) * 0.30;
    let start = -PI * 0.25;
    let sweep = TAU * 0.78;
    let segs = 12;
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = start + sweep * (i as f32 / segs as f32);
        pts.push(Pos2::new(c.x + a.cos() * radius, c.y + a.sin() * radius));
    }
    p.add(egui::Shape::line(pts, Stroke::new(1.5_f32, color)));
    let tip = Pos2::new(c.x + start.cos() * radius, c.y + start.sin() * radius);
    let arrow = Stroke::new(1.5_f32, color);
    p.line_segment([tip, Pos2::new(tip.x - 3.6, tip.y - 0.5)], arrow);
    p.line_segment([tip, Pos2::new(tip.x - 0.2, tip.y + 3.6)], arrow);
}

pub fn paint_sidebar_icon(p: &Painter, rect: Rect, open: bool, color: Color32) {
    let r = rect.shrink2(Vec2::new(2.0, 3.0));
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.2_f32, color), StrokeKind::Inside);
    let div_x = r.left() + r.width() * 0.34;
    if open {
        let side = Rect::from_min_max(r.min, Pos2::new(div_x, r.bottom()));
        p.rect_filled(side.shrink(1.5), CornerRadius::same(1), color);
    }
    p.line_segment(
        [Pos2::new(div_x, r.top()), Pos2::new(div_x, r.bottom())],
        Stroke::new(1.2_f32, color),
    );
}

pub fn paint_split_icon(p: &Painter, rect: Rect, active: bool, color: Color32) {
    let r = rect.shrink2(Vec2::new(2.0, 3.0));
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.2_f32, color), StrokeKind::Inside);
    let mid_y = r.center().y;
    if active {
        let top = Rect::from_min_max(r.min, Pos2::new(r.right(), mid_y));
        p.rect_filled(top.shrink(1.5), CornerRadius::same(1), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 150));
    }
    p.line_segment(
        [Pos2::new(r.left(), mid_y), Pos2::new(r.right(), mid_y)],
        Stroke::new(1.2_f32, color),
    );
}

pub fn paint_led_dot(p: &Painter, center: Pos2, radius: f32, active: bool, color: Color32) {
    if active {
        p.circle_filled(
            center,
            radius * 1.75,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 52),
        );
        p.circle_filled(center, radius, color);
        p.circle_filled(
            Pos2::new(center.x - radius * 0.28, center.y - radius * 0.28),
            radius * 0.35,
            Color32::from_white_alpha(130),
        );
    } else {
        p.circle_filled(center, radius, color);
    }
}

pub fn paint_pencil(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::splat(rect.width().min(rect.height()) * 0.20));
    let stroke = Stroke::new(1.8_f32, color);
    p.line_segment([Pos2::new(r.left() + 2.0, r.bottom() - 2.0), Pos2::new(r.right() - 2.0, r.top() + 2.0)], stroke);
    let tip = vec![
        Pos2::new(r.left(), r.bottom()),
        Pos2::new(r.left() + 4.8, r.bottom() - 1.2),
        Pos2::new(r.left() + 1.2, r.bottom() - 4.8),
    ];
    p.add(egui::Shape::convex_polygon(tip, color, Stroke::NONE));
}

pub fn paint_brush(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::splat(rect.width().min(rect.height()) * 0.18));
    let bar = Rect::from_min_max(
        Pos2::new(r.left() + 1.0, r.top() + 1.0),
        Pos2::new(r.right() - 1.0, r.top() + r.height() * 0.44),
    );
    p.rect_filled(bar, CornerRadius::same(1), color);
    p.line_segment(
        [Pos2::new(r.center().x, bar.bottom()), Pos2::new(r.center().x, r.bottom())],
        Stroke::new(2.0_f32, color),
    );
}

pub fn paint_razor(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::splat(rect.width().min(rect.height()) * 0.18));
    // Vertical cut dashed line + slanted blade
    let cx = r.center().x;
    p.line_segment([Pos2::new(cx, r.top()), Pos2::new(cx, r.top() + 3.0)], Stroke::new(1.3_f32, color));
    p.line_segment([Pos2::new(cx, r.bottom() - 3.0), Pos2::new(cx, r.bottom())], Stroke::new(1.3_f32, color));
    p.line_segment(
        [Pos2::new(r.left(), r.bottom() - 2.0), Pos2::new(r.right(), r.top() + 2.0)],
        Stroke::new(2.0_f32, color),
    );
}

pub fn paint_marquee(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::splat(rect.width().min(rect.height()) * 0.22));
    let arm = (r.width().min(r.height()) * 0.36).max(2.5);
    let s = Stroke::new(1.4_f32, color);
    // 4 corner brackets
    p.line_segment([r.left_top(), Pos2::new(r.left() + arm, r.top())], s);
    p.line_segment([r.left_top(), Pos2::new(r.left(), r.top() + arm)], s);
    p.line_segment([r.right_top(), Pos2::new(r.right() - arm, r.top())], s);
    p.line_segment([r.right_top(), Pos2::new(r.right(), r.top() + arm)], s);
    p.line_segment([r.left_bottom(), Pos2::new(r.left() + arm, r.bottom())], s);
    p.line_segment([r.left_bottom(), Pos2::new(r.left(), r.bottom() - arm)], s);
    p.line_segment([r.right_bottom(), Pos2::new(r.right() - arm, r.bottom())], s);
    p.line_segment([r.right_bottom(), Pos2::new(r.right(), r.bottom() - arm)], s);
}

pub fn paint_mute_clip(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let rad = rect.width().min(rect.height()) * 0.28;
    p.circle_stroke(c, rad, Stroke::new(1.5_f32, color));
    let d = rad * 0.72;
    p.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x + d, c.y - d)], Stroke::new(1.6_f32, color));
}

pub fn paint_slip_arrows(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.18, rect.height() * 0.26));
    let cy = r.center().y;
    let s = Stroke::new(1.5_f32, color);
    p.line_segment([Pos2::new(r.left() + 1.0, cy), Pos2::new(r.right() - 1.0, cy)], s);
    // Left arrowhead
    p.line_segment([Pos2::new(r.left() + 1.0, cy), Pos2::new(r.left() + 4.5, cy - 3.2)], s);
    p.line_segment([Pos2::new(r.left() + 1.0, cy), Pos2::new(r.left() + 4.5, cy + 3.2)], s);
    // Right arrowhead
    p.line_segment([Pos2::new(r.right() - 1.0, cy), Pos2::new(r.right() - 4.5, cy - 3.2)], s);
    p.line_segment([Pos2::new(r.right() - 1.0, cy), Pos2::new(r.right() - 4.5, cy + 3.2)], s);
}

pub fn paint_undo(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let rad = rect.width().min(rect.height()) * 0.27;
    let s = Stroke::new(1.5_f32, color);
    let mut pts = Vec::with_capacity(9);
    for i in 0..=8 {
        let a = -PI * 0.9 + (PI * 1.15) * (i as f32 / 8.0);
        pts.push(Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad + 0.5));
    }
    let tip = pts[0];
    p.add(egui::Shape::line(pts, s));
    p.line_segment([tip, Pos2::new(tip.x + 0.5, tip.y - 3.8)], s);
    p.line_segment([tip, Pos2::new(tip.x + 4.0, tip.y + 0.6)], s);
}

pub fn paint_redo(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let rad = rect.width().min(rect.height()) * 0.27;
    let s = Stroke::new(1.5_f32, color);
    let mut pts = Vec::with_capacity(9);
    for i in 0..=8 {
        let a = -PI * 0.1 - (PI * 1.15) * (i as f32 / 8.0);
        pts.push(Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad + 0.5));
    }
    let tip = pts[0];
    p.add(egui::Shape::line(pts, s));
    p.line_segment([tip, Pos2::new(tip.x - 0.5, tip.y - 3.8)], s);
    p.line_segment([tip, Pos2::new(tip.x - 4.0, tip.y + 0.6)], s);
}

pub fn paint_clip_menu_icon(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let w = rect.width().min(rect.height()) * 0.26;
    let h = w * 0.68;
    let pts = vec![
        Pos2::new(c.x - w, c.y - h * 0.45),
        Pos2::new(c.x + w, c.y - h * 0.45),
        Pos2::new(c.x, c.y + h * 0.85),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn paint_crossfade_icon(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.20, rect.height() * 0.24));
    let s = Stroke::new(1.5_f32, color);
    let segs = 10;
    let mut rising = Vec::with_capacity(segs + 1);
    let mut falling = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let x = r.left() + t * r.width();
        let e_in = (t * std::f32::consts::FRAC_PI_2).sin();
        let e_out = (t * std::f32::consts::FRAC_PI_2).cos();
        rising.push(Pos2::new(x, r.bottom() - e_in * r.height()));
        falling.push(Pos2::new(x, r.bottom() - e_out * r.height()));
    }
    p.add(egui::Shape::line(rising, s));
    p.add(egui::Shape::line(falling, s));
}

pub fn paint_marker_flag(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.24, rect.height() * 0.18));
    let pole_x = r.left() + 1.5;
    p.line_segment(
        [Pos2::new(pole_x, r.top()), Pos2::new(pole_x, r.bottom())],
        Stroke::new(1.6_f32, color),
    );
    let flag = vec![
        Pos2::new(pole_x, r.top()),
        Pos2::new(r.right(), r.top() + r.height() * 0.28),
        Pos2::new(pole_x, r.top() + r.height() * 0.56),
    ];
    p.add(egui::Shape::convex_polygon(flag, color, Stroke::NONE));
}

pub fn paint_lock(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.18, rect.height() * 0.14));
    let body = Rect::from_min_max(
        Pos2::new(r.left(), r.top() + r.height() * 0.42),
        r.max,
    );
    p.rect_filled(body, CornerRadius::same(1), color);
    let shackle_c = Pos2::new(r.center().x, body.top() + 0.5);
    let rad = (body.width() * 0.28).max(1.5);
    let mut arc = Vec::with_capacity(7);
    for i in 0..=6 {
        let a = PI + PI * (i as f32 / 6.0);
        arc.push(Pos2::new(shackle_c.x + a.cos() * rad, shackle_c.y + a.sin() * rad));
    }
    p.add(egui::Shape::line(arc, Stroke::new(1.2_f32, color)));
}

pub fn paint_link_chain(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let w = (rect.width() * 0.28).max(2.6);
    let h = (rect.height() * 0.20).max(2.0);
    let s = Stroke::new(1.4_f32, color);
    let left_r = Rect::from_center_size(Pos2::new(c.x - w * 0.48, c.y + 0.6), Vec2::new(w * 1.35, h * 1.45));
    let right_r = Rect::from_center_size(Pos2::new(c.x + w * 0.48, c.y - 0.6), Vec2::new(w * 1.35, h * 1.45));
    p.rect_stroke(left_r, CornerRadius::same(3), s, StrokeKind::Inside);
    p.rect_stroke(right_r, CornerRadius::same(3), s, StrokeKind::Inside);
}

pub fn paint_insert_space(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.16, rect.height() * 0.22));
    let cy = r.center().y;
    let cx = r.center().x;
    let s = Stroke::new(1.4_f32, color);
    // Vertical split bars in middle
    p.line_segment([Pos2::new(cx - 1.5, r.top()), Pos2::new(cx - 1.5, r.bottom())], s);
    p.line_segment([Pos2::new(cx + 1.5, r.top()), Pos2::new(cx + 1.5, r.bottom())], s);
    // Outward left arrow
    p.line_segment([Pos2::new(cx - 1.5, cy), Pos2::new(r.left(), cy)], s);
    p.line_segment([Pos2::new(r.left(), cy), Pos2::new(r.left() + 3.0, cy - 2.8)], s);
    p.line_segment([Pos2::new(r.left(), cy), Pos2::new(r.left() + 3.0, cy + 2.8)], s);
    // Outward right arrow
    p.line_segment([Pos2::new(cx + 1.5, cy), Pos2::new(r.right(), cy)], s);
    p.line_segment([Pos2::new(r.right(), cy), Pos2::new(r.right() - 3.0, cy - 2.8)], s);
    p.line_segment([Pos2::new(r.right(), cy), Pos2::new(r.right() - 3.0, cy + 2.8)], s);
}

pub fn paint_delete_space(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.16, rect.height() * 0.22));
    let cy = r.center().y;
    let cx = r.center().x;
    let s = Stroke::new(1.4_f32, color);
    // Center seam
    p.line_segment([Pos2::new(cx, r.top()), Pos2::new(cx, r.bottom())], s);
    // Inward left arrow
    p.line_segment([Pos2::new(r.left(), cy), Pos2::new(cx - 1.8, cy)], s);
    p.line_segment([Pos2::new(cx - 1.8, cy), Pos2::new(cx - 4.5, cy - 2.6)], s);
    p.line_segment([Pos2::new(cx - 1.8, cy), Pos2::new(cx - 4.5, cy + 2.6)], s);
    // Inward right arrow
    p.line_segment([Pos2::new(r.right(), cy), Pos2::new(cx + 1.8, cy)], s);
    p.line_segment([Pos2::new(cx + 1.8, cy), Pos2::new(cx + 4.5, cy - 2.6)], s);
    p.line_segment([Pos2::new(cx + 1.8, cy), Pos2::new(cx + 4.5, cy + 2.6)], s);
}

pub fn paint_group_indent(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.26, rect.height() * 0.22));
    let s = Stroke::new(1.5_f32, color);
    let mid_y = r.center().y + 1.0;
    p.line_segment([Pos2::new(r.left(), r.top()), Pos2::new(r.left(), mid_y)], s);
    p.line_segment([Pos2::new(r.left(), mid_y), Pos2::new(r.right(), mid_y)], s);
    p.line_segment([Pos2::new(r.right(), mid_y), Pos2::new(r.right() - 2.6, mid_y - 2.4)], s);
    p.line_segment([Pos2::new(r.right(), mid_y), Pos2::new(r.right() - 2.6, mid_y + 2.4)], s);
}

pub fn paint_automation_curve(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.18, rect.height() * 0.22));
    let s = Stroke::new(1.5_f32, color);
    let pts = vec![
        Pos2::new(r.left(), r.bottom()),
        Pos2::new(r.left() + r.width() * 0.35, r.bottom() - r.height() * 0.12),
        Pos2::new(r.left() + r.width() * 0.55, r.top() + r.height() * 0.38),
        Pos2::new(r.right(), r.top()),
    ];
    p.add(egui::Shape::line(pts, s));
    p.circle_filled(Pos2::new(r.left(), r.bottom()), 2.0, color);
    p.circle_filled(Pos2::new(r.right(), r.top()), 2.0, color);
}

pub fn paint_consolidate(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.18, rect.height() * 0.18));
    let s = Stroke::new(1.4_f32, color);
    // Horizontal wave line at bottom
    let bot_y = r.bottom() - 2.0;
    p.line_segment([Pos2::new(r.left(), bot_y), Pos2::new(r.right(), bot_y)], s);
    // Downward bounce arrow
    let cx = r.center().x;
    p.line_segment([Pos2::new(cx, r.top()), Pos2::new(cx, bot_y - 2.5)], s);
    p.line_segment([Pos2::new(cx, bot_y - 2.5), Pos2::new(cx - 3.2, bot_y - 5.8)], s);
    p.line_segment([Pos2::new(cx, bot_y - 2.5), Pos2::new(cx + 3.2, bot_y - 5.8)], s);
}

pub fn paint_stretch_icon(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.14, rect.height() * 0.24));
    let cy = r.center().y;
    let cx = r.center().x;
    let s = Stroke::new(1.4_f32, color);
    // Horizontal shaft
    p.line_segment([Pos2::new(r.left(), cy), Pos2::new(r.right(), cy)], s);
    // Left arrowhead
    p.line_segment([Pos2::new(r.left(), cy), Pos2::new(r.left() + 3.2, cy - 3.0)], s);
    p.line_segment([Pos2::new(r.left(), cy), Pos2::new(r.left() + 3.2, cy + 3.0)], s);
    // Right arrowhead
    p.line_segment([Pos2::new(r.right(), cy), Pos2::new(r.right() - 3.2, cy - 3.0)], s);
    p.line_segment([Pos2::new(r.right(), cy), Pos2::new(r.right() - 3.2, cy + 3.0)], s);
    // Center vertical tick marks representing elastic audio
    let hh = (r.height() * 0.45).max(2.5);
    p.line_segment([Pos2::new(cx - 1.5, cy - hh), Pos2::new(cx - 1.5, cy + hh)], s);
    p.line_segment([Pos2::new(cx + 1.5, cy - hh), Pos2::new(cx + 1.5, cy + hh)], s);
}

pub fn paint_home(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.18, rect.height() * 0.18));
    let s = Stroke::new(1.4_f32, color);
    let mid_y = r.top() + r.height() * 0.44;
    let cx = r.center().x;
    // Roof
    p.line_segment([Pos2::new(r.left() - 1.0, mid_y), Pos2::new(cx, r.top())], s);
    p.line_segment([Pos2::new(cx, r.top()), Pos2::new(r.right() + 1.0, mid_y)], s);
    // Walls
    let body = Rect::from_min_max(
        Pos2::new(r.left() + 1.5, mid_y),
        Pos2::new(r.right() - 1.5, r.bottom()),
    );
    p.rect_stroke(body, CornerRadius::same(1), s, StrokeKind::Inside);
}

pub fn paint_clock(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let rad = (rect.width().min(rect.height()) * 0.34).max(3.0);
    let s = Stroke::new(1.3_f32, color);
    p.circle_stroke(c, rad, s);
    p.line_segment([c, Pos2::new(c.x, c.y - rad * 0.55)], s);
    p.line_segment([c, Pos2::new(c.x + rad * 0.45, c.y + rad * 0.18)], s);
}

pub fn paint_sparkle(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.36).max(3.0);
    let inner = r * 0.28;
    let pts = vec![
        Pos2::new(c.x, c.y - r),
        Pos2::new(c.x + inner, c.y - inner),
        Pos2::new(c.x + r, c.y),
        Pos2::new(c.x + inner, c.y + inner),
        Pos2::new(c.x, c.y + r),
        Pos2::new(c.x - inner, c.y + inner),
        Pos2::new(c.x - r, c.y),
        Pos2::new(c.x - inner, c.y - inner),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

pub fn paint_trash(p: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink2(Vec2::new(rect.width() * 0.24, rect.height() * 0.22));
    let s = Stroke::new(1.25_f32, color);
    let lid_y = r.top() + 2.0;
    p.line_segment([Pos2::new(r.left() - 1.0, lid_y), Pos2::new(r.right() + 1.0, lid_y)], s);
    p.line_segment([Pos2::new(r.center().x - 2.0, r.top()), Pos2::new(r.center().x + 2.0, r.top())], s);
    let body = Rect::from_min_max(Pos2::new(r.left(), lid_y + 1.5), r.max);
    p.rect_stroke(body, CornerRadius::same(1), s, StrokeKind::Inside);
}

pub fn icon_button(
    ui: &mut Ui,
    size: Vec2,
    bg: Color32,
    border: Color32,
    tooltip: &str,
    draw_fn: impl FnOnce(&Painter, Rect),
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        Color32::from_rgb(
            bg.r().saturating_add(16),
            bg.g().saturating_add(16),
            bg.b().saturating_add(18),
        )
    } else {
        bg
    };
    p.rect_filled(rect, CornerRadius::same(4), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, if resp.hovered() { Color32::from_rgb(255, 140, 42) } else { border }),
        StrokeKind::Inside,
    );
    draw_fn(p, rect);
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip)
    } else {
        resp
    }
}

/// Lerp between two RGB colors for the signature orange → amber → teal `jaM.` gradient.
#[inline]
fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = a.r() as f32 + (b.r() as f32 - a.r() as f32) * t;
    let g = a.g() as f32 + (b.g() as f32 - a.g() as f32) * t;
    let bl = a.b() as f32 + (b.b() as f32 - a.b() as f32) * t;
    Color32::from_rgb(r.round() as u8, g.round() as u8, bl.round() as u8)
}

#[inline]
fn jam_wave_color(t: f32) -> Color32 {
    let orange = Color32::from_rgb(255, 140, 42);
    let amber = Color32::from_rgb(255, 177, 59);
    let teal = Color32::from_rgb(45, 212, 191);
    if t < 0.52 {
        lerp_color(orange, amber, t / 0.52)
    } else {
        lerp_color(amber, teal, (t - 0.52) / 0.48)
    }
}

/// Vector renderer matching `assets/jam-icon.svg` (squircle + stylized waveform `M` + teal dot).
pub fn paint_jam_logo_mark(p: &Painter, rect: Rect, hovered: bool) {
    let side = rect.width().min(rect.height());
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let rounding = CornerRadius::same((side * 0.22).round().max(3.0) as u8);

    // Background dark slate fill
    p.rect_filled(sq, rounding, Color32::from_rgb(22, 26, 34));
    // Subtle inner highlight top band
    let top_band = Rect::from_min_max(
        sq.min + egui::vec2(side * 0.08, side * 0.06),
        Pos2::new(sq.right() - side * 0.08, sq.top() + side * 0.46),
    );
    p.rect_filled(
        top_band,
        CornerRadius::same((side * 0.16).round().max(2.0) as u8),
        Color32::from_white_alpha(7),
    );

    // Hairline glowing border
    let border_col = if hovered {
        Color32::from_rgb(45, 212, 191)
    } else {
        Color32::from_rgb(255, 140, 42)
    };
    p.rect_stroke(
        sq,
        rounding,
        Stroke::new((side * 0.042).max(1.0), Color32::from_rgba_unmultiplied(border_col.r(), border_col.g(), border_col.b(), if hovered { 235 } else { 180 })),
        StrokeKind::Inside,
    );

    // Stylized waveform M path matching jam-icon.svg coordinates (normalized 0..1 inside squircle)
    let map = |nx: f32, ny: f32| Pos2::new(sq.left() + nx * side, sq.top() + ny * side);
    let pts = [
        map(0.22, 0.70),
        map(0.22, 0.36),
        map(0.32, 0.30),
        map(0.50, 0.52),
        map(0.68, 0.30),
        map(0.78, 0.36),
        map(0.78, 0.70),
    ];
    let sw = (side * 0.098).max(1.8);
    // Draw rounded joints + gradient segments
    for i in 0..pts.len() - 1 {
        let t = (i as f32 + 0.5) / (pts.len() - 1) as f32;
        let col = jam_wave_color(t);
        p.line_segment([pts[i], pts[i + 1]], Stroke::new(sw, col));
        p.circle_filled(pts[i], sw * 0.5, col);
    }
    p.circle_filled(*pts.last().unwrap(), sw * 0.5, jam_wave_color(1.0));

    // Center teal playhead bar
    let bar_x = sq.left() + 0.50 * side;
    p.line_segment(
        [
            Pos2::new(bar_x, sq.top() + 0.67 * side),
            Pos2::new(bar_x, sq.top() + 0.76 * side),
        ],
        Stroke::new((side * 0.052).max(1.2), Color32::from_rgb(45, 212, 191)),
    );
    p.circle_filled(map(0.50, 0.67), (side * 0.026).max(0.6), Color32::from_rgb(45, 212, 191));
    p.circle_filled(map(0.50, 0.76), (side * 0.026).max(0.6), Color32::from_rgb(45, 212, 191));
}

/// Full horizontal `jaM.` brand mark + bold wordmark matching `assets/jam-logo.svg`.
pub fn paint_jam_wordmark(p: &Painter, rect: Rect, hovered: bool) {
    let h = rect.height();
    let mark_rect = Rect::from_min_size(rect.min, Vec2::splat(h));
    paint_jam_logo_mark(p, mark_rect, hovered);

    let text_x = mark_rect.right() + h * 0.24;
    let font_size = h * 0.62;
    let font_id = egui::FontId::proportional(font_size);
    let cy = rect.center().y;

    let ja_galley = p.layout_no_wrap(
        "ja".to_string(),
        font_id.clone(),
        Color32::from_rgb(238, 242, 248),
    );
    let ja_w = ja_galley.size().x;
    p.galley(Pos2::new(text_x, cy - ja_galley.size().y * 0.5), ja_galley, Color32::from_rgb(238, 242, 248));

    let m_galley = p.layout_no_wrap(
        "M".to_string(),
        font_id,
        Color32::from_rgb(255, 140, 42),
    );
    let m_w = m_galley.size().x;
    let m_h = m_galley.size().y;
    p.galley(Pos2::new(text_x + ja_w, cy - m_h * 0.5), m_galley, Color32::from_rgb(255, 140, 42));

    // Signature teal period dot
    let dot_r = (h * 0.085).max(1.8);
    p.circle_filled(
        Pos2::new(text_x + ja_w + m_w + dot_r * 1.45, cy + m_h * 0.22),
        dot_r,
        Color32::from_rgb(45, 212, 191),
    );
}

#[inline]
fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let denom = abx * abx + aby * aby;
    let t = if denom > 1e-6 {
        ((apx * abx + apy * aby) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Zero-dependency 64×64 RGBA window icon matching `assets/jam-icon.svg` for Wayland/X11 taskbars.
pub fn build_window_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let segs: [(f32, f32, f32, f32); 6] = [
        (0.22, 0.70, 0.22, 0.36),
        (0.22, 0.36, 0.32, 0.30),
        (0.32, 0.30, 0.50, 0.52),
        (0.50, 0.52, 0.68, 0.30),
        (0.68, 0.30, 0.78, 0.36),
        (0.78, 0.36, 0.78, 0.70),
    ];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 + 0.5) / SIZE as f32;
            let v = (y as f32 + 0.5) / SIZE as f32;

            // Rounded-rect SDF centered at (0.5, 0.5)
            let half = 0.45;
            let rad = 0.19;
            let dx = (u - 0.5).abs() - (half - rad);
            let dy = (v - 0.5).abs() - (half - rad);
            let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - rad;
            let alpha = (1.0 - (outside * SIZE as f32 + 0.5)).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }

            // Dark slate diagonal gradient background
            let gt = ((u + v) * 0.5).clamp(0.0, 1.0);
            let mut col = lerp_color(Color32::from_rgb(34, 39, 49), Color32::from_rgb(17, 20, 26), gt);

            // Subtle orange→teal rim border
            let border_dist = outside.abs();
            let border_a = (1.0 - (border_dist * SIZE as f32 - 0.3)).clamp(0.0, 1.0) * 0.85;
            if border_a > 0.0 {
                let rim = lerp_color(Color32::from_rgb(255, 140, 42), Color32::from_rgb(45, 212, 191), gt);
                col = lerp_color(col, rim, border_a);
            }

            // Waveform M SDF
            let mut min_d = f32::MAX;
            for &(ax, ay, bx, by) in &segs {
                let d = dist_to_segment(u, v, ax, ay, bx, by);
                if d < min_d {
                    min_d = d;
                }
            }
            let wave_half = 0.048;
            let wave_a = (1.0 - ((min_d - wave_half) * SIZE as f32 + 0.5)).clamp(0.0, 1.0);
            if wave_a > 0.0 {
                let wt = ((u - 0.22) / (0.78 - 0.22)).clamp(0.0, 1.0);
                col = lerp_color(col, jam_wave_color(wt), wave_a);
            }

            // Center teal playhead bar
            let bar_d = dist_to_segment(u, v, 0.50, 0.67, 0.50, 0.76);
            let bar_a = (1.0 - ((bar_d - 0.026) * SIZE as f32 + 0.5)).clamp(0.0, 1.0);
            if bar_a > 0.0 {
                col = lerp_color(col, Color32::from_rgb(45, 212, 191), bar_a);
            }

            // Signature teal period dot
            let dot_d = ((u - 0.79).powi(2) + (v - 0.78).powi(2)).sqrt();
            let dot_a = (1.0 - ((dot_d - 0.036) * SIZE as f32 + 0.5)).clamp(0.0, 1.0);
            if dot_a > 0.0 {
                col = lerp_color(col, Color32::from_rgb(45, 212, 191), dot_a);
            }

            let idx = (y * SIZE + x) * 4;
            rgba[idx] = col.r();
            rgba[idx + 1] = col.g();
            rgba[idx + 2] = col.b();
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}
