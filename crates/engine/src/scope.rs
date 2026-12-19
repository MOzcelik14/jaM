//! Whose per-user state a thread works with: the data folder and what is read from it and kept
//! (the preferences, the browser's library, the list of presets). The app has one state, the
//! process's, whatever thread asks. A test takes one of its own, so tests running side by side
//! cannot see or disturb each other's settings, and none of them the real user's.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};

/// The state of the app.
const PROCESS: u64 = 0;

static NEXT: AtomicU64 = AtomicU64::new(PROCESS + 1);

fn fresh() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

thread_local! {
    /// This crate's unit tests run each on a thread of its own, and so each on a state of its own.
    static CURRENT: Cell<u64> = Cell::new(if cfg!(test) { fresh() } else { PROCESS });
}

/// The state the calling thread works with.
pub(crate) fn current() -> u64 {
    CURRENT.get()
}

/// A value there is one of per state.
pub(crate) struct Scoped<T>(Mutex<BTreeMap<u64, T>>);

impl<T: Default> Scoped<T> {
    pub(crate) const fn new() -> Self {
        Scoped(Mutex::new(BTreeMap::new()))
    }

    /// The calling thread's value, starting from the default.
    pub(crate) fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(self.0.lock().unwrap_or_else(PoisonError::into_inner).entry(current()).or_default())
    }
}

/// Gives the calling thread a state of its own from here on, starting from the defaults and kept
/// in a folder of its own under the system's temporary one. For tests; the app never asks.
pub fn isolate() {
    CURRENT.set(fresh());
}

/// Whether the calling thread has a state of its own.
pub fn isolated() -> bool {
    current() != PROCESS
}

/// The data folder of a thread with a state of its own, until it names another.
pub(crate) fn folder() -> Option<PathBuf> {
    /// Process ids come round again: whatever an earlier run left under this one goes first.
    static ROOT: LazyLock<PathBuf> = LazyLock::new(|| {
        let root = std::env::temp_dir().join(format!("jam-test-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    });
    isolated().then(|| ROOT.join(current().to_string()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Session, autosave, prefs};

    #[test]
    fn a_thread_on_its_own_sees_neither_the_folder_nor_the_settings_of_another() {
        let seen = || (autosave::data_dir().unwrap(), prefs::stored().default_tempo, prefs::revision());
        let before = seen();
        Session::default().execute("options.set", &json!({"default_tempo": 77.0})).unwrap();
        let (folder, tempo, revision) = std::thread::spawn(seen).join().unwrap();
        assert!(folder != before.0 && folder.starts_with(std::env::temp_dir()), "{folder:?}");
        assert_eq!((tempo, revision), (before.1, 0), "untouched defaults");
        assert_eq!((seen().0, seen().1, seen().2 > before.2), (before.0.clone(), 77.0, true), "and this one kept its own");

        // Asked for, a thread starts afresh.
        assert!(isolated());
        isolate();
        assert!(isolated() && seen().0 != before.0 && seen().1 == before.1);
        let _ = std::fs::remove_dir_all(before.0);
    }
}
