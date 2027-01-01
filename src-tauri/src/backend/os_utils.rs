//! OS integration helpers for Tauri v2 (no `wry`/`tao` dependencies):
//! - Cross-platform user-level System Proxy toggle (Windows WinINET, macOS networksetup, Linux gsettings)
//! - Clean teardown on app exit when AsrX enabled the system proxy
//! - Windows autostart toggle (`HKCU\...\Run`, off / normal / minimized)

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static SYSTEM_PROXY_OWNED: AtomicBool = AtomicBool::new(false);

fn proxy_owner_marker_path(userdata_dir: &Path) -> std::path::PathBuf {
    userdata_dir.join("vpn").join("system_proxy_owned.json")
}

fn write_proxy_owner_marker(userdata_dir: &Path, enable: bool, host_port: &str) {
    let path = proxy_owner_marker_path(userdata_dir);
    if enable {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = serde_json::json!({
            "host_port": host_port.trim(),
            "pid": std::process::id(),
            "ts_ms": chrono::Utc::now().timestamp_millis(),
        });
        let _ = std::fs::write(&path, body.to_string());
    } else if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
}

/// Sets OS system proxy and records an ownership marker on disk so a hard crash / Force Quit
/// can be safely recovered on the next app launch.
pub fn set_system_proxy_tracked(userdata_dir: &Path, enable: bool, host_port: &str) -> Result<(), String> {
    let res = set_windows_system_proxy(enable, host_port);
    if res.is_ok() {
        write_proxy_owner_marker(userdata_dir, enable, host_port);
    }
    res
}

/// If a previous AsrX session exited abruptly while owning the OS system proxy, disables it now.
pub fn clear_stale_system_proxy_on_startup(userdata_dir: &Path) -> Option<String> {
    let marker = proxy_owner_marker_path(userdata_dir);
    if !marker.exists() {
        return None;
    }
    let prev = std::fs::read_to_string(&marker).unwrap_or_default();
    let _ = set_windows_system_proxy(false, "");
    let _ = std::fs::remove_file(&marker);
    SYSTEM_PROXY_OWNED.store(false, Ordering::Relaxed);
    let host_port = serde_json::from_str::<serde_json::Value>(&prev)
        .ok()
        .and_then(|v| v.get("host_port").and_then(|x| x.as_str()).map(str::to_string))
        .unwrap_or_else(|| "127.0.0.1".to_string());
    Some(host_port)
}

#[cfg(target_os = "windows")]
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
fn run_reg(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = Command::new("reg")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Ошибка reg.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("reg.exe завершился с кодом {:?}", status.code()))
    }
}

pub fn set_windows_system_proxy(enable: bool, host_port: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        if enable {
            let server = host_port.trim();
            if server.is_empty() {
                return Err("Не указан адрес прокси (например 127.0.0.1:10808)".to_string());
            }
            let bypass = "localhost;127.*;10.*;172.16.*;192.168.*;<local>";
            run_reg(&["add", key, "/v", "ProxyServer", "/t", "REG_SZ", "/d", server, "/f"])?;
            run_reg(&["add", key, "/v", "ProxyOverride", "/t", "REG_SZ", "/d", bypass, "/f"])?;
            run_reg(&["add", key, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "1", "/f"])?;
            SYSTEM_PROXY_OWNED.store(true, Ordering::Relaxed);
        } else {
            run_reg(&["add", key, "/v", "ProxyEnable", "/t", "REG_DWORD", "/d", "0", "/f"])?;
            SYSTEM_PROXY_OWNED.store(false, Ordering::Relaxed);
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        return set_macos_system_proxy(enable, host_port);
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        return set_linux_system_proxy(enable, host_port);
    }
    #[cfg(target_os = "android")]
    {
        let _ = (enable, host_port);
        Err("Системный прокси ОС недоступен без прав на Android".to_string())
    }
}

#[cfg(target_os = "macos")]
fn macos_active_services() -> Result<Vec<String>, String> {
    use std::process::Command;
    let out = Command::new("networksetup")
        .arg("-listallnetworkservices")
        .output()
        .map_err(|e| format!("networksetup error: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("networksetup -listallnetworkservices завершился с ошибкой: {stderr}"));
    }
    let services: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('*'))
        .map(str::to_string)
        .collect();
    if services.is_empty() {
        return Err("Не найдены активные сетевые интерфейсы macOS".to_string());
    }
    Ok(services)
}

#[cfg(target_os = "macos")]
fn run_networksetup(args: &[&str]) -> bool {
    std::process::Command::new("networksetup")
        .args(args)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn macos_default_route_service() -> Option<String> {
    use std::process::Command;
    let route_out = Command::new("route").args(["-n", "get", "default"]).output().ok()?;
    if !route_out.status.success() {
        return None;
    }
    let route_txt = String::from_utf8_lossy(&route_out.stdout);
    let iface = route_txt
        .lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("interface:").map(str::trim))
        .filter(|s| !s.is_empty())?;
    let order_out = Command::new("networksetup").arg("-listnetworkserviceorder").output().ok()?;
    if !order_out.status.success() {
        return None;
    }
    let order_txt = String::from_utf8_lossy(&order_out.stdout);
    let mut current_service: Option<String> = None;
    for raw in order_txt.lines() {
        let line = raw.trim();
        if line.starts_with('(') {
            if let Some((_, rest)) = line.split_once(')') {
                let svc = rest.trim();
                if !svc.is_empty() && !svc.starts_with('*') && !svc.contains("Hardware Port:") {
                    current_service = Some(svc.to_string());
                } else {
                    current_service = None;
                }
            }
        } else if line.contains("Device:") {
            let needle = format!("Device: {iface}");
            if line.contains(&needle) {
                return current_service;
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn macos_service_has_loopback_proxy(svc: &str) -> bool {
    for cmd in ["-getwebproxy", "-getsecurewebproxy", "-getsocksfirewallproxy"] {
        if let Ok(out) = std::process::Command::new("networksetup").args([cmd, svc]).output() {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout);
                if txt.contains("Enabled: Yes")
                    && (txt.contains("Server: 127.0.0.1") || txt.contains("Server: localhost"))
                {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "macos")]
fn set_macos_system_proxy(enable: bool, host_port: &str) -> Result<(), String> {
    let services: Vec<String> = if enable {
        if let Some(primary) = macos_default_route_service() {
            vec![primary]
        } else {
            macos_active_services()?
        }
    } else {
        let all = macos_active_services()?;
        let loopback_only: Vec<String> = all
            .iter()
            .filter(|svc| macos_service_has_loopback_proxy(svc))
            .cloned()
            .collect();
        if !loopback_only.is_empty() {
            loopback_only
        } else if let Some(primary) = macos_default_route_service() {
            vec![primary]
        } else {
            all
        }
    };
    let trimmed = host_port.trim();
    let socks_prefix = trimmed.starts_with("socks=");
    let clean = trimmed.strip_prefix("socks=").unwrap_or(trimmed);
    let (host, port) = clean.rsplit_once(':').unwrap_or(("127.0.0.1", "10808"));
    let socks_only = socks_prefix || (!trimmed.starts_with("http=") && port.trim() == "10809");
    let mut ok_count = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for svc in &services {
        let svc_ok = if enable {
            if socks_only {
                let a = run_networksetup(&["-setwebproxystate", svc, "off"]);
                let b = run_networksetup(&["-setsecurewebproxystate", svc, "off"]);
                let c = run_networksetup(&["-setsocksfirewallproxy", svc, host, port]);
                let d = run_networksetup(&[
                    "-setproxybypassdomains", svc, "localhost", "127.0.0.1", "*.local",
                    "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16",
                ]);
                let e = run_networksetup(&["-setsocksfirewallproxystate", svc, "on"]);
                a && b && c && d && e
            } else {
                let a = run_networksetup(&["-setwebproxy", svc, host, port]);
                let b = run_networksetup(&["-setsecurewebproxy", svc, host, port]);
                let c = run_networksetup(&["-setsocksfirewallproxy", svc, host, port]);
                let d = run_networksetup(&[
                    "-setproxybypassdomains", svc, "localhost", "127.0.0.1", "*.local",
                    "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16",
                ]);
                let e = run_networksetup(&["-setwebproxystate", svc, "on"]);
                let f = run_networksetup(&["-setsecurewebproxystate", svc, "on"]);
                let g = run_networksetup(&["-setsocksfirewallproxystate", svc, "on"]);
                a && b && c && d && e && f && g
            }
        } else {
            let a = run_networksetup(&["-setwebproxystate", svc, "off"]);
            let b = run_networksetup(&["-setsecurewebproxystate", svc, "off"]);
            let c = run_networksetup(&["-setsocksfirewallproxystate", svc, "off"]);
            a && b && c
        };
        if svc_ok {
            ok_count += 1;
        } else {
            failed.push(svc.clone());
        }
    }
    if enable {
        if ok_count == 0 {
            SYSTEM_PROXY_OWNED.store(false, Ordering::Relaxed);
            return Err(format!(
                "Не удалось включить системный прокси macOS ни на одном интерфейсе ({})",
                failed.into_iter().take(3).collect::<Vec<_>>().join(", ")
            ));
        }
        SYSTEM_PROXY_OWNED.store(true, Ordering::Relaxed);
        Ok(())
    } else {
        SYSTEM_PROXY_OWNED.store(false, Ordering::Relaxed);
        if ok_count == 0 {
            return Err(format!(
                "Не удалось выключить системный прокси macOS ({})",
                failed.into_iter().take(3).collect::<Vec<_>>().join(", ")
            ));
        }
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
fn set_linux_system_proxy(enable: bool, host_port: &str) -> Result<(), String> {
    use std::process::Command;
    let clean = host_port.trim().strip_prefix("socks=").unwrap_or(host_port.trim());
    let (host, port) = clean.rsplit_once(':').unwrap_or(("127.0.0.1", "10808"));
    if enable {
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy.http", "host", host]).status();
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy.http", "port", port]).status();
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy.https", "host", host]).status();
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy.https", "port", port]).status();
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy.socks", "host", host]).status();
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy.socks", "port", port]).status();
        let st = Command::new("gsettings").args(["set", "org.gnome.system.proxy", "mode", "manual"]).status();
        if st.map(|s| s.success()).unwrap_or(false) {
            SYSTEM_PROXY_OWNED.store(true, Ordering::Relaxed);
            return Ok(());
        }
        Err("Не удалось включить системный прокси (gsettings не найден)".to_string())
    } else {
        let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy", "mode", "none"]).status();
        SYSTEM_PROXY_OWNED.store(false, Ordering::Relaxed);
        Ok(())
    }
}

pub fn system_proxy_label() -> &'static str {
    if cfg!(target_os = "windows") { "Win Прокси" } else { "Системный прокси" }
}

pub fn clear_owned_system_proxy(userdata_dir: &Path) {
    let marker = proxy_owner_marker_path(userdata_dir);
    let owned_on_disk = marker.exists();
    if SYSTEM_PROXY_OWNED.swap(false, Ordering::Relaxed) || owned_on_disk {
        let _ = set_windows_system_proxy(false, "");
        if owned_on_disk {
            let _ = std::fs::remove_file(&marker);
        }
    }
}

pub fn is_system_proxy_active() -> bool {
    if SYSTEM_PROXY_OWNED.load(Ordering::Relaxed) {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
        if let Ok(out) = Command::new("reg")
            .args(["query", key, "/v", "ProxyEnable"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            return text.contains("0x1");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(services) = macos_active_services() {
            for svc in services {
                for cmd in ["-getwebproxy", "-getsecurewebproxy", "-getsocksfirewallproxy"] {
                    if let Ok(out) = std::process::Command::new("networksetup").args([cmd, &svc]).output() {
                        if out.status.success() && String::from_utf8_lossy(&out.stdout).contains("Enabled: Yes") {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

pub fn disable_system_proxy_if_active(userdata_dir: &Path) -> bool {
    let was_active = is_system_proxy_active();
    if was_active {
        clear_owned_system_proxy(userdata_dir);
        let _ = set_windows_system_proxy(false, "");
        return true;
    }
    false
}

#[cfg(target_os = "macos")]
fn dir_bytes(path: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else { return 0 };
    rd.flatten().fold(0u64, |acc, e| {
        let p = e.path();
        if let Ok(m) = std::fs::metadata(&p) {
            acc + if m.is_file() { m.len() } else if m.is_dir() { dir_bytes(&p) } else { 0 }
        } else { acc }
    })
}

#[cfg(target_os = "macos")]
pub fn clear_macos_webkit_cache() -> Result<String, String> {
    let home = std::env::var_os("HOME").ok_or_else(|| "Переменная HOME не задана".to_string())?;
    let base = std::path::PathBuf::from(home).join("Library").join("Caches").join("io.asrx.app");
    if !base.exists() {
        return Ok("Кэш WKWebView уже пуст; cookies и пароли сохранены".to_string());
    }
    let mut freed = 0u64;
    let mut removed = 0usize;
    if let Ok(rd) = std::fs::read_dir(&base) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                freed += dir_bytes(&p);
                if std::fs::remove_dir_all(&p).is_ok() { removed += 1; }
            } else if p.is_file() {
                if let Ok(m) = std::fs::metadata(&p) { freed += m.len(); }
                if std::fs::remove_file(&p).is_ok() { removed += 1; }
            }
        }
    }
    let mb = (freed as f64) / (1024.0 * 1024.0);
    Ok(format!("Очищен кэш WKWebView: {mb:.1} МБ ({removed} элементов); cookies и пароли сохранены"))
}

pub fn set_windows_autostart(mode: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        let name = "AsrXPortable";
        if mode == "off" {
            let _ = run_reg(&["delete", key, "/v", name, "/f"]);
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let val = if mode == "minimized" {
            format!("\"{}\" --minimized", exe.display())
        } else {
            format!("\"{}\"", exe.display())
        };
        run_reg(&["add", key, "/v", name, "/t", "REG_SZ", "/d", &val, "/f"])
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or_else(|| "Переменная HOME не задана".to_string())?;
        let agents_dir = std::path::PathBuf::from(home).join("Library").join("LaunchAgents");
        let plist_path = agents_dir.join("io.asrx.app.plist");
        if mode == "off" {
            if plist_path.exists() {
                std::fs::remove_file(&plist_path).map_err(|e| format!("Не удалось удалить LaunchAgent: {e}"))?;
            }
            return Ok(());
        }
        std::fs::create_dir_all(&agents_dir).map_err(|e| format!("Не удалось создать LaunchAgents: {e}"))?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_esc = crate::backend::dlna_server::xml_escape(&exe.to_string_lossy());
        let args_xml = if mode == "minimized" {
            format!("<string>{exe_esc}</string>\n    <string>--minimized</string>")
        } else {
            format!("<string>{exe_esc}</string>")
        };
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>io.asrx.app</string>\n  <key>ProgramArguments</key>\n  <array>\n    {args_xml}\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n"
        );
        std::fs::write(&plist_path, plist).map_err(|e| format!("Не удалось записать LaunchAgent: {e}"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = mode;
        Err("Автозапуск пока доступен только на Windows и macOS".to_string())
    }
}
