//! The desk bar along the top of the window, two rows read left to right. Row one: the project
//! well, the transport, the tempo, the metronome and recording switches, the song position, the
//! output monitor with the engine's load, undo and redo, and the quick actions. Row two: the menus,
//! master volume and pitch, the song position slider, typing keyboard and step edit, snap, the
//! pattern selector, the window buttons and the hint well. With custom chrome the bar is the
//! window's title bar (its empty part moves the window, the captions sit at its end); with the
//! system's chrome it is the shell's fixed options bar.
//!
//! When the window is too narrow, groups leave whole in production's give-way order (the lowest
//! `fit_rank` first): on row one the load graph, the monitor, the actions, the history, the
//! metronome, then the position; on row two the seek slider, the modes, the pitch, then the volume
//! (which takes the pitch with it). At the smallest sizes the window shortcuts can also give way
//! to the menus. The transport, tempo, snap and pattern selector never leave by rank. A group hidden
//! in View ▸ Toolbars is not built at all.
//!
//! Command controls follow the command state and edit through the command path. Settled keys and
//! the project label can replay while the transport, meters and hint well keep running.

use std::hash::{Hash as _, Hasher as _};
use std::num::NonZeroU8;

use craft::audio::ui::load::LoadHistory;
use craft::audio::ui::meter::{LevelMeter, MeterLook, MeterZones};
use craft::audio::ui::response::{PlotAxis, PlotCurve, PlotInk, PlotKind, ResponsePlot};
use craft::behavior::{Axis, DragModifier, DragModifiers, EditEvent, NavShape, Roving};
use craft::theme::variant::Tone;
use craft::theme::{Size, Variant};
use craft::timeline::ui::timecode::toolbar_clock;
use craft::timeline::ui::{TransportBar, TransportButton};
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::{Button, ButtonFrame, FILLED, IconButton, SwitchTones};
use craft::ui::contract::{
    Bind, Gap, LeastHeight, LeastWidth, MemoProps, MemoView, Pad, PadEdges, Props as _, Show as _, ShowContainer as _, Sizing, ThemeScope, TooltipSpec,
    WrapWidth,
};
use craft::ui::display::{Divider, Elide, Shade, Text};
use craft::ui::layout::RowUnitCount;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::primitives::HAlign;
use craft::ui::runtime::env::{Env, WheelScope, with_env};
use craft::ui::runtime::open::{OpenRequest, request_open};
use craft::ui::shell::TitleBar;
use craft::ui::style::{GlyphRole, SurfaceKind, TypeRole};
use craft::ui::text::{NumberFace, NumberField, StepArrows};
use craft::ui::value_drag::{AngleDial, DialDrag, DialFill, DialSize, Slider, SliderThumb};
use egui::Ui;
use loopcraft_engine::{LINKS, prefs};
use loopcraft_project::{MASTER_PITCH, STEP, TEMPO_RANGE};
use serde_json::{Value, json};

use crate::glyphs::Icon;
use crate::toolbar::{WARN, cents};
use crate::widgets::built_apart;
use crate::{LoopcraftApp, gesture, menus, mixer, patterns};

/// Degrees either side of noon, for three quarters of a turn in all.
const DIAL_SWEEP: f64 = 135.0;

/// The project well in the options bar, and in the title bar where it also takes up
/// the empty start inset so Play and the recording keys keep their places.
const PROJECT_WELL: LeastWidth = LeastWidth::Points(305);
const TITLE_PROJECT_WELL: LeastWidth = LeastWidth::Points(315);

/// Keep the selector at its original width so a long pattern name cannot hide the master controls.
const PATTERN_WELL: LeastWidth = LeastWidth::Points(104);

/// Enough for a clock reading, so the ranked groups leave before the hint becomes an ellipsis.
const CLOCK_WELL: LeastWidth = LeastWidth::Points(48);

/// Room for File, Edit, Add and the overflow button in the compact desk.
const MENU_WELL: LeastWidth = LeastWidth::Points(152);
/// Keep the master dials aligned under the project well when all menu titles fit.
const OPEN_MENU_WELL: LeastWidth = LeastWidth::Points(279);
const TITLE_MENU_WELL: LeastWidth = LeastWidth::Points(289);

/// Below this width, the menu well and the permanent controls no longer fit beside the window keys.
const COMPACT_DESK: LeastWidth = LeastWidth::Points(640);

/// Room for the full desk including the monitor, its history, and quick actions. Measure
/// the whole row, so a group cannot shrink when its own neighbours grow.
fn full_desk(ui: &Ui) -> bool {
    ui.max_rect().width() >= LeastWidth::Points(1440).points(&Env::of(ui).tokens)
}

/// The production song position and snap controls in the full desk.
const SEEK_WELL: LeastWidth = LeastWidth::Points(205);
const SNAP_WELL: LeastWidth = LeastWidth::Points(89);

/// The output meter slot in the production desk. Both lanes fill the available width.
const PEAK_WELL: u16 = 77;

/// The scale dots round the pitch dial: production's 20 ticks.
const PITCH_DOTS: u8 = 20;
/// The peak lanes' scale in dB: production's meter scale, red above full scale only.
const LANE_RANGE: std::ops::RangeInclusive<f32> = -48.0..=6.0;

/// The desk bar: in the title bar with custom chrome, else in the shell's options bar the hub shows
/// it in (`ui`). Called once per pass by the hub.
pub(crate) fn desk_bar(app: &mut LoopcraftApp, ui: &mut Ui) {
    if app.chrome {
        // The title bar owns the window's drag, its double-click maximise and the captions at its end;
        // its Close is only reported, so the app's exit path asks about unsaved changes.
        // The desk bar supplies its own end insets. Occupied edges keep their caption or traffic light space.
        let bar = TitleBar::new();
        let bar = if ui.available_width() < COMPACT_DESK.points(&Env::of(ui).tokens) { bar } else { bar.edge_pad(Pad::None) };
        let close = bar.show_fitted(ui, |ui, _| rows(app, ui), |_, _| {}).close_requested;
        if close {
            app.invoke("file.exit");
        }
    } else {
        rows(app, ui);
    }
}

/// The two rows of the bar.
fn rows(app: &mut LoopcraftApp, ui: &mut Ui) {
    // Two rows: `NonZeroU8::MIN` is one, and one more makes the second.
    let two = NonZeroU8::MIN.saturating_add(1);
    // Home and End belong to each master dial and the seek slider. A roving group around
    // both rows would move focus to the first or last button instead.
    // The compact clock fits within the transport keys. Give both lines their outer
    // inset so the first row clears the title edge and the second clears the panels.
    let edges = if ui.available_width() < COMPACT_DESK.points(&Env::of(ui).tokens) { PadEdges::Inline } else { PadEdges::All };
    built_apart(|| {
        let bar = Bar::new("Desk", BarKind::Tool).rows(two).pad_edges(edges).tab_stops();
        if edges == PadEdges::All { bar.pad(Pad::Chip) } else { bar }
    })
    .show(ui, |ui, _| {
        // The reduced vertical inset leaves the rows at their original height.
        // Keep their horizontal inset unchanged without shrinking the hit targets.
        let line = || {
            let row = Row::new().fill_width();
            if edges == PadEdges::All { row.pad(Pad::Tight).pad_edges(PadEdges::Inline) } else { row }
        };
        built_apart(|| line().roving(Roving::new(NavShape::Flat))).show(ui, |ui, _| row_one(app, ui));
        // Count the window keys at their own width before the lower-ranked groups leave.
        // Otherwise the keys keep the narrow space left beside the seek slider after it goes.
        with_env(
            ui,
            |overrides| {
                overrides.values.set(RowUnitCount::Asked);
            },
            |ui| {
                built_apart(line).show(ui, |ui, _| row_two(app, ui));
            },
        );
    });
}

/// Shows the group `id` (one of `views::TOOLBARS`) as a unit of its row ranked `rank` (`None`:
/// never leaves by rank), unless View ▸ Toolbars hides it.
fn group(ui: &mut Ui, id: &str, rank: Option<u8>, body: impl FnMut(&mut Ui)) {
    if !prefs::toolbar_shown(id) {
        return;
    }
    let mut body = body;
    let row = built_apart(|| match rank {
        Some(rank) => Row::new().fit_rank(rank),
        None => Row::new(),
    });
    // The large keys have the production pitch. Leave the quick actions compact so the
    // graph and meter lanes still fit beside them, including with integrated chrome.
    let row = match id {
        "tempo" | "metronome" | "history" | "modes" | "snap" | "windows" if full_desk(ui) => row.theme(ThemeScope::new().density(Size::Comfortable)),
        _ => row,
    };
    // Centre the first row against the position display. The window buttons also
    // need the full line so their replay stays aligned with Snap and the pattern keys.
    // Keeping each group at its content width preserves the bar’s give-way order.
    let row = match id {
        "transport" | "tempo" | "metronome" | "position" | "monitor" | "history" | "actions" | "windows" => row.sizing(Sizing::FillHeight).center_line(),
        _ => row,
    };
    // Keep arrow navigation within the second row's groups of buttons.
    let row = match id {
        "modes" | "patterns" | "windows" => row.roving(Roving::new(NavShape::Flat)),
        _ => row,
    };
    // Keep the same space between groups when each key has a face of its own.
    let row = match id {
        // Keep the readouts in the measured row. A second row inside its ranked group
        // clips live changes to the memory label in the native options bar.
        "monitor" => row.framed_surface(SurfaceKind::Background).gap(Gap::Tight),
        "patterns" | "volume" => row.gap(Gap::Tight),
        "metronome" | "history" | "actions" | "modes" | "windows" => {
            let row = row.pad(Pad::Tight).gap(Gap::Tight);
            if desk_variant(ui) == FILLED { row } else { row.surface(SurfaceKind::Raised) }
        }
        _ => row,
    };
    row.show(ui, |ui, _| body(ui));
}

/// `params` with the engine's undo merge key, when the edit has one (a one-step `Set` has none).
fn keyed(mut params: Value, key: Option<String>) -> Value {
    if let (Some(key), Some(map)) = (key, params.as_object_mut()) {
        map.insert("drag".into(), Value::String(key));
    }
    params
}

/// The desk keys sit on individual tiles. High contrast keeps the outlined groups and keys.
fn desk_variant(ui: &Ui) -> Variant {
    if craft::ui::style::StyleCx::of_env(ui.ctx(), &Env::of(ui)).contrast() == craft::theme::Contrast::Standard { FILLED } else { Variant::SECONDARY }
}

/// Toolbar commands use the larger glyph inside the existing control square.
fn command_icon(icon: Icon, id: &'static str) -> IconButton<'static> {
    IconButton::command(icon.id(), id).glyphs(GlyphRole::LargeTool).automation_key(id)
}

/// Craft tracks the six command states. The metronome sound belongs to the renderer:
/// read it only while its menu is shown to avoid taking a lock for the replay key.
#[derive(MemoProps)]
struct RecordingKeys<'a> {
    precount_bars: u32,
    live_pass: Option<u64>,
    #[memo_props(covered_by = "live_pass", reason = "the renderer is read and edits are sent only by the two live context menus")]
    app: &'a mut LoopcraftApp,
}

fn recording_keys(keys: &mut RecordingKeys<'_>, ui: &mut Ui) {
    let variant = desk_variant(ui);
    for (id, icon) in [
        ("options.metronome", Icon::Metronome),
        ("options.startOnInput", Icon::Hourglass),
        ("options.precount", Icon::Stopwatch),
        ("options.blendNotes", Icon::Blend),
        ("options.loopRecord", Icon::Loop),
        ("transport.panic", Icon::Panic),
    ] {
        let out = command_icon(icon, id).variant(variant).show(ui);
        if id == "options.metronome" {
            let mut picked = None;
            Menu::context("Metronome sound", &out.response).show(ui, |ui, _| {
                let current = keys.app.session.with_renderer(|r| r.click_sound);
                for sound in loopcraft_audio::ClickSound::ALL {
                    let label = format!("{sound:?}");
                    if MenuItem::new(label.clone()).radio_mark(sound == current).automation_key(format!("{id}.menu.{label}")).show(ui).ran {
                        picked = Some(sound);
                    }
                }
            });
            if let Some(sound) = picked {
                keys.app.exec(id, json!({"sound": sound}));
            }
        } else if id == "options.precount" {
            let chosen = keys.precount_bars;
            let mut picked = None;
            Menu::context("Recording precount", &out.response).show(ui, |ui, _| {
                for (bars, label) in [(1, "1 bar"), (2, "2 bars"), (3, "3 bars"), (4, "4 bars")] {
                    if MenuItem::new(label)
                        .radio_mark(chosen == bars)
                        .automation_key(format!("options.precount.menu.{}", crate::widgets::menu_id(label)))
                        .show(ui)
                        .ran
                    {
                        picked = Some(bars);
                    }
                }
            });
            if let Some(bars) = picked {
                keys.app.exec("options.precount", json!({"bars":bars}));
            }
        }
    }
}

/// Row one: the project well, then the groups.
fn row_one(app: &mut LoopcraftApp, ui: &mut Ui) {
    project_well(app, ui);
    let tall = full_desk(ui);
    group(ui, "transport", None, |ui| transport(app, ui, tall));
    group(ui, "tempo", None, |ui| tempo(app, ui));
    group(ui, "metronome", Some(4), |ui| {
        // A context menu can receive input outside the group. Keep it live through release.
        let live = crate::widgets::menu_or_modal_open(ui.ctx()) || ui.input(|input| input.pointer.any_released());
        let keys = RecordingKeys { precount_bars: app.session.record.precount_bars, live_pass: live.then(|| ui.ctx().cumulative_pass_nr()), app };
        MemoView::new("desk.recording", keys, recording_keys).shown_out_of_view().show(ui);
    });
    group(ui, "position", Some(5), |ui| position(app, ui));
    // Rank the history beside the whole monitor. Nesting a ranked graph inside the
    // ranked monitor loses its width in the options bar used with native frames.
    let graph = !app.load_meter.details;
    group(ui, "monitor", Some(1), |ui| monitor(app, ui));
    group(ui, "monitor", Some(1), |ui| load_well(app, ui));
    if graph {
        group(ui, "monitor", Some(0), |ui| {
            let history = LoadHistory::new("Load", app.load_meter.readings()).warn_above(WARN).automation_key("monitor.graph").tooltip(MONITOR_HINT).show(ui);
            if load_readout_clicked(ui, &history) {
                app.load_meter.details = true;
            }
        });
    }
    group(ui, "history", Some(3), |ui| {
        MemoView::new("desk.history", (), |_, ui| {
            let variant = desk_variant(ui);
            // The focused editor supplies the command state and may have no hint of its own.
            // Keep the toolbar's descriptions independent of which editor owns the selection.
            for (id, icon, hint) in [("edit.undo", Icon::Undo, "Undo"), ("edit.redo", Icon::Redo, "Redo")] {
                command_icon(icon, id).variant(variant).tooltip(hint).show(ui);
            }
        })
        .shown_out_of_view()
        .show(ui);
    });
    group(ui, "actions", Some(2), |ui| {
        // Keep the ranked row in the bar. Craft tracks the command states and delivers
        // clicks on these buttons, including the manual link, only when the view runs.
        MemoView::new("desk.actions", (), |_, ui| {
            let variant = if desk_variant(ui) == FILLED { FILLED } else { Variant::GHOST };
            command_icon(Icon::Cut, "edit.cut").variant(variant).tooltip("Cut the selection").show(ui);
            for (id, icon) in [
                ("options.recordAudio", Icon::Mic),
                ("help.index", Icon::Help),
                ("file.save", Icon::Save),
                ("file.export", Icon::Export),
                ("options.files", Icon::Info),
            ] {
                match LINKS.iter().find(|link| link.0 == id) {
                    // A link opens its page; it is no command of the session.
                    Some((_, label, url)) => {
                        if IconButton::new(icon.id())
                            .variant(variant)
                            .glyphs(GlyphRole::LargeTool)
                            .label(*label)
                            .tooltip("Help: the manual")
                            .automation_key(id)
                            .show(ui)
                            .clicked()
                        {
                            request_open(ui.ctx(), OpenRequest::url(*url, true));
                        }
                    }
                    None => {
                        command_icon(icon, id).variant(variant).show(ui);
                    }
                }
            }
        })
        .shown_out_of_view()
        .show(ui);
    });
}

#[derive(MemoProps)]
struct ProjectWell<'a> {
    file: &'a str,
    dirty: bool,
    title: &'a str,
}

/// The project well: the file (`[name] •` while there are unsaved changes) over the project's
/// title, and the key to the project settings.
fn project_well(app: &mut LoopcraftApp, ui: &mut Ui) {
    let file = app.session.path.as_deref().and_then(|path| std::path::Path::new(path).file_name()).and_then(|f| f.to_str()).unwrap_or("untitled");
    // At compact widths, give the file and title the same space as the pattern name so
    // Play, Stop, Record and tempo fit beside them. Elide long names at either width.
    let width = if ui.available_width() < COMPACT_DESK.points(&Env::of(ui).tokens) {
        PATTERN_WELL
    } else if app.chrome {
        TITLE_PROJECT_WELL
    } else {
        PROJECT_WELL
    };
    built_apart(|| Stack::new().sizing(Sizing::RoleWidth(width)).gap(Gap::None).framed_surface(SurfaceKind::Canvas)).show(ui, |ui, _| {
        // Centre the display itself when other controls are taller than its two lines.
        Stack::new().fill().show(ui, |_, _| {});
        let inputs = ProjectWell { file, dirty: app.session.dirty, title: &app.session.project.title };
        MemoView::new("desk.project", inputs, project_labels).shown_out_of_view().show(ui);
        Stack::new().fill().show(ui, |_, _| {});
    });
}

fn project_labels(project: &mut ProjectWell<'_>, ui: &mut Ui) {
    let height = Env::of(ui).tokens.size.bar.options;
    built_apart(|| Row::new().fill_width().least_height(LeastHeight::Points(height)).pad(Pad::Chip).pad_edges(PadEdges::Inline).center_line()).show(
        ui,
        |ui, _| {
            built_apart(|| Stack::new().sizing(Sizing::FillWidth).gap(Gap::None)).show(ui, |ui, _| {
                let dirty = if project.dirty { " •" } else { "" };
                let title = if project.title.is_empty() { "New project" } else { project.title };
                Text::new(format!("[{}]{dirty}", project.file)).shade(Shade::Faint).elide(Elide::End).automation_key("project.file").show(ui);
                Text::new(title.to_owned()).role(TypeRole::Title).elide(Elide::End).automation_key("project.title").show(ui);
            });
            command_icon(Icon::Settings, "options.project").show(ui);
        },
    );
}

/// The transport capsule: the pattern/song switch, Play, Stop, and Record in its own slot. The
/// look (`TransportLook::Sequencer`) comes from the root env.
fn transport(app: &mut LoopcraftApp, ui: &mut Ui, tall: bool) {
    let buttons = [TransportButton::Mode, TransportButton::PlayStop, TransportButton::Stop, TransportButton::Record];
    // Play keeps production's key; the other buttons are keyed by their own ids.
    let ids = [(TransportButton::PlayStop, "play")];
    let icons = [(TransportButton::PlayStop, Icon::Play.id()), (TransportButton::Stop, Icon::Stop.id()), (TransportButton::Record, Icon::Record.id())];
    let bar = TransportBar::new("Transport", &buttons)
        .icons(&icons)
        .tall_capsule(tall)
        .song(app.session.song_mode)
        .playing(app.transport.playing)
        .recording(app.recording)
        .editable(false)
        .menus(&[TransportButton::Stop])
        .ids(&ids)
        .button_keys("transport");
    let out = with_env(
        ui,
        |overrides| {
            overrides.values.set(SwitchTones::Status);
        },
        |ui| bar.show(ui),
    );
    if let Some((TransportButton::Stop, opener)) = &out.menu {
        let remember = app.session.record.remember_start;
        let mut toggle = false;
        Menu::context("Stop", opener).show(ui, |ui, _| {
            toggle |= MenuItem::new("Remember start position").check(remember).automation_key("transport.stop.menu.rememberStart").show(ui).ran;
        });
        if toggle {
            app.exec("options.rememberStart", json!({}));
        }
    }
    let command = match out.pressed {
        // Any click on the switch toggles the mode.
        Some(TransportButton::Mode) => "transport.mode",
        Some(TransportButton::PlayStop) => "transport.play",
        Some(TransportButton::Stop) => "transport.stop",
        Some(TransportButton::Record) => "transport.record",
        _ => return,
    };
    app.exec(command, json!({}));
}

/// The tempo well: the whole beats large and the thousandths small, step arrows at its end (a beat a
/// minute each), a drag of half a beat a minute per point, and a wheel turn of one beat per line.
fn tempo(app: &mut LoopcraftApp, ui: &mut Ui) {
    let bpm = f64::from(app.session.project.tempo);
    let (low, high) = TEMPO_RANGE;
    let tempo = NumberField::named("Tempo", Bind::<f64>::given(bpm))
        .own_context_menu()
        .range(f64::from(low)..=f64::from(high))
        .step(1.0)
        .step_keeps_decimals()
        .proportional_wheel()
        .shift_fine_arrows(true)
        .desktop_scrub()
        .scrub_step(0.5)
        .scrub_axis(Axis::Y)
        .pointer_modifiers(DragModifiers::new(Some(DragModifier::Shift), None))
        .look(craft::ui::text::FieldLook::Quiet)
        .face(NumberFace::ToolbarSplitFraction)
        .sizing(Sizing::Content)
        .step_arrows(StepArrows::Trailing)
        // Always the thousandths: `126.000`, `60.500`.
        .fixed_decimals(3)
        .commit_decimals(3)
        .tooltip("Tempo. Drag, scroll or press Up or Down to change it. Hold Shift for fine changes. Page Up and Page Down take larger steps. Right-click for presets, half speed, tap tempo or automation.")
        .automation_key("transport.tempo");
    let out = with_env(ui, |env| env.wheel = Some(WheelScope::Free), |ui| tempo.show(ui));
    for (to, key) in gesture::steps(&out.edit.events, "tempo") {
        app.exec("transport.tempo", keyed(json!({"bpm": to}), key));
    }
    // The menu's body cannot hold the app: what it picks runs once it has shown.
    let mut tap = false;
    let mut toggle_speed = false;
    let mut new_tempo = None;
    let half_speed = app.session.half_speed;
    let speed_label = if app.session.half_speed_suspended().is_some() { "Half speed (suspended while audio recording is armed)" } else { "Half speed" };
    let picked = Menu::context("Tempo", &out.edit.response)
        .show(ui, |ui, _| {
            tap |= MenuItem::new("Tap tempo").automation_key("transport.tempo.menu.tapTempo").show(ui).ran;
            toggle_speed |= MenuItem::new(speed_label).check(half_speed).automation_key("transport.tempo.menu.halfSpeed").show(ui).ran;
            let picked = mixer::target_menu(ui, "transport.tempo", json!({"type": "tempo"}));
            Divider::horizontal().show(ui);
            Menu::submenu_row_keyed(ui, "Presets", "transport.tempo.menu.sub.presets", true, None, |ui, _| {
                for preset in [70, 80, 90, 100, 110, 120, 128, 130, 140, 150, 160, 170, 174, 180, 190, 200, 210, 220] {
                    if MenuItem::new(format!("{preset} BPM")).automation_key(format!("transport.tempo.menu.preset.{preset}")).show(ui).ran {
                        new_tempo = Some(f64::from(preset));
                    }
                }
            });
            for (key, label, factor) in [("halve", "Halve tempo", 0.5), ("double", "Double tempo", 2.0)] {
                if MenuItem::new(label).automation_key(format!("transport.tempo.menu.{key}")).show(ui).ran {
                    new_tempo = Some((bpm * factor).clamp(f64::from(low), f64::from(high)));
                }
            }
            picked
        })
        .inner
        .flatten();
    if tap {
        // The tap is timed by `invoke`.
        app.invoke("view.tempoTapper");
    }
    if toggle_speed {
        app.exec("transport.halfSpeed", json!({}));
    }
    if let Some((command, params)) = picked {
        app.exec(command, params);
    }
    if let Some(bpm) = new_tempo {
        app.exec("transport.tempo", json!({"bpm": bpm}));
    }
}

#[test]
fn tempo_presets_and_ratio_commands_edit_the_song_without_changing_playback_speed() {
    let mut rig = crate::rig::Rig::with(loopcraft_engine::Session::default(), 1.0 / 60.0);
    let id = "transport.tempo";
    let menu = "transport.tempo.menu";
    let speed = rig.app().session.half_speed;
    rig.click_at(rig.rect(id).center(), json!({"button": "secondary"}));
    rig.click("transport.tempo.menu.sub.presets");
    rig.click("transport.tempo.menu.preset.174");
    let preset = rig.app().session.project.tempo;
    assert_eq!(preset, 174.0);
    rig.pick(rig.rect(id).center(), menu, "halve");
    assert_eq!(rig.app().session.project.tempo, preset * 0.5);
    rig.pick(rig.rect(id).center(), menu, "double");
    assert_eq!(rig.app().session.project.tempo, preset);
    for (limit, action) in [(TEMPO_RANGE.0, "halve"), (TEMPO_RANGE.1, "double")] {
        rig.run(id, json!({"bpm": limit}));
        rig.pick(rig.rect(id).center(), menu, action);
        assert_eq!(rig.app().session.project.tempo, limit);
    }
    assert_eq!(rig.app().session.half_speed, speed);
}

/// Keep the digits in one place as the playhead moves or the user switches units.
fn position(app: &mut LoopcraftApp, ui: &mut Ui) {
    let in_time = prefs::position_in_time();
    let (time, caption, mode, hint) = if in_time {
        let time = crate::clock_time(app.session.secs_at(app.transport.tick.max(0.0)));
        (time, "M:S:CS", "time", "Position: the playhead in minutes, seconds and centiseconds; click for bars, right-click to choose")
    } else {
        let tick = app.transport.tick.max(0.0) as u32;
        let bars = app.session.project.bars();
        let metre = if app.session.song_mode { *bars.at(tick) } else { bars.base };
        let time = format!("{}:{:02}:{:02}", metre.bar_of(tick).saturating_add(1), metre.offset(tick) / STEP + 1, metre.offset(tick) % STEP);
        (time, "B:S:T", "bars", "Position: the playhead as bar, step and tick; click for real time, right-click to choose")
    };
    let clock = toolbar_clock(&time, caption, "8888:88:88", LeastWidth::Points(128)).show(ui);
    let out = Button::new("Position")
        .variant(Variant::GHOST)
        .painted("")
        .value(format!("Position in {mode}: {time}"))
        .tooltip(hint)
        .automation_key("transport.position")
        .show_at(ui, clock.rect);
    let mut picked = out.clicked().then_some(!in_time);
    Menu::context("Position", &out.response).show(ui, |ui, _| {
        for (on, label) in [(false, "Bars:Steps:Ticks"), (true, "Minutes:Seconds:Centiseconds")] {
            let key = format!("transport.position.menu.{}", crate::widgets::menu_id(label));
            if MenuItem::new(label).radio_mark(on == in_time).automation_key(key).show(ui).ran {
                picked = Some(on);
            }
        }
    });
    if let Some(on) = picked.filter(|&on| on != in_time) {
        app.exec("options.set", json!({"position_in_time":on}));
    }
}

/// The hint of the engine's load well: its read-out, bar and graph.
const MONITOR_HINT: &str = "Engine load: the share of its time the audio thread takes and its last 15 seconds, the memory the app holds, the dropouts heard. Click for the voices and the frame rate";

/// The output monitor’s scope trace and the master’s peak lanes.
fn monitor(app: &mut LoopcraftApp, ui: &mut Ui) {
    let scope = &app.heard.scope;
    let last = scope.len().saturating_sub(1);
    let samples = scope.clone();
    let curve = PlotCurve::new(
        move |x: f64| {
            // Draw the idle baseline until two samples can form a trace.
            if samples.len() < 2 {
                return Some(0.0);
            }
            let at = x.round();
            (at >= 0.0).then(|| samples.get(at as usize).map(|s| f64::from(s.clamp(-1.0, 1.0)))).flatten()
        },
        // The curve changes with its samples only, so an idle monitor settles.
        {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            for sample in scope {
                sample.to_bits().hash(&mut hasher);
            }
            hasher.finish()
        },
    );
    ResponsePlot::new("Scope", PlotAxis::Linear(0.0..=last.max(1) as f64), -1.0..=1.0)
        .kind(PlotKind::Trace)
        .ink(PlotInk::Accent)
        .curve(curve)
        .automation_key("monitor.scope")
        .show(ui);
    // Left over right, each as long as its peak reads on the lanes' scale.
    let [left, right] = app.meters.first().copied().unwrap_or_default();
    // Horizontal meters fill the width offered to them and request none of their own.
    // Assign the well its width, then centre the two lanes as a unit beside the scope.
    built_apart(|| Stack::new().sizing(Sizing::RoleWidth(LeastWidth::Points(PEAK_WELL))).gap(Gap::None)).show(ui, |ui, _| {
        // Split any spare height equally above and below the two lanes.
        Stack::new().fill().show(ui, |_, _| {});
        peak_lanes(ui, left, right);
        Stack::new().fill().show(ui, |_, _| {});
    });
}

fn peak_lanes(ui: &mut Ui, left: f32, right: f32) {
    built_apart(|| Stack::new().fill_width().framed_surface(SurfaceKind::Background).pad(Pad::Tight).gap(Gap::Tight)).show(ui, |ui, _| {
        for (name, key, level) in [("Left", "monitor.peak.left", left), ("Right", "monitor.peak.right", right)] {
            let db = 20.0 * level.max(1e-6).log10();
            // The desk signals an overload across the whole lane. The first fraction above
            // the transition (89% of the scale) is too short to show as a separate zone.
            let hot = db > egui::lerp(LANE_RANGE, 0.89);
            let meter = LevelMeter::new(name, db).axis(Axis::X).range(LANE_RANGE).automation_key(key);
            if hot {
                let floor = *LANE_RANGE.start();
                with_env(
                    ui,
                    |env| {
                        env.values.set(MeterLook::Standard);
                    },
                    |ui| meter.zones(MeterZones::new(floor, floor)).tooltip("Master output peak in dB (above full scale)").show(ui),
                );
            } else {
                meter.zones(MeterZones::new(0.0, 0.0)).tooltip("Master output peak in dB").show(ui);
            }
        }
    });
}

/// The readouts share the load button's action. Add only a primary pointer click to
/// each existing Craft response, keeping its clip and leaving the button as the one
/// keyboard and accessibility action. Measurements of the ranked toolbar take no clicks.
fn load_readout_clicked(ui: &Ui, response: &egui::Response) -> bool {
    ui.is_visible()
        && !ui.is_sizing_pass()
        && !craft::ui::runtime::measure::active(ui.ctx())
        && response.interact(egui::Sense::CLICK).clicked_by(egui::PointerButton::Primary)
}

/// The load well: the current load as a bar, its share and the memory (or, once clicked, the voices
/// and the rates), the graph of the last readings while the row has the room, and the dropouts.
fn load_well(app: &mut LoopcraftApp, ui: &mut Ui) {
    let (load, voices, rate) = (app.heard.load, app.heard.voices, app.heard.sample_rate as u32);
    let dt = ui.input(|i| i.stable_dt);
    let used = load.average.clamp(0.0, 1.0);
    let fps = (1.0 / dt.max(1e-3)).round();
    let memory = app.load_meter.memory().map_or_else(|| "\u{2014} MB".to_string(), |mb| format!("{mb:.0} MB"));
    let dropouts = load.dropouts();
    let details = app.load_meter.details;
    let summary = format!("Load {:.0}%, memory {memory}, dropouts {dropouts}, voices {voices}, {rate} Hz, {fps} fps", used * 100.0);
    let reading = if details { format!("{voices} voices, {rate} Hz, {fps} fps") } else { format!("{:.0}%", used * 100.0) };
    // The monitor was one control in production, with one hint: its bar and graph tell it too.
    let bar = LevelMeter::new("Load", used)
        .range(0.0..=1.0)
        .zones(MeterZones::new(WARN, 1.0))
        .axis(Axis::Y)
        .automation_key("monitor.load.bar")
        .tooltip(MONITOR_HINT)
        .show(ui);

    let mut toggled = load_readout_clicked(ui, &bar);
    toggled |= Button::new(reading).variant(Variant::GHOST).description(summary).tooltip(MONITOR_HINT).automation_key("monitor.load").show(ui).clicked();
    if !details {
        // Keep the unit on the same line as its value when the first row gives up space.
        let reading = Text::new(memory.clone()).sample(memory).shade(Shade::Faint).tooltip(MONITOR_HINT).automation_key("monitor.memory").show(ui);
        toggled |= load_readout_clicked(ui, &reading);
    }
    if dropouts > 0 {
        let text = format!("{dropouts} dropout{}", if dropouts == 1 { "" } else { "s" });
        let count = Text::new(text).tone(Tone::Bad).tooltip(MONITOR_HINT).automation_key("monitor.dropouts").show(ui);
        toggled |= load_readout_clicked(ui, &count);
    }
    if toggled {
        app.load_meter.details = !app.load_meter.details;
    }
}

/// The window keys draw their own open states independently of the commands.
#[derive(MemoProps)]
struct WindowKeys {
    playlist: bool,
    piano_roll: bool,
    channel_rack: bool,
    mixer: bool,
    browser: bool,
    picker: bool,
}

/// Row two: the menus, the groups, and the hint well in the room that is left.
fn row_two(app: &mut LoopcraftApp, ui: &mut Ui) {
    // A menu bar can shrink to its overflow button alone. Keep Add directly reachable even
    // when the window keys have to give way. Their commands remain available through View.
    let compact = ui.available_width() < COMPACT_DESK.points(&Env::of(ui).tokens);
    let full = full_desk(ui);
    let dense = !compact && (app.chrome || full);
    built_apart(|| {
        let well = Stack::new().surface(SurfaceKind::Raised);
        if compact {
            well.width(MENU_WELL)
        } else {
            // Match the project label inset in the dense menu without shrinking the hit targets.
            let well = well.pad(if dense { Pad::Chip } else { Pad::Tight }).sizing(Sizing::FillHeight);
            if app.chrome {
                well.least_width(TITLE_MENU_WELL)
            } else if full {
                well.least_width(OPEN_MENU_WELL)
            } else {
                well
            }
        }
    })
    .show(ui, |ui, _| menus::menu_bar(app, ui, dense));
    group(ui, "volume", Some(3), |ui| {
        // The dials are knobs of the bar's row, not the standard dial a panel stands alone.
        with_env(
            ui,
            |overrides| {
                overrides.values.set(DialSize::Small);
            },
            |ui| {
                master_volume(app, ui);
                // The pitch ranks below its group, so it leaves before the volume does.
                built_apart(|| Row::new().fit_rank(2)).show(ui, |ui, _| master_pitch(app, ui));
            },
        );
    });
    group(ui, "seek", Some(0), |ui| {
        if full {
            built_apart(|| Stack::new().width(SEEK_WELL)).show(ui, |ui, _| seek(app, ui, Sizing::FillWidth));
        } else {
            seek(app, ui, Sizing::Content);
        }
    });
    group(ui, "modes", Some(1), |ui| {
        MemoView::new("desk.modes", (), |_, ui| {
            let variant = desk_variant(ui);
            for (id, icon) in [("options.typingKeyboard", Icon::Keyboard), ("options.stepEdit", Icon::StepEdit)] {
                command_icon(icon, id).variant(variant).show(ui);
            }
        })
        .shown_out_of_view()
        .show(ui);
    });
    group(ui, "snap", None, |ui| {
        let snap = app.session.view.snap;
        let button = Button::new(snap.label());
        let button = if full { button.least_width(SNAP_WELL) } else { button };
        let clicked = button.icon(Icon::Magnet.id()).tooltip("Snap: what edits align to. Click for the next setting").automation_key("snap").show(ui).clicked();
        if clicked {
            app.session.view.snap = snap.next();
        }
    });
    group(ui, "patterns", None, |ui| pattern_selector(app, ui));
    group(ui, "windows", compact.then_some(4), |ui| {
        let v = &app.session.view;
        let keys = WindowKeys {
            playlist: v.playlist,
            piano_roll: v.piano_roll,
            channel_rack: v.channel_rack,
            mixer: v.mixer,
            browser: v.browser,
            picker: v.tools.picker.is_some(),
        };
        MemoView::new("desk.windows", keys, |v, ui| {
            let windows = [
                ("view.playlist", Icon::Playlist, v.playlist),
                ("view.pianoRoll", Icon::PianoRoll, v.piano_roll),
                ("view.channelRack", Icon::Rack, v.channel_rack),
                ("view.mixer", Icon::Mixer, v.mixer),
                ("view.browser", Icon::Browser, v.browser),
                ("view.pluginPicker", Icon::Plug, v.picker),
            ];
            // Several panels can be open together. Light their icons,
            // keeping the stronger selection fill for high contrast.
            let variant = desk_variant(ui);
            with_env(
                ui,
                |overrides| {
                    if variant == FILLED {
                        overrides.values.set(craft::ui::buttons::ActiveLook::Indicator);
                    }
                },
                |ui| {
                    for (id, icon, open) in windows {
                        command_icon(icon, id).variant(variant).selected(open).show(ui);
                    }
                },
            );
        })
        .shown_out_of_view()
        .show(ui);
    });
    // Read where it is shown: a hint written later in the pass reruns the pass (sh.A9), so the
    // well shows this frame's hint.
    let (hint, ink) = hint_line(app, ui.ctx());
    // A very narrow fill slot can keep its elided width after the bar drops a group.
    // Use the clock's own width there. Wider desks can show the rest of the hint too.
    let narrow = ui.available_width() < PATTERN_WELL.points(&Env::of(ui).tokens);
    let well = built_apart(|| Stack::new().surface(SurfaceKind::Background).pad(Pad::Tight));
    let well = if narrow { well.width(CLOCK_WELL) } else { well.fill_width().least_width(CLOCK_WELL) };
    well.show(ui, |ui, _| {
        // Measure the clock consistently. Hints can fill the remaining space without
        // forcing another toolbar layout as the pointer leaves a dock divider.
        let text = Text::new(hint.clone()).sample("0:00:00").sizing(Sizing::FillWidth).elide(Elide::End).automation_key("hint");
        let text = match ink {
            HintInk::Tone(tone) => text.tone(tone),
            HintInk::Shade(shade) => text.shade(shade),
        };
        if app.status.is_empty() && app.notice.is_empty() {
            text.show(ui);
        } else {
            // Plain tips feed this well instead of opening popups. The well itself needs a
            // separate place to read the full warning when the desk cuts its line short.
            text.tooltip(TooltipSpec::new(hint.clone()).independent_rich_content()).show_with_tip(ui, |ui| {
                Stack::new().surface(SurfaceKind::Raised).pad(Pad::Control).wrap_width(WrapWidth::Dialog).show(ui, |ui, _| {
                    Text::new(hint.clone()).show(ui);
                });
            });
        }
    });
}

/// How the hint well letters its line.
#[derive(Clone, Copy, Debug, PartialEq)]
enum HintInk {
    /// An error in the bad tone, the lead-in in the accent.
    Tone(Tone),
    /// A notice or a hint in the normal shade, the song time at rest in the faint one.
    Shade(Shade),
}

/// The hint well's line and its ink: the last error, a notice, the lead-in, what the hovered
/// control does (its tooltip or command hint, whether or not tooltips show); at rest, how far into
/// the song the playhead is. In that priority.
fn hint_line(app: &LoopcraftApp, ctx: &egui::Context) -> (String, HintInk) {
    let lead = match app.lead {
        crate::LeadIn::None => "",
        crate::LeadIn::Count => "Counting in before recording",
        crate::LeadIn::Input if app.recording => "Waiting for input: the first note or sound starts recording",
        crate::LeadIn::Input => "Waiting for input: the first note starts playback",
    };
    if !app.status.is_empty() {
        (app.status.clone(), HintInk::Tone(Tone::Bad))
    } else if !app.notice.is_empty() {
        (app.notice.clone(), HintInk::Shade(Shade::Normal))
    } else if !lead.is_empty() {
        (lead.to_string(), HintInk::Tone(Tone::Accent))
    } else if let Some(hovered) = craft::ui::contract::tooltip::hovered_hint(ctx) {
        // The toolbar has one line. Keep the details after a tooltip heading visible here too.
        (hovered.lines().collect::<Vec<_>>().join(" "), HintInk::Shade(Shade::Normal))
    } else {
        let time = crate::clock_time(app.session.secs_at(app.transport.tick));
        (time, HintInk::Shade(Shade::Faint))
    }
}

/// The master volume dial, on the mixer's fader scale; a drag is one undo step.
fn master_volume(app: &mut LoopcraftApp, ui: &mut Ui) {
    let gain = app.session.project.mixer.first().map_or(1.0, |insert| insert.volume);
    let level = f64::from(mixer::gain_to_fader(gain));
    // Reset to unity gain on the fader's own scale.
    let reading = mixer::db_reading(gain);
    let out = AngleDial::new(Bind::given(level).reset(f64::from(mixer::gain_to_fader(1.0))))
        .label("Master volume")
        .range(0.0..=1.0)
        .step(0.001)
        .key_step(0.01)
        .shift_fine_arrows(true)
        .sweep(DIAL_SWEEP)
        .drag(DialDrag::Relative)
        .fill(DialFill::FromStart)
        .scale(0)
        .tooltip(format!("Master volume {reading}. Shift-drag, Shift+Arrow or Alt+Arrow for fine changes. Page Up and Page Down take large steps. Double-click to reset to unity gain."))
        .value_text(reading)
        .automation_key("master.volume")
        .show(ui);
    for (to, key) in gesture::steps(&out.events, "master.volume") {
        let volume = mixer::fader_to_gain(to as f32);
        app.exec("mixer.set", keyed(json!({"insert": 0, "volume": volume}), key));
    }
}

/// The master pitch dial: an octave either way from the middle, in whole cents, ticked along its
/// travel. The dial runs over 0..1 with no pitch at its middle, which a double click restores.
fn master_pitch(app: &mut LoopcraftApp, ui: &mut Ui) {
    const ID: &str = "transport.masterPitch";
    let pitch = app.session.project.master_pitch;
    let reading = cents(pitch);
    let at = f64::from((pitch / MASTER_PITCH + 1.0) / 2.0);
    let out = AngleDial::new(Bind::given(at).reset(0.5))
        .label("Master pitch")
        .range(0.0..=1.0)
        .step(1.0 / f64::from(2.0 * MASTER_PITCH))
        .key_step(0.01)
        .shift_fine_arrows(true)
        .sweep(DIAL_SWEEP)
        .drag(DialDrag::Relative)
        .fill(DialFill::FromCentre)
        .scale(PITCH_DOTS)
        .value_text(reading.clone())
        .tooltip(format!("Master pitch {reading}. Tunes instruments only. Shift-drag, Shift+Arrow or Alt+Arrow for fine changes. Page Up and Page Down take large steps. Double-click to reset."))
        .automation_key(ID)
        .show(ui);
    for (to, key) in gesture::steps(&out.events, ID) {
        let cents = ((to as f32 * 2.0 - 1.0) * MASTER_PITCH).round();
        app.exec(ID, keyed(json!({"cents": cents}), key));
    }
}

/// The song position slider over the song (song mode) or the pattern: a click or a drag moves the
/// playhead.
fn seek(app: &mut LoopcraftApp, ui: &mut Ui, sizing: Sizing) {
    let project = &app.session.project;
    let len = if app.session.song_mode { project.song_len() } else { project.pattern_len(app.session.pattern) }.max(1) as f64;
    let tick = app.transport.tick.clamp(0.0, len);
    let out = Slider::new(Bind::given(tick), 0.0..=len)
        .sizing(sizing)
        .label("Song position")
        .thumb(SliderThumb::Tab)
        .tooltip("Song position: drag or click to move the playhead")
        .automation_key("transport.seek")
        .show(ui);
    // One seek a pass, to where the pass's last proposal or commit left the thumb.
    if let Some(to) = out.events.iter().rev().find_map(EditEvent::value) {
        app.exec("transport.seek", json!({"tick": to.clamp(0.0, len) as u32}));
    }
}

/// The pattern selector: previous, the current pattern's name opening the picker, next, and add.
fn pattern_selector(app: &mut LoopcraftApp, ui: &mut Ui) {
    if IconButton::new(Icon::Left.id())
        .glyphs(GlyphRole::LargeTool)
        .label("Previous pattern")
        .tooltip("Previous pattern")
        .automation_key("pattern.prev")
        .show(ui)
        .clicked()
    {
        app.exec("pattern.select", json!({"delta": -1}));
    }
    let name = app.session.project.patterns.get(app.session.pattern).map_or_else(String::new, |pattern| pattern.name.clone());
    let opener = built_apart(|| Stack::new().width(PATTERN_WELL).theme(ThemeScope::new().density(Size::Comfortable))).show(ui, |ui, _| {
        Button::new(name.clone())
            .sizing(Sizing::FillWidth)
            .frame(ButtonFrame::Dropdown)
            .align(HAlign::End)
            .text_role(TypeRole::Heading)
            .tooltip("Pattern selector: click to pick. In the list, drag a pattern to another place, right-click it for more")
            .automation_key("pattern.picker")
            .show(ui)
    });
    if let Some(opener) = opener.inner {
        patterns::picker(app, ui, &opener.response);
    }
    if IconButton::new(Icon::Right.id())
        .glyphs(GlyphRole::LargeTool)
        .label("Next pattern")
        .tooltip("Next pattern")
        .automation_key("pattern.next")
        .show(ui)
        .clicked()
    {
        app.exec("pattern.select", json!({"delta": 1}));
    }
    command_icon(Icon::Plus, "pattern.add").show(ui);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn desk_readouts_have_distinct_wells_around_their_own_controls() {
    fn surrounds(shape: &egui::Shape, content: &[egui::Pos2], beside: egui::Pos2) -> bool {
        match shape {
            egui::Shape::Vec(parts) => parts.iter().any(|part| surrounds(part, content, beside)),
            egui::Shape::Rect(frame) => {
                frame.stroke.width > 0.0 && frame.corner_radius.nw > 0 && !frame.rect.contains(beside) && content.iter().all(|at| frame.rect.contains(*at))
            }
            _ => false,
        }
    }

    let rig = crate::rig::Rig::sized(loopcraft_engine::Session::default(), 1.0 / 60.0, egui::vec2(1600.0, 900.0), 1.0, |app| app);
    for (members, beside) in
        [(["project.file", "project.title", "options.project"], "menu.file"), (["monitor.load.bar", "monitor.load", "monitor.memory"], "monitor.peak.left")]
    {
        let content = members.map(|key| rig.rect(key).center());
        let outside = rig.rect(beside).center();
        assert!(rig.h.output().shapes.iter().any(|paint| surrounds(&paint.shape, &content, outside)), "well missing around {members:?}");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn replayed_desk_buttons_follow_playback_edits_and_keyboard_focus() {
    use crate::rig::Rig;
    use craft::ui::testing::{MemoRun, last_pass_memo_runs};

    let mut rig = Rig::with(loopcraft_engine::Session::default(), 1.0 / 60.0);
    rig.set_size(egui::vec2(1600.0, 900.0));
    rig.run("transport.play", json!({}));
    rig.h.state_mut().session.with_renderer(|r| r.render(&mut [0.0; 2048]));
    rig.frames(1);
    assert!(rig.app().transport.playing);
    let runs = last_pass_memo_runs(&rig.h.ctx);
    for view in [std::any::type_name::<ProjectWell<'_>>(), std::any::type_name::<WindowKeys>(), std::any::type_name::<RecordingKeys<'_>>()] {
        assert!(runs.iter().any(|(name, _, run)| *name == view && *run == MemoRun::Replayed), "{view} should replay during playback");
    }
    let line = rig.rect("snap").center().y;
    for key in ["view.playlist", "view.mixer", "view.pluginPicker"] {
        let button = rig.rect(key);
        assert!((button.center().y - line).abs() < 1.0, "{key} at {button:?} must line up with Snap at {line}");
    }
    let file = rig.value("project.file");
    rig.run("options.project", json!({"title": "Live set"}));
    assert_eq!(rig.value("project.title").as_deref(), Some("Live set"));
    assert_ne!(rig.value("project.file"), file, "the unsaved marker follows the edit");

    let mixer = |rig: &Rig| {
        let tree = rig.tree();
        let state = tree.find_key("view.mixer").into_iter().find_map(|node| tree.toggled_of(node));
        assert_eq!(state, Some(craft::behavior::Mixed::Same(rig.app().session.view.mixer)));
    };
    rig.run("view.mixer", json!({"open": false}));
    mixer(&rig);
    rig.send("ui.focus", json!({"id": "view.channelRack"}));
    rig.key("ArrowRight");
    assert_eq!(rig.focused().as_deref(), Some("view.mixer"));
    rig.click("view.mixer");
    assert!(rig.app().session.view.mixer);
    mixer(&rig);
    rig.click("file.export");
    assert!(rig.app().session.view.export.is_some());
}

#[test]
fn replayed_desk_commands_follow_external_edits_and_fire_once() {
    use crate::rig::Rig;
    use craft::behavior::Mixed;

    let mut rig = Rig::with(loopcraft_engine::Session::default(), 1.0 / 60.0);
    rig.set_size(egui::vec2(1600.0, 900.0));
    let checked = |rig: &Rig, id: &str| {
        let tree = rig.tree();
        tree.find_key(id).into_iter().find_map(|node| tree.toggled_of(node))
    };
    for id in ["options.stepEdit", "options.precount"] {
        rig.run(id, json!({"on": true}));
        assert_eq!(checked(&rig, id), Some(Mixed::Same(true)), "{id}");
        rig.click(id);
        assert_eq!(checked(&rig, id), Some(Mixed::Same(false)), "{id}");
    }
    rig.send("ui.focus", json!({"id": "options.typingKeyboard"}));
    rig.key("ArrowRight");
    assert_eq!(rig.focused().as_deref(), Some("options.stepEdit"));
    rig.key("Enter");
    assert!(rig.app().session.record.step_edit);

    let title = rig.app().session.project.title.clone();
    rig.run("options.project", json!({"title": "History test"}));
    rig.click("edit.undo");
    assert_eq!(rig.app().session.project.title, title);
    rig.click("edit.redo");
    assert_eq!(rig.app().session.project.title, "History test");
}

#[test]
fn desk_menus_start_under_the_project_and_keep_their_targets_after_resize() {
    let mut rig = crate::rig::Rig::sized(loopcraft_engine::Session::default(), 1.0 / 60.0, egui::vec2(1600.0, 900.0), 1.0, LoopcraftApp::with_custom_chrome);
    let first = rig.rect("menu.file");
    let volume = rig.rect("master.volume");
    assert!((first.left() - rig.rect("project.file").left()).abs() < 1.0);
    assert!(first.center().y < volume.center().y, "menu titles start above the taller dial's centre");
    let mut right = first.left();
    for (_, key) in menus::MENUS {
        let title = rig.rect(key);
        assert!(title.width() >= title.height() && title.left() >= right && title.right() <= volume.left(), "{key}: {title:?}");
        right = title.right();
    }
    rig.set_size(egui::vec2(480.0, 320.0));
    rig.frames(4);
    let add = rig.rect("menu.add");
    rig.click_at(add.center(), json!({}));
    rig.frames(2);
    assert!(rig.has("menu.add.pluck"));
}

#[test]
fn a_long_pattern_name_keeps_the_master_dials_in_the_narrow_desk() {
    let mut rig = crate::rig::Rig::sized(loopcraft_engine::Session::default(), 1.0 / 60.0, egui::vec2(1024.0, 600.0), 1.0, |app| app);
    let before = rig.rect("pattern.picker");
    let name = "Extended percussion variation with a very long ending";
    rig.run("pattern.set", json!({"pattern":0, "name":name}));
    assert_eq!(rig.rect("pattern.picker").width(), before.width());
    assert!(rig.has("master.volume") && rig.has("transport.masterPitch"));
    rig.click("pattern.picker");
    assert!(rig.has("pattern.picker.0"));
}
