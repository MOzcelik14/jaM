use crate::audio::command::SampleData;
use crate::i18n::Lang;
use crate::ui::icons::{
    icon_button, paint_chevron, paint_folder, paint_play, paint_plus, paint_refresh, paint_stop,
    paint_wave,
};
use crate::ui::theme::{
    ACCENT_ORANGE, ACCENT_TEAL, BG_DEEP, BG_ELEVATED, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct DirEntryInfo {
    name: String,
    path: PathBuf,
    is_dir: bool,
}

pub struct BrowserAction {
    pub pick_folder: bool,
    pub preview_sample: Option<PathBuf>,
    pub stop_preview: bool,
    pub add_sample_channel: Option<PathBuf>,
    pub start_drag_sample: Option<PathBuf>,
}

/// Cached directory tree browser so `std::fs::read_dir` is never called per frame.
pub struct FileBrowser {
    pub root_dir: PathBuf,
    pub search_query: String,
    expanded: HashSet<PathBuf>,
    cache: HashMap<PathBuf, Vec<DirEntryInfo>>,
    pub last_selected: Option<PathBuf>,
}

impl FileBrowser {
    pub fn new() -> Self {
        let root_dir = default_sample_dir();
        let mut browser = Self {
            root_dir: root_dir.clone(),
            search_query: String::new(),
            expanded: HashSet::new(),
            cache: HashMap::new(),
            last_selected: None,
        };
        browser.expanded.insert(root_dir.clone());
        browser.load_dir(&root_dir);
        browser
    }

    pub fn set_root_dir(&mut self, dir: PathBuf) {
        self.root_dir = dir.clone();
        self.expanded.clear();
        self.cache.clear();
        self.expanded.insert(dir.clone());
        self.load_dir(&dir);
    }

    pub fn refresh(&mut self) {
        self.cache.clear();
        let expanded: Vec<PathBuf> = self.expanded.iter().cloned().collect();
        for dir in expanded {
            self.load_dir(&dir);
        }
    }

    fn load_dir(&mut self, dir: &Path) {
        if self.cache.contains_key(dir) {
            return;
        }
        let mut entries = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let is_dir = path.is_dir();
                if is_dir || is_wav_file(&path) {
                    entries.push(DirEntryInfo { name, path, is_dir });
                }
            }
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        self.cache.insert(dir.to_path_buf(), entries);
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        preview_active: bool,
        preview_data: Option<&SampleData>,
        lang: Lang,
    ) -> BrowserAction {
        let mut action = BrowserAction {
            pick_folder: false,
            preview_sample: None,
            stop_preview: false,
            add_sample_channel: None,
            start_drag_sample: None,
        };

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(lang.pick("DOSYA TARAYICI", "BROWSER"))
                    .size(12.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(
                    ui,
                    Vec2::new(24.0, 22.0),
                    BG_ELEVATED,
                    BORDER_SUBTLE,
                    lang.pick("Klasörü yenile", "Refresh folder"),
                    |p, r| paint_refresh(p, r, TEXT_PRIMARY),
                )
                .clicked()
                {
                    self.refresh();
                }
                if preview_active
                    && icon_button(
                        ui,
                        Vec2::new(24.0, 22.0),
                        ACCENT_ORANGE,
                        ACCENT_ORANGE,
                        lang.pick("Önizlemeyi durdur", "Stop preview"),
                        |p, r| paint_stop(p, r, BG_DEEP),
                    )
                    .clicked()
                {
                    action.stop_preview = true;
                }
            });
        });

        ui.add_space(3.0);

        // Quick directory shortcuts: Music, Home, Pick Folder
        ui.horizontal(|ui| {
            if let Some(home) = user_home_dir() {
                let music_candidates = [home.join("Müzik"), home.join("Music")];
                if let Some(music_dir) = music_candidates.into_iter().find(|p| p.is_dir()) {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lang.pick("Müzik", "Music")).size(11.0),
                            )
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        self.set_root_dir(music_dir);
                    }
                }
                if home.is_dir()
                    && ui
                        .add(
                            egui::Button::new(RichText::new(lang.pick("Ev", "Home")).size(11.0))
                                .fill(BG_ELEVATED),
                        )
                        .clicked()
                {
                    self.set_root_dir(home);
                }
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(lang.pick("Klasör…", "Folder…"))
                            .size(11.0)
                            .color(ACCENT_TEAL),
                    )
                    .fill(BG_ELEVATED),
                )
                .on_hover_text(lang.pick("Örnek klasörü seç", "Choose sample folder"))
                .clicked()
            {
                action.pick_folder = true;
            }
        });

        ui.add_space(2.0);
        let root_label = self
            .root_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.root_dir.to_string_lossy().to_string());
        ui.horizontal(|ui| {
            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            paint_folder(ui.painter(), ir, true, ACCENT_TEAL);
            ui.label(
                RichText::new(root_label)
                    .size(11.5)
                    .strong()
                    .color(ACCENT_TEAL),
            )
            .on_hover_text(self.root_dir.to_string_lossy());
        });

        ui.add_space(3.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search_query)
                .hint_text(lang.pick("Ses örneği ara…", "Filter audio samples…"))
                .desired_width(f32::INFINITY),
        );
        ui.separator();

        let query = self.search_query.trim().to_lowercase();
        let root = self.root_dir.clone();
        let reserve_h = if self.last_selected.is_some() { 68.0 } else { 0.0 };
        let tree_h = (ui.available_height() - reserve_h).max(80.0);
        ui.allocate_ui(Vec2::new(ui.available_width(), tree_h), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("browser_tree_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut toggle_dirs = Vec::new();
                    self.render_dir(ui, &root, 0, &query, &mut toggle_dirs, &mut action, preview_active, lang);
                    for dir in toggle_dirs {
                        if self.expanded.contains(&dir) {
                            self.expanded.remove(&dir);
                        } else {
                            self.expanded.insert(dir.clone());
                            self.load_dir(&dir);
                        }
                    }
                });
        });

        // Mini Preview Dock (pinned at bottom of Browser: Play/Stop + compact waveform!)
        if let Some(sel_path) = self.last_selected.clone() {
            ui.add_space(4.0);
            Frame::new()
                .fill(BG_DEEP)
                .stroke(Stroke::new(1.0_f32, if preview_active { ACCENT_ORANGE } else { BORDER_SUBTLE }))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(6, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let btn_bg = if preview_active { ACCENT_ORANGE } else { ACCENT_TEAL };
                        if icon_button(
                            ui,
                            Vec2::new(22.0, 22.0),
                            btn_bg,
                            btn_bg,
                            if preview_active {
                                lang.pick("Önizlemeyi Durdur", "Stop Preview")
                            } else {
                                lang.pick("Önizle", "Preview")
                            },
                            |p, r| {
                                if preview_active {
                                    paint_stop(p, r, BG_DEEP);
                                } else {
                                    paint_play(p, r, BG_DEEP);
                                }
                            },
                        )
                        .clicked()
                        {
                            if preview_active {
                                action.stop_preview = true;
                            } else {
                                action.preview_sample = Some(sel_path.clone());
                            }
                        }

                        let fname = sel_path
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let dur_str = preview_data
                            .map(|d| format!("{:.2}s", d.duration_seconds()))
                            .unwrap_or_else(|| "...".to_string());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(fname)
                                        .size(10.5)
                                        .strong()
                                        .color(if preview_active { ACCENT_ORANGE } else { TEXT_PRIMARY }),
                                )
                                .truncate(),
                            );
                            ui.label(
                                RichText::new(dur_str)
                                    .monospace()
                                    .size(9.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });

                    ui.add_space(3.0);
                    let wf_w = ui.available_width().max(80.0);
                    let (wf_r, wf_resp) =
                        ui.allocate_exact_size(Vec2::new(wf_w, 26.0), Sense::click());
                    let wp = ui.painter();
                    wp.rect_filled(wf_r, CornerRadius::same(2), Color32::from_rgb(14, 17, 22));
                    wp.rect_stroke(
                        wf_r,
                        CornerRadius::same(2),
                        Stroke::new(0.8_f32, BORDER_SUBTLE),
                        StrokeKind::Inside,
                    );
                    let mid_y = wf_r.center().y;
                    if let Some(data) = preview_data {
                        let frames = data.frame_count();
                        let bins = (wf_r.width() as usize).clamp(24, 120);
                        let wf_col = if preview_active { ACCENT_ORANGE } else { ACCENT_TEAL };
                        if frames > 0 {
                            for b in 0..bins {
                                let start = (b * frames) / bins;
                                let end = (((b + 1) * frames) / bins).max(start + 1).min(frames);
                                let step = ((end - start) / 16).max(1);
                                let mut pk = 0.0_f32;
                                let mut idx = start;
                                while idx < end {
                                    let s = data.samples_l[idx]
                                        .abs()
                                        .max(data.samples_r[idx].abs());
                                    if s > pk {
                                        pk = s;
                                    }
                                    idx += step;
                                }
                                let x = wf_r.left() + (b as f32 + 0.5) * (wf_r.width() / bins as f32);
                                let hh = (pk.clamp(0.0, 1.0) * (wf_r.height() * 0.44)).max(1.0);
                                wp.line_segment(
                                    [Pos2::new(x, mid_y - hh), Pos2::new(x, mid_y + hh)],
                                    Stroke::new(1.0_f32, wf_col),
                                );
                            }
                        }
                    } else {
                        wp.line_segment(
                            [Pos2::new(wf_r.left() + 3.0, mid_y), Pos2::new(wf_r.right() - 3.0, mid_y)],
                            Stroke::new(1.0_f32, TEXT_MUTED),
                        );
                    }
                    if wf_resp.clicked() {
                        if preview_active {
                            action.stop_preview = true;
                        } else {
                            action.preview_sample = Some(sel_path);
                        }
                    }
                });
        }

        action
    }

    #[allow(clippy::too_many_arguments)]
    fn render_dir(
        &mut self,
        ui: &mut egui::Ui,
        dir: &Path,
        depth: usize,
        query: &str,
        toggle_dirs: &mut Vec<PathBuf>,
        action: &mut BrowserAction,
        preview_active: bool,
        lang: Lang,
    ) {
        let Some(entries) = self.cache.get(dir).cloned() else {
            return;
        };
        if entries.is_empty() && depth == 0 {
            ui.label(
                RichText::new(lang.pick(
                    "Bu klasörde ses dosyası yok (.wav/.mp3/.flac/.ogg).\nÜstten Klasör… ile seçebilirsin.",
                    "No audio files here (.wav/.mp3/.flac/.ogg).\nUse Folder… to pick your samples.",
                ))
                .size(11.5)
                .color(TEXT_MUTED),
            );
            return;
        }

        let indent = (depth as f32) * 12.0;
        for entry in entries {
            if entry.is_dir {
                let is_open = self.expanded.contains(&entry.path);
                let row_w = ui.available_width().max(80.0);
                let (row_rect, resp) =
                    ui.allocate_exact_size(Vec2::new(row_w, 22.0), Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(row_rect, CornerRadius::same(3), BG_ELEVATED);
                }
                let chev_rect = Rect::from_min_size(
                    Pos2::new(row_rect.left() + indent, row_rect.top() + 3.0),
                    Vec2::splat(16.0),
                );
                let fold_rect = Rect::from_min_size(
                    Pos2::new(chev_rect.right() + 1.0, row_rect.top() + 3.0),
                    Vec2::splat(16.0),
                );
                paint_chevron(p, chev_rect, is_open, TEXT_MUTED);
                paint_folder(
                    p,
                    fold_rect,
                    is_open,
                    if is_open {
                        ACCENT_ORANGE
                    } else {
                        Color32::from_rgb(186, 152, 102)
                    },
                );
                let text_rect = Rect::from_min_max(
                    Pos2::new(fold_rect.right() + 5.0, row_rect.top()),
                    Pos2::new(row_rect.right() - 2.0, row_rect.bottom()),
                );
                p.with_clip_rect(text_rect).text(
                    text_rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    &entry.name,
                    egui::FontId::proportional(12.2),
                    if resp.hovered() {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                );
                if resp.on_hover_text(&entry.name).clicked() {
                    toggle_dirs.push(entry.path.clone());
                }
                if is_open {
                    self.render_dir(ui, &entry.path, depth + 1, query, toggle_dirs, action, preview_active, lang);
                }
            } else {
                if !query.is_empty() && !entry.name.to_lowercase().contains(query) {
                    continue;
                }
                let selected = self.last_selected.as_deref() == Some(entry.path.as_path());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.add_space(indent);
                    if icon_button(
                        ui,
                        Vec2::new(20.0, 20.0),
                        BG_ELEVATED,
                        BORDER_SUBTLE,
                        lang.pick("Sampler kanalı olarak ekle", "Add as Sampler channel"),
                        |p, r| paint_plus(p, r, ACCENT_TEAL),
                    )
                    .clicked()
                    {
                        action.add_sample_channel = Some(entry.path.clone());
                    }

                    let label_w = (ui.available_width() - 2.0).max(56.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(label_w, 22.0), Sense::click_and_drag());
                    let p = ui.painter();
                    if selected {
                        p.rect_filled(
                            rect,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(255, 140, 42, 36),
                        );
                    } else if resp.hovered() {
                        p.rect_filled(rect, CornerRadius::same(3), BG_ELEVATED);
                    }
                    if resp.drag_started() {
                        action.start_drag_sample = Some(entry.path.clone());
                    }
                    let wave_rect = Rect::from_min_size(
                        Pos2::new(rect.left() + 2.0, rect.top() + 3.0),
                        Vec2::splat(16.0),
                    );
                    let accent = if selected { ACCENT_ORANGE } else { ACCENT_TEAL };
                    paint_wave(p, wave_rect, accent);
                    let text_rect = Rect::from_min_max(
                        Pos2::new(wave_rect.right() + 4.0, rect.top()),
                        Pos2::new(rect.right() - 2.0, rect.bottom()),
                    );
                    p.with_clip_rect(text_rect).text(
                        text_rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        &entry.name,
                        egui::FontId::proportional(12.0),
                        if selected { ACCENT_ORANGE } else { TEXT_PRIMARY },
                    );
                    let tip = format!(
                        "{}\n{}",
                        entry.name,
                        lang.pick(
                            "Tıkla: Önizle • Sürükle veya +: Kanal Rafına ekle",
                            "Click: preview • Drag to Channel Rack or press + to add",
                        )
                    );
                    if resp.on_hover_text(tip).clicked() {
                        if selected && preview_active {
                            action.stop_preview = true;
                        } else {
                            self.last_selected = Some(entry.path.clone());
                            action.preview_sample = Some(entry.path.clone());
                        }
                    }
                });
            }
        }
    }
}

impl Default for FileBrowser {
    fn default() -> Self {
        Self::new()
    }
}

fn is_wav_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            ext.eq_ignore_ascii_case("wav")
                || ext.eq_ignore_ascii_case("mp3")
                || ext.eq_ignore_ascii_case("flac")
                || ext.eq_ignore_ascii_case("ogg")
        })
        .unwrap_or(false)
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn default_sample_dir() -> PathBuf {
    if let Some(home) = user_home_dir() {
        for name in ["Müzik", "Music"] {
            let dir = home.join(name);
            if dir.is_dir() {
                return dir;
            }
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
