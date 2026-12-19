use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum WebViewEvent {
    MagnetClicked(String),
    TorrentDownloaded { path: PathBuf, url: String },
    CookiesHarvested(String),
    Closed,
    Error(String),
}

/// Opens an isolated optional built-in browser window dedicated to
/// manual RuTracker authorization and Cloudflare verification (Windows Edge WebView2 or macOS WKWebView).
pub fn open_rutracker_webview<F>(
    url: String,
    data_dir: PathBuf,
    proxy_url: Option<String>,
    is_dark: bool,
    on_event: F,
) -> Result<(), String>
where
    F: Fn(WebViewEvent) + Send + Sync + 'static,
{
    let trimmed = url.trim().to_string();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("RuTracker URL must start with http:// or https://".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        spawn_win32_webview(
            trimmed,
            "Встроенный браузер — AsrX".to_string(),
            data_dir,
            proxy_url,
            is_dark,
            true,
            Some(Box::new(on_event)),
        )
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (proxy_url, is_dark);
        crate::webview_macos::open_macos_rutracker_webview(trimmed, data_dir, on_event)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (data_dir, proxy_url, is_dark, on_event);
        Err("Встроенный браузер авторизации RuTracker поддерживается на Windows и macOS.".to_string())
    }
}

/// Opens any HTTP/HTTPS URL inside a standalone Windows Edge WebView2 window.
pub fn open_url_webview(
    url: String,
    title: String,
    data_dir: PathBuf,
    proxy_url: Option<String>,
    is_dark: bool,
) -> Result<(), String> {
    let trimmed = url.trim().to_string();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("URL must start with http:// or https://".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let win_title = if title.trim().is_empty() {
            "AsrX".to_string()
        } else {
            format!("{} — AsrX", title.trim())
        };
        spawn_win32_webview(trimmed, win_title, data_dir, proxy_url, is_dark, false, None)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, data_dir, proxy_url, is_dark);
        crate::window_win::open_url_in_browser(&trimmed)
    }
}

#[cfg(target_os = "windows")]
fn spawn_win32_webview(
    url: String,
    title: String,
    data_dir: PathBuf,
    proxy_url: Option<String>,
    is_dark: bool,
    harvest_cookies: bool,
    on_event: Option<Box<dyn Fn(WebViewEvent) + Send + Sync>>,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("asrx-webview2".to_string())
        .spawn(move || {
            run_win32_webview2_window(
                url,
                title,
                data_dir,
                proxy_url,
                is_dark,
                harvest_cookies,
                on_event,
            );
        })
        .map_err(|e| format!("Failed to spawn WebView2 thread: {e}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_win32_webview2_window(
    url: String,
    title: String,
    data_dir: PathBuf,
    proxy_url: Option<String>,
    is_dark: bool,
    harvest_cookies: bool,
    on_event: Option<Box<dyn Fn(WebViewEvent) + Send + Sync>>,
) {
    use raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };
    use std::ffi::OsStr;
    use std::num::NonZeroIsize;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::sync::Arc;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::UpdateWindow;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetMessageW, PostMessageW, PostQuitMessage, RegisterClassExW, ShowWindow, TranslateMessage,
        CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, MSG, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_SIZE,
        WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    use wry::{Rect, WebContext, WebViewBuilder, WebViewBuilderExtWindows};

    const WM_APP_RESIZE: u32 = 0x8001; // WM_APP + 1

    struct Win32HostHandle(NonZeroIsize);
    impl HasWindowHandle for Win32HostHandle {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let handle = Win32WindowHandle::new(self.0);
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_SIZE => {
                let _ = PostMessageW(hwnd, WM_APP_RESIZE, 0, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE | WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    let to_wide = |s: &str| -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    };

    let cb: Option<Arc<dyn Fn(WebViewEvent) + Send + Sync>> = on_event.map(Arc::from);
    let _ = std::fs::create_dir_all(&data_dir);

    unsafe {
        let _ = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let hinstance = GetModuleHandleW(ptr::null());
        let class_name = to_wide("AsrX_BuiltInBrowser");
        let title_wide = to_wide(&title);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: ptr::null_mut(),
            hCursor: ptr::null_mut(),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        let _ = RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title_wide.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1080,
            740,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        );
        if hwnd.is_null() {
            if let Some(ref f) = cb {
                f(WebViewEvent::Error(
                    "Win32 CreateWindowExW failed for WebView2 host".to_string(),
                ));
            }
            CoUninitialize();
            return;
        }

        crate::window_win::apply_window_dark_titlebar(hwnd as isize, is_dark);
        crate::window_win::apply_window_icon(hwnd as isize);
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let Some(nz_hwnd) = NonZeroIsize::new(hwnd as isize) else {
            DestroyWindow(hwnd);
            CoUninitialize();
            return;
        };
        let host = Win32HostHandle(nz_hwnd);
        let torrents_tmp_dir = data_dir
            .parent()
            .unwrap_or(&data_dir)
            .join("Downloads")
            .join("torrents_tmp");
        let _ = std::fs::create_dir_all(&torrents_tmp_dir);

        let effective_profile_dir = if let Some(ref p) = proxy_url {
            if !p.trim().is_empty() {
                let sub = if url.to_ascii_lowercase().contains(".onion") {
                    "tor_onion"
                } else {
                    "proxied"
                };
                let isolated = data_dir.join(sub);
                let _ = std::fs::create_dir_all(&isolated);
                isolated
            } else {
                data_dir
            }
        } else {
            data_dir
        };

        let mut web_context = WebContext::new(Some(effective_profile_dir));
        let cb_nav = cb.clone();
        let cb_dl = cb.clone();
        let dl_dir = torrents_tmp_dir.clone();
        let mut builder = WebViewBuilder::with_web_context(&mut web_context)
            .with_url(&url)
            .with_navigation_handler(move |target| {
                let lower = target.to_ascii_lowercase();
                if lower.starts_with("magnet:") {
                    if let Some(ref f) = cb_nav {
                        f(WebViewEvent::MagnetClicked(target));
                    }
                    return false;
                }
                lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower == "about:blank"
            })
            .with_download_started_handler(move |dl_uri, dest| {
                let lower_uri = dl_uri.to_ascii_lowercase();
                let is_torrent_ext = dest
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("torrent"))
                    .unwrap_or(false);
                let is_tracker_dl = lower_uri.contains(".torrent")
                    || lower_uri.contains("/dl.php")
                    || lower_uri.contains("/download.php");
                if is_torrent_ext || is_tracker_dl {
                    let _ = std::fs::create_dir_all(&dl_dir);
                    let raw_name = dest
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("download.torrent");
                    let mut clean: String = raw_name
                        .chars()
                        .map(|c| {
                            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                                c
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    if !clean.to_ascii_lowercase().ends_with(".torrent") {
                        clean.push_str(".torrent");
                    }
                    *dest = dl_dir.join(clean);
                }
                true
            })
            .with_download_completed_handler(move |dl_uri, path_opt, success| {
                if !success {
                    return;
                }
                if let Some(path) = path_opt {
                    let is_torrent = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("torrent"))
                        .unwrap_or(false);
                    if is_torrent {
                        if let Some(ref f) = cb_dl {
                            f(WebViewEvent::TorrentDownloaded {
                                path,
                                url: dl_uri,
                            });
                        }
                    }
                }
            });

        if let Some(proxy) = proxy_url.as_deref().and_then(sanitize_proxy_arg) {
            let is_onion = url.to_ascii_lowercase().contains(".onion");
            let args = if is_onion || proxy.starts_with("http://127.0.0.1:") {
                format!("--proxy-server={proxy} --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1\"")
            } else {
                format!("--proxy-server={proxy}")
            };
            builder = builder.with_additional_browser_args(&args);
        }

        match builder.build(&host) {
            Ok(webview) => {
                let sync_bounds = |wv: &wry::WebView| {
                    let mut rc: RECT = std::mem::zeroed();
                    if GetClientRect(hwnd, &mut rc) != 0 {
                        let w = (rc.right - rc.left).max(0) as u32;
                        let h = (rc.bottom - rc.top).max(0) as u32;
                        if w > 0 && h > 0 {
                            let _ = wv.set_bounds(Rect {
                                position: PhysicalPosition::new(0, 0).into(),
                                size: PhysicalSize::new(w, h).into(),
                            });
                        }
                    }
                };
                sync_bounds(&webview);

                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_APP_RESIZE {
                        sync_bounds(&webview);
                        continue;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if harvest_cookies {
                    if let Ok(cookies) = webview.cookies_for_url(&url) {
                        let header = cookies
                            .iter()
                            .map(|c| format!("{}={}", c.name(), c.value()))
                            .collect::<Vec<_>>()
                            .join("; ");
                        if !header.is_empty() {
                            if let Some(ref f) = cb {
                                f(WebViewEvent::CookiesHarvested(header));
                            }
                        }
                    }
                }
                drop(webview);
            }
            Err(err) => {
                if let Some(ref f) = cb {
                    f(WebViewEvent::Error(format!(
                        "Edge WebView2 Runtime init failed: {err}"
                    )));
                }
            }
        }

        DestroyWindow(hwnd);
        if let Some(ref f) = cb {
            f(WebViewEvent::Closed);
        }
        CoUninitialize();
    }
}

#[cfg(target_os = "windows")]
fn sanitize_proxy_arg(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let valid_scheme = trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("socks5://")
        || trimmed.starts_with("socks5h://");
    if !valid_scheme || trimmed.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("socks5h://") {
        return Some(format!("socks5://{rest}"));
    }
    Some(trimmed.to_string())
}
