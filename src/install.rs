//! Per-user install with no installer and no admin rights. The exe copies
//! itself to `%LOCALAPPDATA%\Programs\Pomogularity`, adds a Start menu shortcut
//! and an Installed apps entry, and can start with Windows. Everything lives in
//! the user's profile and `HKEY_CURRENT_USER`. Windows Settings runs
//! `pomogularity.exe --uninstall` to remove it.
//!
//! The `.lnk` and `.ico` builders are pure, so they are tested on any host.

/// A premultiplied `0xAARRGGBB` pixel as straight-alpha `[b, g, r, a]`.
pub fn straight(p: u32) -> [u8; 4] {
    let [b, g, r, a] = p.to_le_bytes();
    let un = |c: u8| {
        if a == 0 {
            0
        } else {
            (u32::from(c) * 255 / u32::from(a)) as u8
        }
    };
    [un(b), un(g), un(r), a]
}

fn le(out: &mut Vec<u8>, values: &[u32]) {
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
}

/// An `.ico` file with one 32-bit image per `(side, premultiplied pixels)`.
pub fn ico(images: &[(usize, Vec<u32>)]) -> Vec<u8> {
    let bodies: Vec<Vec<u8>> = images
        .iter()
        .map(|(side, px)| {
            let s = *side as u32;
            let mut b = Vec::new();
            // BITMAPINFOHEADER; the height counts the colour rows and the mask rows.
            le(&mut b, &[40, s, 2 * s, 1 | (32 << 16), 0, 0, 0, 0, 0, 0]);
            for row in px.chunks(*side).rev() {
                b.extend(row.iter().flat_map(|&p| straight(p)));
            }
            // AND mask: unused with an alpha channel, but required. Rows pad to 4 bytes.
            b.resize(b.len() + side.div_ceil(32) * 4 * side, 0);
            b
        })
        .collect();
    let mut out = vec![0, 0, 1, 0];
    out.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for ((side, _), body) in images.iter().zip(&bodies) {
        // 256 px is written as 0.
        let s = *side as u8;
        out.extend([s, s, 0, 0]);
        le(
            &mut out,
            &[1 | (32 << 16), body.len() as u32, offset as u32],
        );
        offset += body.len();
    }
    out.extend(bodies.concat());
    out
}

/// A shortcut (`.lnk`, MS-SHLLINK) to the item in `id_list`, started in `dir`,
/// with the icon in `icon`. `id_list` is the target's shell item ID list with
/// its 2-byte terminator, as `ILCreateFromPathW` gives it: the shell does not
/// resolve a shortcut that holds only a path.
pub fn lnk(id_list: &[u8], dir: &str, icon: &str) -> Vec<u8> {
    // HasLinkTargetIDList | HasWorkingDir | HasIconLocation | IsUnicode
    const FLAGS: u32 = 0x01 | 0x10 | 0x40 | 0x80;
    const CLSID: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let mut out = Vec::new();
    // ShellLinkHeader: size, CLSID, flags, attributes (archive), 3 file times,
    // file size, icon index, show normal, hotkey and reserved.
    le(&mut out, &[0x4C]);
    out.extend(CLSID);
    le(&mut out, &[FLAGS, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    out.extend((id_list.len() as u16).to_le_bytes());
    out.extend(id_list);
    // StringData in flag order: working dir, then icon location.
    for s in [dir, icon] {
        out.extend((s.encode_utf16().count() as u16).to_le_bytes());
        out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    }
    le(&mut out, &[0]);
    out
}

#[cfg(windows)]
pub use sys::*;

#[cfg(windows)]
mod sys {
    use super::{ico, lnk};
    use crate::win::{self, wide};
    use std::{
        fs, io,
        path::{Path, PathBuf},
        ptr::null_mut,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::{
            Registry::*,
            Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        },
        UI::{
            Shell::{ILCreateFromPathW, ILFree, ILGetSize},
            WindowsAndMessaging::*,
        },
    };

    const NAME: &str = "Pomogularity";
    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Pomogularity";
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Task Manager and Settings record a startup entry the user turned off.
    const APPROVED_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    fn env(var: &str) -> PathBuf {
        std::env::var_os(var)
            .map(PathBuf::from)
            .unwrap_or_else(|| ".".into())
    }

    pub fn dir() -> PathBuf {
        env("LOCALAPPDATA").join("Programs").join(NAME)
    }

    fn exe() -> PathBuf {
        dir().join("pomogularity.exe")
    }

    fn shortcut() -> PathBuf {
        env("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs\Pomogularity.lnk")
    }

    /// True when this process runs from the installed copy.
    pub fn is_installed_copy() -> bool {
        let here = std::env::current_exe().and_then(|p| p.canonicalize());
        matches!((here, exe().canonicalize()), (Ok(a), Ok(b)) if a == b)
    }

    /// Copy this exe into place, register it and start the installed copy.
    /// Also updates an older installed copy.
    pub fn install() -> io::Result<()> {
        let (src, dir, exe) = (std::env::current_exe()?, dir(), exe());
        // The running tray must let go of the file and of the single-instance mutex.
        close_tray();
        fs::create_dir_all(&dir)?;
        fs::copy(src, &exe)?;
        let icon = dir.join("pomogularity.ico");
        fs::write(&icon, ico(&[32, 48, 256].map(|s| (s, win::icon_argb(s)))))?;
        let (exe_s, dir_s, icon_s) = (
            exe.to_string_lossy(),
            dir.to_string_lossy(),
            icon.to_string_lossy(),
        );
        let start_menu = shortcut();
        if let Some(p) = start_menu.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(start_menu, lnk(&id_list(&exe)?, &dir_s, &icon_s))?;
        for (name, value) in [
            ("DisplayName", NAME),
            ("DisplayVersion", env!("CARGO_PKG_VERSION")),
            ("Publisher", "Chepech"),
            ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY")),
            ("DisplayIcon", &*icon_s),
            ("InstallLocation", &*dir_s),
            ("UninstallString", &format!("\"{exe_s}\" --uninstall")),
        ] {
            set_str(UNINSTALL_KEY, name, value)?;
        }
        let kb = (fs::metadata(&exe)?.len() / 1024) as u32;
        for (name, value) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", kb)] {
            set(UNINSTALL_KEY, name, REG_DWORD, &value.to_le_bytes())?;
        }
        set_autostart(true)?;
        std::process::Command::new(&exe).spawn()?;
        Ok(())
    }

    /// `--uninstall`, run by Settings → Apps. Asks first, then removes the
    /// shortcut, the registry entries and the program folder.
    pub fn uninstall() {
        let answer = message(
            "Remove Pomogularity from this PC?\n\n\
             Yes: remove it, with your settings and override counter.\n\
             No: remove it, keep your settings and counter.\n\
             Cancel: keep everything.",
            MB_YESNOCANCEL | MB_ICONQUESTION,
        );
        if answer == IDCANCEL {
            return;
        }
        close_tray();
        let _ = set_autostart(false);
        let _ = fs::remove_file(shortcut());
        // SAFETY: plain call with a live, nul-terminated key name.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(UNINSTALL_KEY).as_ptr()) };
        // This exe is running, so it cannot be deleted, but it can be moved. Park
        // it in %TEMP%, which Disk Cleanup empties, so the folder can go now.
        let parked =
            std::env::temp_dir().join(format!("pomogularity-removed-{}.exe", std::process::id()));
        let _ = fs::rename(exe(), parked);
        let _ = fs::remove_dir_all(dir());
        if answer == IDYES {
            let _ = fs::remove_dir_all(crate::store::path(""));
        }
    }

    /// The shell item ID list of an existing file, for `lnk`.
    fn id_list(path: &Path) -> io::Result<Vec<u8>> {
        // SAFETY: the shell allocates the list; it is copied out, then freed.
        unsafe {
            let pidl = ILCreateFromPathW(wide(&path.to_string_lossy()).as_ptr());
            if pidl.is_null() {
                return Err(io::Error::last_os_error());
            }
            let bytes =
                std::slice::from_raw_parts(pidl.cast::<u8>(), ILGetSize(pidl) as usize).to_vec();
            ILFree(pidl);
            Ok(bytes)
        }
    }

    /// The Run entry exists and was not turned off in Task Manager or Settings.
    pub fn autostart() -> bool {
        let mut approved = [0u8; 12];
        let mut len = approved.len() as u32;
        // SAFETY: the buffer and its length match; names are live and nul-terminated.
        let (run, flags) = unsafe {
            (
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    wide(RUN_KEY).as_ptr(),
                    wide(NAME).as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                ),
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    wide(APPROVED_KEY).as_ptr(),
                    wide(NAME).as_ptr(),
                    RRF_RT_REG_BINARY,
                    null_mut(),
                    approved.as_mut_ptr().cast(),
                    &mut len,
                ),
            )
        };
        // An odd first byte means turned off.
        run == ERROR_SUCCESS && (flags != ERROR_SUCCESS || approved[0] & 1 == 0)
    }

    pub fn set_autostart(on: bool) -> io::Result<()> {
        // Clear an earlier "turned off" mark, so the checkbox and Windows agree.
        delete(APPROVED_KEY, NAME)?;
        if on {
            set_str(RUN_KEY, NAME, &format!("\"{}\"", exe().display()))
        } else {
            delete(RUN_KEY, NAME)
        }
    }

    fn set(key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> io::Result<()> {
        // SAFETY: names are live and nul-terminated; data and its length match.
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                kind,
                data.as_ptr().cast(),
                data.len() as u32,
            )
        })
    }

    fn set_str(key: &str, name: &str, value: &str) -> io::Result<()> {
        let bytes: Vec<u8> = wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
        set(key, name, REG_SZ, &bytes)
    }

    /// Delete a value; one that is not there counts as deleted.
    fn delete(key: &str, name: &str) -> io::Result<()> {
        // SAFETY: names are live and nul-terminated.
        match unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr())
        } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            err => check(err),
        }
    }

    fn check(err: WIN32_ERROR) -> io::Result<()> {
        match err {
            ERROR_SUCCESS => Ok(()),
            err => Err(io::Error::from_raw_os_error(err as i32)),
        }
    }

    /// Ask a running tray to quit and wait up to 5 s for its process to end.
    fn close_tray() {
        // SAFETY: the window and process are only looked up; the handle is closed.
        unsafe {
            let hwnd = FindWindowW(wide(win::TRAY_CLASS).as_ptr(), std::ptr::null());
            if hwnd.is_null() {
                return;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            if !process.is_null() {
                WaitForSingleObject(process, 5_000);
                CloseHandle(process);
            }
        }
    }

    fn message(text: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        // SAFETY: plain call with live, nul-terminated strings.
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(NAME).as_ptr(), flags) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ico_layout() {
        let f = ico(&[
            (2, vec![0xFF00_0000, 0, 0x8040_2000, 0xFFFF_FFFF]),
            (256, vec![0; 256 * 256]),
        ]);
        assert_eq!(&f[..6], &[0, 0, 1, 0, 2, 0]);
        assert_eq!(f[22], 0, "256 px is written as 0");
        let off = u32::from_le_bytes(f[18..22].try_into().unwrap()) as usize;
        assert_eq!(off, 6 + 32);
        // Height counts the mask; first stored row is the bottom one, straight alpha.
        assert_eq!(
            u32::from_le_bytes(f[off + 8..off + 12].try_into().unwrap()),
            4
        );
        assert_eq!(
            &f[off + 40..off + 48],
            &[0, 0x3F, 0x7F, 0x80, 0xFF, 0xFF, 0xFF, 0xFF]
        );
        let size = u32::from_le_bytes(f[14..18].try_into().unwrap()) as usize;
        assert_eq!(size, 40 + 16 + 2 * 4);
        let off2 = u32::from_le_bytes(f[34..38].try_into().unwrap()) as usize;
        assert_eq!(f.len(), off2 + 40 + 256 * 256 * 4 + 256 * 32);
    }

    #[test]
    fn lnk_layout() {
        let f = lnk(&[4, 0, 0xAB, 0xCD, 0, 0], r"C:\dir", "é");
        assert_eq!(f.len(), 0x4C + 2 + 6 + 2 + 12 + 2 + 2 + 4);
        assert_eq!(&f[..4], &[0x4C, 0, 0, 0]);
        assert_eq!(f[0x14], 0xD1, "flags");
        // ID list size, then the list as given, then the working dir.
        assert_eq!(&f[0x4C..0x56], &[6, 0, 4, 0, 0xAB, 0xCD, 0, 0, 6, 0]);
        assert_eq!(&f[f.len() - 8..], &[1, 0, 0xE9, 0, 0, 0, 0, 0]);
    }
}
