//! OS integration helpers for Tauri v2 (no `wry`/`tao` dependencies):
//! - Cross-platform user-level System Proxy toggle (Windows WinINET, macOS networksetup, Linux gsettings)
//! - Clean teardown on app exit when AsrX enabled the system proxy
//! - Windows autostart toggle (`HKCU\...\Run`, off / normal / minimized)

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static SYSTEM_PROXY_OWNED: AtomicBool = AtomicBool::new(false);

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
fn set_macos_system_proxy(enable: bool, host_port: &str) -> Result<(), String> {
    use std::process::Command;
    let out = Command::new("networksetup")
        .arg("-listallnetworkservices")
        .output()
        .map_err(|e| format!("networksetup error: {e}"))?;
    let list = String::from_utf8_lossy(&out.stdout);
    let services: Vec<&str> = list
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('*'))
        .collect();
    if services.is_empty() {
        return Err("Не найдены активные сетевые интерфейсы macOS".to_string());
    }
    let clean = host_port.trim().strip_prefix("socks=").unwrap_or(host_port.trim());
    let (host, port) = clean.rsplit_once(':').unwrap_or(("127.0.0.1", "10808"));
    for svc in services {
        if enable {
            let _ = Command::new("networksetup").args(["-setwebproxy", svc, host, port]).status();
            let _ = Command::new("networksetup").args(["-setsecurewebproxy", svc, host, port]).status();
            let _ = Command::new("networksetup").args(["-setsocksfirewallproxy", svc, host, port]).status();
            let _ = Command::new("networksetup")
                .args([
                    "-setproxybypassdomains",
                    svc,
                    "localhost",
                    "127.0.0.1",
                    "*.local",
                    "10.0.0.0/8",
                    "172.16.0.0/12",
                    "192.168.0.0/16",
                ])
                .status();
            let _ = Command::new("networksetup").args(["-setwebproxystate", svc, "on"]).status();
            let _ = Command::new("networksetup").args(["-setsecurewebproxystate", svc, "on"]).status();
            let _ = Command::new("networksetup").args(["-setsocksfirewallproxystate", svc, "on"]).status();
        } else {
            let _ = Command::new("networksetup").args(["-setwebproxystate", svc, "off"]).status();
            let _ = Command::new("networksetup").args(["-setsecurewebproxystate", svc, "off"]).status();
            let _ = Command::new("networksetup").args(["-setsocksfirewallproxystate", svc, "off"]).status();
        }
    }
    SYSTEM_PROXY_OWNED.store(enable, Ordering::Relaxed);
    Ok(())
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

pub fn clear_owned_system_proxy(_userdata_dir: &Path) {
    if SYSTEM_PROXY_OWNED.swap(false, Ordering::Relaxed) {
        let _ = set_windows_system_proxy(false, "");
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
    #[cfg(not(target_os = "windows"))]
    {
        let _ = mode;
        Err("Автозапуск реестра доступен только на Windows".to_string())
    }
}
