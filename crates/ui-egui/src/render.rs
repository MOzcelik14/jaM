//! The pattern render dialog: what Patterns ▸ Render as audio clip and Render and replace open
//! instead of rendering at once. Its choice is `Session::view.composer.bypass_master` (so `inspect`
//! shows it, and Quick render keeps to it), and Render starts the command with it in the background.

use egui::{Rect, Sense, Ui, pos2, vec2};
use serde_json::json;

use crate::LoopcraftApp;
use crate::export::Rows;
use crate::theme as t;
use crate::widgets;

const SIZE: egui::Vec2 = vec2(360.0, 132.0);
const PAD: f32 = 12.0;

/// Opens the dialog for render command `id`. Returns whether `id` was such a command.
pub fn open(app: &mut LoopcraftApp, id: &str) -> bool {
    let replace = match id {
        "pattern.render" => false,
        "pattern.renderAndReplace" => true,
        _ => return false,
    };
    app.session.view.composer.render = loopcraft_engine::bounce::RenderDialog::selected(&mut app.session, replace);
    true
}

fn window_id() -> egui::Id {
    egui::Id::unique("patternRender")
}

pub fn show(app: &mut LoopcraftApp, ctx: &egui::Context, workspace: Rect, frame: egui::Frame) {
    let Some(dialog) = app.session.view.composer.render else { return };
    let Some(pattern) = dialog.pattern(&app.session) else {
        app.session.view.composer.render = None;
        return;
    };
    let replace = dialog.replace;
    let title = if replace { "Render and replace" } else { "Render as audio clip" };
    let title = format!("{title}: {}", app.session.project.patterns[pattern].name);
    let mut done = false;
    let at = workspace.center() - SIZE / 2.0;
    let open = widgets::window(app, ctx, window_id(), &title, at, workspace, frame, |app, ui| done = body(app, ui, pattern, replace));
    if !open || done {
        app.session.view.composer.render = None;
    }
}

/// Paints the dialog and applies what is clicked. Returns whether it is done with (rendering or
/// cancelled): a render that is refused (its reason is in the hint bar) keeps it open.
fn body(app: &mut LoopcraftApp, ui: &mut Ui, pattern: usize, replace: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(SIZE, Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, egui::CornerRadius { nw: 0, ne: 0, sw: 4, se: 4 }, t::RACK());
    let inner = rect.shrink(PAD);
    let panel = Rect::from_min_max(inner.min, inner.max - vec2(0.0, 36.0));
    widgets::sunken(&p, panel, 4.0, t::INSET());
    let mut rows = Rows { area: panel.shrink(10.0), y: panel.top() + 10.0, prefix: "patternRender" };
    let previous = !app.session.view.composer.bypass_master;
    let mut master_fx = previous;
    let hint = "Master effects: off renders without the effects on the master track, which the audio plays through again";
    rows.toggle(app, ui, "masterFx", "Master effects", &mut master_fx, hint);
    if master_fx != previous {
        app.exec("pattern.setRenderMasterFx", json!({"master_fx": master_fx}));
    }

    let foot = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 24.0), inner.max);
    let (cancel, go) = Rect::from_min_max(pos2(foot.right() - 196.0, foot.top()), foot.max).split_left_right_at_fraction(0.5);
    let cancelled = widgets::text_button(app, ui, "patternRender.cancel", cancel.shrink2(vec2(2.0, 0.0)), "Cancel", false, "Close without rendering");
    let clicked =
        widgets::text_button(app, ui, "patternRender.go", go.shrink2(vec2(2.0, 0.0)), "Render", true, "Render the selected pattern in the background");
    // Enter is the Render button.
    let go = clicked || app.entered(ui.ctx(), window_id());
    let id = if replace { "pattern.renderAndReplace" } else { "pattern.render" };
    cancelled || (go && app.exec(id, json!({"pattern": pattern, "background": true})).is_some())
}

#[cfg(test)]
mod tests {
    use loopcraft_engine::Session;

    use crate::rig::{Rig, sandbox};

    #[test]
    fn render_items_ask_about_the_master_effects_and_quick_render_keeps_the_choice() {
        let dir = sandbox("patternrender");
        let mut session = Session::default();
        session.path = Some(dir.join("song.loopproj").to_str().unwrap().to_string());
        session.execute("channel.step", &serde_json::json!({"channel": 0, "step": 0})).unwrap();
        session.jobs.sliced = true;
        let mut rig = Rig::with(session, 1.0 / 60.0);
        let finish = |rig: &mut Rig| {
            while rig.app().session.jobs.busy() {
                rig.h.state_mut().session.poll_jobs();
            }
            rig.app().session.jobs.finished.last().map(|job| job.result.clone().unwrap())
        };

        // The item opens the dialog; nothing renders until Render.
        rig.h.state_mut().invoke("pattern.render");
        rig.frames(2);
        let idle = |rig: &Rig| !rig.app().session.jobs.busy() && rig.app().session.jobs.finished.is_empty();
        assert!(rig.app().session.view.composer.render.is_some_and(|dialog| !dialog.replace) && idle(&rig));
        rig.click("patternRender.masterFx");
        assert!(rig.app().session.view.composer.bypass_master);
        rig.click("patternRender.go");
        assert!(rig.app().session.view.composer.render.is_none() && !idle(&rig), "it renders in the background");
        assert!(finish(&mut rig).is_some_and(|out| out["path"].is_string()));

        // Cancel renders nothing; the choice stays, and Quick render goes ahead with it.
        rig.h.state_mut().invoke("pattern.renderAndReplace");
        rig.frames(2);
        assert!(rig.app().session.view.composer.render.is_some_and(|dialog| dialog.replace));
        let ended = rig.app().session.jobs.ended;
        rig.click("patternRender.cancel");
        assert!(rig.app().session.view.composer.render.is_none() && !rig.app().session.jobs.busy() && rig.app().session.jobs.ended == ended);
        let clips = rig.app().session.project.clips.len();
        rig.h.state_mut().invoke("pattern.quickRender");
        assert!(rig.app().session.view.composer.render.is_none() && rig.app().session.view.composer.bypass_master);
        finish(&mut rig);
        assert_eq!(rig.app().session.project.clips.len(), clips + 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn replacement_follows_the_dialogs_pattern_and_opening_a_project_dismisses_it() {
        use loopcraft_project::ClipSource;
        use serde_json::json;

        let dir = sandbox("pattern-render-target");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.loopproj");
        let mut session = Session::default();
        session.execute("channel.step", &json!({"channel": 0, "step": 0})).unwrap();
        session.execute("playlist.addClip", &json!({"pattern": 0, "start": 0})).unwrap();
        session.execute("pattern.clone", &json!({})).unwrap();
        session.execute("playlist.addClip", &json!({"pattern": 1, "start": 768})).unwrap();
        session.execute("pattern.select", &json!({"pattern": 0})).unwrap();
        session.execute("file.saveAs", &json!({"path": path})).unwrap();
        session.jobs.sliced = true;
        let mut rig = Rig::with(session, 1.0 / 60.0);
        rig.h.state_mut().invoke("pattern.renderAndReplace");
        rig.run("pattern.moveDown", json!({"pattern": 0}));
        rig.run("pattern.select", json!({"pattern": 0}));
        rig.click("patternRender.go");
        while rig.app().session.jobs.busy() {
            rig.h.state_mut().session.poll_jobs();
        }
        let clips = &rig.app().session.project.clips;
        assert_eq!(clips.len(), 2);
        assert!(matches!(clips[0].source, ClipSource::Audio { .. }));
        assert_eq!(clips[1].source, ClipSource::Pattern { index: 0 });

        rig.h.state_mut().invoke("pattern.renderAndReplace");
        rig.frames(2);
        assert!(rig.has("patternRender.go"));
        rig.run("file.open", json!({"path": path}));
        assert!(rig.app().session.view.composer.render.is_none() && !rig.has("patternRender.go"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_screen_reader_finds_master_effects_by_its_label_and_hears_it_turn() {
        use egui::accesskit::{Role, Toggled};
        use egui_kittest::kittest::{NodeT, Queryable};

        let mut rig = Rig::with(Session::default(), 1.0 / 60.0);
        rig.h.state_mut().invoke("pattern.render");
        rig.frames(2);
        let told = |rig: &Rig| rig.h.get_by_role_and_label(Role::Switch, "Master effects").accesskit_node().toggled();
        assert_eq!(told(&rig), Some(Toggled::True), "on until it is turned off");
        rig.h.get_by_role_and_label(Role::Switch, "Master effects").click_accesskit();
        rig.frames(4);
        assert!(rig.app().session.view.composer.bypass_master);
        assert_eq!(told(&rig), Some(Toggled::False));
    }
}
