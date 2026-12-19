use std::path::PathBuf;

/// Opens a general URL in an isolated platform In-App WebView window
/// (Windows Edge WebView2, macOS WKWebView subprocess, Android WebViewActivity).
pub fn open_in_app_webview(
    url: String,
    title: String,
    data_dir: PathBuf,
    proxy_url: Option<String>,
    is_dark: bool,
) -> Result<(), String> {
    let trimmed = url.trim().to_string();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err("Only http:// and https:// URLs are allowed".to_string());
    }
    let clean_title = if title.trim().is_empty() {
        "AsrX".to_string()
    } else {
        title.trim().to_string()
    };

    #[cfg(target_os = "windows")]
    {
        crate::webview_win::open_url_webview(trimmed, clean_title, data_dir, proxy_url, is_dark)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (data_dir, is_dark);
        spawn_macos_webview_child(&trimmed, &clean_title, false, proxy_url.as_deref())?;
        Ok(())
    }

    #[cfg(target_os = "android")]
    {
        let _ = (data_dir, is_dark);
        let proxy_str = proxy_url.unwrap_or_default();
        let ok = crate::android_bridge::with_android_activity(|env, activity| {
            use jni::objects::JValue;
            let jurl = env.new_string(&trimmed).ok()?;
            let jtitle = env.new_string(&clean_title).ok()?;
            let jproxy = env.new_string(&proxy_str).ok()?;
            let res = env
                .call_method(
                    activity,
                    "openInAppUrlWithProxy",
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z",
                    &[
                        JValue::Object(&jurl),
                        JValue::Object(&jtitle),
                        JValue::Object(&jproxy),
                    ],
                )
                .and_then(|v| v.z())
                .ok()?;
            Some(res)
        })
        .unwrap_or(false);
        if ok {
            Ok(())
        } else {
            crate::android_bridge::open_in_app_url(&trimmed, &clean_title)
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        let _ = (clean_title, data_dir, proxy_url, is_dark);
        crate::window_win::open_url_in_browser(&trimmed)
    }
}

#[cfg(target_os = "macos")]
pub fn spawn_macos_webview_child(
    url: &str,
    title: &str,
    harvest_cookies: bool,
    proxy_url: Option<&str>,
) -> Result<std::process::Child, String> {
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe()
        .map_err(|e| format!("Cannot resolve current executable for WKWebView: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.arg("--internal-webview").arg(url).arg("--title").arg(title);
    if harvest_cookies {
        cmd.arg("--harvest-cookies");
    }
    if let Some(px) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.env("ASRX_WEBVIEW_PROXY", px);
    }
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::null());
    cmd.spawn()
        .map_err(|e| format!("Failed to spawn macOS WKWebView helper: {e}"))
}

#[cfg(target_os = "macos")]
fn parse_wry_proxy(raw: &str) -> Option<wry::ProxyConfig> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (is_socks, rest) = if let Some(r) = trimmed.strip_prefix("socks5h://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("socks5://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else if let Some(r) = trimmed.strip_prefix("https://") {
        (false, r)
    } else {
        (false, trimmed)
    };
    let host_port = rest.split('/').next().unwrap_or(rest);
    let (host, port) = host_port.rsplit_once(':')?;
    if host.is_empty() || port.is_empty() {
        return None;
    }
    let ep = wry::ProxyEndpoint {
        host: host.to_string(),
        port: port.to_string(),
    };
    Some(if is_socks {
        wry::ProxyConfig::Socks5(ep)
    } else {
        wry::ProxyConfig::Http(ep)
    })
}

#[cfg(target_os = "macos")]
pub fn open_macos_rutracker_webview<F>(
    url: String,
    data_dir: PathBuf,
    on_event: F,
) -> Result<(), String>
where
    F: Fn(crate::webview_win::WebViewEvent) + Send + Sync + 'static,
{
    use crate::webview_win::WebViewEvent;
    use std::io::{BufRead, BufReader};

    let _ = data_dir;
    let mut child = spawn_macos_webview_child(&url, "Встроенный браузер — AsrX", true, None)?;
    let stdout = child.stdout.take();

    std::thread::Builder::new()
        .name("asrx-macos-webview-ipc".to_string())
        .spawn(move || {
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(magnet) = line.strip_prefix("ASRX_WV_MAGNET:") {
                        on_event(WebViewEvent::MagnetClicked(magnet.to_string()));
                    } else if let Some(torrent_url) = line.strip_prefix("ASRX_WV_TORRENT:") {
                        on_event(WebViewEvent::MagnetClicked(torrent_url.to_string()));
                    } else if let Some(cookies) = line.strip_prefix("ASRX_WV_COOKIES:") {
                        on_event(WebViewEvent::CookiesHarvested(cookies.to_string()));
                    } else if let Some(err) = line.strip_prefix("ASRX_WV_ERR:") {
                        on_event(WebViewEvent::Error(err.to_string()));
                    }
                }
            }
            let _ = child.wait();
            on_event(WebViewEvent::Closed);
        })
        .map_err(|e| format!("Failed to spawn macOS WebView IPC thread: {e}"))?;

    Ok(())
}

/// Executes the isolated macOS WKWebView event loop in a dedicated child process.
/// Must be called early from `main`/`run_desktop_main` before Slint/winit initializes NSApplication.
pub fn run_macos_webview_subprocess(
    url: &str,
    title: &str,
    harvest_cookies: bool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::io::{self, Write};
        use tao::{
            dpi::LogicalSize,
            event::{Event, WindowEvent},
            event_loop::{ControlFlow, EventLoop},
            window::WindowBuilder,
        };
        use wry::WebViewBuilder;

        let target_url = url.trim().to_string();
        if !(target_url.starts_with("http://") || target_url.starts_with("https://")) {
            return Err("Invalid URL for WKWebView".to_string());
        }

        let event_loop = EventLoop::new();
        let window = WindowBuilder::new()
            .with_title(if title.trim().is_empty() { "AsrX" } else { title.trim() })
            .with_inner_size(LogicalSize::new(1080.0, 740.0))
            .build(&event_loop)
            .map_err(|e| format!("Failed to create macOS WKWebView window: {e}"))?;

        let mut builder = WebViewBuilder::new().with_url(&target_url);
        if let Ok(raw_proxy) = std::env::var("ASRX_WEBVIEW_PROXY") {
            if let Some(cfg) = parse_wry_proxy(&raw_proxy) {
                builder = builder.with_proxy_config(cfg);
            }
        }
        let webview = builder
            .with_navigation_handler(move |nav_url| {
                let lower = nav_url.to_ascii_lowercase();
                if lower.starts_with("magnet:") {
                    println!("ASRX_WV_MAGNET:{nav_url}");
                    let _ = io::stdout().flush();
                    return false;
                }
                if lower.contains(".torrent")
                    || lower.contains("dl.php?t=")
                    || (lower.contains("download.php") && lower.contains("passkey="))
                {
                    println!("ASRX_WV_TORRENT:{nav_url}");
                    let _ = io::stdout().flush();
                    return false;
                }
                lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower == "about:blank"
            })
            .build(&window)
            .map_err(|e| {
                if harvest_cookies {
                    println!("ASRX_WV_ERR:{e}");
                    let _ = io::stdout().flush();
                }
                format!("Failed to initialize WKWebView: {e}")
            })?;

        let mut cookies_flushed = false;
        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            if let Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } = event
            {
                if harvest_cookies && !cookies_flushed {
                    cookies_flushed = true;
                    if let Ok(cookies) = webview.cookies_for_url(&target_url) {
                        let header = cookies
                            .iter()
                            .map(|c| format!("{}={}", c.name(), c.value()))
                            .collect::<Vec<_>>()
                            .join("; ");
                        if !header.is_empty() {
                            println!("ASRX_WV_COOKIES:{header}");
                            let _ = io::stdout().flush();
                        }
                    }
                }
                *control_flow = ControlFlow::Exit;
            }
        });
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (url, title, harvest_cookies);
        Err("macOS WKWebView subprocess is only supported on macOS".to_string())
    }
}
