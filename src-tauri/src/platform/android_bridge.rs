//! Synchronous loopback HTTP client to Android Kotlin LocalBridgeServer (`127.0.0.1:<port>`).
//! Provides ExoPlayer (Media3), VpnService (`hev-socks5-tunnel`), WebView + ProxyController,
//! ForegroundService wake-lock, APK installer, and native tools IPC.

#![allow(dead_code)]

use std::path::Path;

use serde_json::{json, Value};

#[cfg(target_os = "android")]
fn bridge_endpoint() -> Result<(std::net::SocketAddr, String, String), String> {
    let base = std::env::var("ASRX_ANDROID_BRIDGE")
        .map_err(|_| "Android bridge не инициализирован (ASRX_ANDROID_BRIDGE)".to_string())?;
    let token = std::env::var("ASRX_ANDROID_BRIDGE_TOKEN").unwrap_or_default();
    let host_port = base
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    let addr: std::net::SocketAddr = host_port
        .parse()
        .map_err(|e| format!("Некорректный адрес Android bridge ({host_port}): {e}"))?;
    Ok((addr, host_port.to_string(), token))
}

pub fn is_bridge_available() -> bool {
    #[cfg(target_os = "android")]
    {
        bridge_endpoint().is_ok()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

pub fn bridge_call_json(
    method: &str,
    path: &str,
    body: Option<Value>,
    timeout_secs: u64,
) -> Result<Value, String> {
    #[cfg(not(target_os = "android"))]
    {
        let _ = (method, path, body, timeout_secs);
        Err("Android bridge недоступен на этой платформе".to_string())
    }
    #[cfg(target_os = "android")]
    {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::time::Duration;

        let (addr, host_port, token) = bridge_endpoint()?;
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .map_err(|e| format!("Android bridge недоступен ({path}): {e}"))?;
        let rw_timeout = Some(Duration::from_secs(timeout_secs.max(4)));
        let _ = stream.set_read_timeout(rw_timeout);
        let _ = stream.set_write_timeout(rw_timeout);

        let payload = body
            .map(|v| serde_json::to_vec(&v).unwrap_or_default())
            .unwrap_or_default();
        let req_head = format!(
            "{method} {path} HTTP/1.1\r\n\
             Host: {host_port}\r\n\
             X-Asrx-Token: {token}\r\n\
             Content-Type: application/json\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\r\n",
            payload.len()
        );
        stream
            .write_all(req_head.as_bytes())
            .map_err(|e| format!("Ошибка отправки в Android bridge ({path}): {e}"))?;
        if !payload.is_empty() {
            stream
                .write_all(&payload)
                .map_err(|e| format!("Ошибка передачи тела в Android bridge ({path}): {e}"))?;
        }
        let _ = stream.flush();

        let mut raw = Vec::with_capacity(4096);
        stream
            .read_to_end(&mut raw)
            .map_err(|e| format!("Ошибка чтения ответа Android bridge ({path}): {e}"))?;
        let text = String::from_utf8_lossy(&raw);
        let (head, body_str) = text
            .split_once("\r\n\r\n")
            .ok_or_else(|| format!("Некорректный HTTP-ответ Android bridge ({path})"))?;
        if head.starts_with("HTTP/1.1 401") || head.starts_with("HTTP/1.0 401") {
            return Err("Android bridge отклонил токен авторизации (401)".to_string());
        }
        serde_json::from_str::<Value>(body_str.trim())
            .map_err(|e| format!("Некорректный JSON от Android bridge ({path}): {e}"))
    }
}

pub fn update_foreground_service(active: bool, reason: &str, title: &str) {
    #[cfg(target_os = "android")]
    {
        let _ = bridge_call_json(
            "POST",
            "/foreground",
            Some(json!({ "active": active, "reason": reason, "title": title })),
            4,
        );
    }
    #[cfg(not(target_os = "android"))]
    let _ = (active, reason, title);
}

pub fn launch_exoplayer(url: &str, title: &str, start_secs: u64, external: bool) -> Result<(), String> {
    let val = bridge_call_json(
        "POST",
        "/player/open",
        Some(json!({
            "url": url,
            "title": title,
            "start_secs": start_secs,
            "external": external,
        })),
        6,
    )?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok(())
    } else {
        let err = val
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("Не удалось открыть видеоплеер на Android");
        Err(err.to_string())
    }
}

pub fn query_exoplayer_status() -> Option<(bool, f64, f64, bool)> {
    #[cfg(not(target_os = "android"))]
    {
        None
    }
    #[cfg(target_os = "android")]
    {
        let val = bridge_call_json("GET", "/player/status", None, 4).ok()?;
        let active = val.get("active").and_then(Value::as_bool).unwrap_or(false);
        if !active {
            return None;
        }
        let pos_ms = val.get("position_ms").and_then(Value::as_i64).unwrap_or(0).max(0) as f64;
        let dur_ms = val.get("duration_ms").and_then(Value::as_i64).unwrap_or(0).max(0) as f64;
        let paused = val.get("paused").and_then(Value::as_bool).unwrap_or(false);
        Some((true, pos_ms / 1000.0, dur_ms / 1000.0, paused))
    }
}

pub fn toggle_exoplayer_pause() -> Result<bool, String> {
    let val = bridge_call_json("POST", "/player/pause", Some(json!({})), 4)?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok(val.get("paused").and_then(Value::as_bool).unwrap_or(false))
    } else {
        Err("ExoPlayer сейчас не активен".to_string())
    }
}

pub fn start_vpn_tun(socks_port: u16, dns: &str) -> Result<String, String> {
    let val = bridge_call_json(
        "POST",
        "/vpn/start",
        Some(json!({ "socks_port": socks_port, "dns": dns })),
        55,
    )?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok(format!("Android VPN TUN запущен (SOCKS5 :{socks_port})"))
    } else {
        let msg = val
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("Не удалось запустить Android VpnService");
        Err(msg.to_string())
    }
}

pub fn stop_vpn_tun() {
    #[cfg(target_os = "android")]
    if is_bridge_available() {
        let _ = bridge_call_json("POST", "/vpn/stop", Some(json!({})), 4);
    }
}

pub fn open_webview_browser(
    url: &str,
    title: &str,
    proxy_addr: Option<&str>,
    libreget_port: u16,
    cookies_dir: &Path,
) -> Result<(), String> {
    let norm_proxy = proxy_addr
        .map(|s| {
            let trimmed = s.trim();
            if let Some(rest) = trimmed.strip_prefix("socks5h://") {
                format!("socks5://{rest}")
            } else {
                trimmed.to_string()
            }
        })
        .unwrap_or_default();
    let val = bridge_call_json(
        "POST",
        "/browser/open",
        Some(json!({
            "url": url,
            "title": title,
            "proxy_addr": norm_proxy,
            "libreget_port": libreget_port,
            "cookies_dir": cookies_dir.to_string_lossy().to_string(),
        })),
        6,
    )?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok(())
    } else {
        Err(val
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("Не удалось открыть встроенный WebView")
            .to_string())
    }
}

pub fn clear_webview_browser_cache() -> Result<String, String> {
    let val = bridge_call_json("POST", "/browser/clear_cache", Some(json!({})), 6)?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok("Кэш и cookies встроенного WebView очищены".to_string())
    } else {
        Err("Не удалось очистить кэш WebView".to_string())
    }
}

pub fn install_apk(apk_path: &str) -> Result<String, String> {
    let val = bridge_call_json(
        "POST",
        "/system/install_apk",
        Some(json!({ "apk_path": apk_path })),
        8,
    )?;
    let code = val.get("code").and_then(Value::as_i64).unwrap_or(-1);
    match code {
        0 => Ok("Открыт системный установщик обновления Android (APK). Подтвердите установку.".to_string()),
        1 => Ok("Открыты настройки Android «Неизвестные приложения» — разрешите установку для AsrX и нажмите «Обновить» ещё раз.".to_string()),
        _ => {
            let err = val
                .get("error")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("Не удалось запустить установщик APK");
            Err(err.to_string())
        }
    }
}

pub fn open_path_in_android(path: &Path) -> Result<(), String> {
    let val = bridge_call_json(
        "POST",
        "/system/open_path",
        Some(json!({ "path": path.to_string_lossy().to_string() })),
        6,
    )?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok(())
    } else {
        Err(format!("Не удалось открыть путь на Android: {}", path.display()))
    }
}
