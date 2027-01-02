//! Per-tab / per-module VPN routing policy (`auto` | `vpn` | `direct`, default `auto`).
//! Persisted in `UserData/amnezia_settings.json` under `"module_routes"` without
//! touching the system-wide Windows proxy or frozen `crates/core`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::backend::vpn_failover::emit_app_notification;
use crate::backend::vpn_split::{is_loopback_port_open, read_proxy_ports};

pub const MODULE_KEYS: &[&str] = &[
    "hum",
    "libreget",
    "music",
    "search",
    "movies",
    "torrents",
    "rqbit",
    "lampa",
    "community",
];

const ALERT_DEDUP_SECS: u64 = 60 * 60;

#[derive(Debug, Clone, Serialize)]
pub struct ModuleVpnStatus {
    pub module: String,
    /// User-selected mode: `"auto" | "vpn" | "direct"`.
    pub mode: String,
    /// Actual active transport right now: `"vpn" | "tor" | "direct"`.
    pub effective_route: String,
    pub vpn_available: bool,
    pub tor_available: bool,
    pub proxy_url: Option<String>,
    pub tor_proxy_url: Option<String>,
    pub scope_note: String,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModuleVpnAlertPayload {
    pub module: String,
    pub module_label: String,
    pub mode: String,
    pub suggested_mode: String,
    pub title: String,
    pub message: String,
    pub snooze_key: String,
}

pub fn normalize_module_key(raw: &str) -> String {
    let k = raw.trim().to_ascii_lowercase();
    match k.as_str() {
        "hum" | "libreget" | "music" | "search" | "movies" | "torrents" | "rqbit" | "lampa"
        | "community" => k,
        "my_wave" | "my_wave_sub" | "my_tracks" | "queue" | "music_playlists" => {
            "music".to_string()
        }
        "releases" => "movies".to_string(),
        "offline_downloads" => "torrents".to_string(),
        "search_and_top" | "top" => "search".to_string(),
        _ => "search".to_string(),
    }
}

pub fn normalize_module_vpn_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "vpn" | "proxy" | "vpn_only" | "always" => "vpn".to_string(),
        "direct" | "off" | "never" => "direct".to_string(),
        _ => "auto".to_string(),
    }
}

pub fn module_label_ru(module: &str) -> &'static str {
    match module {
        "hum" => "Hum",
        "libreget" => "LibreGet",
        "music" => "Музыка",
        "search" => "Поиск",
        "movies" => "Фильмы",
        "torrents" => "Торренты",
        "rqbit" => "Торренты RQbit",
        "lampa" => "Лампа",
        "community" => "Сообщества",
        _ => "Модуль",
    }
}

pub fn module_scope_note(module: &str) -> &'static str {
    match module {
        "movies" | "torrents" | "rqbit" => "Метаданные, постеры и трекеры (P2P напрямую)",
        "lampa" => "Прокси постеров для ТВ (видеопоток LAN напрямую)",
        _ => "Все сетевые запросы вкладки",
    }
}

const ROUTES_FILE: &str = "module_vpn_routes.json";

fn read_routes_json(userdata_dir: &Path) -> Value {
    let dedicated = userdata_dir.join(ROUTES_FILE);
    if let Ok(raw) = std::fs::read_to_string(&dedicated) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            return val;
        }
    }
    // One-time fallback migration from legacy amnezia_settings.json["module_routes"].
    if let Ok(raw) = std::fs::read_to_string(userdata_dir.join("amnezia_settings.json")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(legacy) = val.get("module_routes") {
                return legacy.clone();
            }
        }
    }
    Value::Object(serde_json::Map::new())
}

pub fn load_module_modes_map(userdata_dir: &Path) -> HashMap<String, String> {
    let val = read_routes_json(userdata_dir);
    let mut out = HashMap::new();
    for &key in MODULE_KEYS {
        out.insert(key.to_string(), "auto".to_string());
    }
    let obj_opt = val
        .get("module_routes")
        .and_then(Value::as_object)
        .or_else(|| val.as_object());
    if let Some(obj) = obj_opt {
        for (k, v) in obj {
            let nk = normalize_module_key(k);
            if let Some(s) = v.as_str() {
                out.insert(nk, normalize_module_vpn_mode(s));
            }
        }
    }
    out
}

pub fn load_module_vpn_mode(userdata_dir: &Path, module: &str) -> String {
    let key = normalize_module_key(module);
    load_module_modes_map(userdata_dir)
        .get(&key)
        .cloned()
        .unwrap_or_else(|| "auto".to_string())
}

fn build_status(
    key: &str,
    mode: String,
    vpn_available: bool,
    tor_available: bool,
    awg_port: u16,
    tor_port: u16,
) -> ModuleVpnStatus {
    let awg_url = vpn_available.then(|| format!("socks5h://127.0.0.1:{awg_port}"));
    let tor_url = tor_available.then(|| format!("socks5h://127.0.0.1:{tor_port}"));
    let (effective_route, proxy_url, warning) = match mode.as_str() {
        "direct" => ("direct", None, None),
        "vpn" => {
            if let Some(u) = awg_url.clone() {
                ("vpn", Some(u), None)
            } else if let Some(t) = tor_url.clone() {
                ("tor", Some(t), Some("AWG недоступен — используется Tor".to_string()))
            } else {
                ("direct", None, Some("VPN выключен — прямой доступ заблокирован".to_string()))
            }
        }
        _ => {
            if let Some(u) = awg_url.clone() {
                ("vpn", Some(u), None)
            } else if let Some(t) = tor_url.clone() {
                ("tor", Some(t), None)
            } else {
                ("direct", None, None)
            }
        }
    };
    ModuleVpnStatus {
        module: key.to_string(),
        mode,
        effective_route: effective_route.to_string(),
        vpn_available,
        tor_available,
        proxy_url,
        tor_proxy_url: tor_url,
        scope_note: module_scope_note(key).to_string(),
        warning,
    }
}

pub fn save_module_vpn_mode(
    userdata_dir: &Path,
    module: &str,
    mode: &str,
) -> Result<ModuleVpnStatus, String> {
    let key = normalize_module_key(module);
    let norm = normalize_module_vpn_mode(mode);
    let mut modes = load_module_modes_map(userdata_dir);
    modes.insert(key.clone(), norm.clone());
    let path = userdata_dir.join(ROUTES_FILE);
    let _ = std::fs::create_dir_all(userdata_dir);
    let body = serde_json::to_string_pretty(&modes)
        .map_err(|e| format!("serialize {ROUTES_FILE} failed: {e}"))?;
    let tmp = userdata_dir.join(format!("{ROUTES_FILE}.tmp"));
    std::fs::write(&tmp, &body).map_err(|e| format!("write {ROUTES_FILE}.tmp failed: {e}"))?;
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    if std::fs::rename(&tmp, &path).is_err() {
        std::fs::write(&path, body).map_err(|e| format!("write {ROUTES_FILE} failed: {e}"))?;
    }
    Ok(resolve_module_route(userdata_dir, &key))
}

pub fn resolve_module_route(userdata_dir: &Path, module: &str) -> ModuleVpnStatus {
    let key = normalize_module_key(module);
    let mode = load_module_vpn_mode(userdata_dir, &key);
    let (awg_port, tor_port) = read_proxy_ports(userdata_dir);
    let vpn_available = is_loopback_port_open(awg_port);
    let tor_available = is_loopback_port_open(tor_port);
    build_status(&key, mode, vpn_available, tor_available, awg_port, tor_port)
}

pub fn resolve_all_module_routes(userdata_dir: &Path) -> Vec<ModuleVpnStatus> {
    let modes = load_module_modes_map(userdata_dir);
    let (awg_port, tor_port) = read_proxy_ports(userdata_dir);
    let vpn_available = is_loopback_port_open(awg_port);
    let tor_available = is_loopback_port_open(tor_port);
    MODULE_KEYS
        .iter()
        .map(|k| {
            let mode = modes.get(*k).cloned().unwrap_or_else(|| "auto".to_string());
            build_status(k, mode, vpn_available, tor_available, awg_port, tor_port)
        })
        .collect()
}

pub fn maybe_emit_module_vpn_alert(
    app_opt: Option<&AppHandle>,
    userdata_dir: &Path,
    module: &str,
    reason: &str,
    suggested_mode: &str,
) {
    let key = normalize_module_key(module);
    let norm_sug = normalize_module_vpn_mode(suggested_mode);
    let dedup_key = format!("mod_vpn_alert_{key}_{norm_sug}");
    static DEDUP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    let map = DEDUP.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        let now = Instant::now();
        g.retain(|_, until| *until > now);
        if g.contains_key(&dedup_key) {
            return;
        }
        g.insert(dedup_key.clone(), now + Duration::from_secs(ALERT_DEDUP_SECS));
    }

    let lbl = module_label_ru(&key);
    let mode = load_module_vpn_mode(userdata_dir, &key);
    let title = format!("{lbl}: проверьте маршрут VPN");
    let message = if norm_sug == "direct" {
        format!("{reason}. Попробуйте переключить «{lbl}» на прямое соединение или сменить узел VPN.")
    } else {
        format!("{reason}. Попробуйте включить VPN для вкладки «{lbl}».")
    };

    if let Some(app) = app_opt {
        emit_app_notification(app, lbl, "warn", &title, &message);
        let payload = ModuleVpnAlertPayload {
            module: key,
            module_label: lbl.to_string(),
            mode,
            suggested_mode: norm_sug,
            title,
            message,
            snooze_key: dedup_key,
        };
        let _ = app.emit("asrx://module-vpn-alert", payload);
    }
}
