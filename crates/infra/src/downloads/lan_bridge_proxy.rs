use reqwest::{Client, Method};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use super::lan_bridge::{LanBridgeState, LanOfflineEntry};
use super::lan_bridge_http::{
    build_virtual_torrent_json, write_simple_response, LanViewedEvent, ParsedHttpRequest,
};

pub(super) async fn handle_torrents_post(
    stream: &mut TcpStream,
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
) -> bool {
    let Ok(body_json) = serde_json::from_slice::<Value>(&req.body) else {
        return false;
    };
    let action = body_json.get("action").and_then(Value::as_str).unwrap_or("");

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
        let payload = serde_json::to_vec(&Value::Array(list)).unwrap_or_else(|_| b"[]".to_vec());
        write_simple_response(
            stream,
            "200 OK",
            "application/json; charset=utf-8",
            &payload,
            false,
        )
        .await;
        return true;
    }

    if action == "get" {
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
                        write_simple_response(
                            stream,
                            "200 OK",
                            "application/json; charset=utf-8",
                            &bytes,
                            false,
                        )
                        .await;
                        return true;
                    }
                }
            }
        }
        let grp: Vec<&LanOfflineEntry> = snap
            .offline_files
            .iter()
            .filter(|e| {
                e.torrent_hash.eq_ignore_ascii_case(&target_hash)
                    && PathBuf::from(&e.save_path).is_file()
            })
            .collect();
        if !grp.is_empty() {
            let v = build_virtual_torrent_json(&target_hash, &grp);
            let payload = serde_json::to_vec(&v).unwrap_or_else(|_| b"{}".to_vec());
            write_simple_response(
                stream,
                "200 OK",
                "application/json; charset=utf-8",
                &payload,
                false,
            )
            .await;
            return true;
        }
    }
    false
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
            if let Some(idx) = body_json.get("file_index").and_then(Value::as_i64) {
                let fid = (idx as i32).max(1);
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
                write_simple_response(
                    stream,
                    "200 OK",
                    "application/json; charset=utf-8",
                    b"{}",
                    false,
                )
                .await;
            }
            true
        }
        "list" => {
            let mut merged: Vec<Value> = Vec::new();
            let mut seen: HashSet<(String, i32)> = HashSet::new();

            if let Ok(resp) = send_upstream(http, snap, req).await {
                if resp.status().is_success() {
                    if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                        for item in arr {
                            let ih = item
                                .get("hash")
                                .and_then(Value::as_str)
                                .unwrap_or(req_hash.as_str())
                                .trim()
                                .to_ascii_lowercase();
                            let fid = item
                                .get("file_index")
                                .and_then(Value::as_i64)
                                .unwrap_or(0) as i32;
                            if !ih.is_empty() && fid > 0 && seen.insert((ih, fid)) {
                                merged.push(item);
                            }
                        }
                    }
                }
            }

            for (h, ids) in &snap.viewed_by_hash {
                if !req_hash.is_empty() && !h.eq_ignore_ascii_case(&req_hash) {
                    continue;
                }
                for &fid in ids {
                    if fid > 0 && seen.insert((h.clone(), fid)) {
                        merged.push(json!({ "hash": h, "file_index": fid }));
                    }
                }
            }

            let payload =
                serde_json::to_vec(&Value::Array(merged)).unwrap_or_else(|_| b"[]".to_vec());
            write_simple_response(
                stream,
                "200 OK",
                "application/json; charset=utf-8",
                &payload,
                false,
            )
            .await;
            true
        }
        _ => false,
    }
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
) {
    let status = resp.status();
    let reason = status.canonical_reason().unwrap_or("OK");
    let mut hdr = format!("HTTP/1.1 {} {reason}\r\n", status.as_u16());
    let mut has_cors = false;
    for (k, v) in resp.headers() {
        let name = k.as_str();
        if name.eq_ignore_ascii_case("transfer-encoding")
            || name.eq_ignore_ascii_case("connection")
        {
            continue;
        }
        if name.eq_ignore_ascii_case("access-control-allow-origin") {
            has_cors = true;
        }
        if let Ok(val) = v.to_str() {
            hdr.push_str(&format!("{name}: {val}\r\n"));
        }
    }
    if !has_cors {
        hdr.push_str("Access-Control-Allow-Origin: *\r\n");
    }
    hdr.push_str("Connection: close\r\n\r\n");

    if stream.write_all(hdr.as_bytes()).await.is_err() || head_only {
        let _ = stream.flush().await;
        return;
    }
    while let Ok(Some(chunk)) = resp.chunk().await {
        if stream.write_all(&chunk).await.is_err() {
            break;
        }
    }
    let _ = stream.flush().await;
}
