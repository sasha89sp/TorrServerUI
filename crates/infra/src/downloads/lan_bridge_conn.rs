use reqwest::Client;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::net::TcpStream;

use super::dlna_server::handle_dlna_request;
use super::lan_bridge::{LanBridgeState, LanOfflineEntry};
use super::lan_bridge_http::{
    build_offline_m3u, build_offline_stat_json, has_query_flag, percent_decode_basic,
    read_http_request, record_and_spawn_lan_viewed, should_mark_stream_viewed, stream_local_file,
    write_simple_response, LanViewedEvent,
};
use super::lan_bridge_lampa::{handle_lampa_request, LampaSyncStore};
use super::lan_bridge_msx::handle_msx_or_root_request;
use super::lan_bridge_proxy::{
    extract_stream_hash_and_index, forward_reqwest_response, handle_torrents_post,
    handle_viewed_get, handle_viewed_post, match_local_offline_entry, send_upstream,
};
use super::lan_bridge_telemetry::LanBridgeTelemetry;
use super::tv_remux::{handle_tv_remux_request, TvRemuxRegistry};

#[allow(clippy::too_many_arguments)]
pub(super) async fn handle_connection(
    mut stream: TcpStream,
    peer_ip: String,
    state_arc: Arc<Mutex<LanBridgeState>>,
    http: Client,
    viewed_dedup: Arc<Mutex<HashMap<(String, i32), Instant>>>,
    pending_viewed: Arc<Mutex<Vec<LanViewedEvent>>>,
    lampa_store: Arc<Mutex<LampaSyncStore>>,
    telemetry: Arc<LanBridgeTelemetry>,
    tv_remux: Arc<TvRemuxRegistry>,
) {
    let Some(req) = read_http_request(&mut stream).await else {
        return;
    };
    let head_only = req.method == "HEAD";
    if req.method == "OPTIONS" {
        write_simple_response(&mut stream, "204 No Content", "text/plain", b"", true).await;
        return;
    }

    let trimmed_path = req.path.trim_end_matches('/');
    let norm_path = if trimmed_path.is_empty() { "/" } else { trimmed_path };
    telemetry.record_request(&peer_ip, norm_path);

    let snap = state_arc.lock().map(|g| g.clone()).unwrap_or_default();
    let range = req.headers.get("range").map(String::as_str);

    // 1. `/all.m3u`, MSX, `/`, DLNA, Lampa sync plugin, `/tv-remux/`, and `/offline.m3u`
    if handle_tv_remux_request(&mut stream, &req, &tv_remux, &telemetry, head_only).await {
        return;
    }
    if handle_lampa_request(&mut stream, &snap, &lampa_store, &req, norm_path, head_only).await {
        return;
    }
    if handle_msx_or_root_request(&mut stream, &http, &snap, &req, head_only).await {
        return;
    }
    if handle_dlna_request(&mut stream, &http, &snap, &req, head_only).await {
        return;
    }
    if req.path.eq_ignore_ascii_case("/offline.m3u") {
        let base = format!("http://{}:{}", snap.lan_ip, snap.port);
        let m3u = build_offline_m3u(&base, &snap.offline_files);
        write_simple_response(
            &mut stream,
            "200 OK",
            "audio/x-mpegurl; charset=utf-8",
            m3u.as_bytes(),
            head_only,
        )
        .await;
        return;
    }

    // 2. Direct offline file streaming (`/offline/<id>[/<filename>]`)
    if let Some(rest) = req.path.strip_prefix("/offline/") {
        let raw_id = rest.split('/').next().unwrap_or("");
        let decoded_id = percent_decode_basic(raw_id);
        if let Some(entry) = snap.offline_files.iter().find(|e| e.id == decoded_id) {
            if snap.auto_mark_viewed && !head_only && !entry.torrent_hash.is_empty() {
                record_and_spawn_lan_viewed(
                    &http,
                    &snap.upstream_url,
                    snap.upstream_auth_header.clone(),
                    &entry.torrent_hash,
                    entry.file_id,
                    &viewed_dedup,
                    &pending_viewed,
                    &state_arc,
                );
            }
            let _stream_guard = (!head_only).then(|| telemetry.begin_stream());
            stream_local_file(&mut stream, &PathBuf::from(&entry.save_path), range, head_only).await;
            return;
        }
        write_simple_response(
            &mut stream,
            "404 Not Found",
            "text/plain",
            b"Offline file not found",
            head_only,
        )
        .await;
        return;
    }

    // 2b. Direct saved-music streaming (`/music/<id>[/<filename>]`) strictly whitelisted by DB ID.
    if let Some(rest) = req.path.strip_prefix("/music/") {
        let raw_id = rest.split('/').next().unwrap_or("");
        let decoded_id = percent_decode_basic(raw_id);
        if let Some(entry) = snap.music_files.iter().find(|e| e.id == decoded_id) {
            let p = PathBuf::from(&entry.save_path);
            if p.is_file() {
                let _stream_guard = (!head_only).then(|| telemetry.begin_stream());
                stream_local_file(&mut stream, &p, range, head_only).await;
                return;
            }
        }
        write_simple_response(
            &mut stream,
            "404 Not Found",
            "text/plain",
            b"Music track not found",
            head_only,
        )
        .await;
        return;
    }

    // 3. Intercept Lampa/MatriX `/stream` and `/play/<hash>/<index>` when file is already on disk.
    // Never stream the MKV file for TorrServer probe/control flags (?stat, ?preload, ?m3u, ?m3u8, ?save).
    let mut offline_stat_fallback: Option<LanOfflineEntry> = None;
    let is_media_stream_route = matches!(req.method.as_str(), "GET" | "HEAD")
        && (req.path.starts_with("/stream") || req.path.starts_with("/play/"));
    let is_stream_path = req.path.starts_with("/stream");
    let is_preload = is_stream_path && has_query_flag(&req.query, "preload");
    let is_stat = is_stream_path && has_query_flag(&req.query, "stat");
    let is_meta_probe = is_stat
        || (is_stream_path
            && (has_query_flag(&req.query, "m3u")
                || has_query_flag(&req.query, "m3u8")
                || has_query_flag(&req.query, "save")));

    if is_media_stream_route {
        if let Some((hash, index_opt)) = extract_stream_hash_and_index(&req) {
            let local_match = match_local_offline_entry(&snap.offline_files, &hash, index_opt);
            if is_preload {
                if local_match.is_some() {
                    write_simple_response(&mut stream, "200 OK", "text/plain; charset=utf-8", b"OK", head_only).await;
                    return;
                }
            } else if is_meta_probe {
                if is_stat {
                    offline_stat_fallback = local_match.cloned();
                }
            } else {
                if snap.auto_mark_viewed && should_mark_stream_viewed(&req) {
                    record_and_spawn_lan_viewed(
                        &http,
                        &snap.upstream_url,
                        snap.upstream_auth_header.clone(),
                        &hash,
                        index_opt.unwrap_or(1),
                        &viewed_dedup,
                        &pending_viewed,
                        &state_arc,
                    );
                }
                if let Some(entry) = local_match {
                    let _stream_guard = (!head_only).then(|| telemetry.begin_stream());
                    stream_local_file(&mut stream, &PathBuf::from(&entry.save_path), range, head_only).await;
                    return;
                }
            }
        }
    }

    // 4. Lampa `/viewed` cross-TV sync (intercept even if expose_offline_only is false)
    if norm_path == "/viewed" {
        if req.method == "POST"
            && handle_viewed_post(&mut stream, &http, &state_arc, &pending_viewed, &snap, &req).await
        {
            return;
        }
        if matches!(req.method.as_str(), "GET" | "HEAD")
            && handle_viewed_get(&mut stream, &http, &snap, &req, head_only).await
        {
            return;
        }
    }

    // 5. Lampa `/echo` fallback when MatriX is stopped but offline files are exposed
    if req.method == "GET" && norm_path == "/echo" {
        if let Ok(resp) = send_upstream(&http, &snap, &req).await {
            forward_reqwest_response(&mut stream, resp, head_only).await;
            return;
        }
        if snap.expose_offline_only && !snap.offline_files.is_empty() {
            write_simple_response(
                &mut stream,
                "200 OK",
                "text/plain; charset=utf-8",
                b"MatriX.OfflineBridge",
                head_only,
            )
            .await;
            return;
        }
        write_simple_response(&mut stream, "502 Bad Gateway", "text/plain", b"TorrServer offline", head_only).await;
        return;
    }

    // 6. Lampa `POST /torrents` (`add`, `list`, `get`) — keep TV sort order synced + optional offline entries
    if req.method == "POST" && norm_path == "/torrents"
        && handle_torrents_post(&mut stream, &http, &state_arc, &snap, &req).await
    {
        return;
    }

    // 7. Transparent reverse proxy to TorrServer MatriX for all other requests
    let keep_stream_wake = is_media_stream_route && !head_only && !is_preload && !is_meta_probe;
    match send_upstream(&http, &snap, &req).await {
        Ok(resp) => {
            if !resp.status().is_success() {
                if let Some(ref entry) = offline_stat_fallback {
                    let payload = serde_json::to_vec(&build_offline_stat_json(entry))
                        .unwrap_or_else(|_| b"{}".to_vec());
                    write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", &payload, head_only).await;
                    return;
                }
            }
            let _stream_guard = keep_stream_wake.then(|| telemetry.begin_stream());
            if let Some(err) = forward_reqwest_response(&mut stream, resp, head_only).await {
                if keep_stream_wake {
                    telemetry.record_stream_error(&err);
                }
            }
        }
        Err(err) => {
            if let Some(ref entry) = offline_stat_fallback {
                let payload = serde_json::to_vec(&build_offline_stat_json(entry))
                    .unwrap_or_else(|_| b"{}".to_vec());
                write_simple_response(&mut stream, "200 OK", "application/json; charset=utf-8", &payload, head_only).await;
                return;
            }
            let msg = format!("Upstream TorrServer unavailable: {err}");
            write_simple_response(&mut stream, "502 Bad Gateway", "text/plain; charset=utf-8", msg.as_bytes(), head_only).await;
        }
    }
}
