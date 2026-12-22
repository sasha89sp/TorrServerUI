//! Cross-platform OS icon adapter (`taskbar` / `Dock` / `X11` / `Android Launcher`).
//! Consumes RGBA8 pixel buffers produced by `torrserver_core::asrx_icon_render` so every OS
//! uses the exact same monolithic X + Play micro-cube geometry.

#[cfg(target_os = "windows")]
use std::sync::Mutex;

#[cfg(target_os = "windows")]
struct WinIconHandles {
    hwnd: isize,
    h_big: isize,
    h_small: isize,
}

#[cfg(target_os = "windows")]
static WIN_ICON_STATE: Mutex<Option<WinIconHandles>> = Mutex::new(None);

/// Applies dynamic RGBA window/taskbar/Dock icons:
/// - Windows: builds `ICON_SMALL` (32x32) and `ICON_BIG` (256x256) HICONs via `WM_SETICON`
///   and `SetClassLongPtrW`, destroying previous HICONs to prevent GDI leaks.
/// - macOS: calls `NSApplication.sharedApplication.setApplicationIconImage:` via `libobjc`
///   using `NSBitmapImageRep` (zero extra crates).
/// - Linux: safely no-ops on Wayland / X11 when no window icon backend crate is linked.
/// - Android: launcher icon is switched via `apply_android_launcher_icon_alias`.
pub fn apply_os_window_icon_rgba(
    hwnd: isize,
    small_rgba: &[u8],
    small_size: u32,
    big_rgba: &[u8],
    big_size: u32,
) {
    #[cfg(target_os = "windows")]
    apply_windows_rgba(hwnd, small_rgba, small_size, big_rgba, big_size);

    #[cfg(target_os = "macos")]
    {
        let _ = (hwnd, small_rgba, small_size);
        apply_macos_dock_rgba(big_rgba, big_size);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (hwnd, small_rgba, small_size, big_rgba, big_size);
    }
}

/// Switches Android `<activity-alias>` launcher icon (`ClassicBlue` | `ArgusDark` | `NoBgWhite` | `NoBgBlue`).
/// Safely returns `false` on non-Android platforms.
pub fn apply_android_launcher_icon_alias(alias_name: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        crate::android_bridge::with_android_activity(|env, activity| {
            let j_alias = env.new_string(alias_name).ok()?;
            let res = env
                .call_method(
                    activity,
                    "setLauncherIconAlias",
                    "(Ljava/lang/String;)Z",
                    &[JValue::Object(&j_alias)],
                )
                .and_then(|v| v.z())
                .ok();
            res
        })
        .unwrap_or(false)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = alias_name;
        false
    }
}

#[cfg(target_os = "windows")]
fn apply_windows_rgba(
    hwnd: isize,
    small_rgba: &[u8],
    small_size: u32,
    big_rgba: &[u8],
    big_size: u32,
) {
    use windows_sys::Win32::Foundation::{HWND, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, DestroyIcon, SendMessageW, ICON_BIG, ICON_SMALL,
        LR_DEFAULTCOLOR, WM_SETICON,
    };
    #[cfg(target_pointer_width = "64")]
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetClassLongPtrW, GCLP_HICON, GCLP_HICONSM,
    };

    if hwnd == 0 {
        return;
    }
    let expected_small = (small_size as usize) * (small_size as usize) * 4;
    let expected_big = (big_size as usize) * (big_size as usize) * 4;
    if small_rgba.len() < expected_small || big_rgba.len() < expected_big {
        return;
    }

    let big_dib = crate::win_icon::build_app_icon_dib(big_size, big_rgba);
    let small_dib = crate::win_icon::build_app_icon_dib(small_size, small_rgba);

    unsafe {
        let h_big = CreateIconFromResourceEx(
            big_dib.as_ptr(),
            big_dib.len() as u32,
            TRUE,
            0x0003_0000,
            big_size as i32,
            big_size as i32,
            LR_DEFAULTCOLOR,
        );
        let h_small = CreateIconFromResourceEx(
            small_dib.as_ptr(),
            small_dib.len() as u32,
            TRUE,
            0x0003_0000,
            small_size as i32,
            small_size as i32,
            LR_DEFAULTCOLOR,
        );

        if !h_big.is_null() {
            SendMessageW(hwnd as HWND, WM_SETICON, ICON_BIG as usize, h_big as isize);
            #[cfg(target_pointer_width = "64")]
            {
                let _ = SetClassLongPtrW(hwnd as HWND, GCLP_HICON, h_big as isize);
            }
        }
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

        if let Ok(mut guard) = WIN_ICON_STATE.lock() {
            if let Some(prev) = guard.take() {
                if prev.hwnd == hwnd {
                    if prev.h_big != 0 && prev.h_big != h_big as isize {
                        let _ = DestroyIcon(prev.h_big as _);
                    }
                    if prev.h_small != 0 && prev.h_small != h_small as isize {
                        let _ = DestroyIcon(prev.h_small as _);
                    }
                }
            }
            *guard = Some(WinIconHandles {
                hwnd,
                h_big: h_big as isize,
                h_small: h_small as isize,
            });
        }
    }
}

#[cfg(target_os = "macos")]
fn apply_macos_dock_rgba(rgba: &[u8], size: u32) {
    use std::ffi::{c_void, CString};
    use std::ptr;

    let expected = (size as usize) * (size as usize) * 4;
    if size == 0 || rgba.len() < expected {
        return;
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const std::ffi::c_char) -> *mut c_void;
        fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe {
        let cls_app = objc_getClass(b"NSApplication\0".as_ptr() as *const _);
        let cls_rep = objc_getClass(b"NSBitmapImageRep\0".as_ptr() as *const _);
        let cls_img = objc_getClass(b"NSImage\0".as_ptr() as *const _);
        if cls_app.is_null() || cls_rep.is_null() || cls_img.is_null() {
            return;
        }
        let color_space = CString::new("NSDeviceRGBColorSpace").ok();
        let Some(cs_cstr) = color_space else {
            return;
        };
        let cls_str = objc_getClass(b"NSString\0".as_ptr() as *const _);
        if cls_str.is_null() {
            return;
        }

        let send0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send0_void: extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        let send1_ptr: extern "C" fn(*mut c_void, *mut c_void, *const c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send1_obj: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send1_void: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_u8_ptr: extern "C" fn(*mut c_void, *mut c_void) -> *mut u8 =
            std::mem::transmute(objc_msgSend as *const ());

        let sel_alloc = sel_registerName(b"alloc\0".as_ptr() as *const _);
        let sel_shared = sel_registerName(b"sharedApplication\0".as_ptr() as *const _);
        let sel_str = sel_registerName(b"stringWithUTF8String:\0".as_ptr() as *const _);
        let sel_init_rep = sel_registerName(
            b"initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:\0".as_ptr() as *const _,
        );
        let sel_bitmap_data = sel_registerName(b"bitmapData\0".as_ptr() as *const _);
        let sel_init_size = sel_registerName(b"initWithSize:\0".as_ptr() as *const _);
        let sel_add_rep = sel_registerName(b"addRepresentation:\0".as_ptr() as *const _);
        let sel_set_icon = sel_registerName(b"setApplicationIconImage:\0".as_ptr() as *const _);
        let sel_release = sel_registerName(b"release\0".as_ptr() as *const _);

        let ns_cs = send1_ptr(cls_str, sel_str, cs_cstr.as_ptr() as *const _);
        if ns_cs.is_null() {
            return;
        }
        // Pass NULL planes so AppKit allocates and owns the pixel buffer safely beyond this call.
        let init_rep: extern "C" fn(
            *mut c_void, *mut c_void, *mut *mut u8, isize, isize, isize, isize, i8, i8,
            *mut c_void, isize, isize,
        ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let rep = init_rep(
            send0(cls_rep, sel_alloc),
            sel_init_rep,
            ptr::null_mut(),
            size as isize,
            size as isize,
            8,
            4,
            1,
            0,
            ns_cs,
            (size * 4) as isize,
            32,
        );
        if rep.is_null() {
            return;
        }
        let dst = send_u8_ptr(rep, sel_bitmap_data);
        if dst.is_null() {
            send0_void(rep, sel_release);
            return;
        }
        ptr::copy_nonoverlapping(rgba.as_ptr(), dst, expected);

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct NSSize {
            width: f64,
            height: f64,
        }
        let init_img: extern "C" fn(*mut c_void, *mut c_void, NSSize) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let img = init_img(
            send0(cls_img, sel_alloc),
            sel_init_size,
            NSSize {
                width: size as f64,
                height: size as f64,
            },
        );
        if !img.is_null() {
            send1_obj(img, sel_add_rep, rep);
            let app = send0(cls_app, sel_shared);
            if !app.is_null() {
                send1_void(app, sel_set_icon, img);
            }
            send0_void(img, sel_release);
        }
        send0_void(rep, sel_release);
    }
}
