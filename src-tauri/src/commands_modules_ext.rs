//! Tauri IPC commands for Modules 5-7: VPN/Tor, Music, and P2P Community settings.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use torrserver_core::music::MusicSettings;
use torrserver_core::p2p_settings::P2pSettings;
use torrserver_core::vpn::{AmneziaConfigEntry, AmneziaConfigMeta, AmneziaMode};
use torrserver_core::vpn_types::VpnRouteMode;

use crate::backend::activity::{emit_activity, emit_activity_detailed, read_log_source_lines};
use crate::backend::os_utils::disable_system_proxy_if_active;
use crate::backend::settings_modules::{load_section, save_section};
use crate::backend::vpn_failover::{
    emit_vpn_state_changed, set_vpn_expected_running, start_vpn_with_failover,
};
use crate::backend::vpn_parsers::parse_universal_vpn_import;
use crate::backend::vpn_state::{load_tauri_vpn_settings, save_tauri_vpn_settings, TauriVpnSettings};
use crate::backend::BackendState;

const VPN_SECRETS_FILE: &str = "vpn_configs.local.json";
const MUSIC_SETTINGS_FILE: &str = "music_settings.json";
const P2P_SETTINGS_FILE: &str = "p2p_settings.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnImportResult {
    pub config: TauriVpnSettings,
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

fn sync_entry_priorities(userdata_dir: &Path, meta: &[AmneziaConfigMeta]) {
    let mut entries = load_vpn_entries(userdata_dir);
    if entries.is_empty() {
        return;
    }
    let mut changed = false;
    for (idx, m) in meta.iter().enumerate() {
        let p = (idx as u8).saturating_add(1);
        if let Some(e) = entries.iter_mut().find(|x| x.id == m.id) {
            if e.priority != p {
                e.priority = p;
                changed = true;
            }
        }
    }
    if changed {
        let _ = save_vpn_entries(userdata_dir, &entries);
    }
}

#[tauri::command]
pub async fn load_vpn_config(backend: State<'_, Arc<BackendState>>) -> Result<TauriVpnSettings, String> {
    Ok(load_tauri_vpn_settings(&backend.userdata_dir))
}

#[tauri::command]
pub async fn save_vpn_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: TauriVpnSettings,
) -> Result<TauriVpnSettings, String> {
    let t0 = Instant::now();
    let prev = load_tauri_vpn_settings(&backend.userdata_dir);
    let normalized = save_tauri_vpn_settings(&backend.userdata_dir, &config)?;
    sync_entry_priorities(&backend.userdata_dir, &normalized.base.configs_meta);

    if prev.base.active_config_id != normalized.base.active_config_id
        || prev.youtube_route_mode != normalized.youtube_route_mode
    {
        crate::backend::youtube_route::reset_youtube_vpn_cooldown();
    }

    let needs_vpn_restart = prev.base.active_config_id != normalized.base.active_config_id
        || prev.disabled_config_ids != normalized.disabled_config_ids
        || prev.base.local_socks_port != normalized.base.local_socks_port
        || prev.base.route_mode != normalized.base.route_mode
        || prev.base.routing_scope != normalized.base.routing_scope
        || prev.base.bypass_lan != normalized.base.bypass_lan
        || prev.base.dns_mode != normalized.base.dns_mode
        || prev.base.tun_stack != normalized.base.tun_stack
        || prev.base.tun_strict_route != normalized.base.tun_strict_route
        || prev.base.custom_proxy_domains != normalized.base.custom_proxy_domains
        || prev.base.custom_direct_domains != normalized.base.custom_direct_domains;

    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let mode = normalized.base.mode;
    let route_mode = normalized.base.route_mode;
    let tor_on = normalized.base.tor.enabled;
    let active_id = normalized.base.active_config_id.clone();
    let socks_port = normalized.base.local_socks_port;

    let mut vpn_err: Option<String> = None;
    if mode == AmneziaMode::Off {
        set_vpn_expected_running(false);
        let ud_c = ud.clone();
        let pm_c = pm.clone();
        let _ = tokio::task::spawn_blocking(move || {
            crate::backend::vpn_traffic_monitor::handle_vpn_stopped(&ud_c, None);
            pm_c.stop(&ud_c, "amnezia_box")
        })
        .await;
    } else {
        if route_mode != VpnRouteMode::SystemProxy && !normalized.sys_proxy_enabled {
            crate::backend::os_utils::clear_owned_system_proxy(&ud);
        }
        if !pm.is_running("amnezia_box") || needs_vpn_restart {
            if let Err(e) = start_vpn_with_failover(
                Some(&app),
                &ud,
                &pm,
                "Применение настроек VPN",
                false,
            )
            .await
            {
                vpn_err = Some(e);
            }
        }
    }

    let tor_err = tokio::task::spawn_blocking(move || -> Option<String> {
        if tor_on && !pm.is_running("tor") {
            pm.start(&ud, "tor").err()
        } else if !tor_on && pm.is_running("tor") {
            let _ = pm.stop(&ud, "tor");
            None
        } else {
            None
        }
    })
    .await
    .ok()
    .flatten();

    let dur = t0.elapsed().as_millis() as u64;
    match vpn_err {
        None => {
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
        Some(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "VPN",
                "error",
                "Настройки сохранены, но VPN не запустился",
                &err,
                "VPN Config",
                dur,
                None,
            );
        }
    }
    if let Some(err) = tor_err {
        emit_activity(&app, &backend.userdata_dir, "Tor", "error", "Сохранение VPN: ошибка запуска Tor", &err, "tor", dur, None);
    }
    Ok(load_tauri_vpn_settings(&backend.userdata_dir))
}

#[tauri::command]
pub async fn vpn_start_amnezia_box(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    start_vpn_with_failover(
        Some(&app),
        &backend.userdata_dir,
        &backend.process_mgr,
        "Ручной запуск",
        false,
    )
    .await
}

#[tauri::command]
pub async fn vpn_stop_amnezia_box(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<String, String> {
    let t0 = Instant::now();
    set_vpn_expected_running(false);
    let ud = backend.userdata_dir.clone();
    let pm = backend.process_mgr.clone();
    let proxy_cleared = tokio::task::spawn_blocking(move || {
        crate::backend::vpn_traffic_monitor::handle_vpn_stopped(&ud, None);
        let _ = pm.stop(&ud, "amnezia_box");
        disable_system_proxy_if_active(&ud)
    })
    .await
    .unwrap_or(false);
    if proxy_cleared {
        let mut cfg = load_tauri_vpn_settings(&backend.userdata_dir);
        cfg.sys_proxy_enabled = false;
        let _ = save_tauri_vpn_settings(&backend.userdata_dir, &cfg);
        emit_vpn_state_changed(&app);
    }
    let msg = if proxy_cleared {
        format!("amnezia-box остановлен, {} выключен", crate::backend::os_utils::system_proxy_label())
    } else {
        "amnezia-box остановлен".to_string()
    };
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
    let mut cfg = load_tauri_vpn_settings(&backend.userdata_dir);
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

    cfg.base.configs_meta.push(meta.clone());
    if cfg.base.active_config_id.trim().is_empty() {
        cfg.base.active_config_id = meta.id.clone();
    }
    let normalized = save_tauri_vpn_settings(&backend.userdata_dir, &cfg)?;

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

    if normalized.base.mode != AmneziaMode::Off && !backend.process_mgr.is_running("amnezia_box") {
        let _ = start_vpn_with_failover(
            Some(&app),
            &backend.userdata_dir,
            &backend.process_mgr,
            "Автозапуск после импорта",
            false,
        )
        .await;
    }

    Ok(VpnImportResult {
        config: load_tauri_vpn_settings(&backend.userdata_dir),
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
) -> Result<TauriVpnSettings, String> {
    let mut cfg = load_tauri_vpn_settings(&backend.userdata_dir);
    let mut entries = load_vpn_entries(&backend.userdata_dir);
    entries.retain(|e| e.id != profile_id);
    save_vpn_entries(&backend.userdata_dir, &entries)?;

    cfg.base.configs_meta.retain(|m| m.id != profile_id);
    cfg.disabled_config_ids.retain(|id| id != &profile_id);
    if cfg.last_working_config_id == profile_id {
        cfg.last_working_config_id.clear();
    }
    if cfg.base.active_config_id == profile_id {
        cfg.base.active_config_id = cfg
            .base
            .configs_meta
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_default();
    }
    let normalized = save_tauri_vpn_settings(&backend.userdata_dir, &cfg)?;
    emit_activity(&app, &backend.userdata_dir, "VPN", "ok", "Удалён профиль VPN", &format!("id={profile_id}"), "VPN Config", 0, None);
    Ok(normalized)
}

#[tauri::command]
pub async fn reset_vpn_traffic_stats(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<TauriVpnSettings, String> {
    let mut cfg = load_tauri_vpn_settings(&backend.userdata_dir);
    let cur_month = torrserver_core::vpn_traffic::current_month_key();
    let now_unix = chrono::Utc::now().timestamp();
    cfg.base.traffic.reset(&cur_month, now_unix);
    crate::backend::vpn_traffic_monitor::reset_in_memory_stats();
    let normalized = save_tauri_vpn_settings(&backend.userdata_dir, &cfg)?;
    emit_activity(&app, &backend.userdata_dir, "VPN", "ok", "Сброс статистики трафика VPN", &format!("month={cur_month}"), "VPN Config", 0, None);
    Ok(normalized)
}

#[tauri::command]
pub async fn get_vpn_traffic_details(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<crate::backend::vpn_traffic_monitor::VpnTrafficDetailsPayload, String> {
    let vpn_running = backend.process_mgr.is_running("amnezia_box");
    crate::backend::vpn_traffic_monitor::tick_vpn_traffic(
        Some(&app),
        &backend.userdata_dir,
        vpn_running,
        false,
    )
    .await;
    Ok(crate::backend::vpn_traffic_monitor::build_details_payload(&backend.userdata_dir))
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
