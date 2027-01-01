use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextStyle, Vec2, Visuals,
};
use std::f32::consts::PI;
use std::path::Path;
use std::sync::Arc;

pub const BG_DEEP: Color32 = Color32::from_rgb(19, 22, 28);
pub const BG_DARK: Color32 = Color32::from_rgb(26, 30, 38);
pub const BG_PANEL: Color32 = Color32::from_rgb(34, 39, 49);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(44, 51, 64);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(58, 67, 84);

pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(255, 140, 42);
pub const ACCENT_TEAL: Color32 = Color32::from_rgb(45, 212, 191);
pub const ACCENT_RED: Color32 = Color32::from_rgb(239, 68, 68);
pub const ACCENT_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 242, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(165, 177, 196);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(112, 124, 144);

// FL Studio-inspired subtle 4-step pad grouping (slate vs muted warm burgundy)
pub const STEP_GROUP_A: Color32 = Color32::from_rgb(46, 52, 66);
pub const STEP_GROUP_B: Color32 = Color32::from_rgb(65, 50, 58);

const PROPORTIONAL_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
];

const MONO_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "C:\\Windows\\Fonts\\consola.ttf",
];

/// Loads a static Linux system TTF font file (avoiding variable `[wght]` fonts).
pub fn load_system_font_bytes(candidates: &[&str], fc_query: &str) -> Option<(String, Vec<u8>)> {
    for path_str in candidates {
        let p = Path::new(path_str);
        if p.is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                return Some(((*path_str).to_string(), bytes));
            }
        }
    }
    // Fallback to fc-match once at startup only
    if let Ok(out) = std::process::Command::new("fc-match")
        .args([fc_query, "--format=%{file}"])
        .output()
    {
        if out.status.success() {
            let found = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !found.is_empty() && !found.contains('[') && Path::new(&found).is_file() {
                if let Ok(bytes) = std::fs::read(&found) {
                    return Some((found, bytes));
                }
            }
        }
    }
    None
}

fn install_system_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut changed = false;

    if let Some((_path, bytes)) =
        load_system_font_bytes(PROPORTIONAL_FONT_CANDIDATES, "sans-serif")
    {
        fonts
            .font_data
            .insert("sys_sans".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "sys_sans".to_owned());
        changed = true;
    }

    if let Some((_path, bytes)) = load_system_font_bytes(MONO_FONT_CANDIDATES, "monospace") {
        fonts
            .font_data
            .insert("sys_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "sys_mono".to_owned());
        changed = true;
    }

    if changed {
        ctx.set_fonts(fonts);
    }
}

pub fn apply_jam_theme(ctx: &Context) {
    install_system_fonts(ctx);

    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = BG_DARK;
    visuals.faint_bg_color = BG_PANEL;
    visuals.extreme_bg_color = BG_DEEP;
    visuals.code_bg_color = BG_DEEP;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.window_corner_radius = CornerRadius::same(7);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(255, 140, 42, 72);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_ORANGE);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(56, 64, 80);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 64, 80);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_ORANGE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

    visuals.widgets.active.bg_fill = Color32::from_rgb(68, 78, 96);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(68, 78, 96);
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT_ORANGE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.interact_size = Vec2::new(28.0, 22.0);
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(12.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(16.0));
    ctx.set_style(style);
}

/// Segmented stereo horizontal LED peak meter.
pub fn draw_horizontal_peak_meter(ui: &mut egui::Ui, left: f32, right: f32, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), BG_DEEP);

    let segs = 18usize;
    let gap = 1.5_f32;
    let inner_w = (rect.width() - 4.0).max(8.0);
    let seg_w = ((inner_w - gap * (segs as f32 - 1.0)) / segs as f32).max(1.5);
    let half_h = ((rect.height() - 5.0) * 0.5).max(2.0);

    let draw_row = |y: f32, val: f32| {
        let level = val.clamp(0.0, 1.0);
        for i in 0..segs {
            let frac = (i + 1) as f32 / segs as f32;
            let lit = level >= frac - 0.03;
            let color = if frac > 0.90 {
                if lit { ACCENT_RED } else { Color32::from_rgb(56, 26, 28) }
            } else if frac > 0.70 {
                if lit { ACCENT_AMBER } else { Color32::from_rgb(58, 44, 22) }
            } else if lit {
                ACCENT_GREEN
            } else {
                Color32::from_rgb(24, 42, 34)
            };
            let x = rect.left() + 2.0 + i as f32 * (seg_w + gap);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(seg_w, half_h)),
                CornerRadius::same(1),
                color,
            );
        }
    };

    draw_row(rect.top() + 2.0, left);
    draw_row(rect.top() + 3.0 + half_h, right);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
}

/// Segmented stereo vertical LED peak meter.
pub fn draw_vertical_peak_meter(ui: &mut egui::Ui, left: f32, right: f32, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), BG_DEEP);

    let segs = 18usize;
    let gap = 1.5_f32;
    let inner_h = (rect.height() - 4.0).max(16.0);
    let seg_h = ((inner_h - gap * (segs as f32 - 1.0)) / segs as f32).max(1.5);
    let half_w = ((rect.width() - 5.0) * 0.5).max(2.0);

    let draw_col = |x: f32, val: f32| {
        let level = val.clamp(0.0, 1.0);
        for i in 0..segs {
            let frac = (i + 1) as f32 / segs as f32;
            let lit = level >= frac - 0.03;
            let color = if frac > 0.90 {
                if lit { ACCENT_RED } else { Color32::from_rgb(56, 26, 28) }
            } else if frac > 0.70 {
                if lit { ACCENT_AMBER } else { Color32::from_rgb(58, 44, 22) }
            } else if lit {
                ACCENT_GREEN
            } else {
                Color32::from_rgb(24, 42, 34)
            };
            let y = rect.bottom() - 2.0 - (i as f32 + 1.0) * seg_h - i as f32 * gap;
            p.rect_filled(
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(half_w, seg_h)),
                CornerRadius::same(1),
                color,
            );
        }
    };

    draw_col(rect.left() + 2.0, left);
    draw_col(rect.left() + 3.0 + half_w, right);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
}

fn draw_arc_polyline(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    a0: f32,
    a1: f32,
    stroke: Stroke,
) {
    let span = (a1 - a0).abs();
    if span < 0.02 {
        return;
    }
    let steps = ((span / 0.14).ceil() as usize).clamp(4, 28);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let ang = a0 + (a1 - a0) * (i as f32 / steps as f32);
        pts.push(Pos2::new(center.x + ang.cos() * radius, center.y + ang.sin() * radius));
    }
    p.add(egui::Shape::line(pts, stroke));
}

/// Hardware-style rotary knob with 270° colored progress arc (supports bipolar center-zero mode).
#[allow(clippy::too_many_arguments)]
pub fn rotary_knob_ex(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_value: f32,
    size: f32,
    bipolar: bool,
    accent: Color32,
    tooltip: &str,
) -> bool {
    rotary_knob_ex_resp(ui, value, range, default_value, size, bipolar, accent, tooltip).0
}

/// Same as `rotary_knob_ex`, but also returns the underlying `egui::Response` (e.g. for context menus).
#[allow(clippy::too_many_arguments)]
pub fn rotary_knob_ex_resp(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_value: f32,
    size: f32,
    bipolar: bool,
    accent: Color32,
    tooltip: &str,
) -> (bool, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    let mut changed = false;

    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(1e-6);

    if response.double_clicked() {
        if (*value - default_value).abs() > 1e-5 {
            *value = default_value;
            changed = true;
        }
    } else if response.dragged() {
        let delta = -response.drag_delta().y * 0.006 * span;
        let next = (*value + delta).clamp(min, max);
        if (next - *value).abs() > 1e-6 {
            *value = next;
            changed = true;
        }
    }

    let norm = ((*value - min) / span).clamp(0.0, 1.0);
    let center = rect.center();
    let outer_r = size * 0.44;
    let body_r = size * 0.34;
    let p = ui.painter();

    let start_ang = 0.75 * PI;
    let end_ang = 2.25 * PI;
    let cur_ang = start_ang + norm * (end_ang - start_ang);

    // Background track arc
    draw_arc_polyline(
        p,
        center,
        outer_r,
        start_ang,
        end_ang,
        Stroke::new(2.2_f32, Color32::from_rgb(48, 55, 68)),
    );

    // Active value arc (bipolar draws from 12 o'clock)
    let arc_col = if response.hovered() || response.dragged() {
        Color32::from_rgb(
            accent.r().saturating_add(25),
            accent.g().saturating_add(25),
            accent.b().saturating_add(25),
        )
    } else {
        accent
    };
    if bipolar {
        let mid_ang = 1.5 * PI;
        draw_arc_polyline(p, center, outer_r, mid_ang, cur_ang, Stroke::new(2.4_f32, arc_col));
    } else {
        draw_arc_polyline(p, center, outer_r, start_ang, cur_ang, Stroke::new(2.4_f32, arc_col));
    }

    // Metallic recessed dial cap
    p.circle_filled(center, body_r, BG_DEEP);
    p.circle_stroke(
        center,
        body_r,
        Stroke::new(
            1.2_f32,
            if response.hovered() || response.dragged() {
                arc_col
            } else {
                BORDER_SUBTLE
            },
        ),
    );

    // Pointer notch
    let inner = Pos2::new(
        center.x + cur_ang.cos() * (body_r * 0.25),
        center.y + cur_ang.sin() * (body_r * 0.25),
    );
    let outer = Pos2::new(
        center.x + cur_ang.cos() * (body_r * 0.88),
        center.y + cur_ang.sin() * (body_r * 0.88),
    );
    p.line_segment([inner, outer], Stroke::new(2.0_f32, arc_col));

    let response = if !tooltip.is_empty() {
        response.on_hover_text(tooltip)
    } else {
        response
    };
    (changed, response)
}

/// Studio-style vertical column: label -> 34px arc knob -> monospace value readout.
#[allow(clippy::too_many_arguments)]
pub fn labeled_knob(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_value: f32,
    bipolar: bool,
    accent: Color32,
    fmt_val: impl FnOnce(f32) -> String,
) -> bool {
    let mut changed = false;
    let value_text = fmt_val(*value);
    ui.allocate_ui_with_layout(
        Vec2::new(66.0, 68.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(label).size(10.5).color(TEXT_SECONDARY));
            if rotary_knob_ex(ui, value, range, default_value, 34.0, bipolar, accent, label) {
                changed = true;
            }
            ui.label(
                RichText::new(value_text)
                    .monospace()
                    .size(10.5)
                    .color(TEXT_PRIMARY),
            );
        },
    );
    changed
}

/// Compact ADSR envelope graph preview for the PolySynth inspector.
pub fn draw_adsr_preview(
    ui: &mut egui::Ui,
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), BG_DEEP);
    let inner = rect.shrink2(Vec2::new(6.0, 6.0));

    let a_w = (attack.clamp(0.002, 0.8) / 0.8) * 0.28 + 0.05;
    let d_w = (decay.clamp(0.01, 1.5) / 1.5) * 0.26 + 0.06;
    let s_w = 0.20_f32;
    let r_w = (release.clamp(0.02, 2.0) / 2.0) * 0.26 + 0.06;
    let total = a_w + d_w + s_w + r_w;

    let x0 = inner.left();
    let x1 = x0 + (a_w / total) * inner.width();
    let x2 = x1 + (d_w / total) * inner.width();
    let x3 = x2 + (s_w / total) * inner.width();
    let x4 = inner.right();

    let y_bot = inner.bottom();
    let y_top = inner.top();
    let y_sus = y_bot - sustain.clamp(0.0, 1.0) * inner.height();

    let pts = vec![
        Pos2::new(x0, y_bot),
        Pos2::new(x1, y_top),
        Pos2::new(x2, y_sus),
        Pos2::new(x3, y_sus),
        Pos2::new(x4, y_bot),
    ];

    p.add(egui::Shape::line(
        pts.clone(),
        Stroke::new(4.0_f32, Color32::from_rgba_unmultiplied(45, 212, 191, 48)),
    ));
    p.add(egui::Shape::line(pts, Stroke::new(1.8_f32, ACCENT_TEAL)));
    p.circle_filled(Pos2::new(x1, y_top), 2.5, ACCENT_ORANGE);
    p.circle_filled(Pos2::new(x2, y_sus), 2.5, ACCENT_ORANGE);

    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
}

pub fn badge_label(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let pad = Vec2::new(7.0, 3.0);
    let (rect, _) = ui.allocate_exact_size(galley.size() + pad * 2.0, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    ui.painter().galley(rect.min + pad, galley, fg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_linux_system_font_for_turkish_glyphs() {
        let sans = load_system_font_bytes(PROPORTIONAL_FONT_CANDIDATES, "sans-serif");
        assert!(sans.is_some(), "Expected a static system sans-serif TTF font");
        let (path, bytes) = sans.unwrap();
        assert!(!bytes.is_empty(), "Loaded empty font from {path}");
        assert!(!path.contains('['), "Should not select a variable font: {path}");

        let mono = load_system_font_bytes(MONO_FONT_CANDIDATES, "monospace");
        assert!(mono.is_some(), "Expected a static system monospace TTF font");
    }
}
