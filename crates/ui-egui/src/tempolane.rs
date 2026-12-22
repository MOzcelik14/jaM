//! The playlist's tempo and signature lane, under the ruler: the tempo along the song as a line
//! (the project's, and under a tempo automation clip that clip's curve) with the tempo and the
//! signature at the playhead beside it, and every change of time signature as a flag. Drag a flag
//! to move the change by bars, double-click it to type another signature, right-click it to
//! delete it; right-click the lane to add a signature or a tempo change there, to put the time
//! selection in a signature, or to open the tempo curve in the automation editor. Everything it
//! does is a command (`marker.signature`, `playlist.timeSignature`, `marker.set`, `marker.remove`,
//! `playlist.tempoChange`, `playlist.editTempo`).

use egui::{Align2, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use loopcraft_engine::tempolane::tempo_at;
use loopcraft_project::{Bars, MarkerKind, Project, Tick};
use serde_json::json;

use crate::theme::{self as t, font, line};
use crate::{LoopcraftApp, widgets};

pub(crate) const HEIGHT: f32 = 24.0;
/// Pixels between two readings of the tempo along the lane.
const STEP_PX: f32 = 3.0;

/// What the lane keeps between frames.
#[derive(Default)]
pub(crate) struct State {
    /// The signature marker being dragged: its place among the markers, which a move can change.
    drag: Option<usize>,
    /// The tick the lane's menu was opened at.
    menu_at: Tick,
}

/// Where the lane lies and how the playlist maps the song onto it.
pub(crate) struct Place {
    pub lane: Rect,
    /// The cell left of the lane, over the track headers.
    pub head: Rect,
    /// The tick at the lane's left edge, and pixels a tick.
    pub scroll: f32,
    pub ppt: f32,
}

impl Place {
    pub(crate) fn x_of(&self, tick: f32) -> f32 {
        self.lane.left() + (tick - self.scroll) * self.ppt
    }

    fn tick_of(&self, x: f32) -> f32 {
        (self.scroll + (x - self.lane.left()) / self.ppt).max(0.0)
    }
}

pub(crate) fn show(app: &mut LoopcraftApp, ui: &mut Ui, project: &Project, bars: &Bars, place: &Place) {
    let (lane, head) = (place.lane, place.head);
    let p = ui.painter().with_clip_rect(lane.union(head));
    p.rect_filled(lane, 0.0, widgets::tint(t::RULER(), -0.12));
    p.rect_filled(head, 0.0, t::INSET());
    p.line_segment([head.left_bottom(), lane.right_bottom()], line(t::BORDER()));

    // The read-out: tempo and signature where the playhead is (the song's, in song mode).
    let playhead = if app.session.song_mode { app.transport.tick } else { 0.0 };
    let there = bars.at(playhead as Tick);
    let read_out = format!("{:.1} BPM  {}/{}", tempo_at(project, playhead), there.beats, there.unit);
    widgets::label(&p, head.shrink2(vec2(6.0, 0.0)), &read_out, 10.0, t::TEXT());

    // The lane itself: a right-click opens its menu at that place.
    let hint = "Tempo and time signature: right-click to add a signature or a tempo change here, or to edit the tempo curve";
    let resp = widgets::hit(app, ui, "playlist.tempo", lane, Sense::click(), hint);
    if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.secondary_clicked()) {
        app.playlist.tempo.menu_at = place.tick_of(pos.x) as Tick;
    }
    let at = app.playlist.tempo.menu_at;
    resp.context_menu(|ui| {
        if widgets::menu_item(app, ui, "playlist.tempo.menu", "signature", "Add signature change here…", true) {
            let s = bars.at(at);
            app.ask("Time signature", &format!("{}/{}", s.beats, s.unit), "marker.signature", json!({"tick": at}));
        }
        // The song after the time selection keeps its signature.
        let time = app.session.view.arrange.time;
        if widgets::menu_item(app, ui, "playlist.tempo.menu", "selection", "Set signature of selection…", time.is_some())
            && let Some((start, end)) = time
        {
            let s = bars.at(start);
            app.ask("Time signature", &format!("{}/{}", s.beats, s.unit), "playlist.timeSignature", json!({"start": start, "end": end}));
        }
        if widgets::menu_item(app, ui, "playlist.tempo.menu", "tempo", "Add tempo change here", true) {
            // On the beat it was opened in.
            let s = bars.at(at);
            app.exec("playlist.tempoChange", json!({"tick": at - s.offset(at) % s.beat}));
        }
        ui.separator();
        if widgets::menu_item(app, ui, "playlist.tempo.menu", "edit", "Edit tempo curve…", true) {
            app.exec("playlist.editTempo", json!({}));
        }
    });

    // The tempo along what shows, between the lowest and the highest of it.
    let curve = p.with_clip_rect(lane);
    let readings: Vec<(f32, f64)> = (0..=(lane.width() / STEP_PX) as usize)
        .map(|n| lane.left() + n as f32 * STEP_PX)
        .map(|x| (x, tempo_at(project, f64::from(place.tick_of(x)))))
        .collect();
    let (low, high) = readings.iter().fold((f64::MAX, f64::MIN), |(low, high), (_, bpm)| (low.min(*bpm), high.max(*bpm)));
    let y_of = |bpm: f64| if high - low < 1e-6 { lane.center().y } else { lane.bottom() - 4.0 - ((bpm - low) / (high - low)) as f32 * (lane.height() - 8.0) };
    let points: Vec<Pos2> = readings.iter().map(|(x, bpm)| pos2(*x, y_of(*bpm))).collect();
    curve.add(Shape::line(points, Stroke::new(1.5, t::ACCENT())));

    // Signature flags: the project's own at the start (unless the arrangement opens in its own), then one per signature marker.
    let changes = project.markers.iter().enumerate().filter(|(_, m)| m.kind == MarkerKind::Signature).map(|(i, m)| (Some(i), m.tick, m.name.clone()));
    let own = changes.clone().all(|(_, tick, _)| tick > 0).then(|| (None, 0, format!("{}/{}", bars.base.beats, bars.base.unit)));
    for (marker, tick, name) in own.into_iter().chain(changes) {
        let x = place.x_of(tick as f32);
        let width = p.layout_no_wrap(name.clone(), font(9.5), t::TEXT_DARK()).size().x + 10.0;
        let flag = Rect::from_min_size(pos2(x, lane.top() + 2.0), vec2(width, lane.height() - 5.0));
        if flag.right() < lane.left() || flag.left() > lane.right() {
            continue;
        }
        let flag = flag.intersect(lane);
        let (id, hint) = match marker {
            Some(i) => {
                (format!("playlist.tempo.signature{i}"), "Time signature change: drag to move it by bars, double-click to type another, right-click for more")
            }
            None => {
                ("playlist.tempo.signature".to_string(), "The time signature the song starts in, which patterns are written in: double-click to type another")
            }
        };
        // The song's first bar line is no place to drag from.
        let resp = widgets::hit(app, ui, &id, flag, if tick > 0 { Sense::click_and_drag() } else { Sense::click() }, hint);
        let lit = widgets::hover(&p, &resp);
        curve.rect_filled(flag, 2.0, widgets::tint(t::STEP_B_ON(), 0.25 * lit));
        curve.line_segment([pos2(x, lane.top()), pos2(x, lane.bottom())], Stroke::new(1.0, t::STEP_B_ON()));
        curve.with_clip_rect(flag).text(flag.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, &name, font(9.5), t::TEXT_DARK());
        let edit = |app: &mut LoopcraftApp| match marker {
            Some(i) => app.ask("Time signature", &name, "marker.set", json!({"marker": i})),
            None => app.ask("Time signature", &name, "pattern.timeSignature", json!({})),
        };
        if resp.double_clicked() {
            edit(app);
        }
        if resp.drag_started() {
            app.playlist.tempo.drag = marker;
        }
        resp.context_menu(|ui| {
            if widgets::menu_item(app, ui, "playlist.tempo.signature.menu", "edit", "Change…", true) {
                edit(app);
            }
            if let Some(i) = marker
                && widgets::menu_item(app, ui, "playlist.tempo.signature.menu", "delete", "Delete", true)
            {
                app.exec("marker.remove", json!({"marker": i}));
            }
        });
    }
    drag(app, ui, project, bars, place);
}

/// Moves the flag in hand to the bar line under the pointer: a bar line of the signature before
/// it, after that one's own first bar and before the next change, so that a drag passes no other
/// change (and replaces none). The pointer is read from the input, not from the flag: a move can
/// change the marker's place among the markers, and with it the flag's id.
fn drag(app: &mut LoopcraftApp, ui: &Ui, project: &Project, bars: &Bars, place: &Place) {
    let Some(i) = app.playlist.tempo.drag else { return };
    let (down, pointer) = ui.input(|input| (input.pointer.primary_down(), input.pointer.interact_pos()));
    let Some((marker, pointer)) = project.markers.get(i).filter(|m| down && m.kind == MarkerKind::Signature).zip(pointer) else {
        app.playlist.tempo.drag = None;
        return;
    };
    let before = bars.at(marker.tick.saturating_sub(1));
    let next = project.markers.iter().skip(i + 1).find(|m| m.kind == MarkerKind::Signature).map_or(Tick::MAX, |m| m.tick);
    let (first, last) = (before.tick + before.len, before.floor(next.saturating_sub(1)));
    let to = before.floor((place.tick_of(pointer.x) as Tick).saturating_add(before.len / 2)).clamp(first, last.max(first));
    if to != marker.tick && to < next {
        let key = app.drag_key("signature");
        let moved = app.exec("marker.set", json!({"marker": i, "tick": to, "drag": key}));
        app.playlist.tempo.drag = moved.and_then(|out| out["marker"].as_u64()).map(|at| at as usize);
    }
}

#[cfg(test)]
mod tests {
    use loopcraft_engine::Session;
    use loopcraft_project::MarkerKind;
    use serde_json::json;

    use crate::rig::Rig;
    use crate::tests_journeys::listen;
    use crate::tests_journeys2::{click, position};

    #[test]
    fn the_lane_shows_adds_moves_and_changes_signatures_and_adds_tempo_changes() {
        crate::rig::scratch_data();
        let mut session = Session::default();
        session.view.browser = false;
        session.execute("playlist.addClip", &json!({"start": 0, "len": 3072})).unwrap();
        session.execute("transport.mode", &json!({"mode": "song"})).unwrap();
        let mut rig = Rig::with(session, 0.25);
        let signatures = |rig: &Rig| {
            let markers = &rig.app().session.project.markers;
            markers.iter().filter(|m| m.kind == MarkerKind::Signature).map(|m| (m.tick, m.name.clone())).collect::<Vec<_>>()
        };
        // The key in the tool strip switches the lane on: it lies between the ruler and the first track.
        assert!(!rig.has("playlist.tempo"));
        let grid_top = rig.rect("playlist.grid").top();
        rig.click("playlist.tempoLane");
        let (lane, ruler, ppt) = (rig.rect("playlist.tempo"), rig.rect("playlist.ruler"), rig.app().playlist.px_per_tick);
        assert!(rig.app().session.view.arrange.tempo_lane && lane.top() == ruler.bottom() && rig.rect("playlist.grid").top() == grid_top + super::HEIGHT);
        // A right-click in the fourth bar asks for a signature, which goes to the nearest bar line.
        let at = egui::pos2(lane.left() + 1200.0 * ppt, lane.center().y);
        rig.pick(at, "playlist.tempo.menu", "signature");
        assert_eq!(rig.app().prompt.as_ref().map(|prompt| (prompt.title.as_str(), prompt.text.as_str())), Some(("Time signature", "4/4")));
        rig.text("3/4");
        rig.key("Enter");
        assert_eq!(signatures(&rig), [(1152, "3/4".to_string())]);
        // Its flag is dragged by bars: two bars of 4/4 on. It is one step to undo.
        assert!(!rig.has("playlist.marker0"), "the lane shows it, not the ruler");
        let flag = rig.rect("playlist.tempo.signature0").center();
        rig.drag(flag, flag + egui::vec2(2.0 * 384.0 * ppt, 0.0));
        assert_eq!(signatures(&rig), [(1920, "3/4".to_string())]);
        rig.run("edit.undo", json!({}));
        assert_eq!(signatures(&rig), [(1152, "3/4".to_string())]);
        // A double-click types another signature; the flag at the start is the project's own.
        rig.double_click("playlist.tempo.signature0");
        rig.text("7/8");
        rig.key("Enter");
        rig.double_click("playlist.tempo.signature");
        rig.text("2/4");
        rig.key("Enter");
        let project = rig.app().session.project.clone();
        assert_eq!(((project.beats_per_bar, project.beat_unit), signatures(&rig)), ((2, 4), vec![(1152, "7/8".to_string())]));
        // A tempo change lands on the beat that was clicked, on a tempo clip made for it over the song's bars; the editor opens on that clip.
        let at = egui::pos2(lane.left() + 1400.0 * ppt, lane.center().y);
        rig.pick(at, "playlist.tempo.menu", "tempo");
        let project = rig.app().session.project.clone();
        assert_eq!((project.automation.len(), project.automation[0].points.iter().map(|p| p.tick).collect::<Vec<_>>()), (1, vec![0, 1392, 3168]));
        rig.pick(at, "playlist.tempo.menu", "edit");
        assert_eq!(rig.app().session.view.automation.clip, Some(0));
        rig.run("automation.edit", json!({"open": false}));
        // The flag's own menu deletes the change; switched off, the lane is gone and a change is a marker of the ruler.
        let flag = rig.rect("playlist.tempo.signature0").center();
        rig.pick(flag, "playlist.tempo.signature.menu", "delete");
        assert_eq!(signatures(&rig), []);
        rig.run("marker.signature", json!({"bar": 3, "name": "5/4"}));
        rig.click("playlist.tempoLane");
        assert!(!rig.has("playlist.tempo") && rig.has("playlist.marker0"));
    }

    #[test]
    fn the_lane_puts_the_time_selection_in_a_signature() {
        crate::rig::scratch_data();
        let mut session = Session::default();
        session.view.browser = false;
        session.view.arrange.tempo_lane = true;
        session.execute("playlist.addClip", &json!({"start": 0, "len": 3072})).unwrap();
        session.execute("marker.signature", &json!({"tick": 768, "numerator": 3})).unwrap();
        session.execute("transport.mode", &json!({"mode": "song"})).unwrap();
        let mut rig = Rig::with(session, 0.25);
        let at = rig.rect("playlist.tempo").center();
        rig.run("playlist.selectTime", json!({"start": 1056, "end": 2208}));
        rig.pick(at, "playlist.tempo.menu", "selection");
        assert_eq!(rig.app().prompt.as_ref().map(|prompt| prompt.text.as_str()), Some("3/4"));
        rig.text("4/4");
        rig.key("Enter");
        let markers = &rig.app().session.project.markers;
        let signatures: Vec<_> = markers.iter().map(|m| (m.tick, m.name.as_str())).collect();
        assert_eq!(signatures, [(768, "3/4"), (1056, "4/4"), (2208, "3/4")]);

        // The ruler counts three bars of 4/4 from 1056, then bars of 3/4 again from 2208.
        let (lane, ruler, ppt) = (rig.rect("playlist.tempo"), rig.rect("playlist.ruler").center().y, rig.app().playlist.px_per_tick);
        let on = |tick: u32| egui::pos2(lane.left() + tick as f32 * ppt + 1.0, ruler);
        assert!(on(2496).x < lane.right(), "the ruler shows tick 2496: {ppt} points a tick in {lane:?}");
        for (tick, reads) in [(1056, "4:01:00"), (1440, "5:01:00"), (1824, "6:01:00"), (2208, "7:01:00"), (2496, "8:01:00")] {
            rig.click_at(on(tick), json!({}));
            assert_eq!((rig.app().transport.tick, position(&rig).as_str()), (f64::from(tick), reads));
        }
        rig.click_at(on(2400), json!({}));
        assert!(position(&rig).starts_with("7:") && position(&rig) != "7:01:00", "2400 is a beat of bar 7: {}", position(&rig));

        // The metronome is high on those bar lines and low on the beat at 2400.
        rig.click_at(on(0), json!({}));
        rig.run("options.set", json!({"metronome": true}));
        rig.click("transport.play");
        let song = rig.app().session.project.clone();
        let secs = |tick: u32| loopcraft_audio::song_secs(&song, f64::from(tick));
        let heard = listen(&mut rig, secs(2600));
        rig.click("transport.stop");
        for bar in [768, 1056, 1440, 1824, 2208, 2496] {
            assert!(click(&heard, secs(bar)).is_some_and(|hz| hz > 1400.0), "a high click on the bar line at {bar}: {:?}", click(&heard, secs(bar)));
        }
        for beat in [1344, 2400] {
            assert!(click(&heard, secs(beat)).is_some_and(|hz| (600.0..1100.0).contains(&hz)), "a low click at {beat}: {:?}", click(&heard, secs(beat)));
        }
    }
}
