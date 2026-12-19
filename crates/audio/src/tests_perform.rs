//! Performance mode ([`crate::perform`]): a performance is held to the arrangement that plays the
//! same clips at the same lines, sample for sample, so that "in time" and "exactly at the bar
//! line" mean what they say.

use jam_project::perform::{LaunchMode, Quantize};
use jam_project::{Clip, Note, PPQ, STEP};

use super::perform::{MAX_PASSES, Pass};
use super::tests_realtime::busy;
use super::*;

const SR: f32 = 24000.0;
/// A block that does not divide a bar: the lines fall inside blocks.
const BLOCK: usize = 333;
const BAR: u32 = 4 * PPQ;
/// Frames a bar lasts at 120 BPM.
const BAR_FRAMES: usize = 48000;

fn clip(track: usize, start: u32, pattern: usize) -> Clip {
    Clip { track, start, len: BAR, offset: 0, source: ClipSource::Pattern { index: pattern }, muted: false, group: 0, audio: Default::default() }
}

/// Three one-bar patterns: the kick on each beat's first sixteenth and on the third beat, the
/// kick on the second beat, the hat on every beat. The playlist holds one clip of each: A and B
/// on track 0, C on track 1.
fn song() -> Project {
    let mut p = Project { tempo: 120.0, ..Project::default() };
    let (kick, hat) = (p.channels[0].id, p.channels[2].id);
    let notes = |at: &[u32]| at.iter().map(|&start| Note { start, len: STEP, ..Note::default() }).collect::<Vec<_>>();
    p.patterns = vec![Default::default(), Default::default(), Default::default()];
    p.patterns[0].notes.insert(kick, notes(&[0, 2 * PPQ]));
    p.patterns[1].notes.insert(kick, notes(&[PPQ]));
    p.patterns[2].notes.insert(hat, notes(&[0, PPQ, 2 * PPQ, 3 * PPQ]));
    p.clips = vec![clip(0, 0, 0), clip(0, BAR, 1), clip(1, 0, 2)];
    p
}

/// The next `frames` of `r`, in blocks of [`BLOCK`].
fn render(r: &mut Renderer, frames: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(frames * 2);
    let mut buf = vec![0.0f32; BLOCK * 2];
    for _ in 0..frames / BLOCK {
        r.render(&mut buf);
        out.extend_from_slice(&buf);
    }
    out
}

/// A renderer performing `project` from its start.
fn performing(project: Project) -> Renderer {
    let mut r = Renderer::new(Arc::new(project), Arc::new(SampleBank::new()), SR);
    r.mode = PlayMode::Song;
    r.perform(true, 0.0);
    r
}

/// The arrangement of `clips` (what `song` has) played as a song for `frames`.
fn arranged(clips: Vec<Clip>, frames: usize) -> Vec<f32> {
    let mut r = Renderer::new(Arc::new(Project { clips, ..song() }), Arc::new(SampleBank::new()), SR);
    (r.mode, r.looping) = (PlayMode::Song, false);
    r.play();
    render(&mut r, frames)
}

fn same(performed: &[f32], arranged: &[f32]) {
    let peak = arranged.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let off = performed.iter().zip(arranged).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(peak > 0.05 && performed.len() == arranged.len() && off <= 1e-6, "{off} off at a peak of {peak}");
}

/// Whole blocks short of `bars` bars: the arrangement never reaches its end and goes round.
fn frames(bars: usize) -> usize {
    (bars * BAR_FRAMES - 1) / BLOCK * BLOCK
}

#[test]
fn a_launched_clip_loops_in_time() {
    let mut r = performing(song());
    assert_eq!(r.launch(0, Some(0), LaunchMode::Loop, Quantize::Bar), Some(0.0));
    r.play();
    let played = render(&mut r, frames(3));
    same(&played, &arranged(vec![clip(0, 0, 0), clip(0, BAR, 0), clip(0, 2 * BAR, 0)], frames(3)));
    // It plays on past the song's end, where the song would have gone round.
    assert!(r.pos_ticks() > f64::from(r.project.song_len()) && r.lanes()[0].playing.is_some_and(|p| p.clip == 0 && p.origin == 0.0));
}

#[test]
fn a_queued_switch_happens_exactly_at_the_bar_line() {
    let mut r = performing(song());
    let _ = r.take(true, Vec::with_capacity(MAX_PASSES));
    r.launch(0, Some(0), LaunchMode::Loop, Quantize::Bar);
    r.play();
    // A bar and a third in, B is launched: it waits for the bar line after the next.
    let mut played = render(&mut r, BAR_FRAMES * 4 / 3 / BLOCK * BLOCK);
    assert_eq!(r.launch(0, Some(1), LaunchMode::Loop, Quantize::Bar), Some(f64::from(2 * BAR)));
    assert!(r.lanes()[0].queued.is_some_and(|q| q.clip == Some(1)) && r.lanes()[0].playing.is_some_and(|p| p.clip == 0));
    played.extend(render(&mut r, frames(4) - played.len() / 2));
    same(&played, &arranged(vec![clip(0, 0, 0), clip(0, BAR, 0), clip(0, 2 * BAR, 1), clip(0, 3 * BAR, 1)], frames(4)));
    assert_eq!(r.lanes()[0].playing.map(|p| (p.clip, p.origin)), Some((1, f64::from(2 * BAR))));
    // The take has the pass that ended.
    assert_eq!(r.take(false, Vec::new()), [Pass { track: 0, clip: 0, origin: 0.0, to: f64::from(2 * BAR) }]);
}

#[test]
fn a_scene_launches_together_and_a_stop_waits_for_its_line() {
    let mut r = performing(song());
    // A scene: the clips of one column, one per track, each from the same line.
    for (track, clip, mode) in [(0, 0, LaunchMode::Loop), (1, 2, LaunchMode::Loop)] {
        assert_eq!(r.launch(track, Some(clip), mode, Quantize::Bars2), Some(0.0));
    }
    r.play();
    let mut played = render(&mut r, BAR_FRAMES * 3 / 2 / BLOCK * BLOCK);
    // The kick's track stops at the next two-bar line; the hat's plays on.
    assert_eq!(r.launch(0, None, LaunchMode::Loop, Quantize::Bars2), Some(f64::from(2 * BAR)));
    played.extend(render(&mut r, frames(3) - played.len() / 2));
    same(&played, &arranged(vec![clip(0, 0, 0), clip(1, 0, 2), clip(0, BAR, 0), clip(1, BAR, 2), clip(1, 2 * BAR, 2)], frames(3)));
    assert!(r.lanes()[0] == perform::Lane::default() && r.lanes()[1].playing.is_some());
    // Stopping the transport stops every lane and goes back to where the performance began.
    r.stop();
    assert!(r.lanes().iter().all(|lane| *lane == perform::Lane::default()) && r.pos_ticks() == 0.0);
}

#[test]
fn a_clip_launched_to_play_once_plays_once() {
    let mut r = performing(song());
    r.launch(1, Some(2), LaunchMode::Trigger, Quantize::None);
    r.play();
    let played = render(&mut r, frames(2));
    same(&played, &arranged(vec![clip(1, 0, 2)], frames(2)));
    assert_eq!(r.lanes()[1], perform::Lane::default(), "it has played out");
    // What is not on the track it is launched on is not launched.
    assert_eq!(r.launch(1, Some(0), LaunchMode::Loop, Quantize::Bar), None);
}

#[test]
fn performance_mode_off_plays_the_song_as_it_did() {
    // Lanes launched while not performing play nothing: the render is the song's to the bit.
    let (project, bank) = busy();
    let plain = |launched: bool| {
        let mut r = Renderer::new(project.clone(), bank.clone(), SR);
        r.mode = PlayMode::Song;
        if launched {
            r.perform(true, 0.0);
            r.launch(0, Some(0), LaunchMode::Loop, Quantize::None);
            r.perform(false, 0.0);
            r.launch(1, Some(1), LaunchMode::Loop, Quantize::None);
        }
        r.play();
        let out = render(&mut r, 2 * SR as usize);
        fingerprint(&AudioBuffer { sample_rate: SR as u32, channels: vec![out] })
    };
    assert_eq!(plain(true), plain(false));
}

#[test]
fn a_warm_performance_allocates_nothing() {
    // The busy song's pattern and its stretched audio clip, launched, switched and stopped.
    let (project, bank) = busy();
    let mut r = Renderer::new(project, bank, SR);
    r.mode = PlayMode::Song;
    r.perform(true, f64::from(2 * BAR));
    r.seek(f64::from(2 * BAR));
    let _ = r.take(true, Vec::with_capacity(MAX_PASSES));
    r.launch(0, Some(0), LaunchMode::Loop, Quantize::Bar);
    r.launch(1, Some(1), LaunchMode::Retrigger, Quantize::Bar);
    r.play();
    let mut buf = vec![0.0f32; 256 * 2];
    let mut blocks = |r: &mut Renderer, n: usize| (0..n).for_each(|_| r.render(&mut buf));
    blocks(&mut r, 600);
    let warm = r.load.allocations;
    for (track, clip) in [(1, Some(1)), (0, None), (0, Some(0)), (1, None)] {
        r.launch(track, clip, LaunchMode::Retrigger, Quantize::Beat);
        blocks(&mut r, 150);
    }
    assert_eq!(r.load.allocations, warm, "launches, switches and stops allocate nothing");
    assert!(r.lanes()[0].playing.is_some_and(|p| p.clip == 0) && r.voice_count() > 0);
}
