use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    EngineSettings, PlayerSettings, TorrentFilter, TorrentItem, TorrentSort,
};
use torrserver_infra::{
    fallback_matrix_releases, merge_live_with_backup, LocalEngineManager, MatriXRelease,
    TorrServerClient, TorrentsBackupStore,
};
use torrserver_platform::DetectedPlayer;

#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub down_bps: u64,
    pub up_bps: u64,
    pub cache_bytes: u64,
    pub ping_ms: u32,
    pub online: bool,
    pub version_label: String,
    pub silo_warning: String,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            down_bps: 0,
            up_bps: 0,
            cache_bytes: 0,
            ping_ms: 0,
            online: false,
            version_label: "MatriX Idle".to_string(),
            silo_warning: String::new(),
        }
    }
}

pub struct EngineContext {
    pub manager: LocalEngineManager,
    pub app_root: PathBuf,
    pub backup: Arc<Mutex<TorrentsBackupStore>>,
    pub live_torrents: Arc<Mutex<Vec<TorrentItem>>>,
    pub players: Arc<Mutex<Vec<DetectedPlayer>>>,
    pub releases: Arc<Mutex<Vec<MatriXRelease>>>,
    pub basic_auth_pass: Arc<Mutex<String>>,
    pub active_filter: Arc<Mutex<TorrentFilter>>,
    pub active_sort: Arc<Mutex<TorrentSort>>,
    pub search_query: Arc<Mutex<String>>,
    pub last_clipboard_magnet: Arc<Mutex<String>>,
    pub telemetry: Arc<Mutex<TelemetrySnapshot>>,
    pub downloading_matrix: Arc<AtomicBool>,
    pub scrape_notify: tokio::sync::Notify,
}

impl EngineContext {
    pub fn new(torrserver_dir: PathBuf, keep_alive_on_exit: bool, high_priority: bool) -> Self {
        let app_root = torrserver_dir
            .parent()
            .and_then(|u| u.parent())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| torrserver_dir.clone());
        let backup = TorrentsBackupStore::load(&torrserver_dir);
        let initial_torrents = merge_live_with_backup(&[], &backup.records);
        let manager = LocalEngineManager::new(torrserver_dir, keep_alive_on_exit, high_priority);
        Self {
            manager,
            app_root,
            backup: Arc::new(Mutex::new(backup)),
            live_torrents: Arc::new(Mutex::new(initial_torrents)),
            players: Arc::new(Mutex::new(Vec::new())),
            releases: Arc::new(Mutex::new(fallback_matrix_releases())),
            basic_auth_pass: Arc::new(Mutex::new(String::new())),
            active_filter: Arc::new(Mutex::new(TorrentFilter::All)),
            active_sort: Arc::new(Mutex::new(TorrentSort::Newest)),
            search_query: Arc::new(Mutex::new(String::new())),
            last_clipboard_magnet: Arc::new(Mutex::new(String::new())),
            telemetry: Arc::new(Mutex::new(TelemetrySnapshot::default())),
            downloading_matrix: Arc::new(AtomicBool::new(false)),
            scrape_notify: tokio::sync::Notify::new(),
        }
    }

    pub fn build_client(&self, engine: &EngineSettings) -> TorrServerClient {
        let auth = if !engine.basic_auth_user.trim().is_empty() {
            let pass = self
                .basic_auth_pass
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            Some((engine.basic_auth_user.clone(), pass))
        } else {
            None
        };
        TorrServerClient::new(engine.effective_base_url(), auth)
    }

    pub fn resolve_selected_player_exe(&self, player: &PlayerSettings) -> Option<PathBuf> {
        let custom = player.custom_exe_path.trim();
        if !custom.is_empty() {
            let p = torrserver_platform::resolve_portable_path(&self.app_root, custom);
            if p.is_file() {
                return Some(p);
            }
        }
        let selected_id = player.selected_player.trim();
        if selected_id == torrserver_platform::BUNDLED_MPV_ID
            || (selected_id.is_empty() && player.use_embedded_player)
        {
            let user_data = self.app_root.join("UserData");
            if let Some(bundled) = torrserver_platform::find_bundled_mpv_exe_with_root(Some(&user_data)) {
                return Some(bundled);
            }
        }
        if let Ok(list) = self.players.lock() {
            if !selected_id.is_empty() {
                if let Some(found) = list.iter().find(|p| p.id == selected_id && p.exe_path.is_file()) {
                    return Some(found.exe_path.clone());
                }
            } else if cfg!(target_os = "macos") {
                if let Some(best) = crate::simple_mode_bridge::pick_preferred_macos_player(&list) {
                    if best.exe_path.is_file() {
                        return Some(best.exe_path.clone());
                    }
                }
            }
        }
        None
    }

    pub fn find_torrent(&self, hash: &str) -> Option<TorrentItem> {
        let target = hash.trim().to_ascii_lowercase();
        self.live_torrents
            .lock()
            .ok()?
            .iter()
            .find(|t| t.hash.eq_ignore_ascii_case(&target))
            .cloned()
    }
}
