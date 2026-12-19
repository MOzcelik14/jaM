//! Arrangements: several versions of the song in one project, each with playlist tracks, clips and
//! markers of its own over the patterns, channels and mixer they share. The playlist shows the
//! current one, and song playback and export play it ([`jam_project::Arrangement`]).

use jam_project::{Arrangement, MAX_ARRANGEMENTS};
use serde_json::{Value, json};

use crate::commands::{Command, cmd, index, missing, text};
use crate::{Error, Result, Session};

pub const COMMANDS: &[Command] = &[
    cmd("arrangement.add", "Add arrangement", "", "", "name? (an empty one after the current one, which it becomes)", add),
    cmd("arrangement.clone", "Clone arrangement", "", "", "arrangement? (the current one when omitted; the copy follows it and becomes current)", clone),
    cmd("arrangement.select", "Switch arrangement", "", "", "arrangement (the one the playlist shows and the song plays)", select),
    cmd("arrangement.rename", "Rename arrangement", "", "", "arrangement? (the current one when omitted), name", rename),
    cmd("arrangement.remove", "Delete arrangement", "", "", "arrangement? (the current one when omitted; the last one stays)", remove),
    cmd("arrangement.move", "Move arrangement", "", "", "arrangement? (the current one when omitted), to (its new place in the list)", move_to),
];

/// The arrangement `p` names, which must exist: the current one when it names none.
fn place(s: &Session, p: &Value) -> Result<usize> {
    let i = index(p, "arrangement", s.project.arrangement)?;
    if i < s.project.arrangements.len() { Ok(i) } else { Err(missing("arrangement", i)) }
}

fn name(p: &Value) -> Option<String> {
    text(p, "name").map(|n| n.chars().take(64).collect())
}

/// Puts `arrangement` after the current one and makes it current.
fn insert(s: &mut Session, arrangement: Arrangement) -> Result<Value> {
    if s.project.arrangements.len() >= MAX_ARRANGEMENTS {
        return Err(Error::BadParam(format!("a project holds {MAX_ARRANGEMENTS} arrangements at most")));
    }
    let project = s.edit();
    let at = project.arrangement + 1;
    project.arrangements.insert(at, arrangement);
    project.switch_arrangement(at);
    Ok(json!({"arrangement": at}))
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    let name = name(p).unwrap_or_else(|| format!("Arrangement {}", s.project.arrangements.len() + 1));
    insert(s, Arrangement::new(name))
}

fn clone(s: &mut Session, p: &Value) -> Result<Value> {
    let i = place(s, p)?;
    let mut copy = s.project.arrangement_at(i).ok_or_else(|| missing("arrangement", i))?;
    copy.name = name(p).unwrap_or_else(|| format!("{} (copy)", copy.name).chars().take(64).collect());
    insert(s, copy)
}

fn select(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("arrangement").is_none() {
        return Err(Error::BadParam("'arrangement' is required".into()));
    }
    let i = place(s, p)?;
    if i != s.project.arrangement {
        s.edit().switch_arrangement(i);
    }
    Ok(json!({"arrangement": i}))
}

fn rename(s: &mut Session, p: &Value) -> Result<Value> {
    let i = place(s, p)?;
    let name = name(p).ok_or_else(|| Error::BadParam("'name' is required".into()))?;
    if let Some(a) = s.edit().arrangements.get_mut(i) {
        a.name = name;
    }
    Ok(json!({"arrangement": i}))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    let i = place(s, p)?;
    let count = s.project.arrangements.len();
    if count < 2 {
        return Err(Error::BadParam("a project keeps one arrangement at least".into()));
    }
    let project = s.edit();
    // The current one goes after the playlist has moved on to its neighbour.
    if i == project.arrangement {
        project.switch_arrangement(if i + 1 < count { i + 1 } else { i - 1 });
    }
    project.arrangements.remove(i);
    if project.arrangement > i {
        project.arrangement -= 1;
    }
    Ok(json!({"arrangement": project.arrangement}))
}

fn move_to(s: &mut Session, p: &Value) -> Result<Value> {
    let from = place(s, p)?;
    let to = p.get("to").map(|_| index(p, "to", 0)).transpose()?.ok_or_else(|| Error::BadParam("'to' (a place in the list) is required".into()))?;
    let project = s.edit();
    let to = to.min(project.arrangements.len() - 1);
    let moved = project.arrangements.remove(from);
    project.arrangements.insert(to, moved);
    // The current one stays current, wherever the move leaves it.
    let current = project.arrangement;
    project.arrangement = match current {
        _ if current == from => to,
        _ if from < current && current <= to => current - 1,
        _ if to <= current && current < from => current + 1,
        _ => current,
    };
    Ok(json!({"arrangement": to}))
}

#[cfg(test)]
mod tests {
    use jam_audio::{PlayMode, render_offline};
    use jam_project::{ClipSource, MarkerKind};

    use super::*;

    fn run(s: &mut Session, id: &str, p: Value) -> Value {
        s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
    }

    fn names(s: &Session) -> Vec<&str> {
        s.project.arrangements.iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn arrangements_are_added_cloned_switched_and_each_plays_its_own() {
        let mut s = Session::default();
        run(&mut s, "file.openDemo", json!({}));
        let (clips, markers) = (s.project.clips.clone(), s.project.markers.clone());
        assert_eq!(run(&mut s, "arrangement.clone", json!({}))["arrangement"], 1);
        assert_eq!((names(&s), s.project.clips == clips), (vec!["Arrangement 1", "Arrangement 1 (copy)"], true));
        // The copy is edited apart from the original: the first clip goes, and a marker comes.
        run(&mut s, "playlist.removeClips", json!({"clips": [0]}));
        run(&mut s, "marker.add", json!({"tick": 384, "name": "Edit"}));
        assert_eq!(run(&mut s, "arrangement.select", json!({"arrangement": 0}))["arrangement"], 0);
        assert_eq!((s.project.clips == clips, s.project.markers == markers), (true, true), "the original is as it was");
        // A pattern deleted is gone from every arrangement's clips; the rest follow it to its place.
        let of = |s: &Session, index| s.project.all_clips().filter(|c| c.source == ClipSource::Pattern { index }).count();
        let (first, second, all) = (of(&s, 0), of(&s, 1), s.project.all_clips().count());
        assert!(first > s.project.clips.iter().filter(|c| c.source == ClipSource::Pattern { index: 0 }).count() && second > 0);
        run(&mut s, "pattern.remove", json!({"pattern": 0}));
        assert_eq!((s.project.all_clips().count(), of(&s, 0)), (all - first, second));
        assert!((*s.project).clone().sanitise().is_empty());
        // Song playback and export follow the current one: an empty arrangement plays nothing.
        let song = |s: &Session| render_offline(s.project.clone(), s.bank(), 8000, PlayMode::Song, 0.0).frames();
        let full = song(&s);
        run(&mut s, "arrangement.add", json!({"name": "Sketch"}));
        assert_eq!((names(&s)[1], s.project.arrangement, s.project.clips.len(), song(&s)), ("Sketch", 1, 0, 0));
        assert!(full > 0);
        // Each is one step to undo.
        run(&mut s, "edit.undo", json!({}));
        assert_eq!((s.project.arrangements.len(), s.project.arrangement), (2, 0));
        assert_eq!(s.inspect()["project"]["arrangements"][1]["name"], "Arrangement 1 (copy)");
    }

    #[test]
    fn a_jump_marker_follows_the_marker_it_goes_to_and_jumps_wait_for_their_line() {
        let mut s = Session::default();
        run(&mut s, "marker.add", json!({"tick": 384, "name": "Chorus"}));
        run(&mut s, "marker.add", json!({"tick": 1536, "name": "Again", "kind": "jump", "to": 384}));
        let jump = |s: &Session| s.project.markers.iter().find(|m| m.kind == MarkerKind::Jump).map(|m| (m.tick, m.to));
        assert_eq!(jump(&s), Some((1536, 384)));
        // Moved, the marker takes the jump to it along; space put in before both moves both.
        run(&mut s, "marker.set", json!({"marker": 0, "tick": 768}));
        assert_eq!(jump(&s), Some((1536, 768)));
        run(&mut s, "playlist.insertSpace", json!({"tick": 0, "len": 384}));
        assert_eq!(jump(&s), Some((1920, 1152)));
        // Another kind names no place.
        run(&mut s, "marker.set", json!({"marker": 1, "kind": "skip"}));
        assert_eq!((s.project.markers[1].kind, s.project.markers[1].to), (MarkerKind::Skip, 0));
        assert!(s.execute("marker.set", &json!({"marker": 1, "kind": "teleport"})).is_err());
        // The line a jump waits for is the project's, one step to undo.
        assert_eq!(run(&mut s, "playlist.quantizeJumps", json!({"value": "bar"}))["value"], "bar");
        assert!(s.execute("playlist.quantizeJumps", &json!({"value": "3bars"})).is_err());
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(s.project.jumps, jam_project::perform::Quantize::None);
        assert!((*s.project).clone().sanitise().is_empty());
    }

    #[test]
    fn arrangements_are_renamed_moved_and_deleted_and_one_always_stays() {
        let mut s = Session::default();
        run(&mut s, "arrangement.add", json!({"name": "B"}));
        run(&mut s, "arrangement.add", json!({"name": "C"}));
        run(&mut s, "marker.add", json!({"tick": 0, "name": "in C", "kind": "stop"}));
        run(&mut s, "arrangement.rename", json!({"arrangement": 0, "name": "A"}));
        // C, the current one, moves to the front and stays current.
        run(&mut s, "arrangement.move", json!({"to": 0}));
        assert_eq!((names(&s), s.project.arrangement), (vec!["C", "A", "B"], 0));
        run(&mut s, "arrangement.move", json!({"arrangement": 2, "to": 0}));
        assert_eq!((names(&s), s.project.arrangement), (vec!["B", "C", "A"], 1));
        assert_eq!(s.project.markers[0].kind, MarkerKind::Stop);
        // Deleting the current one shows its neighbour; the last one stays.
        run(&mut s, "arrangement.remove", json!({}));
        assert_eq!((names(&s), s.project.arrangement, s.project.markers.len()), (vec!["B", "A"], 1, 0));
        run(&mut s, "arrangement.remove", json!({"arrangement": 0}));
        assert_eq!((names(&s), s.project.arrangement), (vec!["A"], 0));
        assert!(s.execute("arrangement.remove", &json!({})).is_err() && s.execute("arrangement.select", &json!({"arrangement": 3})).is_err());
        assert!(s.execute("arrangement.rename", &json!({})).is_err() && s.execute("arrangement.move", &json!({})).is_err());
        assert!((*s.project).clone().sanitise().is_empty());
    }
}
