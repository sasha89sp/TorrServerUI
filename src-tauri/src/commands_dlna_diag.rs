//! IPC commands for DLNA `GetProtocolInfo` probing and 1-click TV self-check diagnostics.

use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::dlna_protocol::{
    get_cached_protocol_caps, get_tv_transport_state, probe_tv_protocol_info, recommend_tv_mode,
    DlnaProtocolCaps, DlnaSelfCheckReport,
};
use crate::backend::net_lan::list_lan_interfaces;
use crate::backend::tv_remux_video::resolve_ffmpeg_binary;
use crate::backend::BackendState;

#[tauri::command]
pub async fn dlna_get_protocol_info(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    connection_manager_url: Option<String>,
    location: Option<String>,
    force_refresh: Option<bool>,
) -> Result<DlnaProtocolCaps, String> {
    let t0 = Instant::now();
    let caps = probe_tv_protocol_info(
        control_url.trim(),
        connection_manager_url.as_deref(),
        location.as_deref(),
        force_refresh.unwrap_or(false),
    )
    .await;
    let ms = t0.elapsed().as_millis() as u64;
    let status = if caps.fetched { "ok" } else { "warn" };
    let detail = if caps.fetched {
        format!(
            "count={} mkv={} mp4={} ts={} hls={} hevc={} ac3={} eac3={} dts={} aac={} flac={}",
            caps.supported_count,
            caps.supports_mkv,
            caps.supports_mp4,
            caps.supports_mpegts,
            caps.supports_hls,
            caps.supports_hevc,
            caps.supports_ac3,
            caps.supports_eac3,
            caps.supports_dts,
            caps.supports_aac,
            caps.supports_flac
        )
    } else {
        caps.error.clone().unwrap_or_else(|| "Пустой ответ Sink".to_string())
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Smart TV",
        status,
        if caps.fetched {
            "DLNA GetProtocolInfo: получено"
        } else {
            "DLNA GetProtocolInfo: недоступно"
        },
        &detail,
        "DLNA Caps",
        ms,
        None,
    );
    Ok(caps)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn dlna_self_check(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: Option<String>,
    connection_manager_url: Option<String>,
    location: Option<String>,
    is_legacy_tv: Option<bool>,
    is_samsung: Option<bool>,
) -> Result<DlnaSelfCheckReport, String> {
    let t0 = Instant::now();
    let ifaces = tokio::task::spawn_blocking(list_lan_interfaces)
        .await
        .map_err(|e| e.to_string())?;
    let physical_ifaces: Vec<String> = ifaces
        .iter()
        .filter(|i| !i.is_virtual)
        .map(|i| {
            if i.name.is_empty() {
                i.ip.clone()
            } else {
                format!("{} ({})", i.ip, i.name)
            }
        })
        .collect();
    let chosen = ifaces
        .iter()
        .find(|i| i.is_preferred)
        .or_else(|| ifaces.iter().find(|i| !i.is_virtual))
        .or_else(|| ifaces.first());
    let lan_ip = chosen.map(|i| i.ip.clone()).unwrap_or_else(|| "127.0.0.1".to_string());
    let lan_preferred = chosen.map(|i| i.is_preferred).unwrap_or(false);
    let lan_is_virtual = chosen.map(|i| i.is_virtual).unwrap_or(true);

    let bridge_st = backend.lan_bridge.status();
    let bridge_running = bridge_st.running;
    let bridge_url = bridge_st.base_url.clone();
    let bridge_port = if bridge_st.port > 0 { bridge_st.port } else { 8091 };

    let mut bridge_echo_ok = false;
    let mut bridge_echo_ms = 0u64;
    let mut bridge_lan_ok = true;
    if bridge_running {
        let echo_t0 = Instant::now();
        if let Ok(cli) = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(1600))
            .build()
        {
            let echo_url = format!("http://127.0.0.1:{bridge_port}/echo");
            if let Ok(resp) = cli.get(&echo_url).send().await {
                bridge_echo_ok = resp.status().is_success();
                bridge_echo_ms = echo_t0.elapsed().as_millis() as u64;
            }
            if bridge_echo_ok && !lan_is_virtual && lan_ip != "127.0.0.1" {
                let lan_echo_url = format!("http://{lan_ip}:{bridge_port}/echo");
                bridge_lan_ok = matches!(cli.get(&lan_echo_url).send().await, Ok(r) if r.status().is_success());
            }
        }
    }

    let ff_path = resolve_ffmpeg_binary(&backend.userdata_dir);
    let ffmpeg_found = ff_path.is_some();
    let ffmpeg_path = ff_path
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let ctrl = control_url.unwrap_or_default().trim().to_string();
    let is_dlna_http = ctrl.starts_with("http://") || ctrl.starts_with("https://");
    let is_cast = ctrl.starts_with("cast://");
    let is_kodi = ctrl.starts_with("kodi://");
    let mut tv_reachable = false;
    let mut tv_transport_state = String::new();
    let mut protocol_caps: Option<DlnaProtocolCaps> = None;

    if is_dlna_http {
        match get_tv_transport_state(&ctrl).await {
            Ok(state) => {
                tv_reachable = true;
                tv_transport_state = state;
            }
            Err(err) => {
                tv_transport_state = err;
            }
        }
        if tv_reachable {
            let caps = probe_tv_protocol_info(
                &ctrl,
                connection_manager_url.as_deref(),
                location.as_deref(),
                true,
            )
            .await;
            protocol_caps = Some(caps);
        } else {
            protocol_caps = get_cached_protocol_caps(&ctrl);
        }
    } else if is_cast {
        match tokio::time::timeout(
            Duration::from_millis(2600),
            crate::backend::cast_client::cast_get_status(&ctrl),
        )
        .await
        {
            Ok(Ok(st)) => {
                tv_reachable = true;
                tv_transport_state = st.transport_state;
            }
            Ok(Err(err)) => {
                tv_transport_state = err;
            }
            Err(_) => {
                tv_transport_state = "Таймаут Cast (:8009)".to_string();
            }
        }
    } else if is_kodi {
        match tokio::time::timeout(
            Duration::from_millis(2400),
            crate::backend::kodi_client::kodi_get_status(&ctrl),
        )
        .await
        {
            Ok(Ok(st)) => {
                tv_reachable = true;
                tv_transport_state = st.transport_state;
            }
            Ok(Err(err)) => {
                tv_transport_state = err;
            }
            Err(_) => {
                tv_transport_state = "Таймаут Kodi (:8080)".to_string();
            }
        }
    }

    let legacy_flag = is_legacy_tv.unwrap_or(false);
    let samsung_flag = is_samsung.unwrap_or(false);
    let (mut rec_mode, mut recommendations) =
        recommend_tv_mode(protocol_caps.as_ref(), legacy_flag, samsung_flag, ffmpeg_found);
    if is_cast {
        rec_mode = if ffmpeg_found { "hls" } else { "direct" };
        if tv_reachable {
            recommendations.push(
                "Google Cast / AirScreen на связи: MP4 идёт напрямую, а MKV/HEVC/AC3 автоматически перекодируются в HLS.".to_string(),
            );
        } else {
            recommendations.push(
                "Cast (:8009) не отвечает: откройте AirScreen / CastReceiver на ТВ и проверьте общую сеть Wi-Fi.".to_string(),
            );
        }
    } else if is_kodi {
        rec_mode = "direct";
        if tv_reachable {
            recommendations.push(
                "Kodi JSON-RPC на связи: MKV, HEVC, AC3 и DTS работают напрямую в режиме Direct.".to_string(),
            );
        } else {
            recommendations.push(
                "Kodi (:8080) не отвечает: проверьте «Настройки → Службы → Управление → Разрешить управление по HTTP» (без пароля).".to_string(),
            );
        }
    }

    if lan_is_virtual {
        recommendations.push(
            "Выбран виртуальный/VPN-интерфейс (или не найден физический LAN). Включите физический адаптер в списке выше или отключите TUN-маршрут для локальной сети.".to_string(),
        );
    }
    if !bridge_running || !bridge_echo_ok {
        recommendations.push(
            format!("LAN-мост :{bridge_port} не отвечает локально — включите «Smart LAN Bridge» в настройках."),
        );
    } else if !bridge_lan_ok {
        recommendations.push(
            format!("Локальный порт {lan_ip}:{bridge_port} недоступен: разрешите входящие подключения для AsrX в Брандмауэре Windows / сети."),
        );
    }
    if !ffmpeg_found {
        recommendations.push(
            "ffmpeg не найден: режимы MPEG-TS и HLS будут недоступны (только прямой поток).".to_string(),
        );
    }
    if is_dlna_http && !tv_reachable {
        if cfg!(target_os = "windows") {
            recommendations.push(
                format!("ТВ не ответил на проверку. Проверьте питание/подсеть и разрешите порт :{bridge_port} (и входящий UDP :1900) в Брандмауэре Windows."),
            );
        } else if cfg!(target_os = "macos") {
            recommendations.push(
                "ТВ не ответил на проверку. На macOS проверьте разрешение «Локальная сеть» для AsrX в Системных настройках.".to_string(),
            );
        } else {
            recommendations.push(
                format!("ТВ не ответил на проверку. Убедитесь, что устройство и ТВ в одной Wi-Fi/LAN сети и порт :{bridge_port} не закрыт фаерволом."),
            );
        }
    }
    if ctrl.is_empty() {
        recommendations.push(
            "Сначала нажмите «Найти ТВ» и выберите телевизор (или подключите по IP).".to_string(),
        );
    }

    let report = DlnaSelfCheckReport {
        lan_ip: lan_ip.clone(),
        lan_preferred,
        lan_is_virtual,
        physical_ifaces,
        bridge_running,
        bridge_url,
        bridge_echo_ok: bridge_echo_ok && bridge_lan_ok,
        bridge_echo_ms,
        ffmpeg_found,
        ffmpeg_path,
        tv_reachable,
        tv_transport_state: tv_transport_state.clone(),
        protocol_caps: protocol_caps.clone(),
        recommended_mode: rec_mode.to_string(),
        recommendations,
    };

    let ms = t0.elapsed().as_millis() as u64;
    let has_tv_target = is_dlna_http || is_cast || is_kodi;
    let level = if report.bridge_echo_ok && !report.lan_is_virtual && (!has_tv_target || report.tv_reachable) {
        "ok"
    } else {
        "warn"
    };
    let caps_lbl = protocol_caps
        .as_ref()
        .map(|c| {
            if c.fetched {
                format!("sink={} mkv={} ts={} hls={}", c.supported_count, c.supports_mkv, c.supports_mpegts, c.supports_hls)
            } else {
                "no_sink".to_string()
            }
        })
        .unwrap_or_else(|| if is_cast { "cast_v2".to_string() } else if is_kodi { "kodi_rpc".to_string() } else { "skipped".to_string() });
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Smart TV",
        level,
        "Самопроверка ТВ завершена",
        &format!(
            "lan={lan_ip} (virt={lan_is_virtual}, pref={lan_preferred}) | bridge={bridge_running}/echo={bridge_echo_ok}/lan={bridge_lan_ok}({bridge_echo_ms}ms) | ffmpeg={ffmpeg_found} | tv={tv_reachable}({tv_transport_state}) | {caps_lbl} | rec={rec_mode}"
        ),
        "TV SelfCheck",
        ms,
        None,
    );
    Ok(report)
}
