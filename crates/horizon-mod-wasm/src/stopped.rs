//! Mods whose group stopped while the game ran, for the game to tell the player.

use std::sync::Mutex;

static STOPPED: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Records that `module`'s group stopped, and why. A member's file name (`libcreate.so`) is told
/// by its mod id (`create`).
pub(crate) fn record(module: &str, reason: &str) {
    let name = module.strip_suffix(".so").unwrap_or(module);
    let id = name.strip_prefix("lib").unwrap_or(name);
    STOPPED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((id.to_owned(), reason.to_owned()));
}

/// The mods stopped since the last call, each with its reason, oldest first.
pub fn take() -> Vec<(String, String)> {
    let mut stopped = STOPPED.lock().unwrap_or_else(|e| e.into_inner());
    if stopped.is_empty() {
        return Vec::new();
    }
    std::mem::take(&mut *stopped)
}
