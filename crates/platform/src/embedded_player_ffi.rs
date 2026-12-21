//! Zero-dependency dynamic FFI loader for `libmpv` client + software/GPU render API.
//!
//! Resolves bundled `libmpv` libraries first (next to executable / `.app/Contents/Frameworks` /
//! Android `nativeLibraryDir`) and falls back to system library paths when available.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
#[cfg(not(target_os = "android"))]
use std::path::PathBuf;
use std::ptr;

pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;

pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;
pub const MPV_RENDER_UPDATE_FRAME: u64 = 1;
pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;

#[repr(C)]
pub struct MpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvHandle {
    _private: [u8; 0],
}

#[repr(C)]
pub struct MpvRenderContext {
    _private: [u8; 0],
}

#[repr(C)]
pub struct MpvRenderParam {
    pub param_type: c_int,
    pub data: *mut c_void,
}

pub type MpvRenderUpdateFn = unsafe extern "C" fn(*mut c_void);

pub type FnMpvCreate = unsafe extern "C" fn() -> *mut MpvHandle;
pub type FnMpvInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
pub type FnMpvTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
pub type FnMpvSetOptionString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
pub type FnMpvCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
pub type FnMpvSetPropertyString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
pub type FnMpvGetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
pub type FnMpvGetPropertyString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> *mut c_char;
pub type FnMpvFree = unsafe extern "C" fn(*mut c_void);
pub type FnMpvErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
pub type FnMpvRenderContextCreate =
    unsafe extern "C" fn(*mut *mut MpvRenderContext, *mut MpvHandle, *mut MpvRenderParam) -> c_int;
pub type FnMpvRenderContextSetUpdateCallback =
    unsafe extern "C" fn(*mut MpvRenderContext, Option<MpvRenderUpdateFn>, *mut c_void);
pub type FnMpvRenderContextUpdate = unsafe extern "C" fn(*mut MpvRenderContext) -> u64;
pub type FnMpvRenderContextRender =
    unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int;
pub type FnMpvRenderContextFree = unsafe extern "C" fn(*mut MpvRenderContext);
pub type FnMpvWaitEvent = unsafe extern "C" fn(*mut MpvHandle, f64) -> *mut MpvEvent;

pub struct LibMpvApi {
    _lib: DynLib,
    pub loaded_from: String,
    pub mpv_create: FnMpvCreate,
    pub mpv_initialize: FnMpvInitialize,
    pub mpv_terminate_destroy: FnMpvTerminateDestroy,
    pub mpv_set_option_string: FnMpvSetOptionString,
    pub mpv_command: FnMpvCommand,
    pub mpv_set_property_string: FnMpvSetPropertyString,
    pub mpv_get_property: FnMpvGetProperty,
    pub mpv_get_property_string: FnMpvGetPropertyString,
    pub mpv_free: FnMpvFree,
    pub mpv_error_string: FnMpvErrorString,
    pub mpv_render_context_create: FnMpvRenderContextCreate,
    pub mpv_render_context_set_update_callback: Option<FnMpvRenderContextSetUpdateCallback>,
    pub mpv_render_context_update: Option<FnMpvRenderContextUpdate>,
    pub mpv_render_context_render: FnMpvRenderContextRender,
    pub mpv_render_context_free: FnMpvRenderContextFree,
    pub mpv_wait_event: Option<FnMpvWaitEvent>,
}

unsafe impl Send for LibMpvApi {}

impl LibMpvApi {
    /// Loads the first available bundled or system `libmpv` shared library.
    pub fn load() -> Result<Self, String> {
        let candidates = candidate_library_paths();
        let mut last_err = String::from("libmpv не найден в каталоге приложения или системе");
        for cand in candidates {
            match unsafe { DynLib::open(&cand) } {
                Ok(lib) => match unsafe { Self::resolve_symbols(lib, cand) } {
                    Ok(api) => return Ok(api),
                    Err(e) => last_err = e,
                },
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    pub fn error_text(&self, code: c_int) -> String {
        unsafe {
            let ptr = (self.mpv_error_string)(code);
            if ptr.is_null() {
                format!("mpv error {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    unsafe fn resolve_symbols(lib: DynLib, loaded_from: String) -> Result<Self, String> {
        macro_rules! load_sym {
            ($name:literal, $ty:ty) => {{
                let ptr = lib
                    .sym($name)
                    .ok_or_else(|| format!("В {loaded_from} отсутствует символ {}", $name))?;
                std::mem::transmute::<*mut c_void, $ty>(ptr)
            }};
        }
        macro_rules! load_opt_sym {
            ($name:literal, $ty:ty) => {{
                lib.sym($name).map(|ptr| std::mem::transmute::<*mut c_void, $ty>(ptr))
            }};
        }
        Ok(Self {
            loaded_from: loaded_from.clone(),
            mpv_create: load_sym!("mpv_create", FnMpvCreate),
            mpv_initialize: load_sym!("mpv_initialize", FnMpvInitialize),
            mpv_terminate_destroy: load_sym!("mpv_terminate_destroy", FnMpvTerminateDestroy),
            mpv_set_option_string: load_sym!("mpv_set_option_string", FnMpvSetOptionString),
            mpv_command: load_sym!("mpv_command", FnMpvCommand),
            mpv_set_property_string: load_sym!("mpv_set_property_string", FnMpvSetPropertyString),
            mpv_get_property: load_sym!("mpv_get_property", FnMpvGetProperty),
            mpv_get_property_string: load_sym!("mpv_get_property_string", FnMpvGetPropertyString),
            mpv_free: load_sym!("mpv_free", FnMpvFree),
            mpv_error_string: load_sym!("mpv_error_string", FnMpvErrorString),
            mpv_render_context_create: load_sym!(
                "mpv_render_context_create",
                FnMpvRenderContextCreate
            ),
            mpv_render_context_set_update_callback: load_opt_sym!(
                "mpv_render_context_set_update_callback",
                FnMpvRenderContextSetUpdateCallback
            ),
            mpv_render_context_update: load_opt_sym!(
                "mpv_render_context_update",
                FnMpvRenderContextUpdate
            ),
            mpv_render_context_render: load_sym!(
                "mpv_render_context_render",
                FnMpvRenderContextRender
            ),
            mpv_render_context_free: load_sym!("mpv_render_context_free", FnMpvRenderContextFree),
            mpv_wait_event: load_opt_sym!("mpv_wait_event", FnMpvWaitEvent),
            _lib: lib,
        })
    }
}

/// Checks whether a bundled or system `libmpv` binary is present and loadable.
pub fn probe_libmpv_library() -> Option<String> {
    LibMpvApi::load().ok().map(|api| api.loaded_from.clone())
}

fn candidate_library_paths() -> Vec<String> {
    let mut out = Vec::new();
    #[cfg(not(target_os = "android"))]
    let exe_dir: Option<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));

    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = exe_dir {
            for rel in [
                "libmpv-2.dll",
                "mpv-2.dll",
                "mpv-1.dll",
                "lib/libmpv-2.dll",
                "lib/mpv-2.dll",
            ] {
                out.push(dir.join(rel).display().to_string());
            }
        }
        for name in ["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"] {
            out.push(name.to_string());
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(dir) = exe_dir {
            for rel in [
                "../Frameworks/libmpv.2.dylib",
                "../Frameworks/libmpv.dylib",
                "../Frameworks/libmpv.1.dylib",
                "libmpv.2.dylib",
                "libmpv.dylib",
            ] {
                out.push(dir.join(rel).display().to_string());
            }
        }
        for sys in [
            "/opt/homebrew/lib/libmpv.2.dylib",
            "/usr/local/lib/libmpv.2.dylib",
            "libmpv.2.dylib",
            "libmpv.dylib",
        ] {
            out.push(sys.to_string());
        }
    }

    #[cfg(target_os = "android")]
    {
        if let Some(native_dir) = crate::android_native_library_dir() {
            out.push(native_dir.join("libmpv.so").display().to_string());
        }
        out.push("libmpv.so".to_string());
    }

    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        if let Some(dir) = exe_dir {
            for rel in ["lib/libmpv.so.2", "lib/libmpv.so", "libmpv.so.2", "libmpv.so"] {
                out.push(dir.join(rel).display().to_string());
            }
        }
        for sys in ["libmpv.so.2", "libmpv.so.1", "libmpv.so"] {
            out.push(sys.to_string());
        }
    }

    out
}

/// Creates a native child HWND on Windows for zero-copy hardware GPU `libmpv` (`vo=gpu`) rendering.
/// MUST be invoked on the UI thread that owns `parent_hwnd` to prevent cross-thread Win32 deadlocks.
#[cfg(target_os = "windows")]
pub fn create_video_child_hwnd(parent_hwnd: isize, x: i32, y: i32, w: i32, h: i32) -> isize {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
    };
    const SS_BLACKRECT: u32 = 0x0000_0004;
    if parent_hwnd == 0 {
        return 0;
    }
    let class: Vec<u16> = std::ffi::OsStr::new("STATIC")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let title: [u16; 1] = [0];
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | SS_BLACKRECT,
            x,
            y,
            w.max(16),
            h.max(16),
            parent_hwnd as *mut c_void,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        )
    };
    hwnd as isize
}

#[cfg(not(target_os = "windows"))]
pub fn create_video_child_hwnd(_parent_hwnd: isize, _x: i32, _y: i32, _w: i32, _h: i32) -> isize {
    0
}

/// Returns the physical client-area dimensions `(width, height)` of `parent_hwnd` on Windows.
#[cfg(target_os = "windows")]
pub fn get_parent_client_size(parent_hwnd: isize) -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    if parent_hwnd == 0 {
        return None;
    }
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let ok = unsafe { GetClientRect(parent_hwnd as *mut c_void, &mut rect) };
    if ok != 0 {
        let w = (rect.right - rect.left).max(0);
        let h = (rect.bottom - rect.top).max(0);
        (w > 0 && h > 0).then_some((w, h))
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_parent_client_size(_parent_hwnd: isize) -> Option<(i32, i32)> {
    None
}

#[cfg(target_os = "windows")]
pub fn position_video_child_hwnd(child_hwnd: isize, x: i32, y: i32, w: i32, h: i32, visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA,
    };
    if child_hwnd == 0 {
        return;
    }
    let hwnd = child_hwnd as *mut c_void;
    unsafe {
        if visible {
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                x,
                y,
                w.max(16),
                h.max(16),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            ShowWindow(hwnd, SW_SHOWNA);
        } else {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn position_video_child_hwnd(
    _child_hwnd: isize,
    _x: i32,
    _y: i32,
    _w: i32,
    _h: i32,
    _visible: bool,
) {
}

#[cfg(target_os = "windows")]
pub fn destroy_video_child_hwnd(child_hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
    if child_hwnd != 0 {
        unsafe {
            DestroyWindow(child_hwnd as *mut c_void);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn destroy_video_child_hwnd(_child_hwnd: isize) {}

#[cfg(target_os = "windows")]
struct DynLib {
    handle: *mut c_void,
}

#[cfg(target_os = "windows")]
unsafe impl Send for DynLib {}

#[cfg(target_os = "windows")]
impl DynLib {
    unsafe fn open(path: &str) -> Result<Self, String> {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
        }
        let wide: Vec<u16> = std::ffi::OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = LoadLibraryW(wide.as_ptr());
        if handle.is_null() {
            Err(format!("Не удалось загрузить {path}"))
        } else {
            Ok(Self { handle })
        }
    }

    unsafe fn sym(&self, name: &str) -> Option<*mut c_void> {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
        }
        let cname = CString::new(name).ok()?;
        let ptr = GetProcAddress(self.handle, cname.as_ptr());
        if ptr.is_null() { None } else { Some(ptr) }
    }
}

#[cfg(target_os = "windows")]
impl Drop for DynLib {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        extern "system" {
            fn FreeLibrary(h_lib_module: *mut c_void) -> c_int;
        }
        if !self.handle.is_null() {
            unsafe { FreeLibrary(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}

#[cfg(unix)]
struct DynLib {
    handle: *mut c_void,
}

#[cfg(unix)]
unsafe impl Send for DynLib {}

#[cfg(unix)]
impl DynLib {
    unsafe fn open(path: &str) -> Result<Self, String> {
        const RTLD_NOW: c_int = 2;
        extern "C" {
            fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
            fn dlerror() -> *const c_char;
        }
        let cpath = CString::new(path).map_err(|_| format!("Некорректный путь {path}"))?;
        let handle = dlopen(cpath.as_ptr(), RTLD_NOW);
        if handle.is_null() {
            let err_ptr = dlerror();
            let msg = if err_ptr.is_null() {
                format!("dlopen failed for {path}")
            } else {
                CStr::from_ptr(err_ptr).to_string_lossy().into_owned()
            };
            Err(msg)
        } else {
            Ok(Self { handle })
        }
    }

    unsafe fn sym(&self, name: &str) -> Option<*mut c_void> {
        extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        }
        let cname = CString::new(name).ok()?;
        let ptr = dlsym(self.handle, cname.as_ptr());
        if ptr.is_null() { None } else { Some(ptr) }
    }
}

#[cfg(unix)]
impl Drop for DynLib {
    fn drop(&mut self) {
        extern "C" {
            fn dlclose(handle: *mut c_void) -> c_int;
        }
        if !self.handle.is_null() {
            unsafe { dlclose(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}
