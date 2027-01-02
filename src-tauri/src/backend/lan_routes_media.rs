//! Axum routes for offline files (`/offline/*`), M3U playlists (`/all.m3u`, `/offline.m3u`),
//! and direct MatriX reverse-streaming proxy (`/stream*`, `/play/*`).

use std::net::SocketAddr;
use std::sync::atomic::Ordering;

use axum::extract::{ConnectInfo, Path as AxumPath, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;

use crate::backend::lan_axum_helpers::{
    parsed_req_from_axum, proxy_matrix_stream_response, simple_response, stream_local_file_response,
};
use crate::backend::lan_bridge::LanBridgeShared;
use crate::backend::lan_bridge_http::{
    build_offline_url, collect_offline_media, percent_decode_basic,
};

pub async fn echo_handler(State(state): State<LanBridgeShared>, method: Method) -> Response {
    let head_only = method == Method::HEAD;
    let base = state.base_url();
    let dlna_on = state.dlna_enabled.load(Ordering::Relaxed);
    let body = format!(
        "AsrX LAN Bridge OK ({base}) · axum · DLNA: {}",
        if dlna_on { "ON" } else { "OFF" }
    );
    simple_response(
        StatusCode::OK,
        "text/plain; charset=utf-8",
        body.into_bytes(),
        head_only,
    )
}

pub async fn offline_by_id_handler(
    State(state): State<LanBridgeShared>,
    AxumPath(id_raw): AxumPath<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    serve_offline(state, id_raw, method, headers).await
}

pub async fn offline_by_id_file_handler(
    State(state): State<LanBridgeShared>,
    AxumPath((id_raw, _file)): AxumPath<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    serve_offline(state, id_raw, method, headers).await
}

async fn serve_offline(
    state: LanBridgeShared,
    id_raw: String,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let head_only = method == Method::HEAD;
    let req_id = percent_decode_basic(&id_raw);
    let dir_clone = state.userdata_dir.clone();
    let offline = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
        .await
        .unwrap_or_default();
    if let Some(item) = offline.into_iter().find(|it| it.id == req_id) {
        let range = headers.get("range").and_then(|v| v.to_str().ok());
        return stream_local_file_response(&item.path, range, head_only).await;
    }
    simple_response(
        StatusCode::NOT_FOUND,
        "text/plain; charset=utf-8",
        b"Offline file not found".to_vec(),
        head_only,
    )
}

pub async fn all_m3u_handler(State(state): State<LanBridgeShared>, method: Method) -> Response {
    let head_only = method == Method::HEAD;
    let base = state.base_url();
    let sort_ctx = crate::backend::lan_bridge_sort::load_lampa_sort_context(&state.userdata_dir);
    let mut m3u = String::from("#EXTM3U\n");
    let dir_clone = state.userdata_dir.clone();
    let off_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
        .await
        .unwrap_or_default();
    for off in off_items {
        if off.mime.starts_with("audio/") {
            continue;
        }
        m3u.push_str(&format!(
            "#EXTINF:-1 group-title=\"На диске\",{}\n{}\n",
            off.title,
            build_offline_url(&base, &off)
        ));
    }
    if !head_only {
        let _ = crate::backend::matrix_ensure::ensure_matrix_for_lan_request(&state.userdata_dir, "all_m3u").await;
    }
    let mtx = state.matrix_url.read().await.clone();
    let list_url = format!("{}/torrents", mtx.trim_end_matches('/'));
    if let Ok(resp) = state
        .http
        .post(&list_url)
        .json(&serde_json::json!({ "action": "list" }))
        .send()
        .await
    {
        if let Ok(mut items) = resp.json::<Vec<serde_json::Value>>().await {
            crate::backend::lan_bridge_sort::filter_and_sort_matrix_items(&mut items, &sort_ctx);
            for it in items {
                let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("Video");
                let hash = it.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                if !hash.is_empty() {
                    m3u.push_str(&format!(
                        "#EXTINF:-1 group-title=\"MatriX\",{title}\n{base}/stream/video.mkv?link={hash}&index=1&play\n"
                    ));
                }
            }
        }
    }
    simple_response(
        StatusCode::OK,
        "audio/x-mpegurl; charset=utf-8",
        m3u.into_bytes(),
        head_only,
    )
}

pub async fn offline_m3u_handler(State(state): State<LanBridgeShared>, method: Method) -> Response {
    let head_only = method == Method::HEAD;
    let base = state.base_url();
    let mut m3u = String::from("#EXTM3U\n");
    let dir_clone = state.userdata_dir.clone();
    let off_items = tokio::task::spawn_blocking(move || collect_offline_media(&dir_clone))
        .await
        .unwrap_or_default();
    for off in off_items {
        m3u.push_str(&format!(
            "#EXTINF:-1,{}\n{}\n",
            off.title,
            build_offline_url(&base, &off)
        ));
    }
    simple_response(
        StatusCode::OK,
        "audio/x-mpegurl; charset=utf-8",
        m3u.into_bytes(),
        head_only,
    )
}

pub async fn proxy_matrix_handler(
    State(state): State<LanBridgeShared>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let head_only = method == Method::HEAD;
    let req = parsed_req_from_axum(&method, &uri, &headers, Vec::new());
    let peer_ip = addr.ip().to_string();
    let progress_ctx = if head_only {
        None
    } else {
        crate::backend::lan_bridge_playback::record_stream_hit_from_query(
            &state.userdata_dir,
            &peer_ip,
            &req,
        )
    };
    if !head_only {
        let _ = crate::backend::matrix_ensure::ensure_matrix_for_lan_request(&state.userdata_dir, "lan_stream").await;
    } else {
        crate::backend::matrix_lifecycle::touch_lan_activity();
    }
    let mtx = state.matrix_url.read().await.clone();
    let resp = proxy_matrix_stream_response(&mtx, &req, head_only, progress_ctx).await;
    if !head_only && resp.status() == StatusCode::PARTIAL_CONTENT {
        if let Some(cr) = resp
            .headers()
            .get(axum::http::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
        {
            crate::backend::lan_bridge_playback::record_range_progress_estimate(
                &state.userdata_dir,
                &peer_ip,
                &req,
                cr,
            );
        }
    }
    resp
}
