use crate::i18n::Lang;
use crate::model::demos::DemoId;
use crate::ui::icons::{
    icon_button, paint_clock, paint_close_x, paint_folder, paint_play, paint_plus, paint_sparkle,
    paint_trash,
};
use crate::ui::theme::{
    ACCENT_GREEN, ACCENT_ORANGE, ACCENT_RED, ACCENT_TEAL, BG_DARK, BG_DEEP, BG_ELEVATED, BG_PANEL,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Default)]
pub struct WelcomeAction {
    pub new_project: bool,
    pub open_project_dialog: bool,
    pub resume_autosave: bool,
    pub open_recent: Option<PathBuf>,
    pub remove_recent: Option<PathBuf>,
    pub clear_recent: bool,
    pub load_demo: Option<DemoId>,
    pub back_to_workspace: bool,
    pub settings_changed: bool,
}

pub fn show_welcome(
    ctx: &egui::Context,
    lang: &mut Lang,
    show_on_startup: &mut bool,
    recent_projects: &[PathBuf],
    has_autosave: bool,
    can_return_to_workspace: bool,
) -> WelcomeAction {
    let mut action = WelcomeAction::default();
    let l = *lang;

    egui::CentralPanel::default()
        .frame(Frame::new().fill(BG_DARK))
        .show(ctx, |ui| {
            let avail = ui.available_size();
            let card_w = (avail.x - 48.0).clamp(640.0, 1080.0);
            let card_h = (avail.y - 40.0).clamp(440.0, 740.0);

            ui.vertical_centered(|ui| {
                let top_pad = ((avail.y - card_h) * 0.42).max(12.0);
                ui.add_space(top_pad);

                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(card_w - 44.0);
                        ui.set_min_height(card_h - 44.0);

                        // --- HEADER ---
                        ui.horizontal(|ui| {
                            let (logo_r, _) =
                                ui.allocate_exact_size(Vec2::new(136.0, 42.0), Sense::hover());
                            crate::ui::icons::paint_jam_wordmark(ui.painter(), logo_r, false);

                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(l.pick("Hoş Geldin", "Welcome"))
                                        .size(16.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if can_return_to_workspace
                                    && ui
                                        .add_sized(
                                            Vec2::new(142.0, 28.0),
                                            egui::Button::new(
                                                RichText::new(l.pick(
                                                    "Projeye Dön",
                                                    "Back to Project",
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(BG_DEEP),
                                            )
                                            .fill(ACCENT_TEAL),
                                        )
                                        .clicked()
                                {
                                    action.back_to_workspace = true;
                                }

                                ui.add_space(6.0);
                                let en_active = *lang == Lang::En;
                                if ui
                                    .add_sized(
                                        Vec2::new(32.0, 26.0),
                                        egui::Button::new(
                                            RichText::new("EN").size(10.5).strong().color(
                                                if en_active { BG_DEEP } else { TEXT_SECONDARY },
                                            ),
                                        )
                                        .fill(if en_active { ACCENT_ORANGE } else { BG_ELEVATED }),
                                    )
                                    .clicked()
                                {
                                    *lang = Lang::En;
                                    action.settings_changed = true;
                                }
                                let tr_active = *lang == Lang::Tr;
                                if ui
                                    .add_sized(
                                        Vec2::new(32.0, 26.0),
                                        egui::Button::new(
                                            RichText::new("TR").size(10.5).strong().color(
                                                if tr_active { BG_DEEP } else { TEXT_SECONDARY },
                                            ),
                                        )
                                        .fill(if tr_active { ACCENT_ORANGE } else { BG_ELEVATED }),
                                    )
                                    .clicked()
                                {
                                    *lang = Lang::Tr;
                                    action.settings_changed = true;
                                }
                            });
                        });

                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(14.0);

                        // --- 2-COLUMN DASHBOARD ---
                        let body_h = (card_h - 178.0).max(280.0);
                        let inner_w = ui.available_width();
                        let left_w = (inner_w * 0.44).clamp(260.0, 440.0);
                        let right_w = (inner_w - left_w - 22.0).max(280.0);

                        ui.horizontal_top(|ui| {
                            // LEFT COLUMN: Quick Actions + Recent Projects
                            ui.allocate_ui_with_layout(
                                Vec2::new(left_w, body_h),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.label(
                                        RichText::new(l.pick("HIZLI BAŞLAT", "QUICK ACTIONS"))
                                            .size(11.0)
                                            .strong()
                                            .color(ACCENT_ORANGE),
                                    );
                                    ui.add_space(6.0);

                                    if quick_action_card(
                                        ui,
                                        left_w,
                                        ACCENT_ORANGE,
                                        l.pick("Yeni Boş Proje", "New Empty Project"),
                                        l.pick(
                                            "Temiz çalışma alanıyla sıfırdan başla",
                                            "Start fresh with a clean workspace",
                                        ),
                                        |p, r, c| paint_plus(p, r, c),
                                    ) {
                                        action.new_project = true;
                                    }
                                    ui.add_space(6.0);

                                    if quick_action_card(
                                        ui,
                                        left_w,
                                        ACCENT_TEAL,
                                        l.pick("Proje Aç (.jam)", "Open Project (.jam)"),
                                        l.pick(
                                            "Bilgisayardan kayıtlı .jam dosyası yükle",
                                            "Browse and load a saved .jam file",
                                        ),
                                        |p, r, c| paint_folder(p, r, false, c),
                                    ) {
                                        action.open_project_dialog = true;
                                    }
                                    ui.add_space(6.0);

                                    if has_autosave {
                                        if quick_action_card(
                                            ui,
                                            left_w,
                                            ACCENT_GREEN,
                                            l.pick(
                                                "Son Oturuma Devam Et",
                                                "Resume Last Session",
                                            ),
                                            l.pick(
                                                "Otomatik yedekten (autosave.jam) yükle",
                                                "Restore from autosave.jam immediately",
                                            ),
                                            |p, r, c| paint_play(p, r, c),
                                        ) {
                                            action.resume_autosave = true;
                                        }
                                        ui.add_space(6.0);
                                    }

                                    ui.add_space(10.0);

                                    // Recent Projects Header
                                    ui.horizontal(|ui| {
                                        let (clk_r, _) = ui.allocate_exact_size(
                                            Vec2::splat(14.0),
                                            Sense::hover(),
                                        );
                                        paint_clock(ui.painter(), clk_r, TEXT_MUTED);
                                        ui.label(
                                            RichText::new(l.pick(
                                                "SON PROJELER",
                                                "RECENT PROJECTS",
                                            ))
                                            .size(11.0)
                                            .strong()
                                            .color(TEXT_SECONDARY),
                                        );
                                        if !recent_projects.is_empty() {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if icon_button(
                                                        ui,
                                                        Vec2::new(22.0, 20.0),
                                                        BG_ELEVATED,
                                                        BORDER_SUBTLE,
                                                        l.pick(
                                                            "Son projeleri temizle",
                                                            "Clear recent projects",
                                                        ),
                                                        |p, r| paint_trash(p, r, TEXT_MUTED),
                                                    )
                                                    .clicked()
                                                    {
                                                        action.clear_recent = true;
                                                    }
                                                },
                                            );
                                        }
                                    });
                                    ui.add_space(4.0);

                                    Frame::new()
                                        .fill(BG_DEEP)
                                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(6))
                                        .show(ui, |ui| {
                                            ui.set_width(left_w - 14.0);
                                            let list_h = ui.available_height().max(110.0);
                                            egui::ScrollArea::vertical()
                                                .id_salt("welcome_recent_scroll")
                                                .max_height(list_h)
                                                .show(ui, |ui| {
                                                    if recent_projects.is_empty() {
                                                        ui.add_space(16.0);
                                                        ui.vertical_centered(|ui| {
                                                            ui.label(
                                                                RichText::new(l.pick(
                                                                    "Henüz açılmış proje yok.",
                                                                    "No recent projects yet.",
                                                                ))
                                                                .size(11.0)
                                                                .color(TEXT_MUTED),
                                                            );
                                                        });
                                                        ui.add_space(16.0);
                                                    } else {
                                                        for path in recent_projects {
                                                            let exists = path.exists();
                                                            let fname = path
                                                                .file_name()
                                                                .map(|s| s.to_string_lossy().to_string())
                                                                .unwrap_or_else(|| "project.jam".to_string());
                                                            let dir_txt = truncate_dir(
                                                                path.parent(),
                                                                32,
                                                            );
                                                            let mod_txt = format_modified(path, l);

                                                            let row_bg = if exists {
                                                                BG_ELEVATED
                                                            } else {
                                                                Color32::from_rgb(38, 28, 30)
                                                            };
                                                            Frame::new()
                                                                .fill(row_bg)
                                                                .stroke(Stroke::new(
                                                                    1.0_f32,
                                                                    if exists {
                                                                        BORDER_SUBTLE
                                                                    } else {
                                                                        ACCENT_RED
                                                                    },
                                                                ))
                                                                .corner_radius(CornerRadius::same(4))
                                                                .inner_margin(Margin::symmetric(8, 5))
                                                                .show(ui, |ui| {
                                                                    ui.horizontal(|ui| {
                                                                        let clickable_w =
                                                                            (ui.available_width() - 26.0)
                                                                                .max(80.0);
                                                                        let (r, resp) = ui.allocate_exact_size(
                                                                            Vec2::new(clickable_w, 30.0),
                                                                            Sense::click(),
                                                                        );
                                                                        ui.painter().text(
                                                                            egui::pos2(r.left(), r.top() + 8.0),
                                                                            egui::Align2::LEFT_CENTER,
                                                                            &fname,
                                                                            egui::FontId::proportional(11.5),
                                                                            if exists {
                                                                                TEXT_PRIMARY
                                                                            } else {
                                                                                ACCENT_RED
                                                                            },
                                                                        );
                                                                        let sub = if exists {
                                                                            format!("{dir_txt}  •  {mod_txt}")
                                                                        } else {
                                                                            format!(
                                                                                "{}  •  {dir_txt}",
                                                                                l.pick("Eksik dosya", "Missing file")
                                                                            )
                                                                        };
                                                                        ui.painter().text(
                                                                            egui::pos2(r.left(), r.top() + 23.0),
                                                                            egui::Align2::LEFT_CENTER,
                                                                            sub,
                                                                            egui::FontId::proportional(9.5),
                                                                            TEXT_MUTED,
                                                                        );
                                                                        if resp.hovered() && exists {
                                                                            ui.ctx().set_cursor_icon(
                                                                                egui::CursorIcon::PointingHand,
                                                                            );
                                                                        }
                                                                        if resp.clicked() && exists {
                                                                            action.open_recent =
                                                                                Some(path.clone());
                                                                        }

                                                                        if icon_button(
                                                                            ui,
                                                                            Vec2::new(20.0, 20.0),
                                                                            BG_DEEP,
                                                                            BORDER_SUBTLE,
                                                                            l.pick("Listeden kaldır", "Remove from list"),
                                                                            |p, rr| paint_close_x(p, rr, TEXT_MUTED),
                                                                        )
                                                                        .clicked()
                                                                        {
                                                                            action.remove_recent =
                                                                                Some(path.clone());
                                                                        }
                                                                    });
                                                                });
                                                            ui.add_space(4.0);
                                                        }
                                                    }
                                                });
                                        });
                                },
                            );

                            ui.add_space(20.0);

                            // RIGHT COLUMN: 5 Built-in Procedural Demo Projects
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, body_h),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        let (sp_r, _) = ui.allocate_exact_size(
                                            Vec2::splat(14.0),
                                            Sense::hover(),
                                        );
                                        paint_sparkle(ui.painter(), sp_r, ACCENT_TEAL);
                                        ui.label(
                                            RichText::new(l.pick(
                                                "HAZIR DEMO PROJELER (5)",
                                                "BUILT-IN DEMO PROJECTS (5)",
                                            ))
                                            .size(11.0)
                                            .strong()
                                            .color(ACCENT_TEAL),
                                        );
                                    });
                                    ui.add_space(6.0);

                                    let accents = [
                                        ACCENT_ORANGE,
                                        Color32::from_rgb(234, 179, 8),
                                        ACCENT_RED,
                                        Color32::from_rgb(167, 139, 250),
                                        ACCENT_TEAL,
                                    ];

                                    for (idx, demo) in DemoId::ALL.iter().enumerate() {
                                        let accent = accents[idx % accents.len()];
                                        if demo_card(
                                            ui,
                                            right_w,
                                            accent,
                                            l.demo_title(*demo),
                                            l.demo_genre(*demo),
                                            demo.bpm(),
                                            l.demo_desc(*demo),
                                        ) {
                                            action.load_demo = Some(*demo);
                                        }
                                        ui.add_space(8.0);
                                    }
                                },
                            );
                        });

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(8.0);

                        // --- FOOTER ---
                        ui.horizontal(|ui| {
                            if ui
                                .checkbox(
                                    show_on_startup,
                                    RichText::new(l.pick(
                                        "Açılışta bu ekranı göster",
                                        "Show this screen on startup",
                                    ))
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                                )
                                .changed()
                            {
                                action.settings_changed = true;
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(l.pick(
                                        "İpucu: İstediğin zaman üstteki jaM. logosuna tıklayarak geri dönebilirsin.",
                                        "Tip: Click the jaM. logo in the transport bar anytime to reopen.",
                                    ))
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                                );
                            });
                        });
                    });
            });
        });

    action
}

fn quick_action_card(
    ui: &mut egui::Ui,
    width: f32,
    accent: Color32,
    title: &str,
    subtitle: &str,
    draw_icon: impl FnOnce(&egui::Painter, egui::Rect, Color32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(38, 44, 54)
    } else {
        BG_ELEVATED
    };
    let border = if resp.hovered() { accent } else { BORDER_SUBTLE };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let icon_box = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 10.0, rect.center().y - 14.0),
        Vec2::splat(28.0),
    );
    p.rect_filled(
        icon_box,
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36),
    );
    draw_icon(p, icon_box.shrink(4.0), accent);

    p.text(
        egui::pos2(icon_box.right() + 10.0, rect.top() + 18.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.5),
        TEXT_PRIMARY,
    );
    p.text(
        egui::pos2(icon_box.right() + 10.0, rect.top() + 35.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(10.0),
        TEXT_MUTED,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn demo_card(
    ui: &mut egui::Ui,
    width: f32,
    accent: Color32,
    title: &str,
    genre: &str,
    bpm: u32,
    desc: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 60.0), Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(38, 44, 54)
    } else {
        BG_ELEVATED
    };
    let border = if resp.hovered() { accent } else { BORDER_SUBTLE };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    // Left color accent bar
    let bar = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 1.0, rect.top() + 6.0),
        egui::pos2(rect.left() + 4.5, rect.bottom() - 6.0),
    );
    p.rect_filled(bar, CornerRadius::same(2), accent);

    // Title
    p.text(
        egui::pos2(rect.left() + 14.0, rect.top() + 19.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.0),
        TEXT_PRIMARY,
    );

    // Genre / BPM pill badge on top right
    let badge_txt = format!("{genre} • {bpm} BPM");
    let badge_w = (badge_txt.len() as f32 * 6.4 + 14.0).clamp(80.0, 150.0);
    let badge_r = egui::Rect::from_min_size(
        egui::pos2(rect.right() - badge_w - 10.0, rect.top() + 10.0),
        Vec2::new(badge_w, 18.0),
    );
    p.rect_filled(
        badge_r,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34),
    );
    p.text(
        badge_r.center(),
        egui::Align2::CENTER_CENTER,
        badge_txt,
        egui::FontId::proportional(9.5),
        accent,
    );

    // Description
    p.with_clip_rect(rect.shrink2(Vec2::new(12.0, 0.0))).text(
        egui::pos2(rect.left() + 14.0, rect.top() + 41.0),
        egui::Align2::LEFT_CENTER,
        desc,
        egui::FontId::proportional(10.5),
        TEXT_SECONDARY,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn truncate_dir(parent: Option<&Path>, max_chars: usize) -> String {
    let Some(dir) = parent else {
        return String::new();
    };
    let s = dir.to_string_lossy();
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let tail: String = s
        .chars()
        .rev()
        .take(max_chars.saturating_sub(1))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

fn format_modified(path: &Path, lang: Lang) -> String {
    let Ok(meta) = std::fs::metadata(path) else {
        return String::new();
    };
    let Ok(mod_t) = meta.modified() else {
        return String::new();
    };
    let Ok(elapsed) = SystemTime::now().duration_since(mod_t) else {
        return lang.pick("Az önce", "Just now").to_string();
    };
    let secs = elapsed.as_secs();
    if secs < 60 {
        lang.pick("Az önce", "Just now").to_string()
    } else if secs < 3600 {
        let m = secs / 60;
        match lang {
            Lang::Tr => format!("{m} dk önce"),
            Lang::En => format!("{m}m ago"),
        }
    } else if secs < 86400 {
        let h = secs / 3600;
        match lang {
            Lang::Tr => format!("{h} sa önce"),
            Lang::En => format!("{h}h ago"),
        }
    } else {
        let d = secs / 86400;
        match lang {
            Lang::Tr => format!("{d} g önce"),
            Lang::En => format!("{d}d ago"),
        }
    }
}
