use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::sync::Arc;
use torrserver_core::WindowGeometry;

pub const MIN_WINDOW_WIDTH: u32 = 640;
pub const MIN_WINDOW_HEIGHT: u32 = 480;

pub fn clamp_geometry_dimensions(mut geom: WindowGeometry) -> WindowGeometry {
    if geom.width < MIN_WINDOW_WIDTH {
        geom.width = MIN_WINDOW_WIDTH;
    }
    if geom.height < MIN_WINDOW_HEIGHT {
        geom.height = MIN_WINDOW_HEIGHT;
    }
    geom
}

/// Applies Windows 10/11 dark/light titlebar attribute (`DWMWA_USE_IMMERSIVE_DARK_MODE`).
pub fn apply_window_dark_titlebar(hwnd: isize, is_dark: bool) {
    #[cfg(target_os = "windows")]
    unsafe {
        use std::ffi::c_void;
        use windows_sys::Win32::Foundation::{BOOL, FALSE, HWND, TRUE};
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE,
        };

        if hwnd == 0 {
            return;
        }
        let val: BOOL = if is_dark { TRUE } else { FALSE };
        let hr = DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &val as *const BOOL as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );
        // Fallback attribute 19 for older Windows 10 1903/1909 builds.
        if hr != 0 {
            let _ = DwmSetWindowAttribute(
                hwnd as HWND,
                19,
                &val as *const BOOL as *const c_void,
                std::mem::size_of::<BOOL>() as u32,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, is_dark);
    }
}

/// Applies the Fluent Blue TorrServerUI icon (`ICON_BIG` 32x32 + `ICON_SMALL` 16x16) to a Win32 HWND.
pub fn apply_window_icon(hwnd: isize) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::{HWND, TRUE};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateIconFromResourceEx, SendMessageW, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
            WM_SETICON,
        };

        if hwnd == 0 {
            return;
        }
        let big_dib = build_app_icon_dib(32);
        let h_big = CreateIconFromResourceEx(
            big_dib.as_ptr(),
            big_dib.len() as u32,
            TRUE,
            0x0003_0000,
            32,
            32,
            LR_DEFAULTCOLOR,
        );
        if !h_big.is_null() {
            SendMessageW(hwnd as HWND, WM_SETICON, ICON_BIG as usize, h_big as isize);
        }

        let small_dib = build_app_icon_dib(16);
        let h_small = CreateIconFromResourceEx(
            small_dib.as_ptr(),
            small_dib.len() as u32,
            TRUE,
            0x0003_0000,
            16,
            16,
            LR_DEFAULTCOLOR,
        );
        if !h_small.is_null() {
            SendMessageW(
                hwnd as HWND,
                WM_SETICON,
                ICON_SMALL as usize,
                h_small as isize,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

#[cfg(target_os = "windows")]
fn build_app_icon_dib(size: u32) -> Vec<u8> {
    let s = size as f32;
    let r = (s * 0.22).max(2.0);
    let xor_bytes = (size * size * 4) as usize;
    let and_row = ((size + 31) / 32) * 4;
    let and_bytes = (and_row * size) as usize;

    let mut buf = Vec::with_capacity(40 + xor_bytes + and_bytes);
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(size as i32).to_le_bytes());
    buf.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&((xor_bytes + and_bytes) as u32).to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    let mut and_mask = vec![0u8; and_bytes];
    for row in 0..size {
        let y = size - 1 - row;
        let fy = y as f32 + 0.5;
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let dx = (fx - s * 0.5).abs() - (s * 0.5 - r);
            let dy = (fy - s * 0.5).abs() - (s * 0.5 - r);
            let inside = if dx > 0.0 && dy > 0.0 {
                (dx * dx + dy * dy).sqrt() <= r
            } else {
                true
            };
            if !inside {
                buf.extend_from_slice(&[0, 0, 0, 0]);
                let bit_idx = (row * and_row * 8 + x) as usize;
                and_mask[bit_idx / 8] |= 1 << (7 - (bit_idx % 8));
                continue;
            }
            let in_play = fx >= s * 0.34
                && fx <= s * 0.74
                && (fy - s * 0.5).abs() <= (s * 0.74 - fx) * 0.65;
            if in_play {
                buf.extend_from_slice(&[255, 255, 255, 255]);
            } else {
                buf.extend_from_slice(&[0xEB, 0x63, 0x25, 0xFF]);
            }
        }
    }
    buf.extend_from_slice(&and_mask);
    buf
}

/// Restores saved window geometry, falling back to the primary monitor if disconnected.
pub fn apply_window_geometry(hwnd: isize, geom: &WindowGeometry) {
    let clamped = clamp_geometry_dimensions(geom.clone());

    #[cfg(target_os = "windows")]
    unsafe {
        use std::ffi::c_void;
        use windows_sys::Win32::Foundation::{HWND, RECT};
        use windows_sys::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, ShowWindow, SystemParametersInfoW, SPI_GETWORKAREA, SWP_NOACTIVATE,
            SWP_NOZORDER, SW_MAXIMIZE,
        };

        if hwnd == 0 {
            return;
        }

        let target_rect = RECT {
            left: clamped.x,
            top: clamped.y,
            right: clamped.x.saturating_add(clamped.width as i32),
            bottom: clamped.y.saturating_add(clamped.height as i32),
        };

        let monitor = MonitorFromRect(&target_rect, MONITOR_DEFAULTTONULL);
        let (x, y, w, h) = if !monitor.is_null() {
            (clamped.x, clamped.y, clamped.width as i32, clamped.height as i32)
        } else {
            let mut work: RECT = std::mem::zeroed();
            let ok = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                &mut work as *mut RECT as *mut c_void,
                0,
            );
            if ok != 0 {
                let avail_w = (work.right - work.left).max(MIN_WINDOW_WIDTH as i32);
                let avail_h = (work.bottom - work.top).max(MIN_WINDOW_HEIGHT as i32);
                let w = (clamped.width as i32).min(avail_w);
                let h = (clamped.height as i32).min(avail_h);
                let x = work.left + (avail_w - w) / 2;
                let y = work.top + (avail_h - h) / 2;
                (x, y, w, h)
            } else {
                (100, 80, clamped.width as i32, clamped.height as i32)
            }
        };

        let _ = SetWindowPos(
            hwnd as HWND,
            std::ptr::null_mut(),
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if clamped.maximized {
            let _ = ShowWindow(hwnd as HWND, SW_MAXIMIZE);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, clamped);
    }
}

/// Captures current Win32 window position, dimensions, and maximized state.
pub fn capture_window_geometry(hwnd: isize) -> Option<WindowGeometry> {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::{HWND, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};

        if hwnd == 0 || IsIconic(hwnd as HWND) != 0 {
            return None;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd as HWND, &mut rect) == 0 {
            return None;
        }
        let width = (rect.right - rect.left).max(MIN_WINDOW_WIDTH as i32) as u32;
        let height = (rect.bottom - rect.top).max(MIN_WINDOW_HEIGHT as i32) as u32;
        let maximized = IsZoomed(hwnd as HWND) != 0;
        Some(WindowGeometry {
            x: rect.left,
            y: rect.top,
            width,
            height,
            maximized,
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
        None
    }
}

/// Restores a minimized/hidden window and brings it to the foreground.
pub fn restore_and_focus_window(hwnd: isize) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
        };

        if hwnd == 0 {
            return;
        }
        if IsIconic(hwnd as HWND) != 0 {
            let _ = ShowWindow(hwnd as HWND, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd as HWND, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd as HWND);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

/// Opens an HTTP/HTTPS URL safely in the user's default browser.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("Only http:// and https:// URLs are allowed".to_string());
    }

    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

        let mut verb: Vec<u16> = "open".encode_utf16().collect();
        verb.push(0);
        let mut target: Vec<u16> = trimmed.encode_utf16().collect();
        target.push(0);

        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOW,
        );
        if (res as isize) <= 32 {
            return Err("ShellExecuteW failed to launch browser".to_string());
        }
        Ok(())
    }

    #[cfg(target_os = "android")]
    {
        crate::android_bridge::open_browser_url(trimmed)
    }

    #[cfg(not(any(target_os = "windows", target_os = "android")))]
    {
        let _ = trimmed;
        Ok(())
    }
}

/// Enables Win32 `WM_DROPFILES` drag-and-drop on `hwnd` and invokes `on_drop` for `.torrent` files.
pub fn install_torrent_drop_handler<F>(hwnd: isize, on_drop: F)
where
    F: Fn(Vec<PathBuf>) + Send + Sync + 'static,
{
    #[cfg(target_os = "windows")]
    win_drop::install(hwnd, Arc::new(on_drop));

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, on_drop);
    }
}

#[cfg(target_os = "windows")]
mod win_drop {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, OnceLock};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, TRUE, WPARAM};
    use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, SetWindowLongPtrW, GWLP_WNDPROC, WM_DROPFILES, WNDPROC,
    };

    struct HookEntry {
        prev_proc: isize,
        callback: Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>,
    }

    static HOOKS: OnceLock<Mutex<HashMap<isize, HookEntry>>> = OnceLock::new();

    fn hooks() -> &'static Mutex<HashMap<isize, HookEntry>> {
        HOOKS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub fn install(hwnd: isize, callback: Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>) {
        if hwnd == 0 {
            return;
        }
        let Ok(mut map) = hooks().lock() else {
            return;
        };
        if map.contains_key(&hwnd) {
            return;
        }
        unsafe {
            DragAcceptFiles(hwnd as HWND, TRUE);
            let prev = SetWindowLongPtrW(
                hwnd as HWND,
                GWLP_WNDPROC,
                drop_wnd_proc as *const () as isize,
            );
            if prev != 0 {
                map.insert(
                    hwnd,
                    HookEntry {
                        prev_proc: prev,
                        callback,
                    },
                );
            }
        }
    }

    unsafe extern "system" fn drop_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let (prev_proc, callback) = {
            let key = hwnd as isize;
            match hooks().lock() {
                Ok(map) => match map.get(&key) {
                    Some(entry) => (entry.prev_proc, Some(Arc::clone(&entry.callback))),
                    None => (0, None),
                },
                Err(_) => (0, None),
            }
        };

        if msg == WM_DROPFILES {
            let hdrop = wparam as HDROP;
            let count = DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0);
            let mut torrents = Vec::new();
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                if copied > 0 {
                    let path = PathBuf::from(OsString::from_wide(&buf[..copied as usize]));
                    let is_torrent = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("torrent"))
                        .unwrap_or(false);
                    if is_torrent {
                        torrents.push(path);
                    }
                }
            }
            DragFinish(hdrop);

            if !torrents.is_empty() {
                if let Some(cb) = callback {
                    cb(torrents);
                }
            }
            return 0;
        }

        if prev_proc != 0 {
            let proc_fn: WNDPROC = std::mem::transmute(prev_proc);
            CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam)
        } else {
            0
        }
    }
}
