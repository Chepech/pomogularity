//! Pomogularity: research-based work breaks, enforced by a black hole.
//! `pomogularity.exe` runs the tray. `pomogularity.exe --settings` opens the settings window.
#![windows_subsystem = "windows"]
#![cfg_attr(not(windows), allow(dead_code))]

mod lens;
mod model;
mod store;

#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    if std::env::args().any(|a| a == "--settings") {
        settings::run();
    } else {
        tray::run();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Pomogularity runs on Windows. On other hosts only `cargo test` is useful.");
}
