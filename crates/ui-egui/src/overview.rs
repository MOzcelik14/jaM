//! The playlist's overview, over its ruler: the whole song in miniature (each clip a short row
//! block in its colour, on its track's row) with the stretch the grid shows as a lighter window.
//! Drag the window to scroll, either of its edges to zoom, click elsewhere to centre the grid
//! there. It is the playlist's scroll bar across (`playlist.scroll.x`), and the arrows move it
//! from the keyboard as they move any scroll bar.

use egui::{Rect, Sense, Ui, pos2};
use jam_project::Project;

use crate::theme::{self as t, line};
use crate::{JamApp, playlist, widgets};

pub(crate) const HEIGHT: f32 = 18.0;
/// How far above and below the strip the blocks keep, how tall a track's row is at most and at
/// least, and how near an edge of the window takes hold of the edge.
const INSET: f32 = 3.0;
const ROW: (f32, f32) = (1.0, 3.0);
const EDGE: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
enum Grab {
    /// The window, held this many ticks after its start.
    Move(f32),
    Left,
    Right,
}

/// What the overview keeps between frames: what a drag holds, and the length of song the strip
/// stood for when it began (the strip stays put under the pointer while a zoom changes it).
#[derive(Default)]
pub(crate) struct State {
    grab: Option<(Grab, f32)>,
}

/// The strip in `bar`, for a grid `wide` points across showing `total` ticks of song in all.
pub(crate) fn show(app: &mut JamApp, ui: &Ui, project: &Project, bar: Rect, wide: f32, total: f32) {
    let view = &app.playlist;
    let (scroll, page) = (view.scroll, wide / view.px_per_tick);
    let total = view.overview.grab.map_or(total, |(_, then)| then).max(page).max(1.0);
    let x_of = |tick: f32| bar.left() + tick / total * bar.width();
    let tick_of = |x: f32| ((x - bar.left()) / bar.width().max(1.0) * total).max(0.0);
    let p = ui.painter().with_clip_rect(bar);
    p.rect_filled(bar, 0.0, t::INSET_DARK());

    // Each clip a block on its track's row, the rows as tall as the tracks in use leave them.
    let shown = || project.clips.iter().filter(|clip| !clip.frozen_original());
    let rows = shown().map(|clip| clip.track + 1).max().unwrap_or(1);
    let tall = ((bar.height() - 2.0 * INSET) / rows as f32).clamp(ROW.0, ROW.1);
    for clip in shown() {
        let top = bar.top() + INSET + clip.track as f32 * tall;
        if top + tall > bar.bottom() - INSET + 0.01 {
            continue;
        }
        let (x0, x1) = (x_of(clip.start as f32), x_of(clip.end() as f32));
        let color = t::rgb_of(playlist::clip_name(project, &clip.source).1);
        let color = if clip.muted { widgets::mix(color, t::INSET_DARK(), 0.65) } else { color };
        p.rect_filled(Rect::from_min_max(pos2(x0, top), pos2(x1.max(x0 + 1.0), top + tall)), 0.0, color);
    }
    if app.session.song_mode {
        let x = x_of(app.transport.tick as f32);
        p.line_segment([pos2(x, bar.top()), pos2(x, bar.bottom())], line(t::PLAYHEAD()));
    }

    let hint = "Song overview: drag the window to scroll, drag its edges to zoom, click elsewhere to centre there";
    let resp = widgets::hit(app, ui, "playlist.scroll.x", bar, Sense::click_and_drag(), hint);
    let travel = (total - page).max(1.0);
    widgets::access(app, ui, resp.id, |node| {
        crate::focus::slider(node, scroll / travel, None);
        node.set_role(egui::accesskit::Role::ScrollBar);
    });
    let window = Rect::from_min_max(pos2(x_of(scroll), bar.top() + 1.0), pos2(x_of(scroll + page), bar.bottom() - 1.0));
    let near = widgets::hover(&p, &resp);
    p.rect_filled(window, 2.0, t::TEXT().gamma_multiply(0.08 + 0.06 * near));
    p.rect_stroke(window, 2.0, line(t::TEXT().gamma_multiply(0.35 + 0.3 * near)), egui::StrokeKind::Inside);

    // Where a press takes hold: an edge of the window, the window, or the strip elsewhere.
    let grab_at = |x: f32| {
        if (x - window.left()).abs() <= EDGE {
            Some(Grab::Left)
        } else if (x - window.right()).abs() <= EDGE {
            Some(Grab::Right)
        } else if window.x_range().contains(x) {
            Some(Grab::Move(tick_of(x) - scroll))
        } else {
            None
        }
    };
    if let Some(pos) = resp.hover_pos() {
        let cursor = match grab_at(pos.x) {
            Some(Grab::Left | Grab::Right) => egui::CursorIcon::ResizeHorizontal,
            Some(Grab::Move(_)) => egui::CursorIcon::Grab,
            None => egui::CursorIcon::Default,
        };
        ui.ctx().set_cursor_icon(cursor);
    }
    let view = &mut app.playlist;
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
    {
        // Elsewhere, the window comes to be centred there and is held by its middle.
        let grab = grab_at(origin.x).unwrap_or_else(|| {
            view.scroll = (tick_of(origin.x) - page / 2.0).max(0.0);
            Grab::Move(page / 2.0)
        });
        view.overview.grab = Some((grab, total));
    }
    let (least, most) = (wide / playlist::ZOOM.1, wide / playlist::ZOOM.0);
    if let (Some((grab, _)), Some(pos)) = (view.overview.grab, resp.interact_pointer_pos().filter(|_| resp.dragged())) {
        let at = tick_of(pos.x);
        match grab {
            Grab::Move(held) => view.scroll = (at - held).max(0.0),
            Grab::Left => {
                let end = scroll + page;
                let from = at.clamp((end - most).max(0.0), (end - least).max(0.0));
                (view.scroll, view.px_per_tick) = (from, wide / (end - from).max(1.0));
            }
            Grab::Right => view.px_per_tick = wide / (at - scroll).clamp(least, most),
        }
    }
    if resp.drag_stopped() {
        view.overview.grab = None;
    }
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos().filter(|pos| !window.x_range().contains(pos.x))
    {
        view.scroll = (tick_of(pos.x) - page / 2.0).max(0.0);
    }
    // From the keyboard, as any scroll bar ([`widgets::scrollbar`]).
    if let Some(nudge) = app.focus.nudge(ui, &resp) {
        let to = nudge.pixels().map_or_else(|| nudge.of(scroll / travel, 0.0) * travel, |pixels| scroll + pixels / 20.0 * page);
        app.playlist.scroll = to.clamp(0.0, travel);
    }
}
