//! Mods whose group stopped while the game ran, for the game to tell the player.

use std::sync::Mutex;

static STOPPED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Records that `module`'s group stopped, and why.
pub(crate) fn record(module: &str, reason: &str) {
    STOPPED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((module.to_owned(), reason.to_owned()));
}

/// The mods stopped since the last call, each with its reason, oldest first.
pub fn take() -> Vec<(String, String)> {
    let mut stopped = STOPPED.lock().unwrap_or_else(|e| e.into_inner());
    if stopped.is_empty() {
        return Vec::new();
    }
    std::mem::take(&mut *stopped)
}
