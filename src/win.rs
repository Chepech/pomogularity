//! Small Win32 helpers shared by the tray and the settings window.

use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::{SystemInformation::GetLocalTime, Threading::CreateMutexW},
};

/// UTF-16, nul-terminated, for W APIs.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct Now {
    pub date: String,
    /// 0 = Monday ... 6 = Sunday.
    pub weekday: u8,
    /// Minutes after midnight, with seconds as a fraction.
    pub minute: f64,
}

pub fn now() -> Now {
    // SAFETY: GetLocalTime only writes the struct we pass.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    Now {
        date: format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        // Windows counts from Sunday = 0.
        weekday: ((t.wDayOfWeek + 6) % 7) as u8,
        minute: t.wHour as f64 * 60.0 + t.wMinute as f64 + t.wSecond as f64 / 60.0,
    }
}

/// Hold a named mutex for the life of the process. False when another
/// process already holds it.
pub fn single_instance(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: plain call; the handle is left open on purpose until exit.
    // GetLastError is read straight after, before anything else can reset it.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// Window class of the tray process, found by `install` to close it.
pub const TRAY_CLASS: &str = "PomogularityTray";

pub const ICON_SIZE: usize = 32;

/// The app icon at `size` px: dark disc, warm ring, clear outside. Premultiplied
/// `0xAARRGGBB` per pixel, row by row, the layout of a 32-bit DIB.
pub fn icon_argb(size: usize) -> Vec<u32> {
    let c = size as f32 / 2.0 - 0.5;
    // Radii below are drawn for 32 px.
    let k = 32.0 / size as f32;
    (0..size * size)
        .map(|i| {
            let (x, y) = ((i % size) as f32 - c, (i / size) as f32 - c);
            match (x * x + y * y).sqrt() * k {
                r if r < 9.0 => 0xFF00_0000,
                r if r < 12.5 => 0xFFFF_9A2E,
                r if r < 15.0 => 0x6044_2000,
                _ => 0,
            }
        })
        .collect()
}
