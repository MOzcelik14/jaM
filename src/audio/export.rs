use crate::audio::command::{
    AudioChannelConfig, AudioCommand, AudioPatternData, AudioPlaylistData, SampleData,
};
use crate::audio::engine::AudioEngineState;
use crate::dsp::FxProcessor;
use crate::model::{PlayMode, ProjectState, FX_SLOTS_PER_TRACK, PPQ, TICKS_PER_BAR};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Wav,
    Flac,
    Mp3,
    Opus,
    M4a,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 5] = [
        ExportFormat::Wav,
        ExportFormat::Flac,
        ExportFormat::Mp3,
        ExportFormat::Opus,
        ExportFormat::M4a,
    ];

    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Wav => "wav",
            ExportFormat::Flac => "flac",
            ExportFormat::Mp3 => "mp3",
            ExportFormat::Opus => "opus",
            ExportFormat::M4a => "m4a",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Wav => "WAV",
            ExportFormat::Flac => "FLAC",
            ExportFormat::Mp3 => "MP3",
            ExportFormat::Opus => "OPUS",
            ExportFormat::M4a => "M4A",
        }
    }

    pub fn filter_name(self) -> &'static str {
        match self {
            ExportFormat::Wav => "WAV Audio",
            ExportFormat::Flac => "FLAC Lossless Audio",
            ExportFormat::Mp3 => "MP3 Audio",
            ExportFormat::Opus => "Opus Audio",
            ExportFormat::M4a => "M4A (AAC) Audio",
        }
    }

    pub fn is_lossy(self) -> bool {
        matches!(self, ExportFormat::Mp3 | ExportFormat::Opus | ExportFormat::M4a)
    }

    pub fn needs_ffmpeg(self) -> bool {
        !matches!(self, ExportFormat::Wav)
    }

    pub fn preferred_sample_rate(self) -> u32 {
        match self {
            ExportFormat::Opus => 48000,
            _ => 44100,
        }
    }
}

/// Checks once whether `ffmpeg` is available on `PATH` for FLAC/MP3/Opus/M4A encoding.
pub fn ffmpeg_available() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        Command::new("ffmpeg")
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportScope {
    ActivePattern,
    FullSong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportBitDepth {
    Int16,
    Int24,
}

impl ExportBitDepth {
    pub fn bits(self) -> u16 {
        match self {
            ExportBitDepth::Int16 => 16,
            ExportBitDepth::Int24 => 24,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExportConfig {
    pub path: PathBuf,
    pub format: ExportFormat,
    pub scope: ExportScope,
    pub bit_depth: ExportBitDepth,
    pub bitrate_kbps: u32,
    pub sample_rate: u32,
    pub tail_seconds: f32,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            path: PathBuf::from("bounce.wav"),
            format: ExportFormat::Wav,
            scope: ExportScope::ActivePattern,
            bit_depth: ExportBitDepth::Int24,
            bitrate_kbps: 320,
            sample_rate: 44100,
            tail_seconds: 2.0,
        }
    }
}

/// Consolidates a `[start_tick, end_tick)` range of the Song Playlist (optionally isolated to
/// a single `only_track`) directly into an in-memory stereo `SampleData` using the exact same
/// `AudioEngineState` graph, FX chain, fades, crossfades, and automation as live playback.
pub fn render_playlist_range_to_sample(
    project: &ProjectState,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    start_tick: u32,
    end_tick: u32,
    only_track: Option<usize>,
    sample_rate: u32,
    name: String,
) -> Result<SampleData, String> {
    if end_tick <= start_tick {
        return Err("Consolidate range must be non-empty".to_string());
    }
    let sr = sample_rate.max(8000);
    let sr_f = sr as f32;
    let bpm = project.bpm.clamp(40.0, 240.0);

    let mut proj = project.clone();
    if let Some(tr_idx) = only_track {
        for (i, tr) in proj.playlist.tracks.iter_mut().enumerate() {
            tr.solo = i == tr_idx;
            if i == tr_idx {
                tr.mute = false;
            }
        }
    }

    let mut engine = AudioEngineState::new_offline(sr_f);
    engine.apply_command(AudioCommand::SetBpm(bpm));
    engine.apply_command(AudioCommand::SetSwing(proj.swing));
    engine.apply_command(AudioCommand::SetActivePattern(proj.active_pattern));
    engine.apply_command(AudioCommand::SetChannelCount(proj.channels.len()));

    for (&sample_id, data) in loaded_samples {
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id,
            data: data.clone(),
        });
    }
    for (i, ch) in proj.channels.iter().enumerate() {
        engine.apply_command(AudioCommand::SetChannelConfig {
            channel_idx: i,
            config: AudioChannelConfig::from_channel(ch),
        });
    }
    for (idx, pat) in proj.patterns.iter().enumerate() {
        engine.apply_command(AudioCommand::UpdatePatternSnapshot {
            pattern_idx: idx,
            data: Box::new(AudioPatternData::from_pattern(pat)),
        });
    }

    let mut playlist_snapshot = AudioPlaylistData::from_playlist(&proj.playlist);
    playlist_snapshot.loop_enabled = false;
    engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
        data: Box::new(playlist_snapshot),
    });

    for (t_idx, track) in proj.mixer.tracks.iter().enumerate() {
        engine.apply_command(AudioCommand::SetMixerTrack {
            track_idx: t_idx,
            volume: track.volume,
            pan: track.pan,
            mute: track.mute,
            solo: track.solo,
        });
        for slot_idx in 0..FX_SLOTS_PER_TRACK {
            let cfg = &track.fx_slots[slot_idx];
            engine.apply_command(AudioCommand::SetFxProcessor {
                track_idx: t_idx,
                slot_idx,
                enabled: cfg.enabled,
                processor: Box::new(FxProcessor::from_config(cfg, sr_f)),
            });
        }
    }

    engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
    engine.apply_command(AudioCommand::Play);
    engine.apply_command(AudioCommand::SeekTick(start_tick as f64));

    let ticks_per_sec = (bpm as f64 / 60.0) * PPQ as f64;
    let total_frames =
        (((end_tick - start_tick) as f64 / ticks_per_sec) * sr as f64).ceil() as usize;
    let total_frames = total_frames.max(256);

    let mut samples_l = Vec::with_capacity(total_frames);
    let mut samples_r = Vec::with_capacity(total_frames);
    let block_size = 512usize;
    let mut buf_l = vec![0.0_f32; block_size];
    let mut buf_r = vec![0.0_f32; block_size];

    let mut rendered = 0usize;
    while rendered < total_frames {
        let n = (total_frames - rendered).min(block_size);
        engine.process_block(&mut buf_l[..n], &mut buf_r[..n]);
        samples_l.extend_from_slice(&buf_l[..n]);
        samples_r.extend_from_slice(&buf_r[..n]);
        rendered += n;
    }

    Ok(SampleData {
        name,
        sample_rate: sr,
        samples_l,
        samples_r,
    })
}

/// Offline faster-than-realtime renderer using the exact same `AudioEngineState`
/// synthesis graph and mixer DSP chain as live playback.
/// Writes `progress` in `[0, 1000]`.
pub fn export_project_to_wav(
    project: &ProjectState,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    config: &ExportConfig,
    progress: Arc<AtomicU32>,
) -> Result<(), String> {
    progress.store(0, Ordering::Relaxed);

    let sr = config.sample_rate.max(8000);
    let sr_f = sr as f32;
    let bpm = project.bpm.clamp(40.0, 240.0);

    let mut engine = AudioEngineState::new_offline(sr_f);
    engine.apply_command(AudioCommand::SetBpm(bpm));
    engine.apply_command(AudioCommand::SetSwing(project.swing));
    engine.apply_command(AudioCommand::SetActivePattern(project.active_pattern));
    engine.apply_command(AudioCommand::SetChannelCount(project.channels.len()));

    for (&sample_id, data) in loaded_samples {
        engine.apply_command(AudioCommand::LoadSampleSlot {
            sample_id,
            data: data.clone(),
        });
    }
    for (i, ch) in project.channels.iter().enumerate() {
        engine.apply_command(AudioCommand::SetChannelConfig {
            channel_idx: i,
            config: AudioChannelConfig::from_channel(ch),
        });
    }
    for (idx, pat) in project.patterns.iter().enumerate() {
        engine.apply_command(AudioCommand::UpdatePatternSnapshot {
            pattern_idx: idx,
            data: Box::new(AudioPatternData::from_pattern(pat)),
        });
    }

    let mut playlist_snapshot = AudioPlaylistData::from_playlist(&project.playlist);
    // For full-song bounce, always render from bar 1 through arrangement end.
    playlist_snapshot.loop_enabled = false;
    let song_ticks = playlist_snapshot.song_end_tick.max(TICKS_PER_BAR);
    engine.apply_command(AudioCommand::UpdatePlaylistSnapshot {
        data: Box::new(playlist_snapshot),
    });

    for (t_idx, track) in project.mixer.tracks.iter().enumerate() {
        engine.apply_command(AudioCommand::SetMixerTrack {
            track_idx: t_idx,
            volume: track.volume,
            pan: track.pan,
            mute: track.mute,
            solo: track.solo,
        });
        engine.apply_command(AudioCommand::SetMixerRouting {
            track_idx: t_idx,
            sidechain_source: track.sidechain_source,
            sidechain_amount: track.sidechain_amount,
            send_target: track.send_target,
            send_amount: track.send_amount,
            send2_target: track.send2_target,
            send2_amount: track.send2_amount,
        });
        for slot_idx in 0..FX_SLOTS_PER_TRACK {
            let cfg = &track.fx_slots[slot_idx];
            engine.apply_command(AudioCommand::SetFxProcessor {
                track_idx: t_idx,
                slot_idx,
                enabled: cfg.enabled,
                processor: Box::new(FxProcessor::from_config(cfg, sr_f)),
            });
        }
    }

    let content_ticks = match config.scope {
        ExportScope::ActivePattern => {
            engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Pattern));
            project.active_pattern().length_ticks().max(TICKS_PER_BAR)
        }
        ExportScope::FullSong => {
            engine.apply_command(AudioCommand::SetPlayMode(PlayMode::Song));
            song_ticks
        }
    };

    let ticks_per_sec = (bpm as f64 / 60.0) * PPQ as f64;
    let content_frames = ((content_ticks as f64 / ticks_per_sec) * sr as f64).ceil() as usize;
    let tail_frames = (config.tail_seconds.clamp(0.0, 10.0) * sr_f).ceil() as usize;
    let total_frames = (content_frames + tail_frames).max(512);

    let spec = WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: config.bit_depth.bits(),
        sample_format: SampleFormat::Int,
    };
    let mut writer =
        WavWriter::create(&config.path, spec).map_err(|e| format!("Cannot create WAV: {e}"))?;

    engine.apply_command(AudioCommand::Play);

    let block_size = 512usize;
    let mut buf_l = vec![0.0_f32; block_size];
    let mut buf_r = vec![0.0_f32; block_size];
    let mut rendered = 0usize;

    while rendered < total_frames {
        let frames = (total_frames - rendered).min(block_size);
        if rendered >= content_frames {
            // Stop scheduling new notes so envelopes, delays, and reverbs decay naturally.
            engine.is_playing = false;
        }
        let l = &mut buf_l[..frames];
        let r = &mut buf_r[..frames];
        engine.process_block(l, r);

        match config.bit_depth {
            ExportBitDepth::Int16 => {
                for i in 0..frames {
                    let sl = (l[i].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    let sr_s = (r[i].clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    writer
                        .write_sample(sl)
                        .and_then(|_| writer.write_sample(sr_s))
                        .map_err(|e| format!("WAV write error: {e}"))?;
                }
            }
            ExportBitDepth::Int24 => {
                const MAX_I24: f32 = 8_388_607.0;
                for i in 0..frames {
                    let sl = (l[i].clamp(-1.0, 1.0) * MAX_I24) as i32;
                    let sr_s = (r[i].clamp(-1.0, 1.0) * MAX_I24) as i32;
                    writer
                        .write_sample(sl)
                        .and_then(|_| writer.write_sample(sr_s))
                        .map_err(|e| format!("WAV write error: {e}"))?;
                }
            }
        }

        rendered += frames;
        let pct = ((rendered as u64 * 1000) / total_frames as u64).min(1000) as u32;
        progress.store(pct, Ordering::Relaxed);
    }

    writer
        .finalize()
        .map_err(|e| format!("WAV finalize failed: {e}"))?;
    progress.store(1000, Ordering::Relaxed);
    Ok(())
}

/// Encodes a rendered WAV file to FLAC/MP3/Opus/M4A using system `ffmpeg`.
fn encode_with_ffmpeg(
    wav_in: &Path,
    out_path: &Path,
    format: ExportFormat,
    bitrate_kbps: u32,
) -> Result<(), String> {
    if !ffmpeg_available() {
        return Err(format!(
            "ffmpeg not found (needed for {}). Install: sudo apt install ffmpeg",
            format.label()
        ));
    }
    let br = format!("{}k", bitrate_kbps.clamp(64, 512));
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(wav_in);
    match format {
        ExportFormat::Wav => unreachable!("WAV is written directly"),
        ExportFormat::Flac => {
            cmd.args(["-c:a", "flac", "-compression_level", "5"]);
        }
        ExportFormat::Mp3 => {
            cmd.args(["-c:a", "libmp3lame", "-b:a", &br]);
        }
        ExportFormat::Opus => {
            cmd.args(["-c:a", "libopus", "-b:a", &br, "-ar", "48000"]);
        }
        ExportFormat::M4a => {
            cmd.args(["-c:a", "aac", "-b:a", &br, "-movflags", "+faststart"]);
        }
    }
    cmd.arg(out_path);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to launch ffmpeg: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "ffmpeg {} encode failed: {}",
            format.label(),
            stderr.trim()
        ));
    }
    Ok(())
}

/// Offline-renders the project to WAV (pure Rust) or FLAC/MP3/Opus/M4A (via `ffmpeg`).
pub fn export_project_audio(
    project: &ProjectState,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    config: &ExportConfig,
    progress: Arc<AtomicU32>,
) -> Result<(), String> {
    if config.format == ExportFormat::Wav {
        return export_project_to_wav(project, loaded_samples, config, progress);
    }

    let tmp_wav = std::env::temp_dir().join(format!(
        "jam_export_tmp_{}_{}.wav",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let mut wav_cfg = config.clone();
    wav_cfg.path = tmp_wav.clone();
    wav_cfg.format = ExportFormat::Wav;
    wav_cfg.sample_rate = config.format.preferred_sample_rate();

    let render_res = export_project_to_wav(project, loaded_samples, &wav_cfg, progress.clone());
    if let Err(e) = render_res {
        let _ = std::fs::remove_file(&tmp_wav);
        return Err(e);
    }

    progress.store(920, Ordering::Relaxed);
    let enc_res = encode_with_ffmpeg(&tmp_wav, &config.path, config.format, config.bitrate_kbps);
    let _ = std::fs::remove_file(&tmp_wav);
    enc_res?;
    progress.store(1000, Ordering::Relaxed);
    Ok(())
}

/// Renders every used Mixer Insert (`1..=16`) into its own stem file inside `out_dir`
/// (`01_Kick.wav`, `02_Bass.wav`, ...) using the selected `ExportConfig` format and quality.
pub fn export_project_stems(
    project: &ProjectState,
    loaded_samples: &HashMap<usize, Arc<SampleData>>,
    out_dir: &Path,
    base_config: &ExportConfig,
    progress: Arc<AtomicU32>,
) -> Result<usize, String> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Cannot create stems folder: {e}"))?;

    let mut active_inserts: Vec<usize> = Vec::new();
    for t_idx in 1..project.mixer.tracks.len() {
        let has_ch = project.channels.iter().any(|c| c.mixer_track == t_idx);
        let has_clip = project.playlist.clips.iter().any(|c| {
            matches!(
                c.kind,
                crate::model::PlaylistClipKind::Audio { mixer_track, .. } if mixer_track == t_idx
            )
        });
        let is_send = project
            .mixer
            .tracks
            .iter()
            .any(|t| t.send_target == Some(t_idx) || t.send2_target == Some(t_idx));
        if has_ch || has_clip || is_send {
            active_inserts.push(t_idx);
        }
    }
    if active_inserts.is_empty() {
        return Err("No active Mixer Inserts to export as stems".to_string());
    }

    let total = active_inserts.len() as u32;
    for (idx, &t_idx) in active_inserts.iter().enumerate() {
        let mut stem_proj = project.clone();
        for (i, tr) in stem_proj.mixer.tracks.iter_mut().enumerate() {
            if i == 0 {
                tr.mute = false;
                tr.solo = false;
            } else {
                tr.solo = i == t_idx;
                tr.mute = false;
            }
        }
        let raw_name = &project.mixer.tracks[t_idx].name;
        let safe_name: String = raw_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let file_name = format!("{t_idx:02}_{}.{}", safe_name.trim_matches('_'), base_config.format.ext());
        let mut cfg = base_config.clone();
        cfg.path = out_dir.join(file_name);
        let sub_prog = Arc::new(AtomicU32::new(0));
        export_project_audio(&stem_proj, loaded_samples, &cfg, sub_prog)?;
        let pct = (((idx as u32 + 1) * 1000) / total).min(1000);
        progress.store(pct, Ordering::Relaxed);
    }

    progress.store(1000, Ordering::Relaxed);
    Ok(active_inserts.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FxType, ProjectState};
    use hound::WavReader;

    #[test]
    fn offline_export_writes_valid_16bit_and_24bit_stereo_wav() {
        let mut project = ProjectState::default_starter();
        project.mixer.tracks[0].fx_slots[0].fx_type = FxType::Reverb;
        project.mixer.tracks[0].fx_slots[0].enabled = true;

        let samples = HashMap::new();
        for depth in [ExportBitDepth::Int16, ExportBitDepth::Int24] {
            let out = std::env::temp_dir().join(format!(
                "jam_export_{}_{}.wav",
                depth.bits(),
                std::process::id()
            ));
            let progress = Arc::new(AtomicU32::new(0));
            let cfg = ExportConfig {
                path: out.clone(),
                format: ExportFormat::Wav,
                scope: ExportScope::ActivePattern,
                bit_depth: depth,
                bitrate_kbps: 320,
                sample_rate: 44100,
                tail_seconds: 0.4,
            };
            export_project_to_wav(&project, &samples, &cfg, progress.clone()).unwrap();
            assert_eq!(progress.load(Ordering::Relaxed), 1000);

            let reader = WavReader::open(&out).unwrap();
            let spec = reader.spec();
            assert_eq!(spec.channels, 2);
            assert_eq!(spec.sample_rate, 44100);
            assert_eq!(spec.bits_per_sample, depth.bits());
            let max_abs = reader
                .into_samples::<i32>()
                .filter_map(|s| s.ok())
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap_or(0);
            assert!(max_abs > 100, "Exported WAV ({} bit) appeared silent", depth.bits());
            let _ = std::fs::remove_file(&out);
        }
    }

    #[test]
    fn consolidate_range_renders_nonzero_finite_sample() {
        let project = ProjectState::default_starter();
        let samples = HashMap::new();
        let smp = render_playlist_range_to_sample(
            &project,
            &samples,
            0,
            TICKS_PER_BAR,
            None,
            44100,
            "Freeze Test".to_string(),
        )
        .expect("consolidate should succeed");

        assert_eq!(smp.name, "Freeze Test");
        assert_eq!(smp.sample_rate, 44100);
        assert!(smp.frame_count() > 10_000);
        assert_eq!(smp.samples_l.len(), smp.samples_r.len());

        let mut peak = 0.0_f32;
        for (&l, &r) in smp.samples_l.iter().zip(smp.samples_r.iter()) {
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak > 0.05, "Consolidated sample appeared silent, peak={peak}");
    }

    #[test]
    fn multi_format_export_flac_mp3_opus_m4a_when_ffmpeg_present() {
        if !ffmpeg_available() {
            return;
        }
        let project = ProjectState::default_starter();
        let samples = HashMap::new();
        for fmt in [
            ExportFormat::Flac,
            ExportFormat::Mp3,
            ExportFormat::Opus,
            ExportFormat::M4a,
        ] {
            let out = std::env::temp_dir().join(format!(
                "jam_export_fmt_{}.{}",
                std::process::id(),
                fmt.ext()
            ));
            let progress = Arc::new(AtomicU32::new(0));
            let cfg = ExportConfig {
                path: out.clone(),
                format: fmt,
                scope: ExportScope::ActivePattern,
                bit_depth: ExportBitDepth::Int16,
                bitrate_kbps: 192,
                sample_rate: fmt.preferred_sample_rate(),
                tail_seconds: 0.25,
            };
            export_project_audio(&project, &samples, &cfg, progress.clone())
                .unwrap_or_else(|e| panic!("{} export failed: {e}", fmt.label()));
            assert_eq!(progress.load(Ordering::Relaxed), 1000);
            let meta = std::fs::metadata(&out).expect("exported file must exist");
            assert!(meta.len() > 256, "{} output too small ({} bytes)", fmt.label(), meta.len());
            let _ = std::fs::remove_file(&out);
        }
    }
}
