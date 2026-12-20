use reqwest::Client;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use torrserver_core::{percent_encode_basic, LampaSyncRow, TorrentSort};

use super::dlna_server::spawn_dlna_ssdp_responder;
use super::lan_bridge_conn::handle_connection;
use super::lan_bridge_http::LanViewedEvent;
use super::lan_bridge_lampa::LampaSyncStore;
use super::lan_bridge_telemetry::LanBridgeTelemetry;
use super::tv_remux::{TvRemuxRegistry, TvRemuxSpec};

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

#[derive(Debug, Clone, Default)]
pub struct LanMusicEntry {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub save_path: String,
    pub size_bytes: u64,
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
    pub music_files: Vec<LanMusicEntry>,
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
            music_files: Vec::new(),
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
    telemetry: Arc<LanBridgeTelemetry>,
    tv_remux: Arc<TvRemuxRegistry>,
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
            telemetry: Arc::new(LanBridgeTelemetry::default()),
            tv_remux: Arc::new(TvRemuxRegistry::default()),
        }
    }

    pub fn set_tv_remux_session(&self, spec: TvRemuxSpec) -> String {
        let sid = spec.session_id.clone();
        let gen_id = spec.generation;
        self.tv_remux.set_session(spec);
        format!("{}/tv-remux/{sid}/{gen_id}/stream.ts", self.build_base_url())
    }

    pub fn clear_tv_remux_sync(&self) {
        self.tv_remux.clear_session_sync();
    }

    pub async fn stop_tv_remux(&self) {
        self.tv_remux.stop_all().await;
    }

    pub fn telemetry(&self) -> &Arc<LanBridgeTelemetry> {
        &self.telemetry
    }

    pub fn is_streaming_active(&self) -> bool {
        self.telemetry.is_streaming_active()
    }

    pub fn client_status_hint(&self) -> String {
        self.telemetry.format_status_ru(self.is_running(), self.active_port())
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

    pub fn build_music_url(&self, track_id: &str, save_path: &str) -> String {
        let base = self.build_base_url();
        let enc_id = percent_encode_basic(track_id);
        let fname = std::path::Path::new(save_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("track.mp3");
        let enc_file = percent_encode_basic(fname);
        format!("{base}/music/{enc_id}/{enc_file}")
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
        let telemetry_arc = Arc::clone(&self.telemetry);
        let remux_arc = Arc::clone(&self.tv_remux);
        let handle = tokio::spawn(async move {
            loop {
                let Ok((socket, peer)) = listener.accept().await else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                };
                let _ = socket.set_nodelay(true);
                let peer_ip = peer.ip().to_string();
                let st = Arc::clone(&state_arc);
                let cl = http.clone();
                let dd = Arc::clone(&dedup_arc);
                let pv = Arc::clone(&pending_arc);
                let ls = Arc::clone(&lampa_arc);
                let tm = Arc::clone(&telemetry_arc);
                let rx = Arc::clone(&remux_arc);
                tokio::spawn(async move {
                    handle_connection(socket, peer_ip, st, cl, dd, pv, ls, tm, rx).await;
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
        self.tv_remux.clear_session_sync();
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
