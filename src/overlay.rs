//! The black hole: a click-through, topmost, layered window on the main screen.
//!
//! Each frame copies the screen under the window with GDI, bends it through the
//! lens table and pushes the result with `UpdateLayeredWindow`. The window is
//! excluded from screen capture, so the copy never contains the hole itself.
//! The window stays hidden and draws nothing between breaks.
//! ponytail: GDI BitBlt is ~6-9 ms of a frame at 860 px; move to DXGI Desktop
//! Duplication if break-time CPU ever matters.

use crate::{lens, win::wide};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SIZE},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

/// Lissajous speeds in rad/s: slow drift around the screen.
const DRIFT: (f32, f32) = (0.045, 0.063);
/// Fraction of the remaining size gap closed per second, growing and collapsing.
const GROW_RATE: f32 = 1.2;
const COLLAPSE_RATE: f32 = 5.0;
/// Below this diameter in px the hole is gone.
const MIN_D: f32 = 6.0;
/// Slowest size change in px/s, so easing never stalls.
const MIN_SPEED: f32 = 60.0;
/// Drawn diameters are multiples of this, so the lens table and bitmaps are
/// rebuilt only every 16 px of growth, not every frame.
const QUANT: usize = 16;

/// GDI memory DC with a top-down 32-bit DIB selected into it.
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}

impl Surface {
    fn new(screen: HDC, d: i32) -> Option<Self> {
        // SAFETY: standard DIB section setup; every handle is freed in Drop.
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = d;
            bi.bmiHeader.biHeight = -d;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            let bmp = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(screen);
            let old = SelectObject(dc, bmp);
            Some(Self {
                dc,
                bmp,
                old,
                bits: bits.cast(),
            })
        }
    }

    fn bytes(&self, d: usize) -> &[u8] {
        // SAFETY: the DIB holds exactly d*d*4 bytes and lives as long as self.
        unsafe { std::slice::from_raw_parts(self.bits, d * d * 4) }
    }

    fn bytes_mut(&mut self, d: usize) -> &mut [u8] {
        // SAFETY: as above, and &mut self makes the access exclusive.
        unsafe { std::slice::from_raw_parts_mut(self.bits, d * d * 4) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: handles were created in `new` and are not shared.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

struct Frame {
    d: usize,
    lut: Vec<lens::Texel>,
    capture: Surface,
    out: Surface,
}

pub struct Overlay {
    hwnd: HWND,
    size: f32,
    target: f32,
    time: f32,
    frame: Option<Frame>,
    shown: bool,
}

impl Overlay {
    pub fn new() -> Self {
        let hwnd = create_window();
        Self {
            hwnd,
            size: 0.0,
            target: 0.0,
            time: 0.0,
            frame: None,
            shown: false,
        }
    }

    /// Target diameter in px. 0 makes the hole collapse.
    pub fn set_target(&mut self, d: f32) {
        self.target = d;
    }

    /// True while the hole is on screen or about to appear.
    pub fn busy(&self) -> bool {
        self.shown || self.target >= MIN_D
    }

    /// True when the size has reached its target: drift only, fewer frames needed.
    pub fn settled(&self) -> bool {
        (self.target - self.size).abs() < 1.0
    }

    /// Advance by `dt` seconds and draw. Returns `busy()`.
    pub fn step(&mut self, dt: f32) -> bool {
        let gap = self.target - self.size;
        let rate = if gap > 0.0 { GROW_RATE } else { COLLAPSE_RATE };
        // Ease toward the target, but never slower than MIN_SPEED, so a small
        // target still grows from zero and the collapse finishes.
        let floor = MIN_SPEED * dt;
        let ease = gap * (rate * dt).min(1.0);
        self.size += if ease.abs() < floor {
            gap.clamp(-floor, floor)
        } else {
            ease
        };
        self.time += dt;
        if self.size < MIN_D && self.target < MIN_D {
            self.size = 0.0;
            self.hide();
            return self.busy();
        }
        self.draw();
        true
    }

    fn hide(&mut self) {
        if self.shown {
            // SAFETY: our own window handle.
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.shown = false;
        }
        self.frame = None;
    }

    fn draw(&mut self) {
        let d = ((self.size as usize + QUANT / 2) / QUANT * QUANT).max(QUANT);
        // SAFETY: screen DC is released below; all other handles are owned.
        unsafe {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let screen = GetDC(null_mut());
            if self.frame.as_ref().is_none_or(|f| f.d != d) {
                self.frame = make_frame(screen, d);
            }
            let Some(f) = &mut self.frame else {
                ReleaseDC(null_mut(), screen);
                return;
            };
            let (x, y) = drift(self.time, sw, sh, d as i32);
            let di = d as i32;
            BitBlt(f.capture.dc, 0, 0, di, di, screen, x, y, SRCCOPY);
            GdiFlush();
            lens::apply(&f.lut, f.capture.bytes(d), f.out.bytes_mut(d));
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let pos = POINT { x, y };
            let size = SIZE { cx: di, cy: di };
            let zero = POINT { x: 0, y: 0 };
            UpdateLayeredWindow(
                self.hwnd, screen, &pos, &size, f.out.dc, &zero, 0, &blend, ULW_ALPHA,
            );
            ReleaseDC(null_mut(), screen);
            if !self.shown {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.shown = true;
            }
        }
    }
}

fn make_frame(screen: HDC, d: usize) -> Option<Frame> {
    Some(Frame {
        d,
        lut: lens::build(d),
        capture: Surface::new(screen, d as i32)?,
        out: Surface::new(screen, d as i32)?,
    })
}

/// Top-left corner of the hole at time `t`. The centre wanders over the whole
/// screen while the hole stays fully visible.
fn drift(t: f32, sw: i32, sh: i32, d: i32) -> (i32, i32) {
    let (ax, ay) = (((sw - d) / 2).max(0) as f32, ((sh - d) / 2).max(0) as f32);
    let cx = sw as f32 / 2.0 + ax * (t * DRIFT.0).sin();
    let cy = sh as f32 / 2.0 + ay * (t * DRIFT.1 + 1.3).sin();
    (cx as i32 - d / 2, cy as i32 - d / 2)
}

fn create_window() -> HWND {
    let class = wide("PomogularityHole");
    // SAFETY: registers a plain class with the default window procedure.
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let ex =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            inst,
            std::ptr::null(),
        );
        // Keep the hole out of our own screen copy (Windows 10 2004 and later).
        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        hwnd
    }
}
