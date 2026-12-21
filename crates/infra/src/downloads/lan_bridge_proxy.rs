use reqwest::{Client, Method};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use torrserver_core::TorrentSort;

use super::lan_bridge::{LanBridgeState, LanOfflineEntry};
use super::lan_bridge_http::{
    build_virtual_torrent_json, query_param, write_simple_response, LanViewedEvent,
    ParsedHttpRequest,
};

pub(super) async fn handle_torrents_post(
    stream: &mut TcpStream,
    http: &Client,
    state_arc: &Arc<Mutex<LanBridgeState>>,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
) -> bool {
    let Ok(body_json) = serde_json::from_slice::<Value>(&req.body) else {
        return false;
    };
    let action = body_json.get("action").and_then(Value::as_str).unwrap_or("");

    if action == "add" {
        let req_hash_hint = body_json
            .get("link")
            .and_then(Value::as_str)
            .and_then(torrserver_core::extract_infohash_from_magnet)
            .or_else(|| {
                body_json
                    .get("hash")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
            });
        let Ok(resp) = send_upstream(http, snap, req).await else {
            return false;
        };
        let status = resp.status();
        let bytes = resp.bytes().await.unwrap_or_default();
        if status.is_success() {
            let resp_hash = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|v| v.get("hash").and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()))
                .filter(|s| !s.is_empty())
                .or(req_hash_hint);
            if let Some(h) = resp_hash {
                if let Ok(mut st) = state_arc.lock() {
                    st.added_at_by_hash.insert(h, chrono::Utc::now().timestamp());
                }
            }
        }
        let reason = status.canonical_reason().unwrap_or("OK");
        let status_line = format!("{} {reason}", status.as_u16());
        write_simple_response(stream, &status_line, "application/json; charset=utf-8", &bytes, false).await;
        return true;
    }

    if action == "list" {
        let mut list: Vec<Value> = match send_upstream(http, snap, req).await {
            Ok(resp) if resp.status().is_success() => resp
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        if snap.expose_offline_only {
            let mut existing: HashSet<String> = list
                .iter()
                .filter_map(|v| v.get("hash").and_then(Value::as_str))
                .map(|h| h.trim().to_ascii_lowercase())
                .collect();

            let mut grouped: BTreeMap<String, Vec<&LanOfflineEntry>> = BTreeMap::new();
            for e in &snap.offline_files {
                if !PathBuf::from(&e.save_path).is_file() {
                    continue;
                }
                let h = e.torrent_hash.trim().to_ascii_lowercase();
                if !h.is_empty() && !existing.contains(&h) {
                    grouped.entry(h).or_default().push(e);
                }
            }
            for (h, grp) in grouped {
                existing.insert(h.clone());
                list.push(build_virtual_torrent_json(&h, &grp));
            }
        }
        inject_authoritative_timestamps(&mut list, &snap.added_at_by_hash);
        sort_torrents_json(&mut list, snap.active_sort);
        normalize_sorted_timestamps(&mut list, snap.active_sort);
        let payload = serde_json::to_vec(&Value::Array(list)).unwrap_or_else(|_| b"[]".to_vec());
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &payload, false).await;
        return true;
    }

    if action == "get" && snap.expose_offline_only {
        let target_hash = body_json
            .get("hash")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if target_hash.is_empty() {
            return false;
        }
        if let Ok(resp) = send_upstream(http, snap, req).await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    let trimmed = std::str::from_utf8(&bytes).unwrap_or("").trim();
                    if !trimmed.is_empty() && trimmed != "{}" && trimmed != "null" {
                        let out_bytes = if let (Some(&ts), Ok(mut val)) = (
                            snap.added_at_by_hash.get(&target_hash).filter(|&&v| v > 0),
                            serde_json::from_slice::<Value>(&bytes),
                        ) {
                            if let Some(obj) = val.as_object_mut() {
                                obj.insert("timestamp".to_string(), json!(ts));
                            }
                            serde_json::to_vec(&val).unwrap_or_else(|_| bytes.to_vec())
                        } else {
                            bytes.to_vec()
                        };
                        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &out_bytes, false).await;
                        return true;
                    }
                }
            }
        }
        let grp: Vec<&LanOfflineEntry> = snap
            .offline_files
            .iter()
            .filter(|e| e.torrent_hash.eq_ignore_ascii_case(&target_hash) && PathBuf::from(&e.save_path).is_file())
            .collect();
        if !grp.is_empty() {
            let payload = serde_json::to_vec(&build_virtual_torrent_json(&target_hash, &grp)).unwrap_or_else(|_| b"{}".to_vec());
            write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &payload, false).await;
            return true;
        }
    }
    false
}

fn json_ts(v: &Value) -> i64 {
    v.get("timestamp").and_then(Value::as_i64).unwrap_or(0)
}

fn json_hash(v: &Value) -> String {
    v.get("hash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn json_title(v: &Value) -> String {
    v.get("title")
        .or_else(|| v.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase()
}

fn json_size(v: &Value) -> u64 {
    v.get("torrent_size").and_then(Value::as_u64).unwrap_or(0)
}

fn json_speed(v: &Value) -> u64 {
    v.get("download_speed")
        .and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64)))
        .unwrap_or(0)
}

fn inject_authoritative_timestamps(
    list: &mut [Value],
    added_at_by_hash: &std::collections::HashMap<String, i64>,
) {
    for item in list.iter_mut() {
        let h = json_hash(item);
        if let Some(&auth_ts) = added_at_by_hash.get(&h) {
            if auth_ts > 0 {
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("timestamp".to_string(), json!(auth_ts));
                }
            }
        }
    }
}

fn sort_torrents_json(list: &mut [Value], sort: TorrentSort) {
    match sort {
        TorrentSort::Newest => list.sort_by(|a, b| json_ts(b).cmp(&json_ts(a)).then_with(|| json_hash(a).cmp(&json_hash(b)))),
        TorrentSort::Oldest => list.sort_by(|a, b| json_ts(a).cmp(&json_ts(b)).then_with(|| json_hash(a).cmp(&json_hash(b)))),
        TorrentSort::Name => list.sort_by(|a, b| json_title(a).cmp(&json_title(b)).then_with(|| json_hash(a).cmp(&json_hash(b)))),
        TorrentSort::Size => list.sort_by(|a, b| json_size(b).cmp(&json_size(a)).then_with(|| json_hash(a).cmp(&json_hash(b)))),
        TorrentSort::Speed => list.sort_by(|a, b| json_speed(b).cmp(&json_speed(a)).then_with(|| json_ts(b).cmp(&json_ts(a))).then_with(|| json_hash(a).cmp(&json_hash(b)))),
    }
}

/// Ensures Lampa/MatriX clients sorting by `timestamp DESC` observe the exact `active_sort` order.
fn normalize_sorted_timestamps(list: &mut [Value], sort: TorrentSort) {
    let now = chrono::Utc::now().timestamp();
    if matches!(sort, TorrentSort::Newest) {
        let mut ceiling = i64::MAX;
        for (idx, item) in list.iter_mut().enumerate() {
            let mut ts = json_ts(item);
            if ts <= 0 {
                ts = (now - idx as i64).max(1);
            }
            if ts >= ceiling {
                ts = (ceiling - 1).max(1);
            }
            ceiling = ts;
            if let Some(obj) = item.as_object_mut() {
                obj.insert("timestamp".to_string(), json!(ts));
            }
        }
    } else {
        for (idx, item) in list.iter_mut().enumerate() {
            if let Some(obj) = item.as_object_mut() {
                obj.insert("timestamp".to_string(), json!((now - idx as i64).max(1)));
            }
        }
    }
}

fn parse_viewed_file_index(v: Option<&Value>) -> Option<i32> {
    let raw = match v? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }?;
    if raw >= 0 {
        Some((raw as i32).max(1))
    } else {
        None
    }
}

/// Syncs Lampa `/viewed` marks across Smart TVs by merging local SQLite viewed state
/// with upstream TorrServer `/viewed` responses and capturing `set`/`rem` events.
pub(super) async fn handle_viewed_post(
    stream: &mut TcpStream,
    http: &Client,
    state_arc: &Arc<Mutex<LanBridgeState>>,
    pending_viewed: &Arc<Mutex<Vec<LanViewedEvent>>>,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
) -> bool {
    let Ok(body_json) = serde_json::from_slice::<Value>(&req.body) else {
        return false;
    };
    let action = body_json.get("action").and_then(Value::as_str).unwrap_or("");
    let req_hash = body_json
        .get("hash")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    match action {
        "set" | "rem" => {
            if let Some(fid) = parse_viewed_file_index(body_json.get("file_index")) {
                let viewed = action == "set";
                if !req_hash.is_empty() {
                    if let Ok(mut st) = state_arc.lock() {
                        let entry = st.viewed_by_hash.entry(req_hash.clone()).or_default();
                        if viewed {
                            if !entry.contains(&fid) {
                                entry.push(fid);
                            }
                        } else {
                            entry.retain(|&x| x != fid);
                        }
                    }
                    if let Ok(mut q) = pending_viewed.lock() {
                        if q.len() < 256 {
                            q.push(LanViewedEvent {
                                hash: req_hash,
                                file_id: fid,
                                viewed,
                            });
                        }
                    }
                }
            }
            if let Ok(resp) = send_upstream(http, snap, req).await {
                forward_reqwest_response(stream, resp, false).await;
            } else {
                write_simple_response(stream, "200 OK", "application/json; charset=utf-8", b"{}", false).await;
            }
            true
        }
        "list" => {
            let merged = collect_merged_viewed(http, snap, req, &req_hash).await;
            let payload = serde_json::to_vec(&Value::Array(merged)).unwrap_or_else(|_| b"[]".to_vec());
            write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &payload, false).await;
            true
        }
        _ => false,
    }
}

pub(super) async fn handle_viewed_get(
    stream: &mut TcpStream,
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> bool {
    let req_hash = query_param(&req.query, "hash").unwrap_or_default().trim().to_ascii_lowercase();
    let merged = collect_merged_viewed(http, snap, req, &req_hash).await;
    let payload = serde_json::to_vec(&Value::Array(merged)).unwrap_or_else(|_| b"[]".to_vec());
    write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &payload, head_only).await;
    true
}

async fn collect_merged_viewed(
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
    req_hash: &str,
) -> Vec<Value> {
    let mut merged: Vec<Value> = Vec::new();
    let mut seen: HashSet<(String, i32)> = HashSet::new();
    if let Ok(resp) = send_upstream(http, snap, req).await {
        if resp.status().is_success() {
            if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                for item in arr {
                    let ih = item.get("hash").and_then(Value::as_str).unwrap_or(req_hash).trim().to_ascii_lowercase();
                    let Some(fid) = parse_viewed_file_index(item.get("file_index")) else { continue; };
                    if !ih.is_empty() && seen.insert((ih.clone(), fid)) {
                        merged.push(json!({ "hash": ih, "file_index": fid }));
                    }
                }
            }
        }
    }
    for (h, ids) in &snap.viewed_by_hash {
        if !req_hash.is_empty() && !h.eq_ignore_ascii_case(req_hash) { continue; }
        for &fid in ids {
            let norm_fid = fid.max(1);
            if seen.insert((h.clone(), norm_fid)) {
                merged.push(json!({ "hash": h, "file_index": norm_fid }));
            }
        }
    }
    merged
}

pub(super) async fn send_upstream(
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
) -> Result<reqwest::Response, reqwest::Error> {
    let url = format!("{}{}", snap.upstream_url.trim_end_matches('/'), req.target);
    let method = Method::from_bytes(req.method.as_bytes()).unwrap_or(Method::GET);
    let mut builder = http.request(method, &url);
    for key in [
        "range",
        "content-type",
        "accept",
        "if-range",
        "if-none-match",
        "authorization",
    ] {
        if let Some(val) = req.headers.get(key) {
            builder = builder.header(key, val);
        }
    }
    if !req.headers.contains_key("authorization") {
        if let Some(ref auth) = snap.upstream_auth_header {
            builder = builder.header("authorization", auth);
        }
    }
    if !req.body.is_empty() {
        builder = builder.body(req.body.clone());
    }
    builder.send().await
}

pub(super) async fn forward_reqwest_response(
    stream: &mut TcpStream,
    mut resp: reqwest::Response,
    head_only: bool,
) -> Option<String> {
    let status = resp.status();
    let reason = status.canonical_reason().unwrap_or("OK");
    let mut hdr = format!("HTTP/1.1 {} {reason}\r\n", status.as_u16());
    let mut has_cors = false;
    let mut has_dlna_mode = false;
    let mut has_dlna_features = false;
    let mut has_accept_ranges = false;
    let mut is_media = false;
    for (k, v) in resp.headers() {
        let name = k.as_str();
        if name.eq_ignore_ascii_case("transfer-encoding")
            || name.eq_ignore_ascii_case("connection")
        {
            continue;
        }
        if name.eq_ignore_ascii_case("access-control-allow-origin") {
            has_cors = true;
        } else if name.eq_ignore_ascii_case("transfermode.dlna.org") {
            has_dlna_mode = true;
        } else if name.eq_ignore_ascii_case("contentfeatures.dlna.org") {
            has_dlna_features = true;
        } else if name.eq_ignore_ascii_case("accept-ranges") {
            has_accept_ranges = true;
        } else if name.eq_ignore_ascii_case("content-type") {
            if let Ok(ct) = v.to_str() {
                let low = ct.to_ascii_lowercase();
                is_media = low.starts_with("video/") || low.starts_with("audio/");
            }
        }
        if let Ok(val) = v.to_str() {
            hdr.push_str(&format!("{name}: {val}\r\n"));
        }
    }
    if is_media {
        if !has_accept_ranges {
            hdr.push_str("Accept-Ranges: bytes\r\n");
        }
        if !has_dlna_mode {
            hdr.push_str("transferMode.dlna.org: Streaming\r\n");
        }
        if !has_dlna_features {
            hdr.push_str("contentFeatures.dlna.org: DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000\r\n");
        }
    }
    if !has_cors {
        hdr.push_str("Access-Control-Allow-Origin: *\r\n");
    }
    hdr.push_str("Access-Control-Allow-Private-Network: true\r\n");
    hdr.push_str("Connection: close\r\n\r\n");
    if stream.write_all(hdr.as_bytes()).await.is_err() || head_only {
        let _ = stream.flush().await;
        return None;
    }
    let mut err_msg = None;
    loop {
        match resp.chunk().await {
            Ok(Some(c)) if stream.write_all(&c).await.is_ok() => {}
            Ok(_) => break,
            Err(e) => { err_msg = Some(e.to_string()); break; }
        }
    }
    let _ = stream.flush().await;
    err_msg
}

pub(super) fn extract_stream_hash_and_index(req: &ParsedHttpRequest) -> Option<(String, Option<i32>)> {
    if let Some(rest) = req.path.strip_prefix("/play/") {
        let mut parts = rest.split('/');
        let hash = parts.next()?.trim().to_ascii_lowercase();
        let idx = parts.next().and_then(|s| s.parse::<i32>().ok());
        if !hash.is_empty() {
            return Some((hash, idx));
        }
    }
    let link = query_param(&req.query, "link").or_else(|| query_param(&req.query, "hash"))?;
    let hash = torrserver_core::extract_infohash_from_magnet(&link)
        .unwrap_or_else(|| link.trim().to_ascii_lowercase());
    if hash.is_empty() {
        return None;
    }
    let idx = query_param(&req.query, "index").and_then(|s| s.parse::<i32>().ok());
    Some((hash, idx))
}

pub(super) fn match_local_offline_entry<'a>(
    entries: &'a [LanOfflineEntry],
    hash: &str,
    file_index: Option<i32>,
) -> Option<&'a LanOfflineEntry> {
    let matches: Vec<&LanOfflineEntry> = entries
        .iter()
        .filter(|e| {
            e.torrent_hash.eq_ignore_ascii_case(hash) && PathBuf::from(&e.save_path).is_file()
        })
        .collect();
    if matches.is_empty() {
        return None;
    }
    if let Some(idx) = file_index {
        if let Some(exact) = matches.iter().find(|e| e.file_id == idx) {
            return Some(*exact);
        }
        if matches.len() == 1 && idx <= 1 {
            return Some(matches[0]);
        }
        return None;
    }
    Some(matches[0])
}
