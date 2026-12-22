/// Windows AppUserModelID + Win32 window/class icon assignment (`WM_SETICON` + `GCLP_HICON`).

/// Sets a stable explicit Windows AppUserModelID (`AsrX.Portable.App`) before the first
/// window or tray icon is created so Taskbar and Task Manager never reuse stale cached icons.
pub fn init_windows_app_identity() {
    #[cfg(target_os = "windows")]
    unsafe {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

        let id: Vec<u16> = OsStr::new("AsrX.Portable.App")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let _ = SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
}

/// Applies the AsrX icon (`ICON_BIG` 32x32 + `ICON_SMALL` 16x16) to a Win32 HWND
/// and updates its window-class icons (`GCLP_HICON` / `GCLP_HICONSM`) for Task Manager.
pub fn apply_window_icon(hwnd: isize) {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::{HWND, TRUE};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateIconFromResourceEx, SendMessageW, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
            WM_SETICON,
        };
        #[cfg(target_pointer_width = "64")]
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetClassLongPtrW, GCLP_HICON, GCLP_HICONSM,
        };

        if hwnd == 0 {
            return;
        }
        let big_dib = build_app_icon_dib(32, include_bytes!("../../app/assets/icon_32.rgba"));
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
            #[cfg(target_pointer_width = "64")]
            {
                let _ = SetClassLongPtrW(hwnd as HWND, GCLP_HICON, h_big as isize);
            }
        }

        let small_dib = build_app_icon_dib(16, include_bytes!("../../app/assets/icon_16.rgba"));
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
            #[cfg(target_pointer_width = "64")]
            {
                let _ = SetClassLongPtrW(hwnd as HWND, GCLP_HICONSM, h_small as isize);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn build_app_icon_dib(size: u32, rgba: &[u8]) -> Vec<u8> {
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
        for x in 0..size {
            let p_idx = ((y * size + x) * 4) as usize;
            let [r, g, b, a] = if p_idx + 3 < rgba.len() {
                [rgba[p_idx], rgba[p_idx + 1], rgba[p_idx + 2], rgba[p_idx + 3]]
            } else {
                [0, 0, 0, 0]
            };
            buf.extend_from_slice(&[b, g, r, a]);
            if a < 16 {
                let bit_idx = (row * and_row * 8 + x) as usize;
                and_mask[bit_idx / 8] |= 1 << (7 - (bit_idx % 8));
            }
        }
    }
    buf.extend_from_slice(&and_mask);
    buf
}
