//! Tauri IPC commands for Modules 5-7: VPN/Tor, Music, and P2P Community settings.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use torrserver_core::music::MusicSettings;
use torrserver_core::p2p_settings::P2pSettings;
use torrserver_core::vpn::{AmneziaConfigEntry, AmneziaConfigMeta, AmneziaSettings};
use torrserver_core::vpn_types::VpnRouteMode;

use crate::backend::activity::{emit_activity, emit_activity_detailed, read_log_source_lines};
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

fn mirror_awg_check_tail(app: &AppHandle, ud: &Path, status: &str, title: &str, fallback_msg: &str, dur_ms: u64) {
    let tail = read_log_source_lines(ud, "vpn_check", 12);
    let details = if tail.is_empty() { None } else { Some(tail.join("\n")) };
    emit_activity_detailed(app, ud, "VPN", status, title, fallback_msg, "amnezia-box", dur_ms, None, details, None);
}

#[tauri::command]
pub async fn save_vpn_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: AmneziaSettings,
) -> Result<AmneziaSettings, String> {
    let t0 = Instant::now();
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
    let active_id = normalized.active_config_id.clone();
    let socks_port = normalized.local_socks_port;
    let res = tokio::task::spawn_blocking(move || -> (Option<String>, Option<String>) {
        let mut vpn_err = None;
        let mut tor_err = None;
        if mode == torrserver_core::vpn::AmneziaMode::Off {
            let _ = pm.stop(&ud, "amnezia_box");
        } else {
            if route_mode != VpnRouteMode::SystemProxy {
                crate::backend::os_utils::clear_owned_system_proxy(&ud);
            }
            if !pm.is_running("amnezia_box") {
                if let Err(e) = pm.start(&ud, "amnezia_box") {
                    vpn_err = Some(e);
                }
            } else if needs_vpn_restart {
                let _ = pm.stop(&ud, "amnezia_box");
                if let Err(e) = pm.start(&ud, "amnezia_box") {
                    vpn_err = Some(e);
                }
            }
        }
        if tor_on && !pm.is_running("tor") {
            if let Err(e) = pm.start(&ud, "tor") {
                tor_err = Some(e);
            }
        } else if !tor_on && pm.is_running("tor") {
            let _ = pm.stop(&ud, "tor");
        }
        (vpn_err, tor_err)
    })
    .await
    .unwrap_or((None, None));
    let dur = t0.elapsed().as_millis() as u64;
    if let Some(err) = res.0 {
        mirror_awg_check_tail(&app, &backend.userdata_dir, "error", "Сохранение VPN: ошибка amnezia-box", &err, dur);
    } else {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "VPN",
            "ok",
            "Настройки VPN/Tor сохранены",
            &format!("mode={mode:?}, route={route_mode:?}, tor={tor_on}, socks=:{socks_port}, profile={active_id}"),
            "VPN Config",
            dur,
            None,
        );
    }
    if let Some(err) = res.1 {
        emit_activity(&app, &backend.userdata_dir, "Tor", "error", "Сохранение VPN: ошибка запуска Tor", &err, "tor", dur, None);
    }
    Ok(normalized)
}

#[tauri::command]
pub async fn vpn_start_amnezia_box(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let res = tokio::task::spawn_blocking(move || {
        if pm.is_running("amnezia_box") {
            let _ = pm.stop(&ud, "amnezia_box");
        }
        pm.start(&ud, "amnezia_box")
            .map(|info| format!("amnezia-box запущен (PID {})", info.pid))
    })
    .await
    .map_err(|e| e.to_string())?;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(msg) => mirror_awg_check_tail(&app, &backend.userdata_dir, "ok", "Запуск amnezia-box", msg, dur),
        Err(err) => mirror_awg_check_tail(&app, &backend.userdata_dir, "error", "Ошибка запуска amnezia-box", err, dur),
    }
    res
}

#[tauri::command]
pub async fn vpn_stop_amnezia_box(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let msg = tokio::task::spawn_blocking(move || {
        let _ = pm.stop(&ud, "amnezia_box");
        "amnezia-box остановлен".to_string()
    })
    .await
    .map_err(|e| e.to_string())?;
    emit_activity(&app, &backend.userdata_dir, "VPN", "ok", "Остановка amnezia-box", &msg, "amnezia-box", t0.elapsed().as_millis() as u64, None);
    Ok(msg)
}

#[tauri::command]
pub async fn vpn_start_tor(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let res = tokio::task::spawn_blocking(move || {
        if pm.is_running("tor") {
            let _ = pm.stop(&ud, "tor");
        }
        pm.start(&ud, "tor")
            .map(|info| format!("Tor запущен (PID {}) — построение цепочки занимает 10–30 с", info.pid))
    })
    .await
    .map_err(|e| e.to_string())?;
    let dur = t0.elapsed().as_millis() as u64;
    let tail = read_log_source_lines(&backend.userdata_dir, "tor", 12);
    let details = if tail.is_empty() { None } else { Some(tail.join("\n")) };
    match &res {
        Ok(msg) => emit_activity_detailed(&app, &backend.userdata_dir, "Tor", "ok", "Запуск Tor", msg, "tor", dur, None, details, None),
        Err(err) => emit_activity_detailed(&app, &backend.userdata_dir, "Tor", "error", "Ошибка запуска Tor", err, "tor", dur, None, details, None),
    };
    res
}

#[tauri::command]
pub async fn vpn_stop_tor(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let msg = tokio::task::spawn_blocking(move || {
        let _ = pm.stop(&ud, "tor");
        "Tor остановлен".to_string()
    })
    .await
    .map_err(|e| e.to_string())?;
    emit_activity(&app, &backend.userdata_dir, "Tor", "ok", "Остановка Tor", &msg, "tor", t0.elapsed().as_millis() as u64, None);
    Ok(msg)
}

#[tauri::command]
pub async fn vpn_tor_newnym(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let ud = backend.userdata_dir.clone();
    let res = tokio::task::spawn_blocking(move || crate::backend::tor_config::request_tor_newnym(&ud))
        .await
        .map_err(|e| e.to_string())?;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(msg) => emit_activity(&app, &backend.userdata_dir, "Tor", "ok", "Смена цепочки Tor (NEWNYM)", msg, "ControlPort", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Tor", "error", "Ошибка NEWNYM Tor", err, "ControlPort", dur, None),
    };
    res
}

#[tauri::command]
pub async fn read_tor_log_tail(
    backend: State<'_, Arc<BackendState>>,
    max_lines: Option<usize>,
) -> Result<String, String> {
    Ok(crate::backend::tor_config::read_tor_log_tail_text(
        &backend.userdata_dir,
        max_lines.unwrap_or(80),
    ))
}

#[tauri::command]
pub async fn import_vpn_profile_text(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    raw_input: String,
    suggested_name: Option<String>,
) -> Result<VpnImportResult, String> {
    let mut cfg: AmneziaSettings =
        load_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let mut entries = load_vpn_entries(&backend.userdata_dir);
    let next_priority = (entries.len() as u8).saturating_add(1);

    let entry = match parse_universal_vpn_import(&raw_input, suggested_name.as_deref(), next_priority) {
        Ok(e) => e,
        Err(err) => {
            emit_activity(&app, &backend.userdata_dir, "VPN", "error", "Ошибка импорта профиля VPN", &err, "Parser", 0, None);
            return Err(err);
        }
    };
    let meta = entry.to_meta();
    entries.push(entry);
    save_vpn_entries(&backend.userdata_dir, &entries)?;

    cfg.configs_meta.push(meta.clone());
    if cfg.active_config_id.trim().is_empty() {
        cfg.active_config_id = meta.id.clone();
    }
    let normalized = normalize_vpn_config(cfg);
    save_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia", &normalized)?;

    emit_activity(
        &app,
        &backend.userdata_dir,
        "VPN",
        "ok",
        "Импортирован профиль VPN",
        &format!("{} ({})", meta.name, meta.protocol_tag),
        "Parser",
        0,
        None,
    );

    if normalized.mode != torrserver_core::vpn::AmneziaMode::Off && !backend.process_mgr.is_running("amnezia_box") {
        let ud = backend.userdata_dir.clone();
        let pm = backend.process_mgr.clone();
        if let Err(err) = tokio::task::spawn_blocking(move || pm.start(&ud, "amnezia_box"))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map(|_| ()))
        {
            mirror_awg_check_tail(&app, &backend.userdata_dir, "error", "Автозапуск после импорта VPN не удался", &err, 0);
        }
    }

    Ok(VpnImportResult {
        config: normalized,
        added: meta,
    })
}

#[tauri::command]
pub async fn pick_and_import_vpn_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    suggested_name: Option<String>,
) -> Result<Option<VpnImportResult>, String> {
    use tauri_plugin_dialog::DialogExt;
    let handle = app.clone();
    let chosen = tokio::task::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .set_title("Выберите VPN-конфиг (.conf, .json, .vpn, .txt)")
            .add_filter("VPN configs", &["conf", "json", "vpn", "txt", "cfg"])
            .add_filter("All files", &["*"])
            .blocking_pick_file()
            .and_then(|fp| fp.into_path().ok())
    })
    .await
    .map_err(|e| format!("Ошибка диалога: {e}"))?;
    let Some(path) = chosen else {
        return Ok(None);
    };
    let raw = fs::read_to_string(&path).map_err(|e| {
        let msg = format!("Не удалось прочитать файл {}: {e}", path.display());
        emit_activity(&app, &backend.userdata_dir, "VPN", "error", "Ошибка чтения файла VPN", &msg, "FilePicker", 0, None);
        msg
    })?;
    let fallback_name = path.file_stem().and_then(|s| s.to_str()).map(ToOwned::to_owned);
    let name = suggested_name.filter(|s| !s.trim().is_empty()).or(fallback_name);
    let imported = import_vpn_profile_text(app, backend, raw, name).await?;
    Ok(Some(imported))
}

#[tauri::command]
pub async fn remove_vpn_profile(
    app: AppHandle,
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
    emit_activity(&app, &backend.userdata_dir, "VPN", "ok", "Удалён профиль VPN", &format!("id={profile_id}"), "VPN Config", 0, None);
    Ok(normalized)
}

#[tauri::command]
pub async fn reset_vpn_traffic_stats(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<AmneziaSettings, String> {
    let mut cfg: AmneziaSettings =
        load_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia");
    let cur_month = torrserver_core::vpn_traffic::current_month_key();
    let now_unix = chrono::Utc::now().timestamp();
    cfg.traffic.reset(&cur_month, now_unix);
    let normalized = normalize_vpn_config(cfg);
    save_section(&backend.userdata_dir, VPN_SETTINGS_FILE, "amnezia", &normalized)?;
    emit_activity(&app, &backend.userdata_dir, "VPN", "ok", "Сброс статистики трафика VPN", &format!("month={cur_month}"), "VPN Config", 0, None);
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
    let check_path = backend.userdata_dir.join("vpn").join("amnezia-box-check.log");
    let check_text = fs::read_to_string(&check_path).unwrap_or_default();
    let text = fs::read_to_string(&log_path).unwrap_or_default();
    let limit = max_lines.unwrap_or(80).clamp(10, 400);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(limit);
    let body = lines[start..].join("\n");
    if check_text.trim().is_empty() {
        Ok(body)
    } else if body.trim().is_empty() {
        Ok(check_text.trim().to_string())
    } else {
        Ok(format!("=== Schema Check ===\n{}\n\n=== Runtime Log ===\n{}", check_text.trim(), body))
    }
}
