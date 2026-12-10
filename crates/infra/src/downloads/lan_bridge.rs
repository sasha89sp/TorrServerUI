use reqwest::Client;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use torrserver_core::{percent_encode_basic, LampaSyncRow, TorrentSort};

use super::dlna_server::{handle_dlna_request, spawn_dlna_ssdp_responder};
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
    pub auto_mark_viewed: bool,
    pub dlna_enabled: bool,
    pub active_sort: TorrentSort,
    pub offline_files: Vec<LanOfflineEntry>,
    pub viewed_by_hash: HashMap<String, Vec<i32>>,
    pub added_at_by_hash: HashMap<String, i64>,
}

impl Default for LanBridgeState {
    fn default() -> Self {
        Self {
            upstream_url: "http://127.0.0.1:8090".to_string(),
            upstream_auth_header: None,
            lan_ip: "127.0.0.1".to_string(),
            port: 8091,
            expose_offline_only: true,
            auto_mark_viewed: true,
            dlna_enabled: true,
            active_sort: TorrentSort::Newest,
            offline_files: Vec::new(),
            viewed_by_hash: HashMap::new(),
            added_at_by_hash: HashMap::new(),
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
/// syncs `/viewed` episode progress across TVs/Lampa, exposes offline-only entries if enabled,
/// and proxies everything else transparently to TorrServer MatriX.
#[derive(Clone)]
pub struct LanBridgeManager {
    state: Arc<Mutex<LanBridgeState>>,
    server: Arc<Mutex<Option<(u16, JoinHandle<()>)>>>,
    dlna_ssdp: Arc<Mutex<Option<JoinHandle<()>>>>,
    http: Client,
    viewed_dedup: Arc<Mutex<HashMap<(String, i32), Instant>>>,
    pending_viewed: Arc<Mutex<Vec<LanViewedEvent>>>,
    lampa_store: Arc<Mutex<LampaSyncStore>>,
}

impl Default for LanBridgeManager {
    fn default() -> Self { Self::new() }
}

impl LanBridgeManager {
    pub fn new() -> Self {
        let http = Client::builder().no_proxy().connect_timeout(Duration::from_secs(4)).build().unwrap_or_else(|_| Client::new());
        Self {
            state: Arc::new(Mutex::new(LanBridgeState::default())),
            server: Arc::new(Mutex::new(None)),
            dlna_ssdp: Arc::new(Mutex::new(None)),
            http,
            viewed_dedup: Arc::new(Mutex::new(HashMap::new())),
            pending_viewed: Arc::new(Mutex::new(Vec::new())),
            lampa_store: Arc::new(Mutex::new(LampaSyncStore::default())),
        }
    }

    pub fn update_state(&self, mut next: LanBridgeState) {
        if let Ok(pending) = self.pending_viewed.lock() {
            for ev in pending.iter() {
                let entry = next.viewed_by_hash.entry(ev.hash.clone()).or_default();
                if ev.viewed { if !entry.contains(&ev.file_id) { entry.push(ev.file_id); } } else { entry.retain(|&x| x != ev.file_id); }
            }
        }
        if let Ok(mut guard) = self.state.lock() { *guard = next; }
    }

    pub fn set_sort(&self, sort: TorrentSort) {
        if let Ok(mut guard) = self.state.lock() { guard.active_sort = sort; }
    }

    pub fn drain_viewed_events(&self) -> Vec<LanViewedEvent> {
        self.pending_viewed.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    pub fn seed_lampa_sync(&self, rows: Vec<LampaSyncRow>) {
        if let Ok(mut guard) = self.lampa_store.lock() { guard.seed_from_db(rows); }
    }

    pub fn take_dirty_lampa_sync(&self) -> Vec<LampaSyncRow> {
        self.lampa_store.lock().map(|mut g| g.take_dirty_rows()).unwrap_or_default()
    }

    pub fn record_pc_playback_progress(&self, hash: &str, file_id: i32, pos_secs: u64, dur_secs: u64) {
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() || pos_secs == 0 {
            return;
        }
        let pct = if dur_secs > 0 { ((pos_secs * 100) / dur_secs).min(100) } else { 0 };
        let mut map = serde_json::Map::new();
        map.insert(
            format!("tsui_{h}_{}", file_id.max(1)),
            serde_json::json!({ "hash": h, "file_id": file_id.max(1), "time": pos_secs, "duration": dur_secs, "percent": pct }),
        );
        if let Ok(mut g) = self.lampa_store.lock() {
            g.merge_kind_map("file_view", &map);
        }
    }

    pub fn is_running(&self) -> bool {
        self.server
            .lock()
            .map(|g| g.as_ref().map(|(_, h)| !h.is_finished()).unwrap_or(false))
            .unwrap_or(false)
    }

    pub fn active_port(&self) -> u16 {
        self.state.lock().map(|s| s.port).unwrap_or(8091)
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

    /// Ensures the Smart LAN Bridge listener and optional DLNA SSDP responder are active.
    pub async fn sync_listener(&self, enabled: bool, raw_port: u16) -> Result<bool, String> {
        let dlna_on = self.state.lock().map(|s| s.dlna_enabled).unwrap_or(true);
        self.sync_listener_with_dlna(enabled, raw_port, dlna_on).await
    }

    pub async fn sync_listener_with_dlna(
        &self,
        enabled: bool,
        raw_port: u16,
        dlna_enabled: bool,
    ) -> Result<bool, String> {
        let port = if raw_port < 1024 { 8091 } else { raw_port };
        if !enabled {
            self.stop();
            return Ok(false);
        }
        self.sync_dlna_ssdp(dlna_enabled);
        {
            let guard = self.server.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((bound_port, ref handle)) = *guard {
                if bound_port == port && !handle.is_finished() {
                    return Ok(true);
                }
            }
        }
        self.stop();
        self.sync_dlna_ssdp(dlna_enabled);

        let addr: SocketAddr = ([0, 0, 0, 0], port).into();
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| format!("Не удалось открыть LAN-мост на порту {port}: {e}"))?;

        let state_arc = Arc::clone(&self.state);
        let http = self.http.clone();
        let dedup_arc = Arc::clone(&self.viewed_dedup);
        let pending_arc = Arc::clone(&self.pending_viewed);
        let lampa_arc = Arc::clone(&self.lampa_store);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, _peer)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let _ = socket.set_nodelay(true);
                let st = Arc::clone(&state_arc);
                let cl = http.clone();
                let dd = Arc::clone(&dedup_arc);
                let pv = Arc::clone(&pending_arc);
                let ls = Arc::clone(&lampa_arc);
                tokio::spawn(async move {
                    handle_connection(socket, st, cl, dd, pv, ls).await;
                });
            }
        });

        if let Ok(mut guard) = self.server.lock() {
            *guard = Some((port, handle));
        }
        Ok(true)
    }

    fn sync_dlna_ssdp(&self, enabled: bool) {
        if let Ok(mut guard) = self.dlna_ssdp.lock() {
            if !enabled {
                if let Some(h) = guard.take() {
                    h.abort();
                }
                return;
            }
            let alive = guard.as_ref().map(|h| !h.is_finished()).unwrap_or(false);
            if !alive {
                *guard = spawn_dlna_ssdp_responder(Arc::clone(&self.state), true);
            }
        }
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.server.lock() {
            if let Some((_, handle)) = guard.take() {
                handle.abort();
            }
        }
        if let Ok(mut guard) = self.dlna_ssdp.lock() {
            if let Some(handle) = guard.take() {
                handle.abort();
            }
        }
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    state_arc: Arc<Mutex<LanBridgeState>>,
    http: Client,
    viewed_dedup: Arc<Mutex<HashMap<(String, i32), Instant>>>,
    pending_viewed: Arc<Mutex<Vec<LanViewedEvent>>>,
    lampa_store: Arc<Mutex<LampaSyncStore>>,
) {
    let Some(req) = read_http_request(&mut stream).await else { return; };
    let head_only = req.method == "HEAD";
    if req.method == "OPTIONS" {
        write_simple_response(&mut stream, "204 No Content", "text/plain", b"", true).await;
        return;
    }

    let snap = state_arc.lock().map(|g| g.clone()).unwrap_or_default();
    let range = req.headers.get("range").map(String::as_str);
    let trimmed_path = req.path.trim_end_matches('/');
    let norm_path = if trimmed_path.is_empty() { "/" } else { trimmed_path };

    // 1. `/all.m3u`, MSX, `/`, DLNA, Lampa sync plugin, and `/offline.m3u`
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

    // 3. Intercept Lampa/MatriX `/stream` and `/play/<hash>/<index>` when file is already on disk.
    // Never stream the MKV file for TorrServer probe/control flags (?stat, ?preload, ?m3u, ?m3u8, ?save).
    let mut offline_stat_fallback: Option<LanOfflineEntry> = None;
    if matches!(req.method.as_str(), "GET" | "HEAD")
        && (req.path.starts_with("/stream") || req.path.starts_with("/play/"))
    {
        if let Some((hash, index_opt)) = extract_stream_hash_and_index(&req) {
            let is_stream_path = req.path.starts_with("/stream");
            let is_preload = is_stream_path && has_query_flag(&req.query, "preload");
            let is_stat = is_stream_path && has_query_flag(&req.query, "stat");
            let is_meta_probe = is_stat
                || (is_stream_path
                    && (has_query_flag(&req.query, "m3u")
                        || has_query_flag(&req.query, "m3u8")
                        || has_query_flag(&req.query, "save")));

            let local_match = match_local_offline_entry(&snap.offline_files, &hash, index_opt);
            if is_preload {
                if local_match.is_some() {
                    write_simple_response(
                        &mut stream,
                        "200 OK",
                        "text/plain; charset=utf-8",
                        b"OK",
                        head_only,
                    )
                    .await;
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
                    stream_local_file(
                        &mut stream,
                        &PathBuf::from(&entry.save_path),
                        range,
                        head_only,
                    )
                    .await;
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
            write_simple_response(&mut stream, "200 OK", "text/plain; charset=utf-8", b"MatriX.OfflineBridge", head_only).await;
            return;
        }
        write_simple_response(&mut stream, "502 Bad Gateway", "text/plain", b"TorrServer offline", head_only).await;
        return;
    }

    // 6. Lampa `POST /torrents` (`add`, `list`, `get`) — keep TV sort order synced + optional offline entries
    if req.method == "POST" && norm_path == "/torrents" {
        if handle_torrents_post(&mut stream, &http, &state_arc, &snap, &req).await {
            return;
        }
    }

    // 7. Transparent reverse proxy to TorrServer MatriX for all other requests
    match send_upstream(&http, &snap, &req).await {
        Ok(resp) => {
            if !resp.status().is_success() {
                if let Some(ref entry) = offline_stat_fallback {
                    let payload = serde_json::to_vec(&build_offline_stat_json(entry))
                        .unwrap_or_else(|_| b"{}".to_vec());
                    write_simple_response(
                        &mut stream,
                        "200 OK",
                        "application/json; charset=utf-8",
                        &payload,
                        head_only,
                    )
                    .await;
                    return;
                }
            }
            forward_reqwest_response(&mut stream, resp, head_only).await;
        }
        Err(err) => {
            if let Some(ref entry) = offline_stat_fallback {
                let payload = serde_json::to_vec(&build_offline_stat_json(entry))
                    .unwrap_or_else(|_| b"{}".to_vec());
                write_simple_response(
                    &mut stream,
                    "200 OK",
                    "application/json; charset=utf-8",
                    &payload,
                    head_only,
                )
                .await;
                return;
            }
            let msg = format!("Upstream TorrServer unavailable: {err}");
            write_simple_response(
                &mut stream,
                "502 Bad Gateway",
                "text/plain; charset=utf-8",
                msg.as_bytes(),
                head_only,
            )
            .await;
        }
    }
}
