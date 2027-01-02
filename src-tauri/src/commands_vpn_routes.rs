//! IPC commands for per-tab VPN routing (`module_vpn.rs`) and unified video pause toggle.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::module_vpn::{
    module_label_ru, resolve_all_module_routes, save_module_vpn_mode, ModuleVpnStatus,
};
use crate::backend::player_tracker::toggle_tracked_player_pause;
use crate::backend::youtube_route::reset_youtube_vpn_cooldown;
use crate::backend::BackendState;

#[tauri::command]
pub fn get_all_module_vpn_routes(backend: State<'_, Arc<BackendState>>) -> Vec<ModuleVpnStatus> {
    resolve_all_module_routes(&backend.userdata_dir)
}

#[tauri::command]
pub fn set_module_vpn_mode(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    module: String,
    mode: String,
) -> Result<ModuleVpnStatus, String> {
    let status = save_module_vpn_mode(&backend.userdata_dir, &module, &mode)?;
    if status.module == "hum" || status.module == "libreget" {
        reset_youtube_vpn_cooldown();
    }
    let lbl = module_label_ru(&status.module);
    let mode_ru = match status.mode.as_str() {
        "vpn" => "VPN",
        "direct" => "Прямое",
        _ => "Авто",
    };
    let eff_ru = match status.effective_route.as_str() {
        "vpn" => "AWG",
        "tor" => "Tor",
        _ => "Прямое",
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "VPN",
        if status.warning.is_some() { "warn" } else { "ok" },
        &format!("Маршрут «{lbl}»: {mode_ru}"),
        &format!("Активно: {eff_ru} · {}", status.scope_note),
        "module_routes",
        0,
        status.warning.clone(),
    );
    Ok(status)
}

#[tauri::command]
pub fn toggle_tracked_player_pause_cmd(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<bool, String> {
    let paused = toggle_tracked_player_pause()?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Плеер",
        "ok",
        if paused { "Пауза из интерфейса" } else { "Продолжено из интерфейса" },
        "Команда паузы/продолжения передана активному плееру",
        "IPC/HTTP",
        0,
        None,
    );
    Ok(paused)
}

#[tauri::command]
pub fn get_lampa_tv_clients(
    backend: State<'_, Arc<BackendState>>,
) -> Vec<crate::backend::db_lampa_sync::TvClientActivityItem> {
    crate::backend::db_lampa_sync::list_tv_clients_enriched(&backend.userdata_dir)
}

