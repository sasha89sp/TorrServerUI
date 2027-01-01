//! Stage 3 media, MatriX, search, SQLite library, and P2P community IPC commands.

use std::sync::Arc;
use std::time::Instant;

use serde_json::{json, Value};
use tauri::{AppHandle, State};

use crate::backend::activity::emit_activity;
use crate::backend::db::P2pMessageRecord;
use crate::backend::matrix::{
    add_torrent, build_stream_url, list_torrents, probe_matrix, remove_torrent, sample_telemetry,
    LiveTelemetryPayload, MatrixProbeResult,
};
use crate::backend::BackendState;

#[tauri::command]
pub async fn get_live_telemetry(
    backend: State<'_, Arc<BackendState>>,
) -> Result<LiveTelemetryPayload, String> {
    Ok(sample_telemetry(&backend).await)
}

#[tauri::command]
pub async fn get_p2p_traffic_details(
    backend: State<'_, Arc<BackendState>>,
) -> Result<crate::backend::p2p_traffic_monitor::P2pTrafficDetailsPayload, String> {
    Ok(crate::backend::p2p_traffic_monitor::build_details_payload(&backend).await)
}

#[tauri::command]
pub fn reset_p2p_traffic_stats(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    reset_all: Option<bool>,
) -> Result<(), String> {
    crate::backend::p2p_traffic_monitor::reset_stats(
        Some(&app),
        &backend.userdata_dir,
        reset_all.unwrap_or(false),
    )
}

#[tauri::command]
pub async fn probe_matrix_engine(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    url: Option<String>,
) -> Result<MatrixProbeResult, String> {
    let target = url
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| backend.resolve_matrix_url_now());
    if target.starts_with("http://") || target.starts_with("https://") {
        *backend.matrix_url.write().await = target.clone();
    }
    let res = probe_matrix(&backend.http, &target).await;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "MatriX",
        if res.online { "ok" } else { "warn" },
        "Проверка движка MatriX",
        &if res.online {
            format!("Online ({}) · {} мс · раздач: {}", res.version, res.ping_ms, res.active_torrents)
        } else {
            format!("Недоступен: {}", res.error.clone().unwrap_or_default())
        },
        &res.url,
        res.ping_ms,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn list_matrix_torrents(
    backend: State<'_, Arc<BackendState>>,
) -> Result<Vec<Value>, String> {
    let url = backend.matrix_url.read().await.clone();
    let mut rows = list_torrents(&backend.http, &url).await?;
    let states = backend.db.get_media_states_map().unwrap_or_else(|_| json!({}));
    let seeds_cache = backend.db.get_seeds_cache_map().unwrap_or_default();
    let link_dates = backend.db.list_playlist_link_dates();
    let states_map = states.as_object();
    for row in &mut rows {
        if let Some(hash) = row.get("infohash").and_then(|v| v.as_str()).map(|s| s.to_lowercase()) {
            if let Some(obj) = row.as_object_mut() {
                if let Some(&added_ts) = link_dates.get(&hash) {
                    if added_ts > 0 {
                        let added_ms = if added_ts > 10_000_000_000 {
                            added_ts
                        } else {
                            added_ts.saturating_mul(1000)
                        };
                        obj.insert("date_ts".to_string(), json!(added_ms));
                    }
                }
                if let Some(st) = states_map.and_then(|m| m.get(&hash)).and_then(|v| v.as_object()) {
                    for k in ["in_lib", "watched", "liked", "opens", "note"] {
                        if let Some(val) = st.get(k) {
                            obj.insert(k.to_string(), val.clone());
                        }
                    }
                }
                let live_seeds = obj.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
                if let Some(&(cs, cl, updated_at)) = seeds_cache.get(&hash) {
                    obj.insert("seeds_updated_at".to_string(), json!(updated_at));
                    if live_seeds == 0 && (cs > 0 || cl > 0) {
                        obj.insert("seeds".to_string(), json!(cs));
                        obj.insert("leechers".to_string(), json!(cl));
                        obj.insert("peers".to_string(), json!(cs + cl));
                    }
                }
            }
        }
    }
    Ok(rows)
}

#[tauri::command]
pub async fn add_matrix_torrent(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    link: String,
    title: Option<String>,
    category: Option<String>,
) -> Result<Value, String> {
    let t0 = Instant::now();
    let _ = crate::backend::matrix_ensure::ensure_matrix_running(
        &app,
        &backend,
        &format!("add:{}", title.as_deref().unwrap_or("torrent")),
    )
    .await?;
    let url = backend.matrix_url.read().await.clone();
    let trimmed_link = link.trim();
    let eff_link = if let Some(norm) = torrserver_core::normalize_magnet_or_hash(trimmed_link) {
        if norm.to_ascii_lowercase().starts_with("magnet:")
            && !norm.to_ascii_lowercase().contains("&tr=")
        {
            if let Some(h) = torrserver_core::extract_infohash_from_magnet(&norm) {
                torrserver_core::build_magnet_with_trackers(&h, title.as_deref().unwrap_or(""))
            } else {
                norm
            }
        } else {
            norm
        }
    } else {
        trimmed_link.to_string()
    };
    let row = add_torrent(
        &backend.http,
        &url,
        &eff_link,
        title.as_deref().unwrap_or(""),
        "",
        category.as_deref().unwrap_or("Мой"),
    )
    .await?;
    let hash = row.get("infohash").and_then(|v| v.as_str()).unwrap_or("");
    let rtitle = row.get("title").and_then(|v| v.as_str()).unwrap_or("Раздача");
    let _ = backend.db.record_history(hash, rtitle, &row);
    emit_activity(
        &app,
        &backend.userdata_dir,
        "MatriX",
        "ok",
        "Добавлена раздача",
        &format!("Добавлено в MatriX: {rtitle}"),
        "MatriX API",
        t0.elapsed().as_millis() as u64,
        None,
    );
    Ok(row)
}

#[tauri::command]
pub async fn remove_matrix_torrent(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
) -> Result<(), String> {
    let url = backend.matrix_url.read().await.clone();
    remove_torrent(&backend.http, &url, &infohash).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "MatriX",
        "ok",
        "Удалена раздача",
        &format!("Удалено из MatriX: {infohash}"),
        "MatriX API",
        10,
        None,
    );
    Ok(())
}

#[tauri::command]
pub async fn get_matrix_stream_url(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    file_index: Option<usize>,
) -> Result<String, String> {
    let url = backend.matrix_url.read().await.clone();
    Ok(build_stream_url(&url, &infohash, file_index.unwrap_or(1)))
}

#[tauri::command]
pub async fn get_matrix_torrent_info(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
) -> Result<Value, String> {
    let url = backend.matrix_url.read().await.clone();
    let mut row = crate::backend::matrix::get_torrent_info(&backend.http, &url, &infohash).await?;
    let states = backend.db.get_media_states_map().unwrap_or_else(|_| json!({}));
    if let Some(st) = states
        .as_object()
        .and_then(|m| m.get(&infohash.trim().to_lowercase()))
        .and_then(|v| v.as_object())
    {
        if let Some(obj) = row.as_object_mut() {
            for k in ["in_lib", "watched", "liked", "opens", "note"] {
                if let Some(val) = st.get(k) {
                    obj.insert(k.to_string(), val.clone());
                }
            }
        }
    }
    Ok(row)
}

#[tauri::command]
pub async fn inspect_torrent_files(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    allow_cache: Option<bool>,
    topic_url: Option<String>,
) -> Result<Value, String> {
    let t0 = Instant::now();
    let hash = infohash.trim().to_lowercase();
    if hash.len() < 32 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(json!({ "files": [], "source": "invalid_hash" }));
    }

    // 1. Fast read-only probe via MatriX `action: "get"` (never adds to library).
    let mtx_url = backend.matrix_url.read().await.clone();
    if !mtx_url.trim().is_empty() {
        if let Ok(Ok(row)) = tokio::time::timeout(
            std::time::Duration::from_millis(1200),
            crate::backend::matrix::get_torrent_info(&backend.http, &mtx_url, &hash),
        )
        .await
        {
            let files: Vec<String> = row
                .get("files")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(String::from)).filter(|s| !s.trim().is_empty()).collect())
                .unwrap_or_default();
            if !files.is_empty() {
                let mtype = row.get("type").and_then(|v| v.as_str()).unwrap_or("");
                emit_activity(
                    &app,
                    &backend.userdata_dir,
                    "Фильмы",
                    "ok",
                    "Список файлов (авто)",
                    &format!("{} → {} файлов (MatriX)", &hash[..8], files.len()),
                    "FilesProbe",
                    t0.elapsed().as_millis() as u64,
                    None,
                );
                return Ok(json!({ "files": files, "source": "matrix", "media_type": mtype }));
            }
        }
    }

    // 2. Direct RuTor `.torrent` download + public cache lookup (zero MatriX pollution).
    if allow_cache.unwrap_or(true) {
        let t_url = topic_url.as_deref().unwrap_or("").trim();
        let miss_cache = {
            use std::collections::HashMap;
            use std::sync::{Mutex, OnceLock};
            static CACHE: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
            CACHE.get_or_init(|| Mutex::new(HashMap::new()))
        };
        if t_url.is_empty() {
            if let Ok(guard) = miss_cache.lock() {
                if let Some(at) = guard.get(&hash) {
                    if at.elapsed() < std::time::Duration::from_secs(15 * 60) {
                        return Ok(json!({ "files": [], "source": "miss_cached" }));
                    }
                }
            }
        }
        let (clients, _) = crate::backend::hum_ytm::resolve_module_clients(
            &backend.userdata_dir,
            &backend.process_mgr,
            &backend.http,
            "search",
            "https://rutor.info",
        );
        let fetched = if !t_url.is_empty() {
            crate::backend::playlist_restore::fetch_rutor_direct_torrent_bytes(&clients, t_url).await
        } else {
            None
        };
        let fetched = match fetched {
            Some(hit) => Some(hit),
            None => tokio::time::timeout(
                std::time::Duration::from_millis(if t_url.is_empty() { 2500 } else { 5000 }),
                crate::backend::playlist_restore::fetch_torrent_cache_bytes(&clients, &hash),
            )
            .await
            .ok()
            .flatten(),
        };
        if let Some((bytes, client_lbl, src_name)) = fetched {
            if let Some(parsed) = crate::backend::torrent_bencode::parse_torrent_bytes(&bytes) {
                if !parsed.files.is_empty() {
                    emit_activity(
                        &app,
                        &backend.userdata_dir,
                        "Фильмы",
                        "ok",
                        "Список файлов (авто)",
                        &format!("{} → {} файлов ({src_name}/{client_lbl})", &hash[..8], parsed.files.len()),
                        "FilesProbe",
                        t0.elapsed().as_millis() as u64,
                        None,
                    );
                    return Ok(json!({
                        "files": parsed.files,
                        "source": format!("{src_name}/{client_lbl}"),
                        "media_type": parsed.media_type,
                    }));
                }
            }
        }
        if t_url.is_empty() {
            if let Ok(mut guard) = miss_cache.lock() {
                if guard.len() > 1000 {
                    guard.retain(|_, at| at.elapsed() < std::time::Duration::from_secs(30 * 60));
                }
                guard.insert(hash.clone(), Instant::now());
            }
        }
        let elapsed_ms = t0.elapsed().as_millis() as u64;
        if elapsed_ms >= 3000 {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Фильмы",
                "warn",
                "Список файлов не найден",
                &format!("{} → empty (topic={})", &hash[..8], if t_url.is_empty() { "нет" } else { "да" }),
                "FilesProbe",
                elapsed_ms,
                None,
            );
        }
    }

    Ok(json!({ "files": [], "source": "empty" }))
}

pub(crate) fn build_search_run_config(
    backend: &BackendState,
    mirror_override: Option<String>,
    matrix_url: String,
) -> crate::backend::search::SearchRunConfig {
    let sc: torrserver_core::settings::SearchSettings = crate::backend::settings_modules::load_section(
        &backend.userdata_dir,
        "search_settings.json",
        "search",
    );
    let keys_json = std::fs::read_to_string(backend.userdata_dir.join("search_keys.local.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    let api_key = keys_json
        .as_ref()
        .and_then(|v| v.get("jacred_api_key").and_then(|k| k.as_str()).map(String::from))
        .unwrap_or_default();
    let rutracker_cookie = keys_json
        .as_ref()
        .and_then(|v| v.get("rutracker_cookie").and_then(|k| k.as_str()).map(String::from))
        .unwrap_or_default();
    let search_vpn_mode = crate::backend::module_vpn::load_module_vpn_mode(&backend.userdata_dir, "search");
    let (vpn_proxy, tor_proxy) = if search_vpn_mode == "direct" {
        (None, None)
    } else {
        crate::backend::search_smart::resolve_active_proxies(
            &backend.userdata_dir,
            &backend.process_mgr,
            &sc.rutracker_proxy,
        )
    };
    let jacred_url = mirror_override
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or(sc.jacred_url);
    crate::backend::search::SearchRunConfig {
        rutor_url: sc.rutor_url,
        rutracker_url: sc.rutracker_url,
        rutracker_cookie,
        jacred_url,
        enable_rutor: sc.enable_rutor,
        enable_rutracker: sc.enable_rutracker,
        enable_jacred: sc.enable_jacred,
        api_key,
        matrix_url,
        vpn_proxy,
        tor_proxy,
        vpn_mode: search_vpn_mode,
    }
}

#[tauri::command]
pub async fn search_torrents(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    query: String,
    mirror: Option<String>,
    preset: Option<String>,
    options: Option<crate::backend::search_rutor::SearchQueryOptions>,
) -> Result<Vec<Value>, String> {
    let t0 = Instant::now();
    let matrix_url = backend.matrix_url.read().await.clone();
    let cfg = build_search_run_config(&backend, mirror, matrix_url);
    let active_preset = preset.unwrap_or_else(|| "movies".to_string());
    let raw_opts = options.unwrap_or_default();
    let eff_opts = crate::backend::search_query_opts::resolve_effective_search_opts(&query, &raw_opts);
    let opts_note = if eff_opts.is_default() {
        String::new()
    } else {
        format!(" | {}", eff_opts.diag_summary())
    };
    let res = crate::backend::search_presets::run_search_with_preset_opts(
        &backend,
        &query,
        &cfg,
        &active_preset,
        &eff_opts,
    )
    .await;
    match res {
        Ok((rows, source)) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Поиск",
                "ok",
                &format!("Поиск [{active_preset}]"),
                &format!("«{query}» — найдено {}{opts_note}", rows.len()),
                &source,
                t0.elapsed().as_millis() as u64,
                None,
            );
            Ok(rows)
        }
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Поиск",
                "warn",
                &format!("Поиск [{active_preset}]"),
                &format!("Ошибка поиска «{query}»: {err}{opts_note}"),
                "RuTor / JacRed / Музыка",
                t0.elapsed().as_millis() as u64,
                None,
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn fetch_top24(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    period: Option<String>,
) -> Result<Vec<Value>, String> {
    let t0 = Instant::now();
    let matrix_url = backend.matrix_url.read().await.clone();
    let cfg = build_search_run_config(&backend, None, matrix_url);
    let period_val = period.unwrap_or_else(|| "24h".to_string());
    let res = crate::backend::search::fetch_top24_full(&backend.http, &period_val, &cfg).await;
    match res {
        Ok((rows, source)) => {
            let status = if source.contains("fallback:") { "warn" } else { "ok" };
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Топ",
                status,
                &format!("RuTor Топ ({period_val})"),
                &format!("Загружено записей: {}", rows.len()),
                &source,
                t0.elapsed().as_millis() as u64,
                None,
            );
            Ok(rows)
        }
        Err(err) => {
            emit_activity(
                &app,
                &backend.userdata_dir,
                "Топ",
                "warn",
                &format!("RuTor Топ ({period_val})"),
                &err,
                "RuTor / JacRed",
                t0.elapsed().as_millis() as u64,
                None,
            );
            Err(err)
        }
    }
}

#[tauri::command]
pub fn upsert_media_note(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    note: String,
) -> Result<(), String> {
    backend.db.upsert_note(&infohash, &note)
}

#[tauri::command]
pub fn toggle_media_flag(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    field: String,
    value: bool,
) -> Result<(), String> {
    backend.db.toggle_flag(&infohash, &field, value)
}

#[tauri::command]
pub fn get_media_states_map(
    backend: State<'_, Arc<BackendState>>,
) -> Result<Value, String> {
    backend.db.get_media_states_map()
}

#[tauri::command]
pub fn list_history_rows(
    backend: State<'_, Arc<BackendState>>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    backend.db.list_history(limit.unwrap_or(100))
}

#[tauri::command]
pub fn clear_history_rows(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<(), String> {
    backend.db.clear_history()?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "История",
        "ok",
        "Очистка истории просмотров",
        "Таблица asrx_history очищена, счётчики запусков сброшены",
        "SQLite WAL",
        3,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn record_history_play(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
    title: String,
    payload: Value,
) -> Result<(), String> {
    let h = infohash.trim();
    if h.is_empty() {
        return Ok(());
    }
    backend.db.record_history(h, title.trim(), &payload)
}

#[tauri::command]
pub fn remove_history_row(
    backend: State<'_, Arc<BackendState>>,
    infohash: String,
) -> Result<(), String> {
    let h = infohash.trim();
    if h.is_empty() {
        return Ok(());
    }
    backend.db.remove_history_item(h)
}

#[tauri::command]
pub fn get_p2p_messages(
    backend: State<'_, Arc<BackendState>>,
    room: Option<String>,
) -> Result<Vec<P2pMessageRecord>, String> {
    backend.db.list_p2p_messages(room.as_deref())
}

#[tauri::command]
pub fn post_p2p_message(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    room: String,
    author: String,
    text: String,
) -> Result<P2pMessageRecord, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Сообщение пустое".to_string());
    }
    let rec = backend.db.insert_p2p_message(&room, &author, trimmed)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "P2P",
        "ok",
        "Сообщение в сообщество",
        &format!("#{room}: {trimmed}"),
        "SQLite WAL",
        4,
        None,
    );
    Ok(rec)
}
