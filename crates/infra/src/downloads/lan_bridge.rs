use reqwest::{Client, Method};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use torrserver_core::percent_encode_basic;

use super::lan_bridge_http::{
    build_offline_m3u, build_virtual_torrent_json, percent_decode_basic, query_param,
    read_http_request, stream_local_file, write_simple_response, ParsedHttpRequest,
};

#[derive(Debug, Clone, Default)]
pub struct LanOfflineEntry {
    pub id: String,
    pub torrent_hash: String,
    pub torrent_title: String,
    pub file_id: i32,
    pub file_name: String,
    pub save_path: String,
    pub size_bytes: u64,
    pub poster_url: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct LanBridgeState {
    pub upstream_url: String,
    pub upstream_auth_header: Option<String>,
    pub lan_ip: String,
    pub port: u16,
    pub expose_offline_only: bool,
    pub offline_files: Vec<LanOfflineEntry>,
}

impl Default for LanBridgeState {
    fn default() -> Self {
        Self {
            upstream_url: "http://127.0.0.1:8090".to_string(),
            upstream_auth_header: None,
            lan_ip: "127.0.0.1".to_string(),
            port: 8091,
            expose_offline_only: true,
            offline_files: Vec::new(),
        }
    }
}

impl LanBridgeState {
    pub fn basic_auth_header(user: &str, pass: &str) -> Option<String> {
        if user.is_empty() && pass.is_empty() {
            return None;
        }
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        Some(format!("Basic {encoded}"))
    }
}

/// Built-in Smart LAN Bridge for Lampa / Smart TV (`http://<LAN_IP>:8091`) + `/offline.m3u`.
/// Intercepts `/stream` & `/play` for downloaded offline files (instant HTTP Range disk streaming),
/// optionally injects offline-only entries into Lampa's `/torrents` list, and proxies everything else
/// transparently to TorrServer MatriX.
#[derive(Clone)]
pub struct LanBridgeManager {
    state: Arc<Mutex<LanBridgeState>>,
    server: Arc<Mutex<Option<(u16, JoinHandle<()>)>>>,
    http: Client,
}

impl Default for LanBridgeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LanBridgeManager {
    pub fn new() -> Self {
        let http = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            state: Arc::new(Mutex::new(LanBridgeState::default())),
            server: Arc::new(Mutex::new(None)),
            http,
        }
    }

    pub fn update_state(&self, next: LanBridgeState) {
        if let Ok(mut guard) = self.state.lock() {
            *guard = next;
        }
    }

    pub fn is_running(&self) -> bool {
        self.server
            .lock()
            .map(|g| g.as_ref().map(|(_, h)| !h.is_finished()).unwrap_or(false))
            .unwrap_or(false)
    }

    pub fn active_port(&self) -> u16 {
        self.state
            .lock()
            .map(|s| s.port)
            .unwrap_or(8091)
    }

    pub fn build_base_url(&self) -> String {
        let s = self.state.lock().map(|g| g.clone()).unwrap_or_default();
        format!("http://{}:{}", s.lan_ip, s.port)
    }

    pub fn build_item_url(&self, rec_id: &str, save_path: &str) -> String {
        let base = self.build_base_url();
        let enc_id = percent_encode_basic(rec_id);
        let fname = std::path::Path::new(save_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("video.mkv");
        let enc_file = percent_encode_basic(fname);
        format!("{base}/offline/{enc_id}/{enc_file}")
    }

    /// Ensures the Smart LAN Bridge listener is running on `0.0.0.0:<port>` when `enabled == true`,
    /// or stopped cleanly when `enabled == false`.
    pub async fn sync_listener(&self, enabled: bool, raw_port: u16) -> Result<bool, String> {
        let port = if raw_port < 1024 { 8091 } else { raw_port };
        if !enabled {
            self.stop();
            return Ok(false);
        }
        {
            let guard = self.server.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((bound_port, ref handle)) = *guard {
                if bound_port == port && !handle.is_finished() {
                    return Ok(true);
                }
            }
        }
        self.stop();

        let addr: SocketAddr = ([0, 0, 0, 0], port).into();
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| format!("Не удалось открыть LAN-мост на порту {port}: {e}"))?;

        let state_arc = Arc::clone(&self.state);
        let http = self.http.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _peer)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let _ = socket.set_nodelay(true);
                let st = Arc::clone(&state_arc);
                let cl = http.clone();
                tokio::spawn(async move {
                    handle_connection(socket, st, cl).await;
                });
            }
        });

        if let Ok(mut guard) = self.server.lock() {
            *guard = Some((port, handle));
        }
        Ok(true)
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.server.lock() {
            if let Some((_, handle)) = guard.take() {
                handle.abort();
            }
        }
    }
}

async fn handle_connection(mut stream: TcpStream, state_arc: Arc<Mutex<LanBridgeState>>, http: Client) {
    let Some(req) = read_http_request(&mut stream).await else {
        return;
    };
    let head_only = req.method == "HEAD";
    if req.method == "OPTIONS" {
        write_simple_response(&mut stream, "204 No Content", "text/plain", b"", true).await;
        return;
    }

    let snap = state_arc.lock().map(|g| g.clone()).unwrap_or_default();
    let range = req.headers.get("range").map(String::as_str);

    // 1. Auto-generated M3U playlist of all completed offline downloads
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
            stream_local_file(&mut stream, &PathBuf::from(&entry.save_path), range, head_only).await;
            return;
        }
        write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Offline file not found", head_only).await;
        return;
    }

    // 3. Intercept Lampa/MatriX `/stream` and `/play/<hash>/<index>` when file is already on disk
    if matches!(req.method.as_str(), "GET" | "HEAD")
        && (req.path.starts_with("/stream") || req.path.starts_with("/play/"))
    {
        if let Some((hash, index_opt)) = extract_stream_hash_and_index(&req) {
            if let Some(local_path) = match_local_offline_file(&snap.offline_files, &hash, index_opt) {
                stream_local_file(&mut stream, &local_path, range, head_only).await;
                return;
            }
        }
    }

    // 4. Lampa `/echo` fallback when MatriX is stopped but offline files are exposed
    if req.method == "GET" && req.path == "/echo" {
        if let Ok(resp) = send_upstream(&http, &snap, &req).await {
            forward_reqwest_response(&mut stream, resp, head_only).await;
            return;
        }
        if snap.expose_offline_only && !snap.offline_files.is_empty() {
            write_simple_response(&mut stream, "200 OK", "text/plain; charset=utf-8", b"MatriX.OfflineBridge", head_only).await;
            return;
        }
        write_simple_response(&mut stream, "502 Bad Gateway", "text/plain", b"TorrServer offline", head_only).await;
        return;
    }

    // 5. Lampa `POST /torrents` (`list` and `get`) — optionally expose disk-only offline files
    if req.method == "POST" && req.path == "/torrents" && snap.expose_offline_only {
        if handle_torrents_post(&mut stream, &http, &snap, &req).await {
            return;
        }
    }

    // 6. Transparent reverse proxy to TorrServer MatriX for all other requests
    match send_upstream(&http, &snap, &req).await {
        Ok(resp) => forward_reqwest_response(&mut stream, resp, head_only).await,
        Err(err) => {
            let msg = format!("Upstream TorrServer unavailable: {err}");
            write_simple_response(&mut stream, "502 Bad Gateway", "text/plain; charset=utf-8", msg.as_bytes(), head_only).await;
        }
    }
}

fn extract_stream_hash_and_index(req: &ParsedHttpRequest) -> Option<(String, Option<i32>)> {
    if let Some(rest) = req.path.strip_prefix("/play/") {
        let mut parts = rest.split('/');
        let hash = parts.next()?.trim().to_ascii_lowercase();
        let idx = parts.next().and_then(|s| s.parse::<i32>().ok());
        if !hash.is_empty() {
            return Some((hash, idx));
        }
    }
    let link = query_param(&req.query, "link")?;
    let hash = torrserver_core::extract_infohash_from_magnet(&link)
        .unwrap_or_else(|| link.trim().to_ascii_lowercase());
    if hash.is_empty() {
        return None;
    }
    let idx = query_param(&req.query, "index").and_then(|s| s.parse::<i32>().ok());
    Some((hash, idx))
}

fn match_local_offline_file(
    entries: &[LanOfflineEntry],
    hash: &str,
    file_index: Option<i32>,
) -> Option<PathBuf> {
    let matches: Vec<&LanOfflineEntry> = entries
        .iter()
        .filter(|e| e.torrent_hash.eq_ignore_ascii_case(hash) && PathBuf::from(&e.save_path).is_file())
        .collect();
    if matches.is_empty() {
        return None;
    }
    if let Some(idx) = file_index {
        if let Some(exact) = matches.iter().find(|e| e.file_id == idx) {
            return Some(PathBuf::from(&exact.save_path));
        }
        // Single-file torrent tolerance (index 0 or 1)
        if matches.len() == 1 && idx <= 1 {
            return Some(PathBuf::from(&matches[0].save_path));
        }
        return None;
    }
    Some(PathBuf::from(&matches[0].save_path))
}

async fn handle_torrents_post(
    stream: &mut TcpStream,
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
) -> bool {
    let Ok(body_json) = serde_json::from_slice::<Value>(&req.body) else {
        return false;
    };
    let action = body_json
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("");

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
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &payload, false).await;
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
                        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &bytes, false).await;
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
            let v = build_virtual_torrent_json(&target_hash, &grp);
            let payload = serde_json::to_vec(&v).unwrap_or_else(|_| b"{}".to_vec());
            write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &payload, false).await;
            return true;
        }
    }
    false
}

async fn send_upstream(
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
) -> Result<reqwest::Response, reqwest::Error> {
    let url = format!("{}{}", snap.upstream_url.trim_end_matches('/'), req.target);
    let method = Method::from_bytes(req.method.as_bytes()).unwrap_or(Method::GET);
    let mut builder = http.request(method, &url);
    for key in ["range", "content-type", "accept", "if-range", "if-none-match", "authorization"] {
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

async fn forward_reqwest_response(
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
        if name.eq_ignore_ascii_case("transfer-encoding") || name.eq_ignore_ascii_case("connection") {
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
