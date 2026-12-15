//! Tray process: icon, menu, scheduler tick and the frame timer for the hole.
//!
//! One thread, one hidden window. Idle cost is a 5 s timer. The 30 fps frame
//! timer runs only while the black hole is on screen.

use crate::{
    model::{self, Config, Phase, State, hhmm},
    overlay::Overlay,
    store::{self, CONFIG, STATE, Watch},
    win::{self, wide},
};
use std::{cell::RefCell, ptr::null_mut, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};

const TICK_ID: usize = 1;
const FRAME_ID: usize = 2;
const TICK_MS: u32 = 5_000;
/// Frame interval while the hole grows or collapses, and while it only drifts.
/// Screen capture is most of the frame cost, so a settled hole draws less often.
const FRAME_MS: u32 = 33;
const SETTLED_FRAME_MS: u32 = 66;
const WM_TRAY: u32 = WM_APP + 1;

const CMD_SETTINGS: usize = 1;
const CMD_OVERRIDE: usize = 2;
const CMD_QUIT: usize = 3;
const CMD_PREVIEW: usize = 4;
/// Preview: 5 growth steps of this many seconds, then a full-size break as long.
const PREVIEW_STEP: f32 = 2.0;

struct App {
    hwnd: HWND,
    cfg: Config,
    state: State,
    watch_cfg: Watch,
    watch_state: Watch,
    /// `state.json` was read at least once; see `store::may_write`.
    state_ok: bool,
    phase: Phase,
    overlay: Overlay,
    /// Current frame timer interval, 0 when stopped.
    frame_ms: u32,
    last_frame: Instant,
    tip: String,
    /// Set while the menu preview runs; replaces the schedule for 20 s.
    preview: Option<Instant>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
}

/// Run `f` on the app. Never call Win32 modal loops inside `f`.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

pub fn run() {
    if !win::single_instance("Local\\Pomogularity.Tray") {
        // Already running: a second launch (Start menu, double click) opens settings.
        return open_settings();
    }
    // SAFETY: Win32 setup and message loop on the main thread.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide(win::TRAY_CLASS);
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            inst,
            std::ptr::null(),
        );
        if store::modified(CONFIG).is_none() {
            let _ = store::save(CONFIG, &Config::default());
        }
        let app = App {
            hwnd,
            cfg: Config::default(),
            state: State::default(),
            watch_cfg: Watch::default(),
            watch_state: Watch::default(),
            state_ok: false,
            phase: Phase::Off,
            overlay: Overlay::new(),
            frame_ms: 0,
            last_frame: Instant::now(),
            tip: String::new(),
            preview: std::env::args()
                .any(|a| a == "--preview")
                .then(Instant::now),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        add_icon(hwnd);
        with_app(App::tick);
        SetTimer(hwnd, TICK_ID, TICK_MS, None);

        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

impl App {
    fn tick(&mut self) {
        let now = win::now();
        if store::refresh(CONFIG, &mut self.watch_cfg, &mut self.cfg) {
            self.cfg.sanitize();
        }
        self.state_ok |= store::refresh(STATE, &mut self.watch_state, &mut self.state);
        if store::may_write(self.state_ok, STATE)
            && model::roll_day(&mut self.state, &self.cfg, &now.date)
        {
            self.save_state();
        }
        self.phase = model::phase_at(&self.state, &self.cfg, now.weekday, now.minute);
        self.retarget();
        self.update_tip();
    }

    /// Size the hole for the current phase, or for the preview when one runs.
    fn retarget(&mut self) {
        let phase = match self
            .preview
            .map(|t| t.elapsed().as_secs_f32() / PREVIEW_STEP)
        {
            Some(s) if s < 5.0 => Phase::Warning {
                idx: usize::MAX,
                step: s as u32 + 1,
            },
            Some(s) if s < 10.0 => Phase::Break { idx: usize::MAX },
            Some(_) => {
                self.preview = None;
                self.phase
            }
            None => self.phase,
        };
        // SAFETY: plain metric query.
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f32;
        self.overlay
            .set_target(phase.size() * self.cfg.max_size.clamp(0.05, 0.5) * width);
        if self.overlay.busy() && self.frame_ms == 0 {
            self.last_frame = Instant::now();
            self.set_frame_timer(FRAME_MS);
        }
    }

    fn frame(&mut self) {
        if self.preview.is_some() {
            self.retarget();
        }
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.25);
        self.last_frame = Instant::now();
        let ms = match (self.overlay.step(dt), self.overlay.settled()) {
            (false, _) => 0,
            (true, true) => SETTLED_FRAME_MS,
            (true, false) => FRAME_MS,
        };
        self.set_frame_timer(ms);
    }

    fn set_frame_timer(&mut self, ms: u32) {
        if ms == self.frame_ms {
            return;
        }
        self.frame_ms = ms;
        // SAFETY: timer on our own window; SetTimer with the same id replaces it.
        unsafe {
            if ms == 0 {
                KillTimer(self.hwnd, FRAME_ID);
            } else {
                SetTimer(self.hwnd, FRAME_ID, ms, None);
            }
        }
    }

    fn save_state(&mut self) {
        let _ = store::save(STATE, &self.state);
        self.watch_state.mark(STATE);
        // What we wrote is now the truth; later day rolls may write again.
        self.state_ok = true;
    }

    fn override_now(&mut self) {
        if self.preview.take().is_some() {
            return self.retarget();
        }
        // Pick up settings edits from the last few seconds before writing.
        self.tick();
        if let Some(idx) = self.phase.active_idx() {
            let now = win::now().minute as u32;
            model::override_break(&mut self.state, &self.cfg, idx, now);
            self.save_state();
            self.tick();
        }
    }

    /// Earliest pending break today, or None on days and hours with no breaks.
    fn next_break(&self) -> Option<&model::Break> {
        let now = win::now();
        let min = now.minute as u32;
        if !self.cfg.is_work_day(now.weekday) || min >= self.cfg.office_end {
            return None;
        }
        self.state
            .breaks
            .iter()
            .filter(|b| !b.overridden && b.end() > min)
            .min_by_key(|b| b.start)
    }

    fn update_tip(&mut self) {
        let tip = match (self.phase, self.next_break()) {
            (Phase::Break { .. }, _) => "Pomogularity: break time".to_string(),
            (_, Some(b)) => format!("Pomogularity: next break {} ({} min)", hhmm(b.start), b.dur),
            _ => "Pomogularity: no more breaks today".to_string(),
        };
        if tip != self.tip {
            set_tip(self.hwnd, &tip);
            self.tip = tip;
        }
    }

    /// Menu lines: (text, enabled, command).
    fn menu_items(&self) -> Vec<(String, bool, usize)> {
        let now = win::now().minute as u32;
        let active = self.phase.active_idx();
        let mut items = vec![("Today's breaks".to_string(), false, 0)];
        let mut order: Vec<usize> = (0..self.state.breaks.len()).collect();
        order.sort_by_key(|&i| self.state.breaks[i].start);
        for i in order {
            let b = &self.state.breaks[i];
            let mark = if b.overridden {
                "✖ overridden"
            } else if Some(i) == active {
                "▶ now"
            } else if b.end() <= now {
                "✔ done"
            } else {
                ""
            };
            items.push((
                format!("   {} – {}   {}", hhmm(b.start), hhmm(b.end()), mark),
                false,
                0,
            ));
        }
        items.push((String::new(), false, 0));
        let can_override = active.is_some() || self.preview.is_some();
        items.push((
            "Override this break (snooze 1 h)".into(),
            can_override,
            CMD_OVERRIDE,
        ));
        items.push((
            "Preview black hole (20 s)".into(),
            self.preview.is_none(),
            CMD_PREVIEW,
        ));
        items.push(("Schedule && settings…".into(), true, CMD_SETTINGS));
        items.push(("Quit".into(), true, CMD_QUIT));
        items
    }
}

fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings").spawn();
    }
}

fn show_menu(hwnd: HWND) {
    let Some(items) = with_app(|a| a.menu_items()) else {
        return;
    };
    // SAFETY: menu is created, tracked and destroyed here; no app borrow is
    // held during TrackPopupMenu, whose modal loop still delivers timers.
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        for (text, enabled, id) in &items {
            if text.is_empty() {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            } else {
                let flags = if *enabled {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                };
                AppendMenuW(menu, flags, *id, wide(text).as_ptr());
            }
        }
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        // Lets the menu close normally on the next click away (KB135788).
        PostMessageW(hwnd, WM_NULL, 0, 0);
        cmd as usize
    };
    match cmd {
        CMD_SETTINGS => open_settings(),
        CMD_OVERRIDE => {
            with_app(App::override_now);
        }
        // SAFETY: closes our own window, which ends the message loop.
        CMD_PREVIEW => {
            with_app(|a| {
                a.preview = Some(Instant::now());
                a.retarget();
            });
        }
        CMD_QUIT => unsafe {
            DestroyWindow(hwnd);
        },
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TICK_ID => {
            with_app(App::tick);
        }
        WM_TIMER if wp == FRAME_ID => {
            with_app(App::frame);
        }
        WM_TRAY => match lp as u32 & 0xFFFF {
            WM_LBUTTONUP => open_settings(),
            WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
            _ => {}
        },
        WM_DESTROY => {
            remove_icon(hwnd);
            unsafe { PostQuitMessage(0) }
        }
        m if m == TASKBAR_CREATED.with(|t| *t) => {
            // Explorer restarted: the icon is gone, add it back.
            add_icon(hwnd);
            with_app(|a| a.tip.clear());
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    0
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY: zeroed is a valid NOTIFYICONDATAW.
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid
}

fn add_icon(hwnd: HWND) {
    let mut nid = icon_data(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = app_icon();
    copy_tip(&mut nid, "Pomogularity");
    // SAFETY: nid is fully initialised.
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
}

fn remove_icon(hwnd: HWND) {
    // SAFETY: nid identifies our icon.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd)) };
}

fn set_tip(hwnd: HWND, tip: &str) {
    let mut nid = icon_data(hwnd);
    nid.uFlags = NIF_TIP;
    copy_tip(&mut nid, tip);
    // SAFETY: nid is fully initialised.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
}

fn copy_tip(nid: &mut NOTIFYICONDATAW, tip: &str) {
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
        *dst = src;
    }
}

/// The tray icon, made once and kept for the life of the process.
fn app_icon() -> HICON {
    thread_local!(static ICON: std::cell::Cell<HICON> = const { std::cell::Cell::new(null_mut()) });
    ICON.with(|c| {
        if c.get().is_null() {
            c.set(make_icon());
        }
        c.get()
    })
}

fn make_icon() -> HICON {
    const S: i32 = win::ICON_SIZE as i32;
    // SAFETY: GDI bitmap creation; bitmaps are freed after the icon copies them.
    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = S;
        bi.bmiHeader.biHeight = -S;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let color = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if color.is_null() {
            return null_mut();
        }
        let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (S * S) as usize);
        px.copy_from_slice(&win::icon_argb(win::ICON_SIZE));
        let zeros = [0u8; (S * S / 8) as usize];
        let mask = CreateBitmap(S, S, 1, 1, zeros.as_ptr().cast());
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}
