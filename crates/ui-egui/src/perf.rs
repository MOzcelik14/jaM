//! What a frame of the UI costs, measured headless: the app runs in a bare [`egui::Context`]
//! (no window, no GPU, and none of the accessibility bookkeeping a test harness adds), the way
//! `eframe` drives it while no screen reader listens. The `heard` rows of the benchmark are the
//! same scenes with one listening: egui builds its AccessKit tree and the controls describe themselves.
//!
//! The benchmark prints the table (times need a release build):
//!
//! ```text
//! cargo test --release -p jam-ui-egui perf::bench -- --ignored --nocapture
//! ```
//!
//! The tests beside it hold the counts that must not creep back up (frames while idle, shapes and
//! registered controls of a large project): counts only, so they are the same on every machine.

use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::App;
use egui::{Event, Pos2, Rect, vec2};
use jam_dsp::AudioBuffer;
use jam_engine::{Session, prefs, views, workspace};
use jam_project::{
    AutoPoint, AutomationClip, Channel, Clip, ClipSource, EffectSlot, Insert, Marker, Note, PPQ, Pattern, Plugin, PluginKind, Project, STEP, Send, Target,
    Track,
};
use serde_json::json;

use crate::{JamApp, Panel, PluginTarget};

const SIZE: egui::Vec2 = vec2(1600.0, 900.0);
const DT: f32 = 1.0 / 60.0;
const BAR: u32 = PPQ * 4;

/// The app in a bare egui context.
struct Rig {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: JamApp,
    /// The last frame's shapes and when it asked to be painted again.
    shapes: Vec<egui::epaint::ClippedShape>,
    repaint: Duration,
}

/// One frame's cost: laying the UI out, turning its shapes into triangles, and how much there was.
#[derive(Clone, Copy, Default)]
struct Cost {
    ui: Duration,
    tessellate: Duration,
    shapes: usize,
    vertices: usize,
    controls: usize,
}

fn count(shape: &egui::Shape) -> usize {
    match shape {
        egui::Shape::Noop => 0,
        egui::Shape::Vec(shapes) => shapes.iter().map(count).sum(),
        _ => 1,
    }
}

impl Rig {
    fn new(mut session: Session) -> Self {
        crate::rig::tiled(&mut session);
        let mut rig = Rig {
            ctx: egui::Context::default(),
            frame: eframe::Frame::_new_kittest(),
            app: JamApp::new(session).with_custom_chrome(),
            shapes: Vec::new(),
            repaint: Duration::ZERO,
        };
        rig.settle();
        rig
    }

    /// One frame, fed `events`.
    fn step(&mut self, events: Vec<Event>) -> Cost {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), predicted_dt: DT, events, ..Default::default() };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let start = Instant::now();
        let mut out = self.ctx.run_ui(input, |ui| {
            app.logic(ui.ctx(), frame);
            app.ui(ui, frame);
        });
        let ui = start.elapsed();
        // No renderer takes the font atlas.
        out.textures_delta.clear();
        self.repaint = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        self.shapes = out.shapes;
        let start = Instant::now();
        let meshes = self.ctx.tessellate(self.shapes.clone(), out.pixels_per_point);
        let vertices = meshes.iter().map(|m| if let egui::epaint::Primitive::Mesh(mesh) = &m.primitive { mesh.vertices.len() } else { 0 }).sum();
        Cost { ui, tessellate: start.elapsed(), shapes: self.shapes.iter().map(|s| count(&s.shape)).sum(), vertices, controls: self.app.widgets.len() }
    }

    fn settle(&mut self) {
        for _ in 0..8 {
            self.step(Vec::new());
        }
    }

    /// A click on the control whose id ends in `tail`.
    fn click(&mut self, tail: &str) {
        let at = self.app.widgets.iter().find(|(id, _)| id.ends_with(tail)).unwrap_or_else(|| panic!("no control '…{tail}'")).1.center();
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        for event in [Event::PointerMoved(at), button(true), button(false), Event::PointerGone] {
            self.step(vec![event]);
        }
        self.settle();
    }

    /// The frames an event loop would run over a second with nothing happening, each coming when
    /// the frame before asked for it. The opening second (windows fading in, scroll bars finding
    /// their place) is let pass first.
    fn idle_frames(&mut self) -> usize {
        for _ in 0..60 {
            self.step(Vec::new());
        }
        let (mut frames, mut clock) = (0, Duration::ZERO);
        while self.repaint < Duration::from_secs(1).saturating_sub(clock) {
            clock += self.repaint.max(Duration::from_secs_f32(DT));
            self.step(Vec::new());
            frames += 1;
        }
        frames
    }
}

/// The demo song.
fn demo() -> Rig {
    let mut session = Session::default();
    session.execute("file.openDemo", &json!({})).unwrap();
    Rig::new(session)
}

/// A project far larger than the demo: 60 channels, 80 dense patterns (the first with 2000 notes on
/// one channel), 150 tracks holding 3000 clips (pattern, audio and automation), 60 mixer tracks
/// with effects and sends.
fn large_project() -> Project {
    let mut p = Project { channels: Vec::new(), ..Project::default() };
    for i in 0..60 {
        let sampler = i % 10 == 9;
        let mut plugin = Plugin::new(if sampler { PluginKind::Sampler } else { [PluginKind::DrumSynth, PluginKind::TripleOsc, PluginKind::Pluck][i % 3] });
        if sampler {
            plugin.sample = format!("perf{}.wav", i / 10);
        }
        let color = [60 + (i * 37 % 160) as u8, 60 + (i * 59 % 160) as u8, 60 + (i * 83 % 160) as u8];
        p.add_channel(Channel { name: format!("Channel {}", i + 1), color, plugin, insert: i + 1, group: format!("Group {}", i / 20), ..Channel::default() });
    }
    let ids: Vec<u32> = p.channels.iter().map(|c| c.id).collect();
    p.patterns = (0..80u32)
        .map(|n| {
            let mut pattern = Pattern { name: format!("Pattern {}", n + 1), ..Pattern::default() };
            // Steps on some channels, melodies on others: 8 channels, 64 notes each, over four bars.
            for k in 0..8u32 {
                let id = ids[((n * 7 + k * 5) % 60) as usize];
                let notes = (0..64u32).map(|s| Note {
                    start: s * STEP,
                    len: if k % 2 == 0 { STEP } else { STEP * 3 },
                    key: 48 + ((s * (k + 3) + n) % 36) as u8,
                    ..Note::default()
                });
                pattern.notes.insert(id, notes.collect());
            }
            pattern
        })
        .collect();
    // The piano roll's pattern: 2000 notes on the first channel, over 125 bars.
    let melody = (0..2000u32).map(|s| Note {
        start: s * STEP,
        len: STEP * (1 + s % 4),
        key: 36 + (s * 7 % 60) as u8,
        vel: 0.3 + (s % 8) as f32 * 0.08,
        ..Note::default()
    });
    p.patterns[0].notes.insert(ids[0], melody.collect());
    p.automation = (0..10)
        .map(|n| AutomationClip {
            name: format!("Automation {}", n + 1),
            target: Target::InsertVolume { insert: n + 1 },
            points: (0..50u32).map(|k| AutoPoint::at(k * PPQ / 2, ((k * 7 + n as u32) % 10) as f32 / 10.0)).collect(),
            ..AutomationClip::default()
        })
        .collect();
    p.tracks = (0..150).map(|i| Track { name: if i % 3 == 0 { format!("Part {i}") } else { String::new() }, ..Track::default() }).collect();
    p.clips = (0..3000usize)
        .map(|n| {
            let (track, slot) = (n % 150, (n / 150) as u32);
            let source = match track % 15 {
                3 => ClipSource::Audio { channel: ids[10 * (n % 6) + 9] },
                7 => ClipSource::Automation { index: n % 10 },
                _ => ClipSource::Pattern { index: 1 + n % 79 },
            };
            Clip { track, start: slot * 4 * BAR, len: 4 * BAR - PPQ, offset: 0, source, muted: n % 17 == 0, group: 0, audio: Default::default() }
        })
        .collect();
    p.markers = (0..8).map(|n| Marker { tick: n * 10 * BAR, name: format!("Part {}", n + 1), ..Marker::default() }).collect();
    let kinds = [PluginKind::Reverb, PluginKind::Delay, PluginKind::Compressor, PluginKind::ParametricEq];
    p.mixer = (0..=60usize)
        .map(|i| Insert {
            name: if i % 4 == 1 { format!("Bus {i}") } else { String::new() },
            effects: (0..3).map(|s| EffectSlot { plugin: Plugin::new(kinds[(i + s) % kinds.len()]), ..EffectSlot::default() }).collect(),
            sends: if i > 1 { vec![Send { to: 1, level: 0.5, sidechain: i % 5 == 0 }] } else { Vec::new() },
            ..Insert::default()
        })
        .collect();
    p
}

/// The large project on screen: rack, mixer, playlist and the piano roll floating over them on the
/// 2000-note pattern; with `files`, the browser on a folder of 5000 files (it lists the first 2000).
fn large(files: bool) -> Rig {
    let mut session = Session::new(large_project());
    for n in 0..6 {
        // Ten seconds each: the audio clips draw their waveforms.
        let wave = (0..480_000).map(|i| ((i as f32 * 0.002 * (n + 1) as f32).sin() * (i as f32 * 0.00001).cos()) * 0.8).collect();
        session.add_sample(&format!("perf{n}.wav"), AudioBuffer { sample_rate: 48_000, channels: vec![wave] });
    }
    session.view.piano_roll = true;
    let mut rig = Rig::new(session);
    *rig.app.floating(Panel::PianoRoll) = true;
    rig.app.dock.top_tab = Panel::Playlist;
    if files {
        let dir = std::env::temp_dir().join(format!("jam-ui-perf-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in 0..5000 {
            std::fs::write(dir.join(format!("sample {n:04}.wav")), b"").unwrap();
        }
        let folder = dir.to_string_lossy().into_owned();
        // The folder stays in the (temporary) preferences: the tree shows the folders they name.
        rig.app.exec("browser.addFolder", json!({"path": folder}));
        rig.app.browser_tab = 3;
        rig.settle();
        rig.click(&format!("browser.dir.{folder}"));
        let _ = std::fs::remove_dir_all(dir);
        assert!(rig.app.widgets.iter().filter(|(id, _)| id.starts_with("browser.file.")).count() > 10, "the folder is listed");
    }
    rig.settle();
    rig
}

/// The demo with every tool window open.
fn windows() -> Rig {
    let mut rig = demo();
    let view = &mut rig.app.session.view;
    view.piano_roll = true;
    view.settings = Some(prefs::Tab::Audio);
    view.export = Some(Default::default());
    (view.remote_control, view.touch_controller, view.channel_settings) = (true, true, true);
    view.tools = views::Tools { picker: None, generators: true, effects: true, performance: true, toolbars: true, log: true, ..Default::default() };
    view.workspace = Some(workspace::Window::Plugins);
    view.composer.riff = Some(Default::default());
    view.composer.chords = Some(Default::default());
    for panel in Panel::ALL {
        *rig.app.floating(panel) = true;
    }
    rig.app.plugin_windows = (0..4).map(PluginTarget::Channel).chain([PluginTarget::Effect(0, 0)]).collect();
    rig.settle();
    rig
}

#[test]
#[ignore = "a benchmark: run it in a release build, with --nocapture"]
fn bench() {
    const FRAMES: usize = 300;
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    println!(
        "{:<20}{:>9}{:>9}{:>9}{:>9}{:>8}{:>9}{:>9}{:>12}",
        "scenario", "mean ms", "p95 ms", "max ms", "tess ms", "shapes", "vertices", "controls", "idle frames"
    );
    let run = |name: &str, mut rig: Rig, playing: bool| {
        let idle = if playing { "-".to_string() } else { rig.idle_frames().to_string() };
        if playing {
            rig.app.exec("transport.play", json!({}));
        }
        let mut block = vec![0.0; 2 * 800];
        let mut costs: Vec<Cost> = (0..FRAMES)
            .map(|_| {
                if playing {
                    // The audio device plays a frame's worth between two frames.
                    rig.app.session.with_renderer(|r| r.render(&mut block));
                }
                rig.step(Vec::new())
            })
            .collect();
        let last = costs.last().copied().unwrap_or_default();
        costs.sort_by_key(|c| c.ui);
        let mean = |of: fn(&Cost) -> Duration| ms(costs.iter().map(of).sum::<Duration>() / FRAMES as u32);
        let (p95, max) = (ms(costs[FRAMES * 95 / 100].ui), ms(costs[FRAMES - 1].ui));
        let (ui, tessellate) = (mean(|c| c.ui), mean(|c| c.tessellate));
        println!("{name:<20}{ui:>9.3}{p95:>9.3}{max:>9.3}{tessellate:>9.3}{:>8}{:>9}{:>9}{idle:>12}", last.shapes, last.vertices, last.controls);
    };
    run("demo, idle", demo(), false);
    run("demo, playing", demo(), true);
    run("large project", large(true), false);
    run("large, playing", large(true), true);
    run("every window open", windows(), false);
    // With a screen reader listening: egui builds the AccessKit tree and every control tells of itself.
    let heard = |mut rig: Rig| {
        rig.ctx.enable_accesskit();
        rig.settle();
        rig
    };
    run("demo, heard", heard(demo()), false);
    run("large, heard", heard(large(true)), false);
    run("windows, heard", heard(windows()), false);
}

#[test]
fn an_idle_app_stops_painting_and_its_frames_keep_nothing() {
    let mut rig = demo();
    assert!(rig.idle_frames() <= 2, "with nothing playing, moving or pending, no frame is asked for");
    let project = Arc::clone(&rig.app.session.project);
    let (held, ran) = (Arc::strong_count(&project), rig.app.session.log().len());
    for _ in 0..30 {
        rig.step(Vec::new());
    }
    assert!(Arc::ptr_eq(&project, &rig.app.session.project) && rig.app.session.log().len() == ran, "a frame runs no command");
    assert_eq!(Arc::strong_count(&project), held, "and takes no copy of the project that outlives it");
    // A screen reader listening changes none of that: telling of the controls asks for no frame.
    rig.ctx.enable_accesskit();
    assert!(rig.idle_frames() <= 2, "idle with assistive technology on");
    rig.ctx.disable_accesskit();

    // While the song plays the playhead moves, so every frame asks for the next.
    rig.app.exec("transport.play", json!({}));
    rig.step(Vec::new());
    assert_eq!(rig.repaint, Duration::ZERO);
}

#[test]
fn a_large_project_costs_what_is_in_sight() {
    let mut rig = large(false);
    let cost = rig.step(Vec::new());
    // Generous bounds: about twice what it takes now, a fifth of what painting and registering
    // everything, in sight or not, took.
    assert!(cost.shapes < 15_000, "{} shapes", cost.shapes);
    assert!(cost.controls < 1_500, "{} controls", cost.controls);
    // What is in sight keeps its automation id; what is scrolled away has none until it is back.
    let ids = |prefix: &str| rig.app.widgets.iter().filter(|(id, _)| id.starts_with(prefix)).count();
    for (first, far, kind) in
        [("rack.0.name", "rack.59.", "rack rows"), ("playlist.clip0", "playlist.clip2999", "clips"), ("mixer.1.volume", "mixer.60.", "mixer strips")]
    {
        assert!(ids(first) > 0 && ids(far) == 0, "{kind}: {} and {}", ids(first), ids(far));
    }
    assert!((1..500).contains(&ids("piano.note")), "{} notes of 2000", ids("piano.note"));
    assert!((1..64).contains(&ids("rack.1.step")), "{} steps of a row of 64", ids("rack.1.step"));
}
