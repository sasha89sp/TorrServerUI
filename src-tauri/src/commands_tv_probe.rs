//! IPC commands for discovering Smart TVs (Cast mDNS) and probing a TV by manual IP[:port].

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::cast_discovery::{discover_cast_devices, probe_cast_device_by_ip};
use crate::backend::dlna_cast::DlnaTvDevice;
use crate::backend::BackendState;

#[tauri::command]
pub async fn cast_discover_tvs(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    timeout_ms: Option<u64>,
) -> Result<Vec<DlnaTvDevice>, String> {
    let t0 = std::time::Instant::now();
    let eff_timeout = timeout_ms.unwrap_or(2400);
    let (devs, stats) = discover_cast_devices(eff_timeout).await;
    let ms = t0.elapsed().as_millis() as u64;
    let ifaces = crate::backend::net_lan::detect_physical_lan_ipv4s();
    let ifaces_str = if ifaces.is_empty() {
        "none".to_string()
    } else {
        ifaces.iter().map(|ip| ip.to_string()).collect::<Vec<_>>().join(", ")
    };
    let peers_str = if stats.peer_diag.is_empty() {
        String::new()
    } else {
        format!(" | peers=[{}]", stats.peer_diag.join(", "))
    };
    if devs.is_empty() {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "info",
            "Cast-поиск: устройства не найдены",
            &format!(
                "timeout={eff_timeout}ms | LAN={ifaces_str} | sockets={} replies={}{peers_str}",
                stats.sockets, stats.replies
            ),
            "mDNS Cast",
            ms,
            None,
        );
    } else {
        let names = devs
            .iter()
            .take(5)
            .map(|d| format!("{} ({}:{})", d.name, d.host_ip, d.cast_port))
            .collect::<Vec<_>>()
            .join(", ");
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            &format!("Cast-поиск: найдено {}", devs.len()),
            &format!("LAN={ifaces_str} | {names}{peers_str}"),
            "mDNS Cast",
            ms,
            None,
        );
    }
    Ok(devs)
}

#[tauri::command]
pub async fn cast_probe_ip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    ip: String,
    port: Option<u16>,
) -> Result<DlnaTvDevice, String> {
    let t0 = std::time::Instant::now();
    let res = probe_cast_device_by_ip(&ip, port).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(dev) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "Chromecast добавлен по IP",
            &format!("{} ({}:{}) · {}", dev.name, dev.host_ip, dev.cast_port, dev.model),
            "Cast Probe",
            ms,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "Chromecast по IP не найден",
            &format!("{ip}: {err}"),
            "Cast Probe",
            ms,
            None,
        ),
    };
    res
}

#[tauri::command]
pub async fn tv_probe_ip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    ip: String,
    port: Option<u16>,
) -> Result<DlnaTvDevice, String> {
    let t0 = std::time::Instant::now();
    let (ipv4, parsed_port) = crate::backend::net_lan::parse_lan_ip_and_port(&ip)?;
    let eff_port = port.or(parsed_port);

    if eff_port == Some(crate::backend::kodi_client::KODI_DEFAULT_PORT) {
        if let Ok(dev) = crate::backend::kodi_client::probe_kodi_by_ip(ipv4, eff_port).await {
            let ms = t0.elapsed().as_millis() as u64;
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "ok",
                "ТВ добавлен по IP (Kodi)",
                &format!("{} ({}:{}) · {}", dev.name, dev.host_ip, dev.cast_port, dev.model),
                "TV Probe",
                ms,
                None,
            );
            return Ok(dev);
        }
    }

    if eff_port.is_none() || eff_port == Some(8009) {
        if let Ok(dev) = probe_cast_device_by_ip(&ip, eff_port).await {
            let ms = t0.elapsed().as_millis() as u64;
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "ok",
                "ТВ добавлен по IP (Cast)",
                &format!("{} ({}:{}) · {}", dev.name, dev.host_ip, dev.cast_port, dev.model),
                "TV Probe",
                ms,
                None,
            );
            return Ok(dev);
        }
    }

    let dlna_res = crate::backend::dlna_ssdp::probe_dlna_device_by_ip(
        crate::backend::dlna_cast::tv_http_client(),
        &ip,
    )
    .await;
    if let Ok(dev) = dlna_res {
        let ms = t0.elapsed().as_millis() as u64;
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "ТВ добавлен по IP (DLNA)",
            &format!("{} ({}) · {}", dev.name, dev.host_ip, dev.model),
            "TV Probe",
            ms,
            None,
        );
        return Ok(dev);
    }

    let kodi_res = crate::backend::kodi_client::probe_kodi_by_ip(ipv4, eff_port).await;
    let ms = t0.elapsed().as_millis() as u64;
    match kodi_res {
        Ok(dev) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "ok",
                "ТВ добавлен по IP (Kodi)",
                &format!("{} ({}:{}) · {}", dev.name, dev.host_ip, dev.cast_port, dev.model),
                "TV Probe",
                ms,
                None,
            );
            Ok(dev)
        }
        Err(kodi_err) => {
            let final_err = if kodi_err.contains("пароль HTTP") {
                kodi_err
            } else {
                dlna_res.err().unwrap_or(kodi_err)
            };
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "warn",
                "ТВ по IP не найден",
                &format!("{ip}: {final_err}"),
                "TV Probe",
                ms,
                None,
            );
            Err(final_err)
        }
    }
}
