use crate::model::ProjectState;
use std::time::{Duration, Instant};

const MAX_HISTORY: usize = 50;
const COALESCE_WINDOW: Duration = Duration::from_millis(450);

/// Global Undo / Redo history for `ProjectState`.
/// Uses lightweight bounded snapshots with short-interval coalescing so rapid
/// slider drags fold into a single Undo step instead of flooding the stack.
pub struct HistoryStack {
    undo: Vec<ProjectState>,
    redo: Vec<ProjectState>,
    last_snapshot: Option<ProjectState>,
    last_json: String,
    last_change: Instant,
    dirty: bool,
}

impl HistoryStack {
    pub fn new(initial: &ProjectState) -> Self {
        let json = serde_json::to_string(initial).unwrap_or_default();
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            last_snapshot: Some(initial.clone()),
            last_json: json,
            last_change: Instant::now(),
            dirty: false,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Resets history (e.g., when loading a project or starting a demo).
    pub fn reset(&mut self, state: &ProjectState) {
        self.undo.clear();
        self.redo.clear();
        self.last_snapshot = Some(state.clone());
        self.last_json = serde_json::to_string(state).unwrap_or_default();
        self.last_change = Instant::now();
        self.dirty = false;
    }

    /// Polls `current` for edits; commits a snapshot once edits settle for `COALESCE_WINDOW`
    /// or immediately when `force` is true (e.g., right before undo/save).
    pub fn poll(&mut self, current: &ProjectState, pointer_down: bool, force: bool) {
        if pointer_down && !force {
            // Wait until drag/click completes so we don't snapshot mid-gesture.
            return;
        }
        let Ok(cur_json) = serde_json::to_string(current) else {
            return;
        };
        if cur_json != self.last_json {
            if !self.dirty {
                if let Some(prev) = self.last_snapshot.clone() {
                    self.undo.push(prev);
                    if self.undo.len() > MAX_HISTORY {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                }
                self.dirty = true;
            }
            self.last_snapshot = Some(current.clone());
            self.last_json = cur_json;
            self.last_change = Instant::now();
        } else if self.dirty && (force || self.last_change.elapsed() >= COALESCE_WINDOW) {
            self.dirty = false;
        }
    }

    pub fn undo(&mut self, current: &ProjectState) -> Option<ProjectState> {
        let prev = self.undo.pop()?;
        self.redo.push(current.clone());
        if self.redo.len() > MAX_HISTORY {
            self.redo.remove(0);
        }
        self.last_snapshot = Some(prev.clone());
        self.last_json = serde_json::to_string(&prev).unwrap_or_default();
        self.dirty = false;
        Some(prev)
    }

    pub fn redo(&mut self, current: &ProjectState) -> Option<ProjectState> {
        let next = self.redo.pop()?;
        self.undo.push(current.clone());
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.last_snapshot = Some(next.clone());
        self.last_json = serde_json::to_string(&next).unwrap_or_default();
        self.dirty = false;
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_restore_project_state_cleanly() {
        let mut proj = ProjectState::default_starter();
        let mut hist = HistoryStack::new(&proj);
        assert!(!hist.can_undo());

        proj.bpm = 145.0;
        hist.poll(&proj, false, true);
        assert!(hist.can_undo());

        let undone = hist.undo(&proj).expect("undo should succeed");
        assert!((undone.bpm - 128.0).abs() < 0.01);
        assert!(hist.can_redo());

        let redone = hist.redo(&undone).expect("redo should succeed");
        assert!((redone.bpm - 145.0).abs() < 0.01);
    }
}
