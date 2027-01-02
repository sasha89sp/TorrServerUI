//! Axum routes for Lampa (`lampa-sync.js`, `POST /torrents`), MSX (`/msx/*`),
//! playback sync (`/api/playback-position`, `/viewed`), browser bar API, poster proxy, and DLNA DMS (`/dlna/*`).

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use axum::body::to_bytes;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;
use std::sync::OnceLock;
use torrserver_core::percent_encode_basic;

use crate::backend::lan_axum_helpers::{
    cors_json_response, parsed_req_from_axum, simple_no_cache_response, simple_response,
};
use crate::backend::lan_bridge::LanBridgeShared;
use crate::backend::lan_bridge_http::{build_offline_url, collect_offline_media};

const MAX_API_BODY: usize = 2 * 1024 * 1024;

pub async fn dlna_handler(
    State(state): State<LanBridgeShared>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let head_only = parts.method == Method::HEAD;
    let body_bytes = to_bytes(body, MAX_API_BODY).await.unwrap_or_default().to_vec();
    let parsed = parsed_req_from_axum(&parts.method, &parts.uri, &parts.headers, body_bytes);
    let ip = crate::backend::net_lan::detect_lan_ip_fast();
    let port = state.port.load(Ordering::Relaxed);
    let dlna_on = state.dlna_enabled.load(Ordering::Relaxed);
    let mtx = state.matrix_url.read().await.clone();
    crate::backend::dlna_server::handle_dlna_request(
        &state.http,
        &mtx,
        &state.userdata_dir,
        &ip,
        port,
        dlna_on,
        &parsed,
        head_only,
    )
    .await
}

pub async fn lampa_sync_js_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let head_only = method == Method::HEAD;
    let peer_ip = addr.ip().to_string();
    let req = parsed_req_from_axum(&method, &uri, &headers, Vec::new());
    let smart_prefs = crate::backend::smart_prefs::load_smart_prefs(&state.userdata_dir);
    let sort_ctx = crate::backend::lan_bridge_sort::load_lampa_sort_context(&state.userdata_dir);
    crate::backend::lan_bridge_playback::log_lampa_plugin_fetch(
        &state.userdata_dir,
        &peer_ip,
        &req,
        smart_prefs.publish_lampa,
    );
    if !smart_prefs.publish_lampa {
        return simple_no_cache_response(
            StatusCode::FORBIDDEN,
            "text/plain; charset=utf-8",
            "Публикация плейлистов в Lampa отключена в настройках".as_bytes().to_vec(),
            head_only,
        );
    }
    let meta = serde_json::json!({
        "base": state.base_url(),
        "playlistId": sort_ctx.playlist_id,
        "sortMode": sort_ctx.sort_mode,
        "sortDesc": sort_ctx.sort_desc,
    });
    let js = crate::backend::lan_bridge_playback::build_lampa_sync_js(&meta);
    simple_no_cache_response(
        StatusCode::OK,
        "application/javascript; charset=utf-8",
        js.into_bytes(),
        head_only,
    )
}

pub async fn torrents_post_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let peer_ip = addr.ip().to_string();
    let ua_owned = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let ud_clone = state.userdata_dir.clone();
    let ip_clone = peer_ip.clone();
    tokio::task::spawn_blocking(move || {
        crate::backend::lan_bridge_playback::note_lampa_torrents_client(&ud_clone, &ip_clone, &ua_owned);
    });
    let smart_prefs = crate::backend::smart_prefs::load_smart_prefs(&state.userdata_dir);
    if !smart_prefs.publish_lampa {
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "warn",
            "Lampa: POST /torrents отклонён (publish_lampa выкл)",
            &format!("peer={peer_ip}"),
            None,
        );
        return cors_json_response(StatusCode::FORBIDDEN, b"[]".to_vec(), false);
    }
    let sort_ctx = crate::backend::lan_bridge_sort::load_lampa_sort_context(&state.userdata_dir);
    let req_body = std::str::from_utf8(&body).unwrap_or("{\"action\":\"list\"}");
    let mtx = state.matrix_url.read().await.clone();
    let list_url = format!("{}/torrents", mtx.trim_end_matches('/'));
    let parsed_body: serde_json::Value =
        serde_json::from_str(req_body).unwrap_or_else(|_| serde_json::json!({ "action": "list" }));
    let action = parsed_body.get("action").and_then(|v| v.as_str()).unwrap_or("list");
    let is_list = action == "list";
    let is_read_or_play = matches!(action, "list" | "get" | "stat" | "preload");
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if !is_read_or_play && !crate::backend::lan_security::is_trusted_lan_origin(origin) {
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "warn",
            "Lampa: запрос /torrents отклонён (403 Origin)",
            &format!("action={action} · peer={peer_ip} · origin={}", origin.unwrap_or("-")),
            None,
        );
        return cors_json_response(
            StatusCode::FORBIDDEN,
            br#"{"error":"Forbidden cross-origin mutation"}"#.to_vec(),
            false,
        );
    }
    let _ = crate::backend::matrix_ensure::ensure_matrix_for_lan_request(
        &state.userdata_dir,
        &format!("lampa_torrents:{action}"),
    )
    .await;
    match state.http.post(&list_url).json(&parsed_body).send().await {
        Ok(resp) => {
            let code = resp.status();
            let status = StatusCode::from_u16(code.as_u16()).unwrap_or(StatusCode::OK);
            if code.as_u16() >= 400 {
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "warn",
                    "Lampa: MatriX вернул ошибку на /torrents",
                    &format!("action={action} · HTTP {} · peer={peer_ip}", code.as_u16()),
                    Some(format!("upstream={list_url}")),
                );
            }
            if is_list && code.is_success() {
                if let Ok(mut items) = resp.json::<Vec<serde_json::Value>>().await {
                    let stats = crate::backend::lan_bridge_sort::filter_and_sort_matrix_items_with_stats(
                        &mut items, &sort_ctx,
                    );
                    crate::backend::lan_bridge_sort::stamp_monotonic_timestamps(&mut items);
                    log_lampa_torrents_list_if_needed(&peer_ip, &sort_ctx, &stats, &items);
                    let out = serde_json::to_vec(&items).unwrap_or_else(|_| b"[]".to_vec());
                    return cors_json_response(StatusCode::OK, out, false);
                }
            } else if let Ok(bytes) = resp.bytes().await {
                return cors_json_response(status, bytes.to_vec(), false);
            }
        }
        Err(err) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "error",
                "Lampa: сбой прокси /torrents → MatriX (502)",
                &format!("action={action} · peer={peer_ip} · {err}"),
                Some(format!("upstream={list_url}")),
            );
        }
    }
    cors_json_response(StatusCode::BAD_GATEWAY, b"[]".to_vec(), false)
}

pub async fn playback_position_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let head_only = parts.method == Method::HEAD;
    let body_bytes = to_bytes(body, MAX_API_BODY).await.unwrap_or_default().to_vec();
    let parsed = parsed_req_from_axum(&parts.method, &parts.uri, &parts.headers, body_bytes);
    let peer_ip = addr.ip().to_string();
    crate::backend::lan_bridge_playback::handle_playback_position_route(
        &state.userdata_dir,
        &peer_ip,
        &parsed,
        head_only,
    )
    .await
}

pub async fn lampa_timelines_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let head_only = parts.method == Method::HEAD;
    let body_bytes = to_bytes(body, MAX_API_BODY).await.unwrap_or_default().to_vec();
    let parsed = parsed_req_from_axum(&parts.method, &parts.uri, &parts.headers, body_bytes);
    let peer_ip = addr.ip().to_string();
    crate::backend::lan_bridge_playback::handle_lampa_timelines_route(
        &state.userdata_dir,
        &peer_ip,
        &parsed,
        head_only,
    )
    .await
}

pub async fn lampa_ping_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let head_only = method == Method::HEAD;
    let parsed = parsed_req_from_axum(&method, &uri, &headers, Vec::new());
    let peer_ip = addr.ip().to_string();
    crate::backend::lan_bridge_playback::handle_lampa_ping_route(
        &state.userdata_dir,
        &peer_ip,
        &parsed,
        head_only,
    )
    .await
}

pub async fn lampa_setup_page_handler(
    State(state): State<LanBridgeShared>,
    method: Method,
) -> Response {
    let head_only = method == Method::HEAD;
    crate::backend::lampa_setup_page::build_lampa_setup_page_response(&state.base_url(), head_only)
}

pub async fn viewed_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let head_only = parts.method == Method::HEAD;
    let body_bytes = to_bytes(body, MAX_API_BODY).await.unwrap_or_default().to_vec();
    let parsed = parsed_req_from_axum(&parts.method, &parts.uri, &parts.headers, body_bytes);
    let peer_ip = addr.ip().to_string();
    let mtx = state.matrix_url.read().await.clone();
    crate::backend::lan_bridge_playback::handle_viewed_route(
        &state.http,
        &mtx,
        &state.userdata_dir,
        &peer_ip,
        &parsed,
        head_only,
    )
    .await
}

pub async fn browser_api_handler(
    State(state): State<LanBridgeShared>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let head_only = parts.method == Method::HEAD;
    let body_bytes = to_bytes(body, MAX_API_BODY).await.unwrap_or_default().to_vec();
    let parsed = parsed_req_from_axum(&parts.method, &parts.uri, &parts.headers, body_bytes);
    crate::backend::browser_bar::handle_browser_api_route(&state.userdata_dir, &parsed, head_only)
        .await
        .unwrap_or_else(|| {
            simple_response(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", b"Not Found".to_vec(), head_only)
        })
}

pub async fn poster_proxy_handler(
    State(state): State<LanBridgeShared>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let head_only = method == Method::HEAD;
    let parsed = parsed_req_from_axum(&method, &uri, &headers, Vec::new());
    crate::backend::poster_proxy::handle_poster_proxy_route(
        &state.userdata_dir,
        &state.http,
        &parsed,
        head_only,
    )
    .await
}

pub async fn msx_handler(
    State(state): State<LanBridgeShared>,
    method: Method,
    uri: Uri,
) -> Response {
    let head_only = method == Method::HEAD;
    let base = state.base_url();
    match uri.path() {
        "/msx/start.json" => {
            let body = serde_json::json!({
                "name": "AsrX Media",
                "version": env!("CARGO_PKG_VERSION"),
                "parameter": format!("menu:{base}/msx/menu.json"),
            })
            .to_string();
            cors_json_response(StatusCode::OK, body.into_bytes(), head_only)
        }
        "/msx/menu.json" => {
            let body = serde_json::json!({
                "headline": "AsrX Smart TV",
                "menu": [
                    { "icon": "folder", "label": "На диске (Офлайн)", "data": format!("{base}/msx/offline.json") },
                    { "icon": "movie", "label": "Библиотека MatriX", "data": format!("{base}/msx/library.json") }
                ]
            })
            .to_string();
            cors_json_response(StatusCode::OK, body.into_bytes(), head_only)
        }
        "/msx/offline.json" => {
            let dir_clone = state.userdata_dir.clone();
            let off_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
                .await
                .unwrap_or_default();
            let items: Vec<_> = off_items
                .into_iter()
                .map(|e| {
                    serde_json::json!({
                        "title": e.title,
                        "titleFooter": format!("На диске · {} МБ", e.size_bytes / (1024 * 1024)),
                        "action": format!("video:{}", build_offline_url(&base, &e))
                    })
                })
                .collect();
            let body = serde_json::json!({ "type": "list", "headline": "На диске (Офлайн)", "items": items }).to_string();
            cors_json_response(StatusCode::OK, body.into_bytes(), head_only)
        }
        "/msx/library.json" => {
            let sort_ctx = crate::backend::lan_bridge_sort::load_lampa_sort_context(&state.userdata_dir);
            let mtx = state.matrix_url.read().await.clone();
            let list_url = format!("{}/torrents", mtx.trim_end_matches('/'));
            let mut items = match state
                .http
                .post(&list_url)
                .json(&serde_json::json!({ "action": "list" }))
                .send()
                .await
            {
                Ok(resp) => resp.json::<Vec<serde_json::Value>>().await.unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            crate::backend::lan_bridge_sort::filter_and_sort_matrix_items(&mut items, &sort_ctx);
            let mut resume_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
            if let Ok(conn) = rusqlite::Connection::open(state.userdata_dir.join("app_data.db")) {
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT infohash, resume_text FROM asrx_media_state WHERE resume_text != ''",
                ) {
                    if let Ok(rows) = stmt.query_map([], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    }) {
                        for (h, txt) in rows.flatten() {
                            resume_map.insert(h.to_ascii_lowercase(), txt);
                        }
                    }
                }
            }
            let msx_items: Vec<_> = items
                .into_iter()
                .filter_map(|t| {
                    let hash = t.get("hash")?.as_str()?.trim().to_string();
                    let title = t.get("title").or_else(|| t.get("name")).and_then(|v| v.as_str()).unwrap_or(&hash);
                    let poster = t.get("poster").and_then(|v| v.as_str()).unwrap_or("");
                    let resume = resume_map.get(&hash.to_ascii_lowercase()).cloned().unwrap_or_default();
                    let mut obj = serde_json::json!({
                        "title": title,
                        "image": poster,
                        "action": format!("video:{base}/stream/{}?link={hash}&index=1&play", percent_encode_basic("video.mkv"))
                    });
                    if !resume.is_empty() {
                        obj["titleFooter"] = serde_json::Value::String(format!("Прогресс: {resume}"));
                    }
                    Some(obj)
                })
                .collect();
            let body = serde_json::json!({ "type": "list", "headline": "Библиотека MatriX", "items": msx_items }).to_string();
            cors_json_response(StatusCode::OK, body.into_bytes(), head_only)
        }
        _ => simple_response(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", b"Not Found".to_vec(), head_only),
    }
}

fn log_lampa_torrents_list_if_needed(
    peer_ip: &str,
    sort_ctx: &crate::backend::lan_bridge_sort::LampaSortContext,
    stats: &crate::backend::lan_bridge_sort::LampaSortStats,
    items: &[serde_json::Value],
) {
    static LAST_LOG: OnceLock<std::sync::Mutex<Option<(String, Instant)>>> = OnceLock::new();
    let dir_str = if sort_ctx.sort_desc { "desc" } else { "asc" };
    let src = if sort_ctx.playlist_id.is_empty() { "all" } else { sort_ctx.playlist_id.as_str() };
    let top3: Vec<String> = items
        .iter()
        .take(3)
        .map(|it| {
            let raw = it.get("title").or_else(|| it.get("name")).and_then(|v| v.as_str()).unwrap_or("?");
            let (clean, _) = torrserver_core::clean_media_title(raw);
            let t = if clean.trim().is_empty() { raw } else { clean.as_str() };
            t.chars().take(42).collect::<String>()
        })
        .collect();
    let sig = format!(
        "{peer_ip}|{src}|{}:{dir_str}|{}|{}|{}|{}",
        sort_ctx.sort_mode,
        stats.raw_count,
        stats.final_count,
        stats.audio_filtered,
        top3.first().map(String::as_str).unwrap_or("")
    );
    let now = Instant::now();
    let cell = LAST_LOG.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut guard) = cell.lock() {
        if let Some((prev_sig, prev_at)) = guard.as_ref() {
            if *prev_sig == sig && now.duration_since(*prev_at) < Duration::from_secs(12) {
                return;
            }
        }
        *guard = Some((sig, now));
    }
    let src_label = if sort_ctx.playlist_id.is_empty() {
        "Все раздачи".to_string()
    } else {
        format!("Плейлист {}", sort_ctx.playlist_id)
    };
    let msg = format!(
        "{src_label} · {}:{} · {}→{} шт (скрыто аудио: {})",
        sort_ctx.sort_mode, dir_str, stats.raw_count, stats.final_count, stats.audio_filtered
    );
    let details = format!(
        "peer={peer_ip}\nsource={src_label}\nafter_playlist={}\naudio_filtered={}\nfinal={}\ntop3={}",
        stats.after_playlist_count,
        stats.audio_filtered,
        stats.final_count,
        if top3.is_empty() { "-".to_string() } else { top3.join(" | ") }
    );
    crate::backend::hum_audio_proxy::log_module_event("Smart TV", "ok", "Lampa: отдан /torrents (list)", &msg, Some(details));
}
