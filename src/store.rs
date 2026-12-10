//! JSON files in `%APPDATA%\Pomogularity`. The tray process and the settings
//! process share them: each reloads a file when its modified time changes.
//! ponytail: last writer wins; add a lock file if both start editing at once often.

use serde::{Serialize, de::DeserializeOwned};
use std::{fs, path::PathBuf, time::SystemTime};

pub const CONFIG: &str = "config.json";
pub const STATE: &str = "state.json";

pub fn path(name: &str) -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into());
    base.join("Pomogularity").join(name)
}

/// Load a file. `None` when it is missing, locked or broken: callers then keep
/// what they have in memory, so a failed read never resets the override counter.
/// A file that reads but does not parse is renamed to `*.bad` (kept for repair
/// by hand), so the app can start fresh instead of waiting forever.
pub fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
    let p = path(name);
    let bytes = fs::read(&p).ok()?;
    let parsed = serde_json::from_slice(&bytes).ok();
    if parsed.is_none() {
        let _ = fs::rename(&p, p.with_extension("json.bad"));
    }
    parsed
}

/// Write through a temp file and rename, so a reader never sees half a file.
pub fn save<T: Serialize>(name: &str, value: &T) -> std::io::Result<()> {
    let p = path(name);
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir)?;
    }
    // One temp file per process, so the tray and settings never share one.
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, p)
}

pub fn modified(name: &str) -> Option<SystemTime> {
    fs::metadata(path(name)).and_then(|m| m.modified()).ok()
}

/// Tracks one file's modified time to tell when another process wrote it.
#[derive(Default, PartialEq)]
pub struct Watch(Option<SystemTime>);

impl Watch {
    /// True when the file changed since the last call (or the last `mark`).
    pub fn changed(&mut self, name: &str) -> bool {
        let now = modified(name);
        let changed = now != self.0;
        self.0 = now;
        changed
    }

    /// Record our own write so it does not count as an outside change.
    pub fn mark(&mut self, name: &str) {
        self.0 = modified(name);
    }
}

/// Reload `value` from `name` when another process changed the file. A failed
/// read keeps `value` and resets the watch, so the next call tries again.
/// Returns true when `value` was replaced.
pub fn refresh<T: DeserializeOwned>(name: &str, watch: &mut Watch, value: &mut T) -> bool {
    if !watch.changed(name) {
        return false;
    }
    match load(name) {
        Some(v) => *value = v,
        None => *watch = Watch::default(),
    }
    *watch != Watch::default()
}

/// True when it is safe to write a fresh state: it was loaded once, or there
/// is no file. A file that exists but did not load yet must not be replaced,
/// or the all-time override counter would be lost.
pub fn may_write(loaded: bool, name: &str) -> bool {
    loaded || modified(name).is_none()
}
