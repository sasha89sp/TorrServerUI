//! IPC commands for Smart LAN Bridge (`:8091`) and DLNA Smart TV discovery/cast.

use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::dlna_cast::{cast_url_to_tv, control_tv, DlnaTvDevice};
use crate::backend::lan_bridge::LanBridgeStatus;
use crate::backend::BackendState;

#[tauri::command]
pub async fn lan_bridge_status(backend: State<'_, Arc<BackendState>>) -> Result<LanBridgeStatus, String> {
    Ok(backend.lan_bridge.status())
}

#[tauri::command]
pub async fn lan_bridge_start(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<LanBridgeStatus, String> {
    let t0 = std::time::Instant::now();
    let was_running = backend.lan_bridge.is_running();
    let dl_cfg: torrserver_core::downloads::DownloadSettings =
        crate::backend::settings_modules::load_section(&backend.userdata_dir, "downloads_settings.json", "downloads");
    let st = backend
        .lan_bridge
        .start(backend.matrix_url.clone(), backend.userdata_dir.clone(), dl_cfg.dlna_server_enabled)
        .await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "LAN-мост",
        "ok",
        if was_running {
            "Smart LAN Bridge уже запущен"
        } else {
            "Smart LAN Bridge запущен"
        },
        &st.base_url,
        "HTTP :8091 + DLNA",
        t0.elapsed().as_millis() as u64,
        None,
    );
    crate::backend::engine_restore::save_running_engines_snapshot(
        &backend.userdata_dir,
        &backend.process_mgr,
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running,
    );
    crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
    Ok(st)
}

#[tauri::command]
pub async fn lan_bridge_stop(app: AppHandle, backend: State<'_, Arc<BackendState>>) -> Result<LanBridgeStatus, String> {
    backend.lan_bridge.stop().await;
    crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
    crate::backend::engine_restore::save_running_engines_snapshot(
        &backend.userdata_dir,
        &backend.process_mgr,
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running,
    );
    Ok(backend.lan_bridge.status())
}

#[tauri::command]
pub async fn dlna_discover_tvs(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    timeout_ms: Option<u64>,
) -> Result<Vec<DlnaTvDevice>, String> {
    let t0 = std::time::Instant::now();
    let eff_timeout = timeout_ms.unwrap_or(2400);
    let all_ifaces = crate::backend::net_lan::list_lan_interfaces();
    let ifaces_str = if all_ifaces.is_empty() {
        "none".to_string()
    } else {
        all_ifaces
            .iter()
            .take(6)
            .map(|info| {
                let mut tag = String::new();
                if info.is_preferred {
                    tag.push_str("(pin)");
                } else if info.is_virtual {
                    tag.push_str("(virt)");
                }
                format!("{}{tag}", info.ip)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    match crate::backend::dlna_ssdp::discover_tvs_with_stats(
        crate::backend::dlna_cast::tv_http_client(),
        eff_timeout,
    )
    .await
    {
        Ok((devs, st)) => {
            let ms = t0.elapsed().as_millis() as u64;
            let locs_str = if st.loc_diag.is_empty() {
                String::new()
            } else {
                format!(" | loc=[{}]", st.loc_diag.join("; "))
            };
            let peers_str = if st.peer_diag.is_empty() {
                String::new()
            } else {
                format!(" | peers=[{}]", st.peer_diag.join(", "))
            };
            let noloc_str = if st.no_loc_replies > 0 {
                format!(" noloc={}", st.no_loc_replies)
            } else {
                String::new()
            };
            if devs.is_empty() {
                let mac_hint = if cfg!(target_os = "macos") {
                    " | Проверьте macOS: Системные настройки → Конфиденциальность и безопасность → Локальная сеть → AsrX"
                } else {
                    ""
                };
                emit_activity(
                    &app,
                    &backend.userdata_dir,
                    "DLNA",
                    "warn",
                    "DLNA-поиск: ТВ не найдены",
                    &format!(
                        "timeout={eff_timeout}ms | LAN={ifaces_str} | sockets={} probes={} udp={}{noloc_str} locs={} xml={}{peers_str}{locs_str}{mac_hint}",
                        st.sockets, st.probes_sent, st.udp_replies, st.locations_found, st.xml_ok
                    ),
                    "SSDP",
                    ms,
                    None,
                );
            } else {
                let names = devs
                    .iter()
                    .take(5)
                    .map(|d| format!("{} ({})", d.name, d.host_ip))
                    .collect::<Vec<_>>()
                    .join(", ");
                emit_activity(
                    &app,
                    &backend.userdata_dir,
                    "DLNA",
                    "ok",
                    &format!("DLNA-поиск: найдено {}", devs.len()),
                    &format!("LAN={ifaces_str} | {names}{peers_str}{locs_str}"),
                    "SSDP",
                    ms,
                    None,
                );
            }
            Ok(devs)
        }
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "DLNA",
                "error",
                "Ошибка DLNA-поиска",
                &format!("LAN={ifaces_str} | {err}"),
                "SSDP",
                t0.elapsed().as_millis() as u64,
                None,
            );
            Err(err)
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DlnaCastResult {
    pub mode: String,
    pub remux_active: bool,
    pub start_secs: u64,
    pub duration_secs: u64,
    pub video_transcode: bool,
    pub is_hdr: bool,
    pub tonemapped: bool,
    pub audio_plan: String,
    pub detail: String,
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn dlna_cast_url(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    media_url: String,
    title: String,
    poster_url: Option<String>,
    remux_legacy: Option<bool>,
    remux_mode: Option<String>,
    video_mode: Option<String>,
    audio_mode: Option<String>,
    encoder_mode: Option<String>,
    is_legacy_tv: Option<bool>,
    is_samsung: Option<bool>,
    start_secs: Option<u64>,
) -> Result<DlnaCastResult, String> {
    if !backend.lan_bridge.is_running() {
        let dl_cfg: torrserver_core::downloads::DownloadSettings =
            crate::backend::settings_modules::load_section(&backend.userdata_dir, "downloads_settings.json", "downloads");
        if let Err(err) = backend
            .lan_bridge
            .start(backend.matrix_url.clone(), backend.userdata_dir.clone(), dl_cfg.dlna_server_enabled)
            .await
        {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "LAN-мост",
                "warn",
                "Не удалось запустить LAN-мост перед отправкой на ТВ",
                &err,
                "DLNA AVTransport",
                0,
                None,
            );
        }
    }
    let lan_base = if backend.lan_bridge.is_running() {
        Some(backend.lan_bridge.status().base_url)
    } else {
        None
    };
    let resolved_remux_mode = remux_mode.unwrap_or_else(|| {
        if remux_legacy.unwrap_or(false) {
            "always".to_string()
        } else {
            "auto".to_string()
        }
    });
    let compat = crate::backend::dlna_cast::CastTvCompatOptions {
        remux_mode: resolved_remux_mode,
        video_mode: video_mode.unwrap_or_else(|| "auto".to_string()),
        audio_mode: audio_mode.unwrap_or_else(|| "auto".to_string()),
        encoder_mode: encoder_mode.unwrap_or_else(|| "auto".to_string()),
        is_legacy_tv: is_legacy_tv.unwrap_or(false),
        is_samsung: is_samsung.unwrap_or(false),
    };
    let t0 = std::time::Instant::now();
    let outcome = cast_url_to_tv(
        &backend.http,
        &backend.userdata_dir,
        &control_url,
        &media_url,
        &title,
        poster_url.as_deref(),
        &compat,
        lan_base.as_deref(),
        start_secs,
    )
    .await?;
    let ms = t0.elapsed().as_millis() as u64;
    let hdr_note = if outcome.video_transcode && outcome.is_hdr {
        if outcome.tonemapped {
            " · HDR10→SDR (tone-mapping)"
        } else {
            " · HDR10→SDR без tone-mapping"
        }
    } else {
        ""
    };
    let ss_note = if outcome.start_secs >= 5 {
        format!(" · ss={}s", outcome.start_secs)
    } else {
        String::new()
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Smart TV",
        if outcome.video_transcode && outcome.is_hdr && !outcome.tonemapped { "warn" } else { "ok" },
        "Отправлено на ТВ",
        &format!("{title} · {}{ss_note}{hdr_note}", outcome.detail),
        "DLNA AVTransport",
        ms,
        None,
    );
    crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
    Ok(DlnaCastResult {
        remux_active: outcome.mode != "direct",
        mode: outcome.mode,
        start_secs: outcome.start_secs,
        duration_secs: outcome.duration_secs,
        video_transcode: outcome.video_transcode,
        is_hdr: outcome.is_hdr,
        tonemapped: outcome.tonemapped,
        audio_plan: outcome.audio_plan,
        detail: outcome.detail,
    })
}

#[tauri::command]
pub async fn dlna_control_tv(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    action: String,
) -> Result<(), String> {
    let res = control_tv(&backend.http, &control_url, &action).await;
    match &res {
        Ok(()) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "ok", &format!("DLNA команда: {action}"), &control_url, "DLNA AVTransport", 0, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Smart TV", "warn", &format!("DLNA ошибка: {action}"), err, "DLNA AVTransport", 0, None),
    };
    res
}

#[tauri::command]
pub async fn dlna_get_position(
    control_url: String,
) -> Result<crate::backend::dlna_remote::DlnaPositionInfo, String> {
    crate::backend::dlna_remote::get_position_info(&control_url).await
}

#[tauri::command]
pub async fn dlna_seek(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    target_secs: u64,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = crate::backend::dlna_remote::seek_tv(&control_url, target_secs).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(attempts) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "DLNA Seek",
            &if *attempts > 1 {
                format!("→ {target_secs}s (попытка {attempts}, {ms} мс)")
            } else {
                format!("→ {target_secs}s ({ms} мс)")
            },
            "DLNA AVTransport",
            ms,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "DLNA Seek ошибка",
            &format!("{target_secs}s: {err}"),
            "DLNA AVTransport",
            ms,
            None,
        ),
    };
    res.map(|_| ())
}

#[tauri::command]
pub async fn dlna_get_volume(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    rendering_control_url: String,
) -> Result<crate::backend::dlna_remote::DlnaVolumeInfo, String> {
    let info = crate::backend::dlna_remote::get_volume(&rendering_control_url).await;
    if !info.supported {
        static VOL_UNSUPP_LOGGED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>> = std::sync::OnceLock::new();
        let key = if rendering_control_url.trim().is_empty() {
            "<empty>".to_string()
        } else {
            rendering_control_url.trim().to_string()
        };
        let should_log = {
            let map = VOL_UNSUPP_LOGGED.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
            if let Ok(mut g) = map.lock() {
                let stale = g
                    .get(&key)
                    .map(|at| at.elapsed() >= std::time::Duration::from_secs(600))
                    .unwrap_or(true);
                if stale {
                    g.insert(key.clone(), std::time::Instant::now());
                }
                stale
            } else {
                false
            }
        };
        if should_log {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Smart TV",
                "info",
                "DLNA GetVolume недоступен",
                &format!("url={key}"),
                "DLNA RenderingControl",
                0,
                None,
            );
        }
    }
    Ok(info)
}

#[tauri::command]
pub async fn dlna_set_volume(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    rendering_control_url: String,
    volume: u8,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = crate::backend::dlna_remote::set_volume(&rendering_control_url, volume).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(()) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "DLNA SetVolume",
            &format!("vol={volume}% · url={rendering_control_url}"),
            "DLNA RenderingControl",
            ms,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "DLNA SetVolume ошибка",
            &format!("vol={volume}% · url={rendering_control_url} · {err}"),
            "DLNA RenderingControl",
            ms,
            None,
        ),
    };
    res
}

#[tauri::command]
pub async fn dlna_set_mute(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    rendering_control_url: String,
    muted: bool,
) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let res = crate::backend::dlna_remote::set_mute(&rendering_control_url, muted).await;
    let ms = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(()) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "DLNA SetMute",
            &format!("muted={muted} · url={rendering_control_url}"),
            "DLNA RenderingControl",
            ms,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "warn",
            "DLNA SetMute ошибка",
            &format!("muted={muted} · url={rendering_control_url} · {err}"),
            "DLNA RenderingControl",
            ms,
            None,
        ),
    };
    res
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn dlna_recast_remux(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    control_url: String,
    media_url: String,
    title: String,
    poster_url: Option<String>,
    seek_secs: u64,
    audio_idx: usize,
    audio_codec: Option<String>,
    sub_idx: Option<usize>,
    sub_codec: Option<String>,
    aspect_mode: String,
    video_h264: Option<bool>,
    audio_mode: Option<String>,
    encoder_mode: Option<String>,
    is_samsung: Option<bool>,
    is_hdr: Option<bool>,
) -> Result<String, String> {
    if !backend.lan_bridge.is_running() {
        let dl_cfg: torrserver_core::downloads::DownloadSettings =
            crate::backend::settings_modules::load_section(&backend.userdata_dir, "downloads_settings.json", "downloads");
        backend
            .lan_bridge
            .start(backend.matrix_url.clone(), backend.userdata_dir.clone(), dl_cfg.dlna_server_enabled)
            .await
            .map_err(|e| format!("LAN-мост для DLNA remux не запущен: {e}"))?;
    }
    let lan_base = backend.lan_bridge.status().base_url;
    let samsung_flag = is_samsung.unwrap_or(false);
    let safe_amode = crate::backend::tv_remux_video::parse_audio_mode(audio_mode.as_deref().unwrap_or("auto"));
    let safe_enc = crate::backend::tv_remux_video::parse_encoder_mode(encoder_mode.as_deref().unwrap_or("auto"));
    let h264_flag = video_h264.unwrap_or(false);
    let hdr_flag = is_hdr.unwrap_or(false);
    let tonemap_hdr = if h264_flag && hdr_flag {
        if let Some((bin, _)) = crate::backend::sidecars::find_binary_on_disk(&backend.userdata_dir, &["ffmpeg.exe", "ffmpeg"]) {
            tokio::task::spawn_blocking(move || crate::backend::tv_remux_video::supports_hdr_tonemap(&bin))
                .await
                .unwrap_or(false)
        } else {
            false
        }
    } else {
        false
    };
    let sub_mode = match (sub_idx, sub_codec.as_deref()) {
        (None, _) => "off(-sn)",
        (Some(_), Some(c)) if {
            let low = c.trim().to_ascii_lowercase();
            low.starts_with("dvb_subtitle") || low.starts_with("dvbsub")
        } => "dvb_copy",
        (Some(_), Some(c)) if crate::backend::tv_remux::is_image_subtitle_codec(c) => "image_sub_skip",
        (Some(_), _) if samsung_flag => "srt_caption",
        (Some(_), _) => "sn_non_samsung",
    };
    let audio_plan = crate::backend::tv_remux_video::decide_audio_plan(
        audio_codec.as_deref().unwrap_or(""),
        safe_amode,
        samsung_flag,
    );
    let res = crate::backend::dlna_remote::recast_with_remux(
        &control_url,
        &lan_base,
        &media_url,
        &title,
        poster_url.as_deref(),
        seek_secs,
        audio_idx,
        audio_codec.as_deref(),
        sub_idx,
        sub_codec.as_deref(),
        &aspect_mode,
        h264_flag,
        safe_amode,
        safe_enc,
        samsung_flag,
        tonemap_hdr,
    )
    .await;
    match &res {
        Ok(_url) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "ok",
            "DLNA переключение потока (remux)",
            &format!(
                "{title} · ss={seek_secs}s · vh264={h264_flag} · enc={safe_enc} · audio={audio_idx}({}→{audio_plan}) · sub={sub_idx:?}({}→{sub_mode}) · samsung={samsung_flag} · aspect={aspect_mode}",
                audio_codec.as_deref().unwrap_or("-"),
                sub_codec.as_deref().unwrap_or("-"),
            ),
            "TV Remux",
            0,
            None,
        ),
        Err(err) => emit_activity(
            &app,
            &backend.userdata_dir,
            "Smart TV",
            "error",
            "Ошибка DLNA remux",
            err,
            "TV Remux",
            0,
            None,
        ),
    };
    crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
    res
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LampaTvPrefs {
    #[serde(default)]
    pub lampa_playlist_id: String,
    #[serde(default = "default_seeds_refresh_minutes")]
    pub seeds_refresh_minutes: u32,
    #[serde(default)]
    pub lampa_sort_col: String,
    #[serde(default = "default_true")]
    pub lampa_sort_desc: bool,
    #[serde(default)]
    pub playlist_sort_dirs: std::collections::HashMap<String, bool>,
}

fn default_seeds_refresh_minutes() -> u32 {
    60
}

fn default_true() -> bool {
    true
}

impl Default for LampaTvPrefs {
    fn default() -> Self {
        Self {
            lampa_playlist_id: String::new(),
            seeds_refresh_minutes: 60,
            lampa_sort_col: String::new(),
            lampa_sort_desc: true,
            playlist_sort_dirs: std::collections::HashMap::new(),
        }
    }
}

impl LampaTvPrefs {
    pub fn default_for_new_user() -> Self {
        Self {
            lampa_playlist_id: crate::backend::db_playlists::PLAYLIST_FAVORITES_ID.to_string(),
            ..Self::default()
        }
    }
}

#[tauri::command]
pub fn load_lampa_tv_prefs(backend: State<'_, Arc<BackendState>>) -> LampaTvPrefs {
    let path = backend.userdata_dir.join("lampa_tv_prefs.json");
    if !path.exists() {
        return LampaTvPrefs::default_for_new_user();
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<LampaTvPrefs>(&raw).ok())
        .unwrap_or_else(LampaTvPrefs::default_for_new_user)
}

#[tauri::command]
pub fn save_lampa_tv_prefs(
    backend: State<'_, Arc<BackendState>>,
    prefs: LampaTvPrefs,
) -> Result<(), String> {
    let path = backend.userdata_dir.join("lampa_tv_prefs.json");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, data.as_bytes()).map_err(|e| e.to_string())?;
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct SeedQueryItem {
    pub infohash: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SeedCacheEntry {
    pub seeds: u64,
    pub leechers: u64,
    pub peers: u64,
    pub updated_at: i64,
}

#[tauri::command]
pub async fn refresh_torrent_seeds(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    items: Vec<SeedQueryItem>,
) -> Result<std::collections::HashMap<String, SeedCacheEntry>, String> {
    let t0 = std::time::Instant::now();
    let matrix_url = backend.matrix_url.read().await.clone();
    let search_cfg = crate::commands_media::build_search_run_config(&backend, None, matrix_url.clone());
    let route_lbl = match (search_cfg.vpn_proxy.is_some(), search_cfg.tor_proxy.is_some()) {
        (true, true) => "AWG+Tor",
        (true, false) => "AWG",
        (false, true) => "Tor",
        (false, false) => "Прямое",
    };
    let now = chrono::Utc::now().timestamp();
    let mut out = std::collections::HashMap::new();
    let total_req = items.len().min(20);
    let mut found_cnt = 0usize;
    let mut not_found_cnt = 0usize;
    let mut skipped_raw_hash_cnt = 0usize;
    let mut fallback_search_cnt = 0usize;
    let mut fallback_timeout_cnt = 0usize;

    let sem = Arc::new(tokio::sync::Semaphore::new(4));
    let mut join_set = tokio::task::JoinSet::new();

    for item in items.into_iter().take(20) {
        let hash = item.infohash.trim().to_lowercase();
        if hash.is_empty() {
            continue;
        }
        let http = backend.http.clone();
        let mtx = matrix_url.clone();
        let cfg = search_cfg.clone();
        let sem_c = sem.clone();
        let title = item.title.trim().to_string();

        join_set.spawn(async move {
            let _permit = sem_c.acquire().await;
            let mut seeds = 0u64;
            let mut leechers = 0u64;
            let mut found = false;
            let mut skipped_raw = false;
            let mut did_search = false;
            let mut timed_out = false;

            if let Ok(info) = crate::backend::matrix::get_torrent_info(&http, &mtx, &hash).await {
                let s = info
                    .get("connected_seeders")
                    .or_else(|| info.get("seeders"))
                    .or_else(|| info.get("seeds"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let p = info
                    .get("peers")
                    .or_else(|| info.get("active_peers"))
                    .or_else(|| info.get("total_peers"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let l = info
                    .get("leechers")
                    .and_then(|v| v.as_u64())
                    .unwrap_or_else(|| p.saturating_sub(s));
                if s > 0 {
                    seeds = s;
                    leechers = l;
                    found = true;
                }
            }

            let is_raw_hash_title = title.to_ascii_lowercase().starts_with("infohash:")
                || ((title.len() == 32 || title.len() == 40)
                    && title.bytes().all(|b| b.is_ascii_hexdigit()));
            if !found && is_raw_hash_title {
                skipped_raw = true;
            } else if !found && !title.is_empty() {
                did_search = true;
                let (cleaned, _) = torrserver_core::clean_media_title(&title);
                let q = if cleaned.chars().count() >= 3 {
                    cleaned.as_str()
                } else {
                    title.as_str()
                };
                match tokio::time::timeout(
                    std::time::Duration::from_secs(4),
                    crate::backend::search::run_search_full(&http, q, &cfg),
                )
                .await
                {
                    Ok(Ok((results, _))) => {
                        let exact = results.iter().find(|r| {
                            r.get("infohash")
                                .or_else(|| r.get("hash"))
                                .and_then(|v| v.as_str())
                                .map(|h| h.eq_ignore_ascii_case(&hash))
                                .unwrap_or(false)
                        });
                        if let Some(p) = exact {
                            let s = p
                                .get("seeds")
                                .or_else(|| p.get("seeders"))
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            let l = p
                                .get("leechers")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            seeds = s;
                            leechers = l;
                            found = true;
                        }
                    }
                    Err(_) => {
                        timed_out = true;
                    }
                    _ => {}
                }
            }

            (hash, seeds, leechers, found, skipped_raw, did_search, timed_out)
        });
    }

    while let Some(Ok((hash, seeds, leechers, found, skipped_raw, did_search, timed_out))) = join_set.join_next().await {
        if skipped_raw {
            skipped_raw_hash_cnt += 1;
        }
        if did_search {
            fallback_search_cnt += 1;
        }
        if timed_out {
            fallback_timeout_cnt += 1;
        }
        if found {
            found_cnt += 1;
            let _ = backend.db.upsert_seeds_cache(&hash, seeds, leechers);
            out.insert(
                hash,
                SeedCacheEntry {
                    seeds,
                    leechers,
                    peers: seeds + leechers,
                    updated_at: now,
                },
            );
        } else if !timed_out && !skipped_raw {
            not_found_cnt += 1;
        }
    }

    let elapsed_ms = t0.elapsed().as_millis() as u64;
    if skipped_raw_hash_cnt > 0 || fallback_timeout_cnt > 0 || not_found_cnt > 0 || elapsed_ms >= 800 {
        emit_activity(
            &app,
            &backend.userdata_dir,
            "Торренты",
            if fallback_timeout_cnt > 0 { "warn" } else { "ok" },
            "Обновление сидов (пакет)",
            &format!(
                "Обработано {total_req}: найдено={found_cnt}, не найдено={not_found_cnt}, пропущено infohash={skipped_raw_hash_cnt}, поиск={fallback_search_cnt}, таймауты={fallback_timeout_cnt}, сеть={route_lbl} ({elapsed_ms} мс)"
            ),
            "SeedRefresh",
            elapsed_ms,
            None,
        );
    }

    Ok(out)
}

#[tauri::command]
pub async fn lan_list_interfaces(
    refresh: Option<bool>,
) -> Result<Vec<crate::backend::net_lan::LanInterfaceInfo>, String> {
    let do_refresh = refresh.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        if do_refresh {
            crate::backend::net_lan::refresh_all_lan_interfaces()
        } else {
            crate::backend::net_lan::list_lan_interfaces()
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn lan_set_preferred_ip(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    ip: Option<String>,
) -> Result<Option<String>, String> {
    let saved = crate::backend::net_lan::set_preferred_lan_ip(&backend.userdata_dir, ip.as_deref())?;
    let label = saved.as_deref().unwrap_or("Авто (физический LAN)");
    emit_activity(
        &app,
        &backend.userdata_dir,
        "LAN-мост",
        "ok",
        "Адаптер LAN для ТВ обновлён",
        &format!("preferred_lan_ip={label}"),
        "LAN NIC",
        0,
        None,
    );
    Ok(saved)
}
