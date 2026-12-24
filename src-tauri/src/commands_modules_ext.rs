//! Tauri IPC commands for Modules 5-7: VPN/Tor, Music, and P2P Community settings.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::State;
use torrserver_core::music::MusicSettings;
use torrserver_core::p2p_settings::P2pSettings;
use torrserver_core::vpn::{AmneziaConfigEntry, AmneziaConfigMeta, AmneziaSettings};
use torrserver_core::vpn_types::VpnRouteMode;

use crate::backend::settings_modules::{load_section, save_section};
use crate::backend::vpn_parsers::parse_universal_vpn_import;
use crate::backend::BackendState;

const VPN_SECRETS_FILE: &str = "vpn_configs.local.json";
const VPN_SETTINGS_FILE: &str = "amnezia_settings.json";
const MUSIC_SETTINGS_FILE: &str = "music_settings.json";
const P2P_SETTINGS_FILE: &str = "p2p_settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnImportResult {
    pub config: AmneziaSettings,
    pub added: AmneziaConfigMeta,
}

fn load_vpn_entries(userdata_dir: &Path) -> Vec<AmneziaConfigEntry> {
    let path = userdata_dir.join(VPN_SECRETS_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<AmneziaConfigEntry>>(&raw).ok())
        .unwrap_or_default()
}

fn save_vpn_entries(userdata_dir: &Path, entries: &[AmneziaConfigEntry]) -> Result<(), String> {
    let path = userdata_dir.join(VPN_SECRETS_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("Write temp failed {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| format!("Rename failed {}: {e}", path.display()))
}

fn normalize_vpn_config(mut cfg: AmneziaSettings) -> AmneziaSettings {
    if cfg.local_socks_port < 1024 {
        cfg.local_socks_port = 10808;
    }
    if cfg.tor.local_socks_port < 1024 {
        cfg.tor.local_socks_port = 10809;
    }
    if cfg.sys_proxy_port < 1024 {
        cfg.sys_proxy_port = 10810;
    }
    cfg
}

#[tauri::command]
pub async fn load_vpn_config(backend: State<'_, Arc<BackendState>>) -> Result<AmneziaSettings, String> {
    Ok(normalize_vpn_config(load_section(
        &backend.userdata_dir,
        VPN_SETTINGS_FILE,
        "amnezia",
    )))
}

#[tauri::command]
pub async fn save_vpn_config(
    backend: State<'_, Arc<BackendState>>,
    config: AmneziaSettings,
) -> Result<AmneziaSettings, String> {
    let prev: AmneziaSettings = load_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let normalized = normalize_vpn_config(config);
    save_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia", &normalized)?;
    let needs_vpn_restart = prev.active_config_id != normalized.active_config_id
        || prev.local_socks_port != normalized.local_socks_port
        || prev.route_mode != normalized.route_mode
        || prev.routing_scope != normalized.routing_scope
        || prev.bypass_lan != normalized.bypass_lan
        || prev.dns_mode != normalized.dns_mode
        || prev.tun_stack != normalized.tun_stack
        || prev.tun_strict_route != normalized.tun_strict_route
        || prev.custom_proxy_domains != normalized.custom_proxy_domains
        || prev.custom_direct_domains != normalized.custom_direct_domains;
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let mode = normalized.mode;
    let route_mode = normalized.route_mode;
    let tor_on = normalized.tor.enabled;
    let _ = tokio::task::spawn_blocking(move || {
        if mode == torrserver_core::vpn::AmneziaMode::Off {
            let _ = pm.stop(&ud, "amnezia_box");
        } else {
            if route_mode != VpnRouteMode::SystemProxy {
                crate::backend::os_utils::clear_owned_system_proxy(&ud);
            }
            if !pm.is_running("amnezia_box") {
                let _ = pm.start(&ud, "amnezia_box");
            } else if needs_vpn_restart {
                let _ = pm.stop(&ud, "amnezia_box");
                let _ = pm.start(&ud, "amnezia_box");
            }
        }
        if tor_on && !pm.is_running("tor") {
            let _ = pm.start(&ud, "tor");
        } else if !tor_on && pm.is_running("tor") {
            let _ = pm.stop(&ud, "tor");
        }
    })
    .await;
    Ok(normalized)
}

#[tauri::command]
pub async fn vpn_start_amnezia_box(
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    tokio::task::spawn_blocking(move || {
        if pm.is_running("amnezia_box") {
            let _ = pm.stop(&ud, "amnezia_box");
        }
        pm.start(&ud, "amnezia_box")
            .map(|info| format!("amnezia-box запущен (PID {})", info.pid))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn vpn_stop_amnezia_box(
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    tokio::task::spawn_blocking(move || {
        let _ = pm.stop(&ud, "amnezia_box");
        "amnezia-box остановлен".to_string()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_vpn_profile_text(
    backend: State<'_, Arc<BackendState>>,
    raw_input: String,
    suggested_name: Option<String>,
) -> Result<VpnImportResult, String> {
    let mut cfg: AmneziaSettings =
        load_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let mut entries = load_vpn_entries(&backend.userdata_dir);
    let next_priority = (entries.len() as u8).saturating_add(1);

    let entry = parse_universal_vpn_import(&raw_input, suggested_name.as_deref(), next_priority)?;
    let meta = entry.to_meta();
    entries.push(entry);
    save_vpn_entries(&backend.userdata_dir, &entries)?;

    cfg.configs_meta.push(meta.clone());
    if cfg.active_config_id.trim().is_empty() {
        cfg.active_config_id = meta.id.clone();
    }
    let normalized = normalize_vpn_config(cfg);
    save_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia", &normalized)?;

    if normalized.mode != torrserver_core::vpn::AmneziaMode::Off && !backend.process_mgr.is_running("amnezia_box") {
        let ud = backend.userdata_dir.clone();
        let pm = backend.process_mgr.clone();
        let _ = tokio::task::spawn_blocking(move || pm.start(&ud, "amnezia_box")).await;
    }

    Ok(VpnImportResult {
        config: normalized,
        added: meta,
    })
}

#[tauri::command]
pub async fn remove_vpn_profile(
    backend: State<'_, Arc<BackendState>>,
    profile_id: String,
) -> Result<AmneziaSettings, String> {
    let mut cfg: AmneziaSettings =
        load_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let mut entries = load_vpn_entries(&backend.userdata_dir);
    entries.retain(|e| e.id != profile_id);
    save_vpn_entries(&backend.userdata_dir, &entries)?;

    cfg.configs_meta.retain(|m| m.id != profile_id);
    if cfg.active_config_id == profile_id {
        cfg.active_config_id = cfg
            .configs_meta
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_default();
    }
    let normalized = normalize_vpn_config(cfg);
    save_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia", &normalized)?;
    Ok(normalized)
}

#[tauri::command]
pub async fn reset_vpn_traffic_stats(
    backend: State<'_, Arc<BackendState>>,
) -> Result<AmneziaSettings, String> {
    let mut cfg: AmneziaSettings =
        load_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let cur_month = torrserver_core::vpn_traffic::current_month_key();
    let now_unix = chrono::Utc::now().timestamp();
    cfg.traffic.reset(&cur_month, now_unix);
    let normalized = normalize_vpn_config(cfg);
    save_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia", &normalized)?;
    Ok(normalized)
}

#[tauri::command]
pub async fn load_music_config(backend: State<'_, Arc<BackendState>>) -> Result<MusicSettings, String> {
    Ok(load_section(&backend.userdata_dir, MUSIC_SETTINGS_FILE, "music"))
}

#[tauri::command]
pub async fn save_music_config(
    backend: State<'_, Arc<BackendState>>,
    config: MusicSettings,
) -> Result<MusicSettings, String> {
    let mut normalized = config;
    normalized.volume = normalized.volume.clamp(0.0, 1.0);
    save_section(&backend.userdata_dir, MUSIC_SETTINGS_FILE, "music", &normalized)?;
    Ok(normalized)
}

#[tauri::command]
pub async fn reset_music_taste_cache(backend: State<'_, Arc<BackendState>>) -> Result<String, String> {
    let mut removed = 0usize;
    for name in ["music_taste.json", "music_history.json", "music_cache.json"] {
        let p = backend.userdata_dir.join(name);
        if p.exists() && fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    Ok(if removed > 0 {
        format!("Очищено локальных файлов вкусов/истории: {removed}")
    } else {
        "История прослушиваний и профиль вкусов уже пусты".to_string()
    })
}

#[tauri::command]
pub async fn load_p2p_config(backend: State<'_, Arc<BackendState>>) -> Result<P2pSettings, String> {
    let cfg: P2pSettings = load_section(&backend.userdata_dir, P2P_SETTINGS_FILE, "p2p");
    Ok(cfg.normalized())
}

#[tauri::command]
pub async fn save_p2p_config(
    backend: State<'_, Arc<BackendState>>,
    config: P2pSettings,
) -> Result<P2pSettings, String> {
    let normalized = config.normalized();
    save_section(&backend.userdata_dir, P2P_SETTINGS_FILE, "p2p", &normalized)?;
    Ok(normalized)
}

#[tauri::command]
pub async fn read_vpn_log_tail(backend: State<'_, Arc<BackendState>>, max_lines: Option<usize>) -> Result<String, String> {
    let log_path = crate::backend::awg_config::vpn_log_path(&backend.userdata_dir);
    let text = fs::read_to_string(&log_path).unwrap_or_default();
    let limit = max_lines.unwrap_or(80).clamp(10, 400);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(limit);
    Ok(lines[start..].join("\n"))
}
