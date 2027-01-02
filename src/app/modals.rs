use super::*;

impl JamApp {
    pub(super) fn show_about_modal(&mut self, ctx: &egui::Context) {
        if !self.about_modal_open {
            return;
        }
        let l = self.lang;
        let version = env!("CARGO_PKG_VERSION");
        let mut close = false;

        egui::Window::new(l.pick("Hakkında — jaM.", "About — jaM."))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_min_width(340.0);
                ui.add_space(6.0);
                ui.vertical_centered(|ui| {
                    let (logo_r, _) =
                        ui.allocate_exact_size(egui::Vec2::new(152.0, 46.0), egui::Sense::hover());
                    crate::ui::icons::paint_jam_wordmark(ui.painter(), logo_r, false);

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!("v{version}"))
                            .size(13.0)
                            .strong()
                            .color(ACCENT_TEAL),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(l.pick(
                            "Hafif, native Linux DAW",
                            "Lightweight, native Linux DAW",
                        ))
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                    );
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                egui::Grid::new("about_info_grid")
                    .num_columns(2)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(l.pick("Geliştirici:", "Developer:"))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new("MOzcelik14")
                                .size(12.0)
                                .strong()
                                .color(ACCENT_ORANGE),
                        );
                        ui.end_row();

                        ui.label(
                            RichText::new(l.pick("Sürüm:", "Version:"))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(format!("{version}"))
                                .monospace()
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.end_row();

                        ui.label(
                            RichText::new(l.pick("Teknoloji:", "Built with:"))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new("Rust • egui / glow • cpal")
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.end_row();

                        ui.label(
                            RichText::new(l.pick("Proje Formatı:", "Project File:"))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(".jam")
                                .monospace()
                                .size(11.5)
                                .color(ACCENT_TEAL),
                        );
                        ui.end_row();
                    });

                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    if ui
                        .add_sized(
                            egui::Vec2::new(110.0, 26.0),
                            egui::Button::new(
                                RichText::new(l.pick("Kapat", "Close"))
                                    .strong()
                                    .color(BG_DEEP),
                            )
                            .fill(ACCENT_ORANGE),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                });
                ui.add_space(2.0);
            });

        if close {
            self.about_modal_open = false;
        }
    }

    pub(super) fn show_shortcuts_modal(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_modal_open {
            return;
        }
        let l = self.lang;
        let mut close = false;

        egui::Window::new(l.pick("Klavye Kısayolları", "Keyboard Shortcuts"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                egui::Grid::new("shortcuts_grid")
                    .num_columns(2)
                    .spacing([18.0, 6.0])
                    .striped(true)
                    .show(ui, |ui| {
                        let rows = [
                            ("Space", l.pick("Çal / Durdur", "Play / Stop")),
                            ("F5 / F6 / F7 / F9", l.pick("Playlist / Kanal Rafı / Piano Roll / Mikser", "Playlist / Channel Rack / Piano Roll / Mixer")),
                            ("Ctrl + N", l.pick("Yeni Proje", "New Project")),
                            ("Ctrl + O", l.pick("Proje Aç (.jam)", "Open Project (.jam)")),
                            ("Ctrl + S", l.pick("Kaydet", "Save")),
                            ("Ctrl + Shift + S", l.pick("Farklı Kaydet", "Save As")),
                            ("Ctrl + G", l.pick("Seçili Pattern Kliplerini Birleştir", "Merge Selected Pattern Clips")),
                            ("Ctrl + Alt + C", l.pick("Playlist Seçimini WAV Consolidate", "Consolidate Playlist Selection")),
                            ("Z..M / Q..I", l.pick("Klavyeden Piyano (KB açıkken)", "Typing Keyboard Piano (when KB is on)")),
                        ];
                        for (key, desc) in rows {
                            ui.label(RichText::new(key).monospace().strong().color(ACCENT_TEAL));
                            ui.label(RichText::new(desc).size(11.5).color(TEXT_PRIMARY));
                            ui.end_row();
                        }
                    });

                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    if ui
                        .add_sized(
                            egui::Vec2::new(100.0, 26.0),
                            egui::Button::new(
                                RichText::new(l.pick("Kapat", "Close"))
                                    .strong()
                                    .color(BG_DEEP),
                            )
                            .fill(ACCENT_ORANGE),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                });
            });

        if close {
            self.shortcuts_modal_open = false;
        }
    }

    pub(super) fn show_export_modal(&mut self, ctx: &egui::Context) {
        if !self.export_modal_open {
            return;
        }
        let l = self.lang;
        let mut close = false;
        let mut start_pick = false;
        let running_progress = self
            .export_job
            .as_ref()
            .map(|j| j.progress.load(Ordering::Relaxed) as f32 / 1000.0);

        // Subtle dimmed backdrop behind the Export modal
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("export_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    egui::Color32::from_black_alpha(145),
                );
            });

        // Compute live duration / bar count / estimated output size
        let content_ticks = match self.export_scope {
            ExportScope::ActivePattern => self.project.active_pattern().length_ticks().max(TICKS_PER_BAR),
            ExportScope::FullSong => self.project.playlist.song_end_tick().max(TICKS_PER_BAR),
        };
        let bars = (content_ticks / TICKS_PER_BAR).max(1);
        let ticks_per_sec = (self.project.bpm.clamp(40.0, 240.0) as f64 / 60.0) * PPQ as f64;
        let total_secs = (content_ticks as f64 / ticks_per_sec) + self.export_tail_seconds.clamp(0.0, 6.0) as f64;
        let mins = (total_secs / 60.0).floor() as u32;
        let secs = (total_secs % 60.0).round() as u32;
        let sr = self.export_format.preferred_sample_rate();
        let est_bytes = match self.export_format {
            ExportFormat::Wav => total_secs * sr as f64 * 2.0 * (self.export_bit_depth.bits() as f64 / 8.0),
            ExportFormat::Flac => total_secs * sr as f64 * 2.0 * (self.export_bit_depth.bits() as f64 / 8.0) * 0.56,
            ExportFormat::Mp3 | ExportFormat::Opus | ExportFormat::M4a => {
                total_secs * (self.export_bitrate_kbps as f64 * 1000.0 / 8.0)
            }
        };
        let est_mb = (est_bytes / (1024.0 * 1024.0)).max(0.01);
        let est_size_str = if est_mb >= 1.0 {
            format!("~{est_mb:.1} MB")
        } else {
            format!("~{:.0} KB", (est_bytes / 1024.0).max(1.0))
        };
        let fmt_desc = match self.export_format {
            ExportFormat::Wav => l.pick("Kayıpsız stüdyo master • Saf Rust (harici araç gerekmez)", "Lossless studio master • Pure Rust"),
            ExportFormat::Flac => l.pick("Kayıpsız sıkıştırılmış arşiv formatı", "Lossless compressed archive"),
            ExportFormat::Mp3 => l.pick("Evrensel paylaşım ve yayın formatı", "Universal sharing format"),
            ExportFormat::Opus => l.pick("Yüksek verimlilik • Düşük boyut (48 kHz)", "Modern high-efficiency codec (48 kHz)"),
            ExportFormat::M4a => l.pick("AAC • Apple ve mobil cihaz uyumlu", "AAC • Apple & mobile friendly"),
        };

        egui::Window::new(l.pick("Ses Dışa Aktar", "Export Audio"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.2_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.set_width(452.0);

                // Header: logo mark + title + close X
                ui.horizontal(|ui| {
                    let (lr, _) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::hover());
                    crate::ui::icons::paint_jam_logo_mark(ui.painter(), lr, false);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new(l.pick("SES DIŞA AKTAR", "EXPORT AUDIO"))
                                .size(14.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{:.1} kHz • Stereo • {}",
                                sr as f32 / 1000.0,
                                l.pick("Çevrimdışı Render", "Offline Render")
                            ))
                            .size(10.5)
                            .color(ACCENT_TEAL),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::ui::icons::icon_button(
                            ui,
                            Vec2::splat(24.0),
                            BG_DEEP,
                            BORDER_SUBTLE,
                            l.pick("Kapat", "Close"),
                            |p, r| crate::ui::icons::paint_close_x(p, r, TEXT_SECONDARY),
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });

                ui.add_space(10.0);

                // 3-stat Summary Strip
                Frame::new()
                    .fill(BG_DEEP)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.columns(3, |cols| {
                            cols[0].vertical_centered(|ui| {
                                ui.label(RichText::new(l.pick("SÜRE", "DURATION")).size(9.5).color(TEXT_MUTED));
                                ui.label(RichText::new(format!("{mins:02}:{secs:02}")).monospace().size(13.5).strong().color(TEXT_PRIMARY));
                            });
                            cols[1].vertical_centered(|ui| {
                                ui.label(RichText::new(l.pick("ÖLÇÜ", "BARS")).size(9.5).color(TEXT_MUTED));
                                ui.label(RichText::new(format!("{bars}")).monospace().size(13.5).strong().color(ACCENT_TEAL));
                            });
                            cols[2].vertical_centered(|ui| {
                                ui.label(RichText::new(l.pick("TAHMİNİ BOYUT", "EST. SIZE")).size(9.5).color(TEXT_MUTED));
                                ui.label(RichText::new(est_size_str).monospace().size(13.5).strong().color(ACCENT_ORANGE));
                            });
                        });
                    });

                ui.add_space(12.0);

                // Format section
                ui.label(RichText::new(l.pick("FORMAT", "FORMAT")).size(10.0).strong().color(TEXT_MUTED));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let btn_w = (ui.available_width() - 4.0 * 6.0) / 5.0;
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for fmt in ExportFormat::ALL {
                        let active = self.export_format == fmt;
                        if ui
                            .add_sized(
                                Vec2::new(btn_w, 30.0),
                                egui::Button::new(
                                    RichText::new(fmt.label())
                                        .size(11.5)
                                        .strong()
                                        .color(if active { BG_DEEP } else { TEXT_PRIMARY }),
                                )
                                .corner_radius(CornerRadius::same(5))
                                .fill(if active { ACCENT_ORANGE } else { BG_DEEP })
                                .stroke(Stroke::new(1.0_f32, if active { ACCENT_ORANGE } else { BORDER_SUBTLE })),
                            )
                            .clicked()
                        {
                            self.export_format = fmt;
                        }
                    }
                });
                ui.add_space(3.0);
                ui.label(RichText::new(fmt_desc).size(10.5).color(TEXT_SECONDARY));

                if self.export_format.needs_ffmpeg() && !ffmpeg_available() {
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(l.pick(
                            "Bu format için ffmpeg gerekli: sudo apt install ffmpeg",
                            "ffmpeg required for this format: sudo apt install ffmpeg",
                        ))
                        .size(10.5)
                        .color(crate::ui::theme::ACCENT_RED),
                    );
                }

                ui.add_space(10.0);

                // Scope section
                ui.label(RichText::new(l.pick("KAPSAM", "SCOPE")).size(10.0).strong().color(TEXT_MUTED));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let btn_w = (ui.available_width() - 6.0) * 0.5;
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (scope, tr_l, en_l) in [
                        (ExportScope::ActivePattern, "Aktif Pattern", "Active Pattern"),
                        (ExportScope::FullSong, "Tüm Şarkı (Playlist)", "Full Song (Playlist)"),
                    ] {
                        let active = self.export_scope == scope;
                        if ui
                            .add_sized(
                                Vec2::new(btn_w, 28.0),
                                egui::Button::new(
                                    RichText::new(l.pick(tr_l, en_l))
                                        .size(11.5)
                                        .strong()
                                        .color(if active { BG_DEEP } else { TEXT_PRIMARY }),
                                )
                                .corner_radius(CornerRadius::same(5))
                                .fill(if active { ACCENT_TEAL } else { BG_DEEP })
                                .stroke(Stroke::new(1.0_f32, if active { ACCENT_TEAL } else { BORDER_SUBTLE })),
                            )
                            .clicked()
                        {
                            self.export_scope = scope;
                        }
                    }
                });

                ui.add_space(10.0);

                // Quality section (Bit Depth or Bitrate)
                if self.export_format.is_lossy() {
                    ui.label(RichText::new("BITRATE").size(10.0).strong().color(TEXT_MUTED));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let btn_w = (ui.available_width() - 3.0 * 6.0) / 4.0;
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for br in [128u32, 192, 256, 320] {
                            let active = self.export_bitrate_kbps == br;
                            if ui
                                .add_sized(
                                    Vec2::new(btn_w, 26.0),
                                    egui::Button::new(
                                        RichText::new(format!("{br} kbps"))
                                            .size(11.0)
                                            .strong()
                                            .color(if active { BG_DEEP } else { TEXT_PRIMARY }),
                                    )
                                    .corner_radius(CornerRadius::same(5))
                                    .fill(if active { ACCENT_ORANGE } else { BG_DEEP })
                                    .stroke(Stroke::new(1.0_f32, if active { ACCENT_ORANGE } else { BORDER_SUBTLE })),
                                )
                                .clicked()
                            {
                                self.export_bitrate_kbps = br;
                            }
                        }
                    });
                } else {
                    ui.label(RichText::new(l.pick("BİT DERİNLİĞİ", "BIT DEPTH")).size(10.0).strong().color(TEXT_MUTED));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let btn_w = (ui.available_width() - 6.0) * 0.5;
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (depth, lbl) in [
                            (ExportBitDepth::Int16, "16-bit PCM (CD)"),
                            (ExportBitDepth::Int24, "24-bit PCM (Studio)"),
                        ] {
                            let active = self.export_bit_depth == depth;
                            if ui
                                .add_sized(
                                    Vec2::new(btn_w, 26.0),
                                    egui::Button::new(
                                        RichText::new(lbl)
                                            .size(11.0)
                                            .strong()
                                            .color(if active { BG_DEEP } else { TEXT_PRIMARY }),
                                    )
                                    .corner_radius(CornerRadius::same(5))
                                    .fill(if active { ACCENT_ORANGE } else { BG_DEEP })
                                    .stroke(Stroke::new(1.0_f32, if active { ACCENT_ORANGE } else { BORDER_SUBTLE })),
                                )
                                .clicked()
                            {
                                self.export_bit_depth = depth;
                            }
                        }
                    });
                }

                ui.add_space(6.0);
                ui.checkbox(
                    &mut self.export_stems,
                    RichText::new(l.pick(
                        "Stems olarak dışa aktar (her Mikser İzi ayrı dosya)",
                        "Export as Stems (one file per active Mixer Insert)",
                    ))
                    .size(11.0)
                    .color(TEXT_PRIMARY),
                );

                ui.add_space(10.0);

                // FX Tail slider
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(l.pick("EFEKT KUYRUĞU (TAIL)", "FX TAIL"))
                            .size(10.0)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("+{:.1} sn", self.export_tail_seconds))
                                .monospace()
                                .size(11.0)
                                .color(ACCENT_TEAL),
                        );
                    });
                });
                ui.add_space(2.0);
                ui.spacing_mut().slider_width = ui.available_width() - 6.0;
                ui.add(
                    egui::Slider::new(&mut self.export_tail_seconds, 0.0..=6.0)
                        .show_value(false)
                        .fixed_decimals(1),
                );

                if let Some(pct) = running_progress {
                    ui.add_space(10.0);
                    ui.add(
                        egui::ProgressBar::new(pct)
                            .fill(ACCENT_TEAL)
                            .text(l.fmt_render_progress(pct))
                            .animate(true),
                    );
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let can_start = running_progress.is_none() && self.dialog_rx.is_none();
                    let cta_w = ui.available_width() - 94.0;
                    if ui
                        .add_enabled(
                            can_start,
                            egui::Button::new(
                                RichText::new(l.pick(
                                    "Dosya Seç ve Dışa Aktar…",
                                    "Choose File & Render…",
                                ))
                                .size(12.0)
                                .strong()
                                .color(BG_DEEP),
                            )
                            .min_size(Vec2::new(cta_w, 34.0))
                            .corner_radius(CornerRadius::same(6))
                            .fill(ACCENT_ORANGE),
                        )
                        .clicked()
                    {
                        start_pick = true;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add_sized(
                            Vec2::new(88.0, 34.0),
                            egui::Button::new(
                                RichText::new(l.pick("Kapat", "Close"))
                                    .size(12.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .corner_radius(CornerRadius::same(6))
                            .fill(BG_ELEVATED),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                });
            });

        if start_pick {
            self.open_export_wav_dialog();
        }
        if close {
            self.export_modal_open = false;
        }
    }

    pub(super) fn show_prefs_modal(&mut self, ctx: &egui::Context) {
        if !self.prefs_modal_open {
            return;
        }
        let l = self.lang;
        let mut close = false;
        let mut apply_reconnect = false;
        let mut refresh_devices = false;

        let sr = self
            .audio
            .telemetry
            .actual_sample_rate
            .load(std::sync::atomic::Ordering::Relaxed)
            .max(8000);
        let ch = self
            .audio
            .telemetry
            .actual_channels
            .load(std::sync::atomic::Ordering::Relaxed);
        let midi_ok = self.midi_in.is_connected();

        egui::Window::new(l.pick("Ses & MIDI Ayarları", "Audio & MIDI Settings"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(430.0)
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(l.pick("Çıkış Cihazı", "Output Device"))
                        .size(11.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.horizontal(|ui| {
                    let selected_label = self
                        .audio_device
                        .as_deref()
                        .unwrap_or_else(|| l.pick("Sistem Varsayılanı", "System Default"));
                    egui::ComboBox::from_id_salt("prefs_audio_device")
                        .width(290.0)
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    self.audio_device.is_none(),
                                    l.pick("Sistem Varsayılanı", "System Default"),
                                )
                                .clicked()
                            {
                                self.audio_device = None;
                            }
                            for name in &self.available_output_devices {
                                let is_sel = self.audio_device.as_deref() == Some(name.as_str());
                                if ui.selectable_label(is_sel, name).clicked() {
                                    self.audio_device = Some(name.clone());
                                }
                            }
                        });
                    if ui.button(l.pick("Yenile", "Refresh")).clicked() {
                        refresh_devices = true;
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new(l.pick("Buffer Boyutu (Gecikme)", "Buffer Size (Latency)"))
                        .size(11.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.horizontal(|ui| {
                    for &buf in &[0_u32, 128, 256, 512, 1024] {
                        let label = if buf == 0 {
                            l.pick("Otomatik", "Auto").to_string()
                        } else {
                            format!("{buf}")
                        };
                        if ui
                            .selectable_label(self.audio_buffer_size == buf, label)
                            .clicked()
                        {
                            self.audio_buffer_size = buf;
                        }
                    }
                });

                let latency_text = if self.audio_buffer_size > 0 {
                    format!(
                        "{:.1} ms @ {sr} Hz ({ch} ch)",
                        (self.audio_buffer_size as f32 / sr as f32) * 1000.0
                    )
                } else {
                    format!(
                        "{} @ {sr} Hz ({ch} ch)",
                        l.pick("Otomatik", "Auto")
                    )
                };
                ui.add_space(8.0);
                Frame::new()
                    .fill(BG_DEEP)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}: {latency_text}",
                                l.pick("Durum", "Status")
                            ))
                            .size(11.0)
                            .color(ACCENT_TEAL),
                        );
                        ui.label(
                            RichText::new(format!(
                                "MIDI: {}",
                                if midi_ok {
                                    l.pick("Bağlı", "Connected")
                                } else {
                                    l.pick("Cihaz bulunamadı", "No device detected")
                                }
                            ))
                            .size(11.0)
                            .color(if midi_ok { ACCENT_TEAL } else { TEXT_MUTED }),
                        );
                    });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(l.pick(
                                    "Uygula ve Yeniden Bağlan",
                                    "Apply & Reconnect",
                                ))
                                .strong()
                                .color(BG_DEEP),
                            )
                            .fill(ACCENT_ORANGE),
                        )
                        .clicked()
                    {
                        apply_reconnect = true;
                    }
                    if ui.button(l.pick("Kapat", "Close")).clicked() {
                        close = true;
                    }
                });
            });

        if refresh_devices {
            self.available_output_devices = AudioEngine::list_output_devices();
        }
        if apply_reconnect {
            self.save_settings();
            self.audio.reconnect_with_prefs(
                &self.project,
                self.audio_device.as_deref(),
                (self.audio_buffer_size > 0).then_some(self.audio_buffer_size),
            );
            for (&sid, data) in &self.loaded_samples {
                self.audio.send(AudioCommand::LoadSampleSlot {
                    sample_id: sid,
                    data: data.clone(),
                });
            }
            self.toast(l.pick(
                "Ses ayarları uygulandı.",
                "Audio settings applied.",
            ));
            close = true;
        }
        if close {
            self.prefs_modal_open = false;
        }
    }

    pub(super) fn show_close_confirm_modal(&mut self, ctx: &egui::Context) {
        if !self.close_confirm_open {
            return;
        }
        let l = self.lang;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("close_confirm_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, egui::Color32::from_black_alpha(150));
            });

        let mut do_save = false;
        let mut do_discard = false;
        let mut do_cancel = false;

        egui::Window::new(l.pick("Kaydedilmemiş Değişiklikler", "Unsaved Changes"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(380.0)
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.2_f32, ACCENT_ORANGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(l.pick(
                        "Projede kaydedilmemiş değişiklikler var.\nÇıkmadan önce kaydetmek ister misin?",
                        "You have unsaved changes in this project.\nDo you want to save before exiting?",
                    ))
                    .size(12.5)
                    .color(TEXT_PRIMARY),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(l.pick("Kaydet", "Save"))
                                    .strong()
                                    .color(BG_DEEP),
                            )
                            .fill(ACCENT_ORANGE)
                            .min_size(Vec2::new(88.0, 28.0)),
                        )
                        .clicked()
                    {
                        do_save = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(l.pick("Kaydetme", "Don't Save"))
                                    .color(TEXT_PRIMARY),
                            )
                            .fill(BG_ELEVATED)
                            .min_size(Vec2::new(88.0, 28.0)),
                        )
                        .clicked()
                    {
                        do_discard = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(l.pick("İptal", "Cancel")).color(TEXT_SECONDARY),
                            )
                            .min_size(Vec2::new(72.0, 28.0)),
                        )
                        .clicked()
                    {
                        do_cancel = true;
                    }
                });
            });

        if do_save {
            self.close_confirm_open = false;
            if let Some(path) = self.project_path.clone() {
                self.close_after_save = true;
                self.save_to_path(path, ctx);
            } else {
                self.close_after_save = true;
                self.save_project_as_dialog();
            }
        } else if do_discard {
            self.close_confirm_open = false;
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if do_cancel {
            self.close_confirm_open = false;
            self.close_after_save = false;
        }
    }
}
