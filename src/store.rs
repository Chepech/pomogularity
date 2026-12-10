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

/// Load a file, or the default when it is missing or broken.
pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    fs::read(path(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Write through a temp file and rename, so a reader never sees half a file.
pub fn save<T: Serialize>(name: &str, value: &T) -> std::io::Result<()> {
    let p = path(name);
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(tmp, p)
}

pub fn modified(name: &str) -> Option<SystemTime> {
    fs::metadata(path(name)).and_then(|m| m.modified()).ok()
}

/// Tracks one file's modified time to tell when another process wrote it.
#[derive(Default)]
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
