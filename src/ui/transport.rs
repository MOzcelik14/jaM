use crate::audio::command::AudioCommand;
use crate::audio::AudioEngine;
use crate::i18n::Lang;
use crate::model::{
    PlayMode, ProjectState, MAX_BPM, MAX_PATTERNS, MIN_BPM, PPQ, TICKS_PER_BAR, TICKS_PER_STEP,
};
use crate::ui::icons::{
    icon_button, paint_close_x, paint_play, paint_sidebar_icon, paint_split_icon, paint_stop,
};
use crate::ui::theme::{
    badge_label, draw_horizontal_peak_meter, rotary_knob_ex, ACCENT_GREEN, ACCENT_ORANGE,
    ACCENT_RED, ACCENT_TEAL, BG_DEEP, BG_ELEVATED, BG_PANEL, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::ActiveTab;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::sync::atomic::Ordering;

pub struct TransportAction {
    pub toggle_browser: bool,
    pub open_welcome: bool,
    pub open_about: bool,
    pub open_shortcuts_modal: bool,
    pub open_prefs_modal: bool,
    pub reconnect_audio: bool,
    pub new_project: bool,
    pub open_project: bool,
    pub open_recent: Option<std::path::PathBuf>,
    pub save_project: bool,
    pub save_project_as: bool,
    pub bundle_project: bool,
    pub export_zip: bool,
    pub undo: bool,
    pub redo: bool,
    pub open_export_dialog: bool,
    pub open_folder_dialog: bool,
    pub add_kick: bool,
    pub add_snare: bool,
    pub add_hihat: bool,
    pub add_synth: bool,
    pub toggle_show_welcome_on_startup: bool,
    pub panic_stop: bool,
}

fn capsule(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(BG_DEEP)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                add_contents(ui);
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn show_transport(
    ui: &mut egui::Ui,
    project: &mut ProjectState,
    audio: &mut AudioEngine,
    active_tab: &mut ActiveTab,
    browser_open: bool,
    split_view: &mut bool,
    is_recording: &mut bool,
    typing_kb: &mut bool,
    metronome_enabled: &mut bool,
    count_in_bars: &mut u8,
    can_undo: bool,
    can_redo: bool,
    midi_connected: bool,
    show_welcome_on_startup: bool,
    recent_projects: &[std::path::PathBuf],
    lang: &mut Lang,
    meter_l: f32,
    meter_r: f32,
) -> TransportAction {
    let mut action = TransportAction {
        toggle_browser: false,
        open_welcome: false,
        open_about: false,
        open_shortcuts_modal: false,
        open_prefs_modal: false,
        reconnect_audio: false,
        new_project: false,
        open_project: false,
        open_recent: None,
        save_project: false,
        save_project_as: false,
        bundle_project: false,
        export_zip: false,
        undo: false,
        redo: false,
        open_export_dialog: false,
        open_folder_dialog: false,
        add_kick: false,
        add_snare: false,
        add_hihat: false,
        add_synth: false,
        toggle_show_welcome_on_startup: false,
        panic_stop: false,
    };

    let l = *lang;
    let is_playing = audio.telemetry.is_playing.load(Ordering::Relaxed);
    let playhead_tick = audio.telemetry.playhead_tick();
    let cpu_load = audio.telemetry.cpu_load();
    let audio_error = audio.telemetry.audio_error.load(Ordering::Relaxed);
    let sr = audio.telemetry.actual_sample_rate.load(Ordering::Relaxed);

    // Row 0: FL Studio-style sleek top-left menu toolbar
    Frame::new()
        .fill(BG_DEEP)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Clickable vector `jaM.` SVG-matched logo mark + wordmark
                let (brand_rect, brand_resp) =
                    ui.allocate_exact_size(Vec2::new(78.0, 22.0), Sense::click());
                crate::ui::icons::paint_jam_wordmark(ui.painter(), brand_rect, brand_resp.hovered());
                if brand_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if brand_resp
                    .on_hover_text(l.pick(
                        "Başlangıç Ekranını Aç (Projeyi kaybetmez)",
                        "Open Welcome Screen (keeps current project)",
                    ))
                    .clicked()
                {
                    action.open_welcome = true;
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(2.0);

                // FL-style compact menu bar items
                let menu_text = |s: &str| {
                    RichText::new(s)
                        .size(11.5)
                        .strong()
                        .color(TEXT_SECONDARY)
                };

                // 1. FILE / DOSYA
                ui.menu_button(menu_text(l.pick("Dosya", "File")), |ui| {
                    if ui
                        .button(l.pick("Yeni Proje  (Ctrl+N)", "New Project  (Ctrl+N)"))
                        .clicked()
                    {
                        action.new_project = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick("Proje Aç (.jam)…  (Ctrl+O)", "Open .jam…  (Ctrl+O)"))
                        .clicked()
                    {
                        action.open_project = true;
                        ui.close_menu();
                    }
                    ui.menu_button(l.pick("Son Projeler", "Recent Projects"), |ui| {
                        if recent_projects.is_empty() {
                            ui.label(
                                RichText::new(l.pick("Henüz kayıt yok", "No recent files"))
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        } else {
                            for path in recent_projects.iter().take(10) {
                                let name = path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                                if ui
                                    .button(name)
                                    .on_hover_text(path.to_string_lossy())
                                    .clicked()
                                {
                                    action.open_recent = Some(path.clone());
                                    ui.close_menu();
                                }
                            }
                        }
                    });
                    ui.separator();
                    if ui
                        .button(l.pick("Kaydet  (Ctrl+S)", "Save  (Ctrl+S)"))
                        .clicked()
                    {
                        action.save_project = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick(
                            "Farklı Kaydet…  (Ctrl+Shift+S)",
                            "Save As…  (Ctrl+Shift+S)",
                        ))
                        .clicked()
                    {
                        action.save_project_as = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick(
                            "Ses Dışa Aktar (WAV/MP3/FLAC…)",
                            "Export Audio (WAV/MP3/FLAC…)",
                        ))
                        .clicked()
                    {
                        action.open_export_dialog = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick(
                            "Projeyi Paketle (Sample'ları Topla)…",
                            "Bundle Project (Collect All Samples)…",
                        ))
                        .clicked()
                    {
                        action.bundle_project = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick(
                            "Projeyi ZIP Olarak Dışa Aktar…",
                            "Export Project as ZIP…",
                        ))
                        .clicked()
                    {
                        action.export_zip = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick("Başlangıç Ekranı…", "Welcome Screen…"))
                        .clicked()
                    {
                        action.open_welcome = true;
                        ui.close_menu();
                    }
                });

                // 2. EDIT / DÜZENLE
                ui.menu_button(menu_text(l.pick("Düzenle", "Edit")), |ui| {
                    if ui
                        .add_enabled(
                            can_undo,
                            egui::Button::new(l.pick("Geri Al  (Ctrl+Z)", "Undo  (Ctrl+Z)")),
                        )
                        .clicked()
                    {
                        action.undo = true;
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            can_redo,
                            egui::Button::new(l.pick("İleri Al  (Ctrl+Y)", "Redo  (Ctrl+Y)")),
                        )
                        .clicked()
                    {
                        action.redo = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick(
                            "Aktif Pattern'i Temizle",
                            "Clear Active Pattern",
                        ))
                        .clicked()
                    {
                        let pat = project.active_pattern_mut();
                        for lane in &mut pat.step_lanes {
                            lane.steps.fill(false);
                        }
                        for notes in &mut pat.piano_roll {
                            notes.clear();
                        }
                        let idx = project.active_pattern;
                        audio.sync_pattern(idx, project);
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(
                            project.playlist.loop_enabled,
                            l.pick("Playlist Döngüsü", "Playlist Loop"),
                        )
                        .clicked()
                    {
                        project.playlist.loop_enabled = !project.playlist.loop_enabled;
                        audio.sync_playlist(project);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick("Tüm Sesleri Sustur (Panic)", "Stop All Sound (Panic)"))
                        .clicked()
                    {
                        action.panic_stop = true;
                        ui.close_menu();
                    }
                });

                // 3. ADD / EKLE
                ui.menu_button(menu_text(l.pick("Ekle", "Add")), |ui| {
                    if ui.button(l.pick("Kick Kanalı", "Kick Channel")).clicked() {
                        action.add_kick = true;
                        ui.close_menu();
                    }
                    if ui.button(l.pick("Snare Kanalı", "Snare Channel")).clicked() {
                        action.add_snare = true;
                        ui.close_menu();
                    }
                    if ui.button(l.pick("Hi-Hat Kanalı", "Hi-Hat Channel")).clicked() {
                        action.add_hihat = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick("Poly Synth Kanalı", "Poly Synth Channel"))
                        .clicked()
                    {
                        action.add_synth = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick("Örnek Klasörü Aç…", "Open Sample Folder…"))
                        .clicked()
                    {
                        action.open_folder_dialog = true;
                        ui.close_menu();
                    }
                });

                // 4. PATTERNS / PATTERNLER
                ui.menu_button(menu_text(l.pick("Patternler", "Patterns")), |ui| {
                    if project.patterns.len() < MAX_PATTERNS {
                        if ui
                            .button(l.pick("+ Yeni Pattern", "+ New Pattern"))
                            .clicked()
                        {
                            let idx = project.add_pattern(None);
                            audio.sync_pattern(idx, project);
                            audio.send(AudioCommand::SetActivePattern(idx));
                            ui.close_menu();
                        }
                        if ui
                            .button(l.pick("Aktif Pattern'i Kopyala", "Clone Active Pattern"))
                            .clicked()
                        {
                            let idx = project.clone_active_pattern();
                            audio.sync_pattern(idx, project);
                            audio.send(AudioCommand::SetActivePattern(idx));
                            ui.close_menu();
                        }
                        if ui
                            .button(l.pick(
                                "Kanallara Göre Böl (Split)",
                                "Split by Channel",
                            ))
                            .clicked()
                        {
                            let created = project.split_active_pattern_by_channel();
                            for idx in created {
                                audio.sync_pattern(idx, project);
                            }
                            audio.send(AudioCommand::SetActivePattern(project.active_pattern));
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    let cur_steps = project.active_pattern().step_count;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(l.pick("Adım:", "Steps:"))
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                        for st in [16usize, 32usize] {
                            if ui.selectable_label(cur_steps == st, format!("{st}")).clicked() {
                                let pat = project.active_pattern_mut();
                                pat.set_step_count(st);
                                let idx = project.active_pattern;
                                audio.sync_pattern(idx, project);
                                ui.close_menu();
                            }
                        }
                    });
                    if ui
                        .button(l.pick(
                            "Playhead'de Playlist'e Ekle",
                            "Place on Playlist at Playhead",
                        ))
                        .clicked()
                    {
                        let bar_tick = ((playhead_tick.max(0.0) as u32) / TICKS_PER_BAR) * TICKS_PER_BAR;
                        let pat_idx = project.active_pattern;
                        let len = project.active_pattern().length_ticks().max(TICKS_PER_BAR);
                        project.playlist.add_pattern_clip(0, bar_tick, len, pat_idx);
                        audio.sync_playlist(project);
                        ui.close_menu();
                    }
                    if project.patterns.len() > 1 {
                        ui.separator();
                        if ui
                            .button(l.pick("Aktif Pattern'i Sil", "Delete Active Pattern"))
                            .clicked()
                            && project.remove_active_pattern()
                        {
                            audio.sync_full_project(project);
                            ui.close_menu();
                        }
                    }
                });

                // 5. VIEW / GÖRÜNÜM
                ui.menu_button(menu_text(l.pick("Görünüm", "View")), |ui| {
                    for (tab, tr_l, en_l) in [
                        (ActiveTab::ChannelRack, "Kanal Rafı  (F6)", "Channel Rack  (F6)"),
                        (ActiveTab::PianoRoll, "Piano Roll  (F7)", "Piano Roll  (F7)"),
                        (ActiveTab::Playlist, "Playlist  (F5)", "Playlist  (F5)"),
                        (ActiveTab::Mixer, "Mikser  (F9)", "Mixer  (F9)"),
                    ] {
                        if ui
                            .selectable_label(*active_tab == tab, l.pick(tr_l, en_l))
                            .clicked()
                        {
                            *active_tab = tab;
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui
                        .selectable_label(
                            browser_open,
                            l.pick("Dosya Tarayıcı", "Sample Browser"),
                        )
                        .clicked()
                    {
                        action.toggle_browser = true;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(*split_view, l.pick("Bölünmüş Görünüm", "Split View"))
                        .clicked()
                    {
                        *split_view = !*split_view;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick("Başlangıç Ekranı", "Welcome Screen"))
                        .clicked()
                    {
                        action.open_welcome = true;
                        ui.close_menu();
                    }
                });

                // 6. TOOLS / ARAÇLAR
                ui.menu_button(menu_text(l.pick("Araçlar", "Tools")), |ui| {
                    if ui
                        .button(l.pick(
                            "Hızlı Dışa Aktar (WAV/MP3/FLAC…)",
                            "Quick Bounce (WAV/MP3/FLAC…)",
                        ))
                        .clicked()
                    {
                        action.open_export_dialog = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label(RichText::new(l.pick("Tempo Önayarları", "Tempo Presets")).size(10.5).color(TEXT_MUTED));
                    ui.horizontal(|ui| {
                        for preset in [85.0_f32, 112.0, 128.0, 140.0, 174.0] {
                            if ui.small_button(format!("{preset:.0}")).clicked() {
                                project.bpm = preset;
                                audio.send(AudioCommand::SetBpm(preset));
                                ui.close_menu();
                            }
                        }
                    });
                    if ui
                        .button(l.pick("Swing'i Sıfırla (0%)", "Reset Swing (0%)"))
                        .clicked()
                    {
                        project.swing = 0.0;
                        audio.send(AudioCommand::SetSwing(0.0));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick(
                            "Kanal Mute/Solo Temizle",
                            "Clear Channel Mute/Solo",
                        ))
                        .clicked()
                    {
                        for (idx, ch) in project.channels.iter_mut().enumerate() {
                            ch.mute = false;
                            ch.solo = false;
                            audio.send(AudioCommand::SetChannelConfig {
                                channel_idx: idx,
                                config: crate::audio::command::AudioChannelConfig::from_channel(ch),
                            });
                        }
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick(
                            "Mikser Mute/Solo Temizle",
                            "Clear Mixer Mute/Solo",
                        ))
                        .clicked()
                    {
                        for (idx, tr) in project.mixer.tracks.iter_mut().enumerate() {
                            tr.mute = false;
                            tr.solo = false;
                            audio.send(AudioCommand::SetMixerTrack {
                                track_idx: idx,
                                volume: tr.volume,
                                pan: tr.pan,
                                mute: false,
                                solo: false,
                            });
                        }
                        ui.close_menu();
                    }
                });

                // 7. OPTIONS / SEÇENEKLER
                ui.menu_button(menu_text(l.pick("Seçenekler", "Options")), |ui| {
                    if ui
                        .selectable_label(
                            *typing_kb,
                            l.pick("Klavyeden Piyano (KB)", "Typing Keyboard Piano (KB)"),
                        )
                        .clicked()
                    {
                        *typing_kb = !*typing_kb;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(
                            *is_recording,
                            l.pick("Kayıt Modu (REC)", "Record Mode (REC)"),
                        )
                        .clicked()
                    {
                        *is_recording = !*is_recording;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(
                            show_welcome_on_startup,
                            l.pick("Açılışta Hoş Geldin Ekranı", "Show Welcome on Startup"),
                        )
                        .clicked()
                    {
                        action.toggle_show_welcome_on_startup = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(l.pick("Ses & MIDI Ayarları...", "Audio & MIDI Settings..."))
                        .clicked()
                    {
                        action.open_prefs_modal = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick("Sesi Yeniden Bağla", "Reconnect Audio Engine"))
                        .clicked()
                    {
                        action.reconnect_audio = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .selectable_label(*lang == Lang::Tr, "Türkçe (TR)")
                        .clicked()
                    {
                        *lang = Lang::Tr;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(*lang == Lang::En, "English (EN)")
                        .clicked()
                    {
                        *lang = Lang::En;
                        ui.close_menu();
                    }
                });

                // 8. HELP / YARDIM
                ui.menu_button(menu_text(l.pick("Yardım", "Help")), |ui| {
                    if ui
                        .button(l.pick("Başlangıç Ekranı & Demolar", "Welcome & Demos"))
                        .clicked()
                    {
                        action.open_welcome = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(l.pick("Klavye Kısayolları…", "Keyboard Shortcuts…"))
                        .clicked()
                    {
                        action.open_shortcuts_modal = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(
                            RichText::new(l.pick("Hakkında (jaM.)…", "About jaM.…"))
                                .strong()
                                .color(ACCENT_ORANGE),
                        )
                        .clicked()
                    {
                        action.open_about = true;
                        ui.close_menu();
                    }
                });

                // Right side of Menu Bar: CPU, TR/EN, Sample Rate
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cpu_pct = (cpu_load * 100.0).clamp(0.0, 199.0);
                    let cpu_bg = if cpu_pct > 75.0 {
                        ACCENT_RED
                    } else if cpu_pct > 45.0 {
                        Color32::from_rgb(160, 100, 20)
                    } else {
                        BG_PANEL
                    };
                    badge_label(ui, &format!("CPU {cpu_pct:>2.0}%"), cpu_bg, TEXT_PRIMARY);

                    ui.add_space(4.0);
                    for option in [Lang::En, Lang::Tr] {
                        let active = *lang == option;
                        if ui
                            .add_sized(
                                Vec2::new(26.0, 18.0),
                                egui::Button::new(
                                    RichText::new(option.code())
                                        .size(9.5)
                                        .strong()
                                        .color(if active { BG_DEEP } else { TEXT_SECONDARY }),
                                )
                                .fill(if active { ACCENT_ORANGE } else { BG_PANEL }),
                            )
                            .on_hover_text(l.pick(
                                "Arayüz dili: Türkçe / İngilizce",
                                "UI Language: Turkish / English",
                            ))
                            .clicked()
                        {
                            *lang = option;
                        }
                    }

                    ui.add_space(4.0);
                    if audio_error {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(l.pick("Sesi Yeniden Bağla", "Reconnect Audio"))
                                        .size(10.0)
                                        .color(Color32::WHITE),
                                )
                                .fill(ACCENT_RED),
                            )
                            .on_hover_text(&audio.status_message)
                            .clicked()
                        {
                            action.reconnect_audio = true;
                        }
                    } else {
                        ui.label(
                            RichText::new(format!("{:.1} kHz", sr as f32 / 1000.0))
                                .monospace()
                                .size(10.5)
                                .color(TEXT_MUTED),
                        )
                        .on_hover_text(&audio.status_message);
                    }
                    ui.add_space(4.0);
                    badge_label(
                        ui,
                        if midi_connected { "MIDI ON" } else { "MIDI" },
                        if midi_connected { ACCENT_TEAL } else { BG_PANEL },
                        if midi_connected { BG_DEEP } else { TEXT_MUTED },
                    );
                });
            });
        });

    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            // Row 1: Main Hardware Console
            ui.horizontal(|ui| {
                // Home icon button (quick jump back to Welcome Screen)
                if icon_button(
                    ui,
                    Vec2::new(28.0, 28.0),
                    BG_ELEVATED,
                    BORDER_SUBTLE,
                    l.pick("Başlangıç Ekranı", "Welcome Screen"),
                    |p, r| crate::ui::icons::paint_home(p, r, TEXT_SECONDARY),
                )
                .clicked()
                {
                    action.open_welcome = true;
                }

                ui.add_space(2.0);

                // Transport Capsule: Play/Stop + PAT/SONG
                capsule(ui, |ui| {
                    let play_color = if is_playing { ACCENT_ORANGE } else { ACCENT_GREEN };
                    let play_label = if is_playing {
                        l.pick("DURDUR", "STOP")
                    } else {
                        l.pick("ÇAL", "PLAY")
                    };
                    let (btn_rect, btn_resp) =
                        ui.allocate_exact_size(Vec2::new(92.0, 26.0), Sense::click());
                    let fill = if btn_resp.hovered() {
                        Color32::from_rgb(
                            play_color.r().saturating_add(16),
                            play_color.g().saturating_add(16),
                            play_color.b().saturating_add(16),
                        )
                    } else {
                        play_color
                    };
                    ui.painter()
                        .rect_filled(btn_rect, CornerRadius::same(4), fill);
                    let icon_rect =
                        egui::Rect::from_min_size(btn_rect.min + egui::vec2(6.0, 5.0), Vec2::splat(16.0));
                    if is_playing {
                        paint_stop(ui.painter(), icon_rect, BG_DEEP);
                    } else {
                        paint_play(ui.painter(), icon_rect, BG_DEEP);
                    }
                    ui.painter().text(
                        egui::pos2(icon_rect.right() + 5.0, btn_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        play_label,
                        egui::FontId::proportional(12.0),
                        BG_DEEP,
                    );
                    let count_in_active = audio.telemetry.count_in_active.load(Ordering::Relaxed);
                    let count_in_beat = audio.telemetry.count_in_beat.load(Ordering::Relaxed);
                    if btn_resp
                        .on_hover_text(l.pick("Çal / Durdur (Space)", "Play / Stop (Space)"))
                        .clicked()
                    {
                        if is_playing || count_in_active {
                            audio.send(AudioCommand::Stop);
                        } else if *is_recording && *count_in_bars > 0 {
                            audio.send(AudioCommand::PlayWithCountIn {
                                bars: *count_in_bars,
                            });
                        } else {
                            audio.send(AudioCommand::Play);
                        }
                    }
                    if count_in_active {
                        badge_label(
                            ui,
                            &format!("CNT {count_in_beat}"),
                            ACCENT_ORANGE,
                            BG_DEEP,
                        );
                    }

                    // REC toggle (vector red dot, zero tofu)
                    let (rec_rect, rec_resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
                    let rec_bg = if *is_recording {
                        Color32::from_rgba_unmultiplied(238, 72, 72, 58)
                    } else {
                        BG_ELEVATED
                    };
                    let rec_border = if *is_recording {
                        ACCENT_RED
                    } else {
                        BORDER_SUBTLE
                    };
                    ui.painter()
                        .rect_filled(rec_rect, CornerRadius::same(4), rec_bg);
                    ui.painter().rect_stroke(
                        rec_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0_f32, rec_border),
                        StrokeKind::Inside,
                    );
                    ui.painter().circle_filled(
                        rec_rect.center(),
                        5.2,
                        if *is_recording {
                            ACCENT_RED
                        } else {
                            Color32::from_rgb(130, 82, 82)
                        },
                    );
                    if rec_resp
                        .on_hover_text(l.pick(
                            "Kayıt (REC) — Çalarken bilgisayar klavyesiyle Piano Roll'a canlı kaydet",
                            "Record (REC) — Live-record typing keyboard notes into Piano Roll",
                        ))
                        .clicked()
                    {
                        *is_recording = !*is_recording;
                    }

                    // Typing Keyboard -> Piano toggle
                    if ui
                        .add_sized(
                            Vec2::new(30.0, 26.0),
                            egui::Button::new(
                                RichText::new("KB")
                                    .size(10.5)
                                    .strong()
                                    .color(if *typing_kb { BG_DEEP } else { TEXT_SECONDARY }),
                            )
                            .fill(if *typing_kb { ACCENT_TEAL } else { BG_ELEVATED }),
                        )
                        .on_hover_text(l.pick(
                            "Klavyeden Piyano (Z..M / Q..I) — Playlist dışında çalışır",
                            "Typing Keyboard Piano (Z..M / Q..I) — Active outside Playlist",
                        ))
                        .clicked()
                    {
                        *typing_kb = !*typing_kb;
                    }

                    // Metronome toggle
                    if ui
                        .add_sized(
                            Vec2::new(36.0, 26.0),
                            egui::Button::new(
                                RichText::new("MET")
                                    .size(10.0)
                                    .strong()
                                    .color(if *metronome_enabled { BG_DEEP } else { TEXT_SECONDARY }),
                            )
                            .fill(if *metronome_enabled { ACCENT_ORANGE } else { BG_ELEVATED }),
                        )
                        .on_hover_text(l.pick(
                            "Metronom aç/kapat",
                            "Toggle Metronome click",
                        ))
                        .clicked()
                    {
                        *metronome_enabled = !*metronome_enabled;
                        audio.send(AudioCommand::SetMetronome(*metronome_enabled));
                    }

                    // Count-in bar selector (0 -> 1 -> 2 -> 0) for REC
                    let ci_label = if *count_in_bars == 0 {
                        "0B".to_string()
                    } else {
                        format!("{}B", *count_in_bars)
                    };
                    if ui
                        .add_sized(
                            Vec2::new(28.0, 26.0),
                            egui::Button::new(
                                RichText::new(ci_label)
                                    .size(10.0)
                                    .strong()
                                    .color(if *count_in_bars > 0 { BG_DEEP } else { TEXT_MUTED }),
                            )
                            .fill(if *count_in_bars > 0 { ACCENT_TEAL } else { BG_ELEVATED }),
                        )
                        .on_hover_text(l.pick(
                            "Count-In (REC açıkken başlangıç sayışı: 0 / 1 / 2 ölçü)",
                            "Count-In before REC starts (0 / 1 / 2 bars)",
                        ))
                        .clicked()
                    {
                        *count_in_bars = (*count_in_bars + 1) % 3;
                    }

                    let pat_active = project.play_mode == PlayMode::Pattern;
                    if ui
                        .add_sized(
                            Vec2::new(42.0, 26.0),
                            egui::Button::new(
                                RichText::new("PAT")
                                    .size(11.5)
                                    .strong()
                                    .color(if pat_active { BG_DEEP } else { TEXT_SECONDARY }),
                            )
                            .fill(if pat_active { ACCENT_ORANGE } else { BG_ELEVATED }),
                        )
                        .on_hover_text(l.pick("Pattern Modu", "Pattern Mode"))
                        .clicked()
                    {
                        project.play_mode = PlayMode::Pattern;
                        audio.send(AudioCommand::SetPlayMode(PlayMode::Pattern));
                    }
                    if ui
                        .add_sized(
                            Vec2::new(56.0, 26.0),
                            egui::Button::new(
                                RichText::new(l.pick("ŞARKI", "SONG"))
                                    .size(11.5)
                                    .strong()
                                    .color(if !pat_active { BG_DEEP } else { TEXT_SECONDARY }),
                            )
                            .fill(if !pat_active { ACCENT_TEAL } else { BG_ELEVATED }),
                        )
                        .on_hover_text(l.pick("Şarkı Modu (Playlist)", "Song Mode (Playlist)"))
                        .clicked()
                    {
                        project.play_mode = PlayMode::Song;
                        audio.send(AudioCommand::SetPlayMode(PlayMode::Song));
                    }
                });

                // Tempo & Swing Capsule
                capsule(ui, |ui| {
                    ui.label(RichText::new("BPM").size(10.5).strong().color(TEXT_SECONDARY));
                    let bpm_resp = ui.add(
                        egui::DragValue::new(&mut project.bpm)
                            .range(MIN_BPM..=MAX_BPM)
                            .speed(0.5)
                            .fixed_decimals(1),
                    );
                    if bpm_resp.changed() {
                        audio.send(AudioCommand::SetBpm(project.bpm));
                    }

                    let tap_id = egui::Id::new("jam_tap_tempo_times");
                    let tap_resp = ui
                        .add(
                            egui::Button::new(
                                RichText::new("TAP")
                                    .size(9.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            )
                            .fill(BG_ELEVATED)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(4))
                            .min_size(Vec2::new(32.0, 20.0)),
                        )
                        .on_hover_text(lang.pick(
                            "Ritime tıklayarak BPM ayarla",
                            "Click repeatedly in time to set BPM",
                        ));
                    if tap_resp.clicked() {
                        let now = std::time::Instant::now();
                        let mut taps: Vec<std::time::Instant> = ui
                            .ctx()
                            .data_mut(|d| d.get_temp(tap_id).unwrap_or_default());
                        if let Some(last) = taps.last() {
                            if now.duration_since(*last).as_secs_f32() > 2.5 {
                                taps.clear();
                            }
                        }
                        taps.push(now);
                        if taps.len() > 8 {
                            let excess = taps.len() - 8;
                            taps.drain(0..excess);
                        }
                        if taps.len() >= 2 {
                            let span = now.duration_since(taps[0]).as_secs_f32();
                            let intervals = (taps.len() - 1) as f32;
                            if span > 0.1 {
                                let new_bpm = (60.0 * intervals / span)
                                    .round()
                                    .clamp(MIN_BPM, MAX_BPM);
                                project.bpm = new_bpm;
                                audio.send(AudioCommand::SetBpm(project.bpm));
                            }
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(tap_id, taps));
                    }

                    ui.add_space(6.0);
                    ui.label(RichText::new("SWING").size(10.5).strong().color(TEXT_SECONDARY));
                    let mut swing_pct = project.swing * 100.0;
                    if rotary_knob_ex(
                        ui,
                        &mut swing_pct,
                        0.0..=100.0,
                        0.0,
                        26.0,
                        false,
                        ACCENT_ORANGE,
                        l.pick("Swing (çift tık: 0%)", "Swing (double-click: 0%)"),
                    ) {
                        project.swing = swing_pct * 0.01;
                        audio.send(AudioCommand::SetSwing(project.swing));
                    }
                    ui.label(
                        RichText::new(format!("{swing_pct:>3.0}%"))
                            .monospace()
                            .size(11.5)
                            .color(TEXT_PRIMARY),
                    );
                });

                // Recessed LCD Clock (painted inside exact rect — never use vertical_centered inside horizontal!)
                let total_ticks = playhead_tick.max(0.0) as u32;
                let bar = total_ticks / TICKS_PER_BAR + 1;
                let beat = (total_ticks % TICKS_PER_BAR) / PPQ + 1;
                let step = (total_ticks % PPQ) / TICKS_PER_STEP + 1;
                let (lcd_rect, _) = ui.allocate_exact_size(Vec2::new(102.0, 34.0), Sense::hover());
                let lp = ui.painter();
                lp.rect_filled(lcd_rect, CornerRadius::same(5), BG_DEEP);
                lp.rect_stroke(
                    lcd_rect,
                    CornerRadius::same(5),
                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                    StrokeKind::Inside,
                );
                lp.text(
                    egui::pos2(lcd_rect.center().x, lcd_rect.top() + 12.5),
                    egui::Align2::CENTER_CENTER,
                    format!("{bar:02}:{beat}:{step}"),
                    egui::FontId::monospace(14.5),
                    ACCENT_TEAL,
                );
                lp.text(
                    egui::pos2(lcd_rect.center().x, lcd_rect.bottom() - 7.5),
                    egui::Align2::CENTER_CENTER,
                    l.pick("ÖLÇÜ:VUR:ADM", "BAR:BEAT:STP"),
                    egui::FontId::proportional(8.5),
                    TEXT_MUTED,
                );

                // Master Output Capsule
                capsule(ui, |ui| {
                    ui.label(
                        RichText::new(l.pick("ANA SES", "MASTER"))
                            .size(10.5)
                            .strong()
                            .color(TEXT_SECONDARY),
                    );
                    let mut master_vol = project.mixer.tracks[0].volume;
                    let tip = l.fmt_vol_tooltip(master_vol * 100.0);
                    if rotary_knob_ex(
                        ui,
                        &mut master_vol,
                        0.0..=1.25,
                        0.9,
                        26.0,
                        false,
                        ACCENT_TEAL,
                        &tip,
                    ) {
                        project.mixer.tracks[0].volume = master_vol;
                        audio.send(AudioCommand::SetMasterVolume(master_vol));
                    }
                    draw_horizontal_peak_meter(ui, meter_l, meter_r, Vec2::new(108.0, 20.0));
                });
            });

            ui.add_space(5.0);

            // Row 2: View Navigation Tabs + Split View + Right-aligned Pattern Manager
            ui.horizontal(|ui| {
                // Sidebar toggle with crisp vector icon
                if icon_button(
                    ui,
                    Vec2::new(28.0, 24.0),
                    if browser_open { BG_ELEVATED } else { BG_DEEP },
                    if browser_open { ACCENT_TEAL } else { BORDER_SUBTLE },
                    l.pick("Tarayıcıyı aç/kapat", "Toggle Browser"),
                    |p, r| paint_sidebar_icon(p, r, browser_open, if browser_open { ACCENT_TEAL } else { TEXT_SECONDARY }),
                )
                .clicked()
                {
                    action.toggle_browser = true;
                }
                ui.label(
                    RichText::new(l.pick("Tarayıcı", "Browser"))
                        .size(11.5)
                        .color(if browser_open { ACCENT_TEAL } else { TEXT_SECONDARY }),
                );

                ui.separator();

                for (tab, tr_label, en_label) in [
                    (ActiveTab::ChannelRack, "Kanal Rafı (F6)", "Channel Rack (F6)"),
                    (ActiveTab::PianoRoll, "Piano Roll (F7)", "Piano Roll (F7)"),
                    (ActiveTab::Playlist, "Playlist (F5)", "Playlist (F5)"),
                    (ActiveTab::Mixer, "Mikser (F9)", "Mixer (F9)"),
                ] {
                    let selected = *active_tab == tab;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(l.pick(tr_label, en_label))
                                    .size(12.0)
                                    .strong()
                                    .color(if selected { BG_DEEP } else { TEXT_PRIMARY }),
                            )
                            .fill(if selected { ACCENT_ORANGE } else { BG_ELEVATED }),
                        )
                        .clicked()
                    {
                        *active_tab = tab;
                    }
                }

                ui.add_space(4.0);
                // Split View toggle
                if icon_button(
                    ui,
                    Vec2::new(28.0, 24.0),
                    if *split_view { BG_ELEVATED } else { BG_DEEP },
                    if *split_view { ACCENT_TEAL } else { BORDER_SUBTLE },
                    l.pick("Bölünmüş görünümü aç/kapat", "Toggle Split View"),
                    |p, r| paint_split_icon(p, r, *split_view, if *split_view { ACCENT_TEAL } else { TEXT_SECONDARY }),
                )
                .clicked()
                {
                    *split_view = !*split_view;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(l.pick("Bölünmüş", "Split"))
                                .size(11.5)
                                .color(if *split_view { ACCENT_TEAL } else { TEXT_SECONDARY }),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    *split_view = !*split_view;
                }

                // Right-aligned Pattern Manager (flat inside right_to_left — no nested Frame/horizontal!)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if project.patterns.len() > 1
                        && icon_button(
                            ui,
                            Vec2::new(24.0, 22.0),
                            BG_ELEVATED,
                            BORDER_SUBTLE,
                            l.pick("Aktif pattern'i sil", "Delete active pattern"),
                            |p, r| paint_close_x(p, r, ACCENT_RED),
                        )
                        .clicked()
                        && project.remove_active_pattern()
                    {
                        audio.sync_full_project(project);
                    }

                    if project.patterns.len() < MAX_PATTERNS {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(l.pick("Kopyala", "Clone"))
                                        .size(11.0)
                                        .color(TEXT_PRIMARY),
                                )
                                .fill(BG_ELEVATED),
                            )
                            .on_hover_text(l.pick("Aktif pattern'i kopyala", "Clone active pattern"))
                            .clicked()
                        {
                            let idx = project.clone_active_pattern();
                            audio.sync_pattern(idx, project);
                            audio.send(AudioCommand::SetActivePattern(idx));
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(l.pick("Böl", "Split"))
                                        .size(11.0)
                                        .color(ACCENT_TEAL),
                                )
                                .fill(BG_ELEVATED),
                            )
                            .on_hover_text(l.pick(
                                "Kanallara Göre Böl (Split by Channel)",
                                "Split active pattern into one pattern per active channel",
                            ))
                            .clicked()
                        {
                            let created = project.split_active_pattern_by_channel();
                            for idx in created {
                                audio.sync_pattern(idx, project);
                            }
                            audio.send(AudioCommand::SetActivePattern(project.active_pattern));
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(l.pick("+ Yeni", "+ New"))
                                        .size(11.0)
                                        .strong()
                                        .color(ACCENT_TEAL),
                                )
                                .fill(BG_ELEVATED),
                            )
                            .on_hover_text(l.pick("Boş pattern ekle", "Add blank pattern"))
                            .clicked()
                        {
                            let idx = project.add_pattern(None);
                            audio.sync_pattern(idx, project);
                            audio.send(AudioCommand::SetActivePattern(idx));
                        }
                    }

                    let rename_resp = ui.add_sized(
                        Vec2::new(98.0, 20.0),
                        egui::TextEdit::singleline(&mut project.active_pattern_mut().name)
                            .hint_text(l.pick("Pattern adı…", "Rename…")),
                    );
                    rename_resp.on_hover_text(l.pick("Pattern adını düzenle", "Rename active pattern"));

                    let cur_pat_name = project.active_pattern().name.clone();
                    let prev_pat_idx = project.active_pattern;
                    egui::ComboBox::from_id_salt("pattern_selector")
                        .width(116.0)
                        .selected_text(cur_pat_name)
                        .show_ui(ui, |ui| {
                            for (idx, pat) in project.patterns.iter().enumerate() {
                                ui.selectable_value(&mut project.active_pattern, idx, &pat.name);
                            }
                        });
                    if project.active_pattern != prev_pat_idx {
                        audio.send(AudioCommand::SetActivePattern(project.active_pattern));
                    }

                    ui.label(
                        RichText::new("PAT:")
                            .size(11.0)
                            .strong()
                            .color(TEXT_SECONDARY),
                    );
                });
            });
        });

    action
}
