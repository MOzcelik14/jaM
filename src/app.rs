use crate::audio::command::{AudioCommand, SampleData};
use crate::audio::export::{
    export_project_audio, export_project_stems, ffmpeg_available, render_playlist_range_to_sample,
    ExportBitDepth, ExportConfig, ExportFormat, ExportScope,
};
use crate::audio::midi_in::{MidiInEvent, MidiInputMonitor};
use crate::audio::sampler::{SampleLoadPurpose, SampleLoader};
use crate::audio::AudioEngine;
use crate::i18n::Lang;
use crate::model::history::HistoryStack;
use crate::model::{
    AutomationTarget, Channel, InstrumentKind, PlaylistClipKind, ProjectState, MAX_CHANNELS,
    MAX_MIXER_TRACKS, MAX_SAMPLES, PPQ, TICKS_PER_BAR, TOTAL_MIXER_TRACKS,
};
use crate::ui::browser::FileBrowser;
use crate::ui::icons::paint_wave;
use crate::ui::mixer;
use crate::ui::piano_roll::PianoRollState;
use crate::ui::playlist::{ConsolidateRequest, PlaylistState};
use crate::ui::theme::{
    apply_jam_theme, ACCENT_ORANGE, ACCENT_TEAL, BG_DARK, BG_DEEP, BG_ELEVATED, BG_PANEL,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::{channel_rack, transport, ActiveTab};
use crossbeam_channel::Receiver;
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

enum DialogEvent {
    PickedSampleFolder(PathBuf),
    OpenProject(PathBuf),
    SaveProject(PathBuf),
    ExportWav(PathBuf),
    ExportStemsDir(PathBuf),
    BundleProjectDir(PathBuf),
    ExportZip(PathBuf),
}

struct ActiveExportJob {
    path: PathBuf,
    progress: Arc<AtomicU32>,
    result_rx: Receiver<Result<(), String>>,
}

struct ActiveConsolidateJob {
    req: ConsolidateRequest,
    result_rx: Receiver<Result<SampleData, String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitBottomTab {
    Mixer,
    PianoRoll,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct AppSettings {
    #[serde(default)]
    lang_en: bool,
    #[serde(default)]
    split_view: bool,
    #[serde(default)]
    last_browser_dir: Option<PathBuf>,
    #[serde(default = "default_true")]
    show_welcome_on_startup: bool,
    #[serde(default)]
    recent_projects: Vec<PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            lang_en: false,
            split_view: false,
            last_browser_dir: None,
            show_welcome_on_startup: true,
            recent_projects: Vec::new(),
        }
    }
}

impl AppSettings {
    fn config_dir() -> Option<PathBuf> {
        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return Some(PathBuf::from(appdata).join("jam"));
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(home) = std::env::var_os("HOME") {
                return Some(PathBuf::from(home).join("Library/Application Support/jam"));
            }
        }
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/jam"))
    }

    fn path() -> Option<PathBuf> {
        Self::config_dir().map(|d| d.join("settings.json"))
    }

    fn autosave_path() -> Option<PathBuf> {
        Self::config_dir().map(|d| d.join("autosave.jam"))
    }

    fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

pub struct JamApp {
    pub project: ProjectState,
    pub project_path: Option<PathBuf>,
    pub audio: AudioEngine,
    pub active_tab: ActiveTab,
    pub lang: Lang,
    pub split_view: bool,
    pub show_welcome: bool,
    pub show_welcome_on_startup: bool,
    pub recent_projects: Vec<PathBuf>,
    split_bottom_tab: SplitBottomTab,
    pub selected_channel: usize,
    pub selected_mixer_track: usize,
    pub typing_keyboard_enabled: bool,
    pub is_recording: bool,
    pub metronome_enabled: bool,
    pub count_in_bars: u8,
    pub history: HistoryStack,
    pub midi_in: MidiInputMonitor,
    pub input_rec: crate::audio::input_rec::LiveInputRecorder,
    pub browser_open: bool,
    pub browser: FileBrowser,
    pub piano_roll: PianoRollState,
    pub playlist_ui: PlaylistState,
    pub sample_loader: SampleLoader,
    pub loaded_samples: HashMap<usize, Arc<SampleData>>,
    pub sample_path_to_id: HashMap<PathBuf, usize>,
    next_sample_id: usize,
    dragging_sample: Option<PathBuf>,
    dialog_rx: Option<Receiver<DialogEvent>>,
    pending_sample_loads: usize,
    export_modal_open: bool,
    about_modal_open: bool,
    shortcuts_modal_open: bool,
    export_scope: ExportScope,
    export_format: ExportFormat,
    export_stems: bool,
    export_bit_depth: ExportBitDepth,
    export_bitrate_kbps: u32,
    export_tail_seconds: f32,
    export_job: Option<ActiveExportJob>,
    consolidate_job: Option<ActiveConsolidateJob>,
    pub status_toast: Option<(String, std::time::Instant)>,
    pub meter_l: [f32; TOTAL_MIXER_TRACKS],
    pub meter_r: [f32; TOTAL_MIXER_TRACKS],
}

impl JamApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_jam_theme(&cc.egui_ctx);
        let settings = AppSettings::load();
        let mut browser = FileBrowser::new();
        if let Some(dir) = settings.last_browser_dir.filter(|p| p.is_dir()) {
            browser.set_root_dir(dir);
        }
        let project = ProjectState::default_starter();
        let history = HistoryStack::new(&project);
        let midi_in = MidiInputMonitor::spawn();
        let audio = AudioEngine::start(&project);
        Self {
            project,
            project_path: None,
            audio,
            active_tab: ActiveTab::ChannelRack,
            lang: if settings.lang_en { Lang::En } else { Lang::Tr },
            split_view: settings.split_view,
            show_welcome: settings.show_welcome_on_startup,
            show_welcome_on_startup: settings.show_welcome_on_startup,
            recent_projects: settings.recent_projects,
            split_bottom_tab: SplitBottomTab::Mixer,
            selected_channel: 0,
            selected_mixer_track: 0,
            typing_keyboard_enabled: true,
            is_recording: false,
            metronome_enabled: false,
            count_in_bars: 1,
            history,
            midi_in,
            input_rec: crate::audio::input_rec::LiveInputRecorder::new(),
            browser_open: true,
            browser,
            piano_roll: PianoRollState::new(),
            playlist_ui: PlaylistState::new(),
            sample_loader: SampleLoader::spawn(),
            loaded_samples: HashMap::new(),
            sample_path_to_id: HashMap::new(),
            next_sample_id: 0,
            dragging_sample: None,
            dialog_rx: None,
            pending_sample_loads: 0,
            export_modal_open: false,
            about_modal_open: false,
            shortcuts_modal_open: false,
            export_scope: ExportScope::ActivePattern,
            export_format: ExportFormat::Wav,
            export_stems: false,
            export_bit_depth: ExportBitDepth::Int24,
            export_bitrate_kbps: 320,
            export_tail_seconds: 2.0,
            export_job: None,
            consolidate_job: None,
            status_toast: None,
            meter_l: [0.0; TOTAL_MIXER_TRACKS],
            meter_r: [0.0; TOTAL_MIXER_TRACKS],
        }
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some((msg.into(), std::time::Instant::now()));
    }

    fn update_window_title(&self, ctx: &egui::Context) {
        let title = match &self.project_path {
            Some(p) => {
                let name = p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "project.jam".to_string());
                format!("jaM. — {name}")
            }
            None => "jaM.".to_string(),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }

    fn register_sample(&mut self, path: PathBuf, data: Arc<SampleData>) -> Option<usize> {
        if let Some(&id) = self.sample_path_to_id.get(&path) {
            self.loaded_samples.insert(id, data.clone());
            self.audio
                .send(AudioCommand::LoadSampleSlot { sample_id: id, data });
            return Some(id);
        }
        if self.next_sample_id >= MAX_SAMPLES {
            let msg = self
                .lang
                .pick("Örnek bankası sınırına ulaşıldı (256)", "Sample bank limit reached (256)");
            self.toast(msg);
            return None;
        }
        let id = self.next_sample_id;
        self.next_sample_id += 1;
        self.sample_path_to_id.insert(path, id);
        self.loaded_samples.insert(id, data.clone());
        self.audio
            .send(AudioCommand::LoadSampleSlot { sample_id: id, data });
        Some(id)
    }

    fn preview_sample_path(&mut self, path: PathBuf) {
        if let Some(&id) = self.sample_path_to_id.get(&path) {
            if let Some(data) = self.loaded_samples.get(&id).cloned() {
                self.audio.send(AudioCommand::PreviewSample { data });
                return;
            }
        }
        self.pending_sample_loads += 1;
        self.sample_loader.request(path, SampleLoadPurpose::Preview);
    }

    fn add_sampler_channel_from_path(&mut self, path: PathBuf) {
        if self.project.channels.len() >= MAX_CHANNELS {
            let msg = self
                .lang
                .pick("Kanal sınırına ulaşıldı (32)", "Channel limit reached (32)");
            self.toast(msg);
            return;
        }
        if let Some(&id) = self.sample_path_to_id.get(&path) {
            if let Some(data) = self.loaded_samples.get(&id).cloned() {
                self.insert_sampler_channel(path, id, data);
                return;
            }
        }
        self.pending_sample_loads += 1;
        self.sample_loader
            .request(path, SampleLoadPurpose::AddChannel);
    }

    fn insert_sampler_channel(&mut self, path: PathBuf, sample_id: usize, data: Arc<SampleData>) {
        if self.project.channels.len() >= MAX_CHANNELS {
            return;
        }
        let track = (self.project.channels.len() + 1).min(MAX_MIXER_TRACKS);
        let name = data.name.clone();
        let ch = Channel::new_sampler(&name, path, Some(sample_id), track);
        let idx = self.project.add_channel(ch);
        self.selected_channel = idx;
        self.audio
            .send(AudioCommand::SetChannelCount(self.project.channels.len()));
        self.audio.sync_channel(idx, &self.project);
        self.audio
            .sync_pattern(self.project.active_pattern, &self.project);
        self.audio.send(AudioCommand::TriggerNote {
            channel_idx: idx,
            midi_note: 60,
            velocity: 0.9,
            duration_ticks: None,
        });
        let msg = self.lang.fmt_added_sampler(&name);
        self.toast(msg);
    }

    fn insert_playlist_audio_clip(
        &mut self,
        path: PathBuf,
        sample_id: usize,
        data: Arc<SampleData>,
        track_idx: usize,
        start_tick: u32,
    ) {
        let secs = data.duration_seconds();
        let beats = secs * (self.project.bpm / 60.0);
        let dur_ticks = (beats * PPQ as f32).round().max(48.0) as u32;
        let mixer_track = self
            .project
            .playlist
            .tracks
            .get(track_idx)
            .and_then(|t| t.mixer_track)
            .unwrap_or(0);
        let name = data.name.clone();
        self.playlist_ui.push_undo(&self.project.playlist);
        self.project.playlist.add_audio_clip(
            track_idx,
            start_tick,
            dur_ticks,
            Some(path),
            Some(sample_id),
            name.clone(),
            mixer_track,
        );
        self.audio.sync_playlist(&self.project);
        let msg = match self.lang {
            Lang::Tr => format!("Playlist'e ses klibi eklendi: {name}"),
            Lang::En => format!("Added audio clip to Playlist: {name}"),
        };
        self.toast(msg);
    }

    fn create_automation_clip(&mut self, target: AutomationTarget) {
        let initial_norm = self.project.automation_target_current_norm(target);
        let name = self
            .project
            .automation_target_label(target, self.lang == Lang::Tr);
        let (start_tick, length_ticks) = if self.project.playlist.loop_enabled
            && self.project.playlist.loop_end_tick > self.project.playlist.loop_start_tick
        {
            (
                self.project.playlist.loop_start_tick,
                self.project.playlist.loop_end_tick - self.project.playlist.loop_start_tick,
            )
        } else {
            (0, TICKS_PER_BAR * 4)
        };
        let track_idx = self
            .project
            .playlist
            .find_free_track_for_automation(start_tick, start_tick.saturating_add(length_ticks));
        self.playlist_ui.push_undo(&self.project.playlist);
        self.project.playlist.add_automation_clip(
            track_idx,
            start_tick,
            length_ticks,
            target,
            name.clone(),
            initial_norm,
        );
        self.audio.sync_playlist(&self.project);
        if !self.split_view {
            self.active_tab = ActiveTab::Playlist;
        }
        let msg = match self.lang {
            Lang::Tr => format!("Otomasyon klibi oluşturuldu: {name}"),
            Lang::En => format!("Created automation clip: {name}"),
        };
        self.toast(msg);
    }

    fn save_settings(&self) {
        AppSettings {
            lang_en: self.lang == Lang::En,
            split_view: self.split_view,
            last_browser_dir: Some(self.browser.root_dir.clone()),
            show_welcome_on_startup: self.show_welcome_on_startup,
            recent_projects: self.recent_projects.clone(),
        }
        .save();
    }

    fn record_recent(&mut self, path: &PathBuf) {
        self.recent_projects.retain(|p| p != path);
        self.recent_projects.insert(0, path.clone());
        self.recent_projects.truncate(10);
        self.save_settings();
    }

    fn load_demo_project(&mut self, demo: crate::model::demos::DemoId, ctx: &egui::Context) {
        self.audio.send(AudioCommand::Stop);
        self.audio.send(AudioCommand::ClearAllSamples);
        self.loaded_samples.clear();
        self.sample_path_to_id.clear();
        self.next_sample_id = 0;
        self.project = demo.build();
        self.project_path = None;
        self.selected_channel = 0;
        self.selected_mixer_track = 0;
        self.playlist_ui.clear_history();
        self.history.reset(&self.project);
        self.audio.sync_full_project(&self.project);
        self.active_tab = ActiveTab::Playlist;
        self.show_welcome = false;
        self.update_window_title(ctx);
        let msg = match self.lang {
            Lang::Tr => format!("Demo yüklendi: {} ({} BPM)", self.lang.demo_title(demo), demo.bpm()),
            Lang::En => format!("Loaded demo: {} ({} BPM)", self.lang.demo_title(demo), demo.bpm()),
        };
        self.toast(msg);
    }

    fn new_project(&mut self, ctx: &egui::Context) {
        self.audio.send(AudioCommand::Stop);
        self.audio.send(AudioCommand::ClearAllSamples);
        self.loaded_samples.clear();
        self.sample_path_to_id.clear();
        self.next_sample_id = 0;
        self.project = ProjectState::default_starter();
        self.project_path = None;
        self.selected_channel = 0;
        self.selected_mixer_track = 0;
        self.playlist_ui.clear_history();
        self.history.reset(&self.project);
        self.audio.sync_full_project(&self.project);
        self.update_window_title(ctx);
        let msg = self
            .lang
            .pick("Yeni başlangıç projesi oluşturuldu", "Created new starter project");
        self.toast(msg);
    }

    fn save_to_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        match self.project.save_to_file(&path) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "project.jam".to_string());
                self.project_path = Some(path.clone());
                self.record_recent(&path);
                self.update_window_title(ctx);
                let msg = self.lang.fmt_saved(&name);
                self.toast(msg);
            }
            Err(err) => {
                let msg = self.lang.fmt_error_save(&err);
                self.toast(msg);
            }
        }
    }

    fn load_from_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        match ProjectState::load_from_file(&path) {
            Ok(loaded) => {
                self.audio.send(AudioCommand::Stop);
                self.audio.send(AudioCommand::ClearAllSamples);
                self.loaded_samples.clear();
                self.sample_path_to_id.clear();
                self.next_sample_id = 0;
                self.project = loaded;
                self.project_path = Some(path.clone());
                if AppSettings::autosave_path().as_deref() != Some(path.as_path()) {
                    self.record_recent(&path);
                }
                self.show_welcome = false;
                self.selected_channel = 0;
                self.selected_mixer_track = 0;
                self.playlist_ui.clear_history();
                self.history.reset(&self.project);
                self.audio.sync_full_project(&self.project);
                self.update_window_title(ctx);

                for (ch_idx, ch) in self.project.channels.iter().enumerate() {
                    if let InstrumentKind::Sampler(smp) = &ch.instrument {
                        if let Some(p) = smp.sample_path.clone() {
                            self.pending_sample_loads += 1;
                            self.sample_loader.request(
                                p,
                                SampleLoadPurpose::ReloadChannel {
                                    channel_idx: ch_idx,
                                },
                            );
                        }
                    }
                }
                for clip in &self.project.playlist.clips {
                    if let PlaylistClipKind::Audio {
                        sample_path: Some(p),
                        ..
                    } = &clip.kind
                    {
                        self.pending_sample_loads += 1;
                        self.sample_loader.request(
                            p.clone(),
                            SampleLoadPurpose::ReloadAudioClip { clip_id: clip.id },
                        );
                    }
                }

                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "project.jam".to_string());
                let msg = self.lang.fmt_loaded(&name);
                self.toast(msg);
            }
            Err(err) => {
                let msg = self.lang.fmt_error_load(&err);
                self.toast(msg);
            }
        }
    }

    fn start_export_job(&mut self, out_path: PathBuf) {
        if self.export_job.is_some() {
            return;
        }
        let fmt = self.export_format;
        let cfg = ExportConfig {
            path: out_path.clone(),
            format: fmt,
            scope: self.export_scope,
            bit_depth: self.export_bit_depth,
            bitrate_kbps: self.export_bitrate_kbps,
            sample_rate: fmt.preferred_sample_rate(),
            tail_seconds: self.export_tail_seconds,
        };
        let proj_snapshot = self.project.clone();
        let samples_snapshot = self.loaded_samples.clone();
        let progress = Arc::new(AtomicU32::new(0));
        let prog_worker = progress.clone();
        let (tx, rx) = crossbeam_channel::bounded(1);

        thread::spawn(move || {
            let res = export_project_audio(&proj_snapshot, &samples_snapshot, &cfg, prog_worker);
            let _ = tx.send(res);
        });

        self.export_job = Some(ActiveExportJob {
            path: out_path,
            progress,
            result_rx: rx,
        });
    }

    fn poll_export_job(&mut self) {
        let mut finished = None;
        if let Some(job) = self.export_job.as_ref() {
            if let Ok(res) = job.result_rx.try_recv() {
                finished = Some((job.path.clone(), res));
            }
        }
        if let Some((path, res)) = finished {
            self.export_job = None;
            match res {
                Ok(()) => {
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "bounce.wav".to_string());
                    let msg = self.lang.fmt_exported(&name);
                    self.toast(msg);
                }
                Err(err) => {
                    let msg = self.lang.fmt_error_export(&err);
                    self.toast(msg);
                }
            }
        }
    }

    fn start_consolidate_job(&mut self, req: ConsolidateRequest) {
        if self.consolidate_job.is_some() || req.end_tick <= req.start_tick {
            return;
        }
        let proj_snap = self.project.clone();
        let samples_snap = self.loaded_samples.clone();
        let sr = (self.audio.sample_rate.max(8000.0)) as u32;
        let label = match req.only_track {
            Some(ti) => format!(
                "{} (Bounce)",
                self.project
                    .playlist
                    .tracks
                    .get(ti)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Track")
            ),
            None => "Consolidated".to_string(),
        };
        let (tx, rx) = crossbeam_channel::bounded(1);
        thread::spawn(move || {
            let res = render_playlist_range_to_sample(
                &proj_snap,
                &samples_snap,
                req.start_tick,
                req.end_tick,
                req.only_track,
                sr,
                label,
            );
            let _ = tx.send(res);
        });
        self.consolidate_job = Some(ActiveConsolidateJob { req, result_rx: rx });
        let msg = self
            .lang
            .pick("Sese donduruluyor…", "Consolidating to audio…");
        self.toast(msg);
    }

    fn poll_consolidate_job(&mut self) {
        let mut finished = None;
        if let Some(job) = self.consolidate_job.as_ref() {
            if let Ok(res) = job.result_rx.try_recv() {
                finished = Some((job.req, res));
            }
        }
        if let Some((req, res)) = finished {
            self.consolidate_job = None;
            match res {
                Ok(data) => {
                    let arc = Arc::new(data);
                    let name = arc.name.clone();
                    let fake_path = PathBuf::from(format!("__consolidated_{}_{}.wav", name, self.next_sample_id));
                    if let Some(sample_id) = self.register_sample(fake_path, arc) {
                        self.playlist_ui.push_undo(&self.project.playlist);
                        if req.mute_source_clips {
                            for c in &mut self.project.playlist.clips {
                                let in_track = req.only_track.map(|t| c.track_idx == t).unwrap_or(true);
                                if in_track
                                    && c.start_tick < req.end_tick
                                    && c.end_tick() > req.start_tick
                                    && !matches!(c.kind, PlaylistClipKind::Automation { .. })
                                {
                                    c.muted = true;
                                }
                            }
                        }
                        let track_idx = self
                            .project
                            .playlist
                            .find_free_track_for_automation(req.start_tick, req.end_tick);
                        self.project.playlist.add_audio_clip(
                            track_idx,
                            req.start_tick,
                            req.end_tick - req.start_tick,
                            None,
                            Some(sample_id),
                            name.clone(),
                            0,
                        );
                        self.audio.sync_playlist(&self.project);
                        let msg = match self.lang {
                            Lang::Tr => format!("Sese donduruldu: {name}"),
                            Lang::En => format!("Consolidated: {name}"),
                        };
                        self.toast(msg);
                    }
                }
                Err(err) => {
                    let msg = self.lang.fmt_error_export(&err);
                    self.toast(msg);
                }
            }
        }
    }

    fn poll_sample_loader(&mut self) {
        while let Some(res) = self.sample_loader.try_recv() {
            self.pending_sample_loads = self.pending_sample_loads.saturating_sub(1);
            match res.data {
                Ok(data) => match res.purpose {
                    SampleLoadPurpose::Preview => {
                        let _ = self.register_sample(res.path, data.clone());
                        self.audio.send(AudioCommand::PreviewSample { data });
                    }
                    SampleLoadPurpose::AddChannel => {
                        if let Some(id) = self.register_sample(res.path.clone(), data.clone()) {
                            self.insert_sampler_channel(res.path, id, data);
                        }
                    }
                    SampleLoadPurpose::AddPlaylistAudioClip {
                        track_idx,
                        start_tick,
                    } => {
                        if let Some(id) = self.register_sample(res.path.clone(), data.clone()) {
                            self.insert_playlist_audio_clip(
                                res.path,
                                id,
                                data,
                                track_idx,
                                start_tick,
                            );
                        }
                    }
                    SampleLoadPurpose::ReloadChannel { channel_idx } => {
                        if let Some(id) = self.register_sample(res.path, data.clone()) {
                            if let Some(ch) = self.project.channels.get_mut(channel_idx) {
                                if let InstrumentKind::Sampler(smp) = &mut ch.instrument {
                                    smp.sample_id = Some(id);
                                    smp.sample_name = data.name.clone();
                                }
                            }
                            self.audio.sync_channel(channel_idx, &self.project);
                        }
                    }
                    SampleLoadPurpose::ReloadAudioClip { clip_id } => {
                        if let Some(id) = self.register_sample(res.path, data) {
                            if let Some(clip) = self
                                .project
                                .playlist
                                .clips
                                .iter_mut()
                                .find(|c| c.id == clip_id)
                            {
                                if let PlaylistClipKind::Audio { sample_id, .. } = &mut clip.kind {
                                    *sample_id = Some(id);
                                }
                            }
                            self.audio.sync_playlist(&self.project);
                        }
                    }
                },
                Err(err) => {
                    let msg = self.lang.fmt_error_wav(&err);
                    self.toast(msg);
                }
            }
        }
    }

    fn poll_dialogs(&mut self, ctx: &egui::Context) {
        let mut received = None;
        let mut disconnected = false;
        if let Some(rx) = self.dialog_rx.as_ref() {
            match rx.try_recv() {
                Ok(event) => received = Some(event),
                Err(crossbeam_channel::TryRecvError::Disconnected) => disconnected = true,
                Err(crossbeam_channel::TryRecvError::Empty) => {}
            }
        }
        if received.is_some() || disconnected {
            self.dialog_rx = None;
        }
        if let Some(event) = received {
            match event {
                DialogEvent::PickedSampleFolder(dir) => {
                    self.browser.set_root_dir(dir);
                }
                DialogEvent::OpenProject(path) => {
                    self.load_from_path(path, ctx);
                }
                DialogEvent::SaveProject(mut path) => {
                    if path.extension().and_then(|e| e.to_str()) != Some("jam") {
                        path.set_extension("jam");
                    }
                    self.save_to_path(path, ctx);
                }
                DialogEvent::ExportWav(mut path) => {
                    let ext = self.export_format.ext();
                    if path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case(ext))
                        != Some(true)
                    {
                        path.set_extension(ext);
                    }
                    self.start_export_job(path);
                }
                DialogEvent::ExportStemsDir(dir) => {
                    self.start_stems_export_job(dir);
                }
                DialogEvent::ExportZip(mut path) => {
                    if path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("zip"))
                        != Some(true)
                    {
                        path.set_extension("zip");
                    }
                    match self.project.export_zip(&path) {
                        Ok(count) => {
                            let msg = self.lang.pick("ZIP arşivi oluşturuldu", "ZIP exported");
                            self.toast(format!("{msg}: {} ({count} sample)", path.display()));
                        }
                        Err(e) => {
                            self.toast(format!("ZIP error: {e}"));
                        }
                    }
                }
                DialogEvent::BundleProjectDir(dir) => {
                    let name = self
                        .project_path
                        .as_ref()
                        .and_then(|p| p.file_stem())
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "jaM_bundle".to_string());
                    match self.project.bundle_to_dir(&dir, &name) {
                        Ok((jam_path, count)) => {
                            let msg = self.lang.pick(
                                "Proje paketlendi",
                                "Project bundled",
                            );
                            self.toast(format!("{msg}: {} ({count} sample)", jam_path.display()));
                        }
                        Err(e) => {
                            self.toast(format!("Bundle error: {e}"));
                        }
                    }
                }
            }
        }
    }

    fn open_folder_dialog(&mut self) {
        if self.dialog_rx.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        let start_dir = self.browser.root_dir.clone();
        self.dialog_rx = Some(rx);
        thread::spawn(move || {
            if let Some(folder) = rfd::FileDialog::new()
                .set_directory(&start_dir)
                .pick_folder()
            {
                let _ = tx.send(DialogEvent::PickedSampleFolder(folder));
            }
        });
    }

    fn open_project_dialog(&mut self) {
        if self.dialog_rx.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.dialog_rx = Some(rx);
        thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("jaM Project", &["jam"])
                .pick_file()
            {
                let _ = tx.send(DialogEvent::OpenProject(path));
            }
        });
    }

    fn save_project_as_dialog(&mut self) {
        if self.dialog_rx.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.dialog_rx = Some(rx);
        thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("jaM Project", &["jam"])
                .set_file_name("untitled.jam")
                .save_file()
            {
                let _ = tx.send(DialogEvent::SaveProject(path));
            }
        });
    }

    fn open_export_zip_dialog(&mut self) {
        if self.dialog_rx.is_some() {
            return;
        }
        let default_name = self
            .project_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| format!("{}.zip", s.to_string_lossy()))
            .unwrap_or_else(|| "jaM_project.zip".to_string());
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.dialog_rx = Some(rx);
        thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("ZIP Archive", &["zip"])
                .set_file_name(default_name)
                .save_file()
            {
                let _ = tx.send(DialogEvent::ExportZip(path));
            }
        });
    }

    fn open_bundle_dialog(&mut self) {
        if self.dialog_rx.is_some() {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.dialog_rx = Some(rx);
        thread::spawn(move || {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                let _ = tx.send(DialogEvent::BundleProjectDir(dir));
            }
        });
    }

    fn perform_undo(&mut self) {
        if let Some(prev) = self.history.undo(&self.project) {
            self.project = prev;
            self.project.ensure_valid();
            self.audio.sync_full_project(&self.project);
            self.toast(self.lang.pick("Geri alındı", "Undone"));
        }
    }

    fn perform_redo(&mut self) {
        if let Some(next) = self.history.redo(&self.project) {
            self.project = next;
            self.project.ensure_valid();
            self.audio.sync_full_project(&self.project);
            self.toast(self.lang.pick("İleri alındı", "Redone"));
        }
    }

    fn poll_midi_in(&mut self) {
        let ch_idx = self.selected_channel;
        if ch_idx >= self.project.channels.len() {
            while self.midi_in.rx.try_recv().is_ok() {}
            return;
        }
        let is_playing = self.audio.telemetry.is_playing.load(Ordering::Relaxed);
        let cur_tick = self.audio.telemetry.playhead_tick().max(0.0) as u32;
        while let Ok(ev) = self.midi_in.rx.try_recv() {
            match ev {
                MidiInEvent::NoteOn { note, velocity } => {
                    let vel = (velocity as f32 / 127.0).clamp(0.05, 1.0);
                    self.audio.send(AudioCommand::TriggerNote {
                        channel_idx: ch_idx,
                        midi_note: note,
                        velocity: vel,
                        duration_ticks: Some(PPQ),
                    });
                    if self.is_recording && is_playing {
                        let pat = self.project.active_pattern_mut();
                        let len = pat.length_ticks().max(TICKS_PER_BAR);
                        let local_tick = cur_tick % len;
                        let snap = (PPQ / 4).max(1);
                        let q_tick = ((local_tick + snap / 2) / snap) * snap;
                        if ch_idx < pat.piano_roll.len() {
                            pat.piano_roll[ch_idx].push(crate::model::Note {
                                midi_note: note,
                                start_tick: q_tick % len,
                                duration_ticks: snap,
                                velocity: vel,
                                slide: false,
                            });
                            let p_idx = self.project.active_pattern;
                            self.audio.sync_pattern(p_idx, &self.project);
                        }
                    }
                }
                MidiInEvent::NoteOff { note } => {
                    let _ = note;
                }
            }
        }
    }

    fn start_stems_export_job(&mut self, out_dir: PathBuf) {
        if self.export_job.is_some() {
            return;
        }
        let fmt = self.export_format;
        let job_path = out_dir.clone();
        let cfg = ExportConfig {
            path: out_dir.clone(),
            format: fmt,
            scope: self.export_scope,
            bit_depth: self.export_bit_depth,
            bitrate_kbps: self.export_bitrate_kbps,
            sample_rate: fmt.preferred_sample_rate(),
            tail_seconds: self.export_tail_seconds,
        };
        let proj_snapshot = self.project.clone();
        let samples_snapshot = self.loaded_samples.clone();
        let progress = Arc::new(AtomicU32::new(0));
        let prog_worker = progress.clone();
        let (tx, rx) = crossbeam_channel::bounded(1);

        thread::spawn(move || {
            let res = export_project_stems(
                &proj_snapshot,
                &samples_snapshot,
                &out_dir,
                &cfg,
                prog_worker,
            )
            .map(|_| ());
            let _ = tx.send(res);
        });

        self.export_job = Some(ActiveExportJob {
            path: job_path,
            progress,
            result_rx: rx,
        });
    }

    fn open_export_wav_dialog(&mut self) {
        if self.dialog_rx.is_some() {
            return;
        }
        let fmt = self.export_format;
        let stems = self.export_stems;
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.dialog_rx = Some(rx);
        thread::spawn(move || {
            if stems {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let _ = tx.send(DialogEvent::ExportStemsDir(dir));
                }
            } else if let Some(path) = rfd::FileDialog::new()
                .add_filter(fmt.filter_name(), &[fmt.ext()])
                .set_file_name(format!("jaM_bounce.{}", fmt.ext()))
                .save_file()
            {
                let _ = tx.send(DialogEvent::ExportWav(path));
            }
        });
    }

    fn trigger_save(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.project_path.clone() {
            self.save_to_path(path, ctx);
        } else {
            self.save_project_as_dialog();
        }
    }

    fn update_meters(&mut self) -> bool {
        let mut any_active = false;
        for t in 0..TOTAL_MIXER_TRACKS {
            let (raw_l, raw_r) = self.audio.telemetry.track_peak(t);
            self.meter_l[t] = (self.meter_l[t] * 0.84).max(raw_l);
            self.meter_r[t] = (self.meter_r[t] * 0.84).max(raw_r);
            if self.meter_l[t] > 0.001 || self.meter_r[t] > 0.001 {
                any_active = true;
            }
        }
        any_active
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (ctrl_s, ctrl_shift_s, ctrl_o, ctrl_n) = ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            (
                cmd && !shift && i.key_pressed(egui::Key::S),
                cmd && shift && i.key_pressed(egui::Key::S),
                cmd && i.key_pressed(egui::Key::O),
                cmd && i.key_pressed(egui::Key::N),
            )
        });
        if ctrl_s {
            self.trigger_save(ctx);
        } else if ctrl_shift_s {
            self.save_project_as_dialog();
        } else if ctrl_o {
            self.open_project_dialog();
        } else if ctrl_n {
            self.new_project(ctx);
        }

        if ctx.wants_keyboard_input() {
            return;
        }
        let mut toggle_play = false;
        let mut do_undo = false;
        let mut do_redo = false;
        let mut next_tab = None;

        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space) {
                toggle_play = true;
            }
            if (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Z) {
                if i.modifiers.shift {
                    do_redo = true;
                } else {
                    do_undo = true;
                }
            }
            if (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::Y) {
                do_redo = true;
            }
            if i.key_pressed(egui::Key::F5) {
                next_tab = Some(ActiveTab::Playlist);
            }
            if i.key_pressed(egui::Key::F6) {
                next_tab = Some(ActiveTab::ChannelRack);
            }
            if i.key_pressed(egui::Key::F7) {
                next_tab = Some(ActiveTab::PianoRoll);
            }
            if i.key_pressed(egui::Key::F9) {
                next_tab = Some(ActiveTab::Mixer);
            }
        });

        if do_undo {
            self.perform_undo();
        }
        if do_redo {
            self.perform_redo();
        }
        if toggle_play {
            let playing = self.audio.telemetry.is_playing.load(Ordering::Relaxed);
            let counting = self.audio.telemetry.count_in_active.load(Ordering::Relaxed);
            if playing || counting {
                self.audio.send(AudioCommand::Stop);
            } else if self.is_recording && self.count_in_bars > 0 {
                self.audio.send(AudioCommand::PlayWithCountIn {
                    bars: self.count_in_bars,
                });
            } else {
                self.audio.send(AudioCommand::Play);
            }
        }
        if let Some(tab) = next_tab {
            self.active_tab = tab;
        }

        // Typing Keyboard -> Piano (active outside Playlist so P/B/C/E/T/S tool keys never conflict)
        if self.typing_keyboard_enabled
            && self.active_tab != ActiveTab::Playlist
            && !self.project.channels.is_empty()
        {
            const KEY_MAP: [(egui::Key, u8); 25] = [
                (egui::Key::Z, 48), // C3
                (egui::Key::S, 49), // C#3
                (egui::Key::X, 50), // D3
                (egui::Key::D, 51), // D#3
                (egui::Key::C, 52), // E3
                (egui::Key::V, 53), // F3
                (egui::Key::G, 54), // F#3
                (egui::Key::B, 55), // G3
                (egui::Key::H, 56), // G#3
                (egui::Key::N, 57), // A3
                (egui::Key::J, 58), // A#3
                (egui::Key::M, 59), // B3
                (egui::Key::Q, 60), // C4
                (egui::Key::Num2, 61),
                (egui::Key::W, 62), // D4
                (egui::Key::Num3, 63),
                (egui::Key::E, 64), // E4
                (egui::Key::R, 65), // F4
                (egui::Key::Num5, 66),
                (egui::Key::T, 67), // G4
                (egui::Key::Num6, 68),
                (egui::Key::Y, 69), // A4
                (egui::Key::Num7, 70),
                (egui::Key::U, 71), // B4
                (egui::Key::I, 72), // C5
            ];
            let mut triggered_notes = Vec::new();
            ctx.input(|i| {
                let no_mod = !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt;
                if no_mod {
                    for (key, midi) in KEY_MAP {
                        if i.key_pressed(key) {
                            triggered_notes.push(midi);
                        }
                    }
                }
            });
            let ch_idx = self.selected_channel.min(self.project.channels.len() - 1);
            let playing = self.audio.telemetry.is_playing.load(Ordering::Relaxed);
            let playhead = self.audio.telemetry.playhead_tick();
            let mut recorded_any = false;
            for midi in triggered_notes {
                self.audio.send(AudioCommand::TriggerNote {
                    channel_idx: ch_idx,
                    midi_note: midi,
                    velocity: 0.85,
                    duration_ticks: Some(48),
                });
                if self.is_recording && playing {
                    let pat_idx = self.project.active_pattern;
                    let pat_len = self.project.patterns[pat_idx].length_ticks().max(24);
                    let raw_tick = (playhead as u32) % pat_len;
                    // Softly quantize to 1/16 step for tight live recording
                    let q_tick = ((raw_tick + 12) / 24) * 24 % pat_len;
                    if let Some(lane) = self.project.patterns[pat_idx].piano_roll.get_mut(ch_idx) {
                        lane.push(crate::model::Note {
                            midi_note: midi,
                            start_tick: q_tick,
                            duration_ticks: 24,
                            velocity: 0.85,
                            slide: false,
                        });
                        recorded_any = true;
                    }
                }
            }
            if recorded_any {
                self.audio.sync_pattern(self.project.active_pattern, &self.project);
            }
        }
    }

    fn show_about_modal(&mut self, ctx: &egui::Context) {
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

    fn show_shortcuts_modal(&mut self, ctx: &egui::Context) {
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

    fn show_export_modal(&mut self, ctx: &egui::Context) {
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
}

impl eframe::App for JamApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
        if let Some(autosave) = AppSettings::autosave_path() {
            if let Some(parent) = autosave.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = self.project.save_to_file(&autosave);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.audio.drain_gc();
        self.poll_sample_loader();
        self.poll_midi_in();
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match ext.as_str() {
                "jam" => {
                    self.show_welcome = false;
                    self.load_from_path(path, ctx);
                }
                "wav" | "mp3" | "flac" | "ogg" => {
                    if self.active_tab == ActiveTab::Playlist {
                        let start_tick = (self.audio.telemetry.playhead_tick().max(0.0) as u32
                            / TICKS_PER_BAR)
                            * TICKS_PER_BAR;
                        self.pending_sample_loads += 1;
                        self.sample_loader.request(
                            path,
                            SampleLoadPurpose::AddPlaylistAudioClip {
                                track_idx: 0,
                                start_tick,
                            },
                        );
                    } else {
                        self.add_sampler_channel_from_path(path);
                    }
                }
                _ => {}
            }
        }
        let ptr_down = ctx.input(|i| i.pointer.any_down());
        self.history.poll(&self.project, ptr_down, false);
        self.poll_dialogs(ctx);
        self.poll_export_job();
        self.poll_consolidate_job();

        if self.show_welcome {
            let has_autosave = AppSettings::autosave_path()
                .map(|p| p.exists())
                .unwrap_or(false);
            let wa = crate::ui::welcome::show_welcome(
                ctx,
                &mut self.lang,
                &mut self.show_welcome_on_startup,
                &self.recent_projects,
                has_autosave,
                true,
            );
            if wa.settings_changed {
                self.save_settings();
            }
            if wa.new_project {
                self.new_project(ctx);
                self.show_welcome = false;
            } else if wa.open_project_dialog {
                self.open_project_dialog();
            } else if wa.resume_autosave {
                if let Some(ap) = AppSettings::autosave_path() {
                    self.load_from_path(ap, ctx);
                }
            } else if let Some(path) = wa.open_recent {
                self.load_from_path(path, ctx);
            } else if let Some(demo) = wa.load_demo {
                self.load_demo_project(demo, ctx);
            } else if wa.back_to_workspace {
                self.show_welcome = false;
            }
            if let Some(rm) = wa.remove_recent {
                self.recent_projects.retain(|p| p != &rm);
                self.save_settings();
            }
            if wa.clear_recent {
                self.recent_projects.clear();
                self.save_settings();
            }
            return;
        }

        self.handle_shortcuts(ctx);
        let meters_active = self.update_meters();

        if let Some((_, ts)) = &self.status_toast {
            if ts.elapsed() > Duration::from_secs(4) {
                self.status_toast = None;
            }
        }

        let lang = self.lang;

        egui::TopBottomPanel::top("transport_panel")
            .frame(Frame::new().fill(BG_DARK))
            .show(ctx, |ui| {
                let action = transport::show_transport(
                    ui,
                    &mut self.project,
                    &mut self.audio,
                    &mut self.active_tab,
                    self.browser_open,
                    &mut self.split_view,
                    &mut self.is_recording,
                    &mut self.typing_keyboard_enabled,
                    &mut self.metronome_enabled,
                    &mut self.count_in_bars,
                    self.history.can_undo(),
                    self.history.can_redo(),
                    self.midi_in.is_connected(),
                    self.show_welcome_on_startup,
                    &self.recent_projects,
                    &mut self.lang,
                    self.meter_l[0],
                    self.meter_r[0],
                );
                if action.undo {
                    self.perform_undo();
                }
                if action.redo {
                    self.perform_redo();
                }
                if action.bundle_project {
                    self.open_bundle_dialog();
                }
                if action.export_zip {
                    self.open_export_zip_dialog();
                }
                if action.toggle_browser {
                    self.browser_open = !self.browser_open;
                }
                if action.open_welcome {
                    self.show_welcome = true;
                }
                if action.open_about {
                    self.about_modal_open = true;
                }
                if action.open_shortcuts_modal {
                    self.shortcuts_modal_open = true;
                }
                if action.panic_stop {
                    self.audio.send(AudioCommand::Stop);
                    self.audio.sync_full_project(&self.project);
                    self.toast(self.lang.pick("Tüm sesler susturuldu", "All sound stopped"));
                }
                if action.toggle_show_welcome_on_startup {
                    self.show_welcome_on_startup = !self.show_welcome_on_startup;
                    self.save_settings();
                }
                if let Some(recent_path) = action.open_recent {
                    self.load_from_path(recent_path, ctx);
                }
                if action.open_folder_dialog {
                    self.open_folder_dialog();
                }
                if action.reconnect_audio {
                    self.audio.reconnect(&self.project);
                    for (&sample_id, data) in &self.loaded_samples {
                        self.audio.send(AudioCommand::LoadSampleSlot {
                            sample_id,
                            data: data.clone(),
                        });
                    }
                }
                if action.new_project {
                    self.new_project(ctx);
                }
                if action.open_project {
                    self.open_project_dialog();
                }
                if action.save_project {
                    self.trigger_save(ctx);
                }
                if action.save_project_as {
                    self.save_project_as_dialog();
                }
                if action.open_export_dialog {
                    self.export_modal_open = true;
                }
                if self.project.channels.len() < crate::model::MAX_CHANNELS {
                    let next_track = (self.project.channels.len() % 16) + 1;
                    let new_ch = if action.add_kick {
                        Some(Channel::new_kick("Kick", next_track))
                    } else if action.add_snare {
                        Some(Channel::new_snare("Snare", next_track))
                    } else if action.add_hihat {
                        Some(Channel::new_hihat("Hi-Hat", next_track))
                    } else if action.add_synth {
                        Some(Channel::new_poly_synth("Poly Synth", next_track))
                    } else {
                        None
                    };
                    if let Some(ch) = new_ch {
                        let idx = self.project.add_channel(ch);
                        self.selected_channel = idx;
                        self.audio.sync_full_project(&self.project);
                    }
                }
            });

        if self.browser_open {
            let preview_active = self.audio.telemetry.preview_active.load(Ordering::Relaxed);
            egui::SidePanel::left("browser_panel")
                .default_width(248.0)
                .min_width(185.0)
                .resizable(true)
                .frame(
                    Frame::new()
                        .fill(BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .inner_margin(Margin::same(10)),
                )
                .show(ctx, |ui| {
                    let preview_data = self
                        .browser
                        .last_selected
                        .as_ref()
                        .and_then(|p| self.sample_path_to_id.get(p))
                        .and_then(|id| self.loaded_samples.get(id))
                        .map(|arc| arc.as_ref());
                    let b_action = self.browser.show(ui, preview_active, preview_data, lang);
                    if b_action.pick_folder {
                        self.open_folder_dialog();
                    }
                    if let Some(p) = b_action.preview_sample {
                        self.preview_sample_path(p);
                    }
                    if b_action.stop_preview {
                        self.audio.send(AudioCommand::StopPreview);
                    }
                    if let Some(p) = b_action.add_sample_channel {
                        self.add_sampler_channel_from_path(p);
                    }
                    if let Some(p) = b_action.start_drag_sample {
                        self.dragging_sample = Some(p);
                    }
                });
        }

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some((msg, _)) = &self.status_toast {
                        ui.label(RichText::new(msg).size(11.5).color(ACCENT_TEAL));
                    } else {
                        ui.label(
                            RichText::new(&self.audio.status_message)
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    }
                    if self.pending_sample_loads > 0 {
                        ui.separator();
                        ui.label(
                            RichText::new(lang.fmt_loading_samples(self.pending_sample_loads))
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                        );
                    }
                    if let Some(job) = &self.export_job {
                        let pct = job.progress.load(Ordering::Relaxed) as f32 / 10.0;
                        ui.separator();
                        ui.label(
                            RichText::new(lang.fmt_exporting_wav(pct))
                                .size(11.5)
                                .color(ACCENT_ORANGE),
                        );
                    }
                    // Live Microphone / Line-In Recording toggle (Phase G4)
                    self.input_rec.poll();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rec_on = self.input_rec.active;
                        let lbl = if rec_on {
                            lang.pick("Kaydı Durdur", "Stop Rec")
                        } else {
                            lang.pick("Mik. Kayıt", "Mic Rec")
                        };
                        let bg = if rec_on {
                            egui::Color32::from_rgb(190, 52, 52)
                        } else {
                            BG_ELEVATED
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lbl).size(10.5).color(TEXT_PRIMARY),
                                )
                                .fill(bg),
                            )
                            .on_hover_text(lang.pick(
                                "Mikrofondan / Line-In'den canlı ses kaydedip Playlist'e Audio Clip olarak ekle",
                                "Record live audio input directly to a Playlist Audio Clip",
                            ))
                            .clicked()
                        {
                            if rec_on {
                                let name = format!("Rec {}", self.next_sample_id + 1);
                                if let Some(smp) = self.input_rec.stop_take(name.clone()) {
                                    let dur_secs = smp.duration_seconds();
                                    let sid = self.next_sample_id;
                                    self.next_sample_id += 1;
                                    let arc = Arc::new(smp);
                                    self.loaded_samples.insert(sid, arc.clone());
                                    self.audio.send(AudioCommand::LoadSampleSlot {
                                        sample_id: sid,
                                        data: arc,
                                    });
                                    let ticks_per_sec =
                                        (self.project.bpm.max(40.0) / 60.0) * crate::model::PPQ as f32;
                                    let len_ticks = (dur_secs * ticks_per_sec).round().max(24.0) as u32;
                                    let track_idx = self.project.playlist.find_free_track_for_automation(0, len_ticks);
                                    self.project.playlist.add_audio_clip(
                                        track_idx,
                                        0,
                                        len_ticks,
                                        None,
                                        Some(sid),
                                        name,
                                        0,
                                    );
                                    self.audio.sync_playlist(&self.project);
                                    self.toast(
                                        lang.pick(
                                            "Kayıt Playlist'e eklendi",
                                            "Recording added to Playlist",
                                        )
                                        .to_string(),
                                    );
                                } else {
                                    self.toast(
                                        lang.pick(
                                            "Kayıt çok kısa veya boş",
                                            "Recording too short or empty",
                                        )
                                        .to_string(),
                                    );
                                }
                            } else if let Err(err) = self.input_rec.start() {
                                self.toast(err);
                            } else {
                                self.toast(
                                    lang.pick("Mikrofon kaydı başladı...", "Recording started...")
                                        .to_string(),
                                );
                            }
                        }
                    });
                });
            });

        let mut pending_auto_target: Option<AutomationTarget> = None;

        // Split View docked bottom panel (Mixer or Piano Roll)
        if self.split_view {
            let max_h = (ctx.screen_rect().height() * 0.48).max(240.0);
            egui::TopBottomPanel::bottom("split_dock_panel")
                .resizable(true)
                .default_height(310.0)
                .min_height(210.0)
                .max_height(max_h)
                .frame(
                    Frame::new()
                        .fill(BG_DARK)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .inner_margin(Margin::symmetric(8, 6)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(lang.pick("ALT PANEL:", "DOCK:"))
                                .size(10.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        for (bt, tr_lbl, en_lbl) in [
                            (SplitBottomTab::Mixer, "Mikser", "Mixer"),
                            (SplitBottomTab::PianoRoll, "Piano Roll", "Piano Roll"),
                        ] {
                            let active = self.split_bottom_tab == bt;
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lang.pick(tr_lbl, en_lbl))
                                            .size(11.0)
                                            .color(if active { BG_DEEP } else { TEXT_PRIMARY }),
                                    )
                                    .fill(if active { ACCENT_TEAL } else { BG_ELEVATED }),
                                )
                                .clicked()
                            {
                                self.split_bottom_tab = bt;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    match self.split_bottom_tab {
                        SplitBottomTab::Mixer => {
                            if let Some(target) = mixer::show_mixer(
                                ui,
                                &mut self.project,
                                &mut self.audio,
                                &mut self.selected_mixer_track,
                                &self.meter_l,
                                &self.meter_r,
                                lang,
                            ) {
                                pending_auto_target = Some(target);
                            }
                        }
                        SplitBottomTab::PianoRoll => {
                            self.piano_roll.show(
                                ui,
                                &mut self.project,
                                &mut self.audio,
                                &mut self.selected_channel,
                                lang,
                            );
                        }
                    }
                });
        }

        let mut drop_sample_to_add = None;
        let mut playlist_drop = None;
        let mut consolidate_req = None;
        let dragging_sample_ref = self.dragging_sample.clone();
        let central_resp = egui::CentralPanel::default()
            .frame(Frame::new().fill(BG_DARK).inner_margin(Margin::same(8)))
            .show(ctx, |ui| match self.active_tab {
                ActiveTab::ChannelRack => {
                    let cr_action = channel_rack::show_channel_rack(
                        ui,
                        &mut self.project,
                        &mut self.audio,
                        &mut self.selected_channel,
                        &self.loaded_samples,
                        self.dragging_sample.is_some(),
                        lang,
                    );
                    if let Some(ch_idx) = cr_action.open_piano_roll {
                        self.selected_channel = ch_idx;
                        if self.split_view {
                            self.split_bottom_tab = SplitBottomTab::PianoRoll;
                        } else {
                            self.active_tab = ActiveTab::PianoRoll;
                        }
                    }
                    if let Some(target) = cr_action.create_automation {
                        pending_auto_target = Some(target);
                    }
                }
                ActiveTab::PianoRoll => {
                    self.piano_roll.show(
                        ui,
                        &mut self.project,
                        &mut self.audio,
                        &mut self.selected_channel,
                        lang,
                    );
                }
                ActiveTab::Playlist => {
                    let pl_out = self.playlist_ui.show(
                        ui,
                        &mut self.project,
                        &mut self.audio,
                        &self.loaded_samples,
                        &self.sample_path_to_id,
                        dragging_sample_ref.as_deref(),
                        lang,
                    );
                    playlist_drop = pl_out.drop_request;
                    consolidate_req = pl_out.consolidate_request;
                }
                ActiveTab::Mixer => {
                    if let Some(target) = mixer::show_mixer(
                        ui,
                        &mut self.project,
                        &mut self.audio,
                        &mut self.selected_mixer_track,
                        &self.meter_l,
                        &self.meter_r,
                        lang,
                    ) {
                        pending_auto_target = Some(target);
                    }
                }
            });

        if let Some(target) = pending_auto_target {
            self.create_automation_clip(target);
        }
        if let Some(req) = consolidate_req {
            self.start_consolidate_job(req);
        }

        // Vector-icon drag ghost when dragging a sample from Browser
        if let Some(dragged) = self.dragging_sample.clone() {
            let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
            let released = ctx.input(|i| i.pointer.any_released());
            if let Some(pos) = pointer_pos {
                egui::Area::new(egui::Id::new("drag_sample_ghost"))
                    .fixed_pos(pos + egui::vec2(14.0, 10.0))
                    .interactable(false)
                    .show(ctx, |ui| {
                        let label = dragged
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "sample.wav".to_string());
                        Frame::new()
                            .fill(BG_PANEL)
                            .stroke(Stroke::new(1.2_f32, ACCENT_TEAL))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (wr, _) =
                                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                                    paint_wave(ui.painter(), wr, ACCENT_TEAL);
                                    ui.label(
                                        RichText::new(label).size(11.5).color(ACCENT_TEAL),
                                    );
                                });
                            });
                    });
                if released
                    && playlist_drop.is_none()
                    && self.active_tab == ActiveTab::ChannelRack
                    && central_resp.response.rect.contains(pos)
                {
                    drop_sample_to_add = Some(dragged);
                }
            }
            if released {
                self.dragging_sample = None;
            }
        }
        if let Some(req) = playlist_drop {
            self.dragging_sample = None;
            if let Some(&id) = self.sample_path_to_id.get(&req.path) {
                if let Some(data) = self.loaded_samples.get(&id).cloned() {
                    self.insert_playlist_audio_clip(
                        req.path,
                        id,
                        data,
                        req.track_idx,
                        req.start_tick,
                    );
                }
            } else {
                self.pending_sample_loads += 1;
                self.sample_loader.request(
                    req.path,
                    SampleLoadPurpose::AddPlaylistAudioClip {
                        track_idx: req.track_idx,
                        start_tick: req.start_tick,
                    },
                );
            }
        }
        if let Some(path) = drop_sample_to_add {
            self.add_sampler_channel_from_path(path);
        }

        self.show_export_modal(ctx);
        self.show_about_modal(ctx);
        self.show_shortcuts_modal(ctx);

        let is_playing = self.audio.telemetry.is_playing.load(Ordering::Relaxed);
        let preview_active = self.audio.telemetry.preview_active.load(Ordering::Relaxed);
        let bg_active = self.pending_sample_loads > 0
            || self.dialog_rx.is_some()
            || self.dragging_sample.is_some()
            || self.status_toast.is_some()
            || self.export_job.is_some()
            || self.consolidate_job.is_some();
        if is_playing || preview_active || meters_active || bg_active {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}
