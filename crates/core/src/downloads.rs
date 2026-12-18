use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadBackendKind {
    Rqbit,
    Aria2,
    Hybrid,
    Matrix,
}

impl Default for DownloadBackendKind {
    fn default() -> Self {
        Self::Hybrid
    }
}

impl DownloadBackendKind {
    pub fn toggle(self) -> Self {
        self.toggle_for_platform(true)
    }

    pub fn toggle_for_platform(self, supports_aria2: bool) -> Self {
        if !supports_aria2 {
            return match self {
                Self::Rqbit => Self::Hybrid,
                Self::Hybrid | Self::Aria2 => Self::Matrix,
                Self::Matrix => Self::Rqbit,
            };
        }
        match self {
            Self::Rqbit => Self::Aria2,
            Self::Aria2 => Self::Hybrid,
            Self::Hybrid => Self::Matrix,
            Self::Matrix => Self::Rqbit,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Rqbit => 0,
            Self::Aria2 => 1,
            Self::Hybrid => 2,
            Self::Matrix => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Aria2,
            2 => Self::Hybrid,
            3 => Self::Matrix,
            _ => Self::Rqbit,
        }
    }

    pub fn as_platform_index(self, supports_aria2: bool) -> i32 {
        if supports_aria2 {
            self.as_index()
        } else {
            match self {
                Self::Rqbit => 0,
                Self::Matrix => 2,
                Self::Hybrid | Self::Aria2 => 1,
            }
        }
    }

    pub fn from_platform_index(idx: i32, supports_aria2: bool) -> Self {
        if supports_aria2 {
            Self::from_index(idx)
        } else {
            match idx {
                0 => Self::Rqbit,
                2 => Self::Matrix,
                _ => Self::Hybrid,
            }
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rqbit => "rqbit",
            Self::Aria2 => "aria2",
            Self::Hybrid => "hybrid",
            Self::Matrix => "matrix",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aria2" => Self::Aria2,
            "hybrid" => Self::Hybrid,
            "matrix" => Self::Matrix,
            _ => Self::Rqbit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedingMode {
    Off,
    Ratio1,
    Ratio2,
    TimedHours,
    #[serde(alias = "unlimited")]
    UntilExit,
}

impl Default for SeedingMode {
    fn default() -> Self {
        Self::Ratio1
    }
}

impl SeedingMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::Ratio1 => 1,
            Self::Ratio2 => 2,
            Self::TimedHours => 3,
            Self::UntilExit => 4,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Off,
            2 => Self::Ratio2,
            3 => Self::TimedHours,
            4 => Self::UntilExit,
            _ => Self::Ratio1,
        }
    }

    pub fn target_ratio(self) -> Option<f64> {
        match self {
            Self::Ratio1 => Some(1.0),
            Self::Ratio2 => Some(2.0),
            _ => None,
        }
    }

    /// Returns `aria2c --seed-ratio` argument, or `None` when seeding is disabled (`--seed-time=0`).
    pub fn aria2_seed_ratio(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::Ratio1 => Some("1.0"),
            Self::Ratio2 => Some("2.0"),
            Self::TimedHours | Self::UntilExit => Some("0.0"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Seeding,
    Paused,
    PausedStream,
    Completed,
    Error,
}

impl Default for DownloadStatus {
    fn default() -> Self {
        Self::Queued
    }
}

impl DownloadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Seeding => "seeding",
            Self::Paused => "paused",
            Self::PausedStream => "paused_stream",
            Self::Completed => "completed",
            Self::Error => "error",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "downloading" => Self::Downloading,
            "seeding" => Self::Seeding,
            "paused" => Self::Paused,
            "paused_stream" => Self::PausedStream,
            "completed" => Self::Completed,
            "error" => Self::Error,
            _ => Self::Queued,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OfflineDownloadRecord {
    pub id: String,
    pub torrent_hash: String,
    pub torrent_title: String,
    pub file_id: i32,
    pub file_name: String,
    /// Exact final file path on disk (used for `✓ На диске` offline playback and Reveal in Finder).
    pub save_path: String,
    pub size_bytes: u64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub speed_bps: u64,
    pub upload_speed_bps: u64,
    pub status: DownloadStatus,
    pub backend: DownloadBackendKind,
    pub watched: bool,
    pub error_message: String,
    pub updated_at: i64,
    #[serde(default)]
    pub source_label: String,
    #[serde(default)]
    pub blake3_hex: String,
    #[serde(default)]
    pub sequential: bool,
    #[serde(default)]
    pub quarantine_ack: bool,
    #[serde(default)]
    pub priority_order: i64,
    #[serde(default)]
    pub files_json: String,
    #[serde(default)]
    pub magnet_uri: String,
}

impl Default for OfflineDownloadRecord {
    fn default() -> Self {
        Self {
            id: String::new(),
            torrent_hash: String::new(),
            torrent_title: String::new(),
            file_id: 1,
            file_name: String::new(),
            save_path: String::new(),
            size_bytes: 0,
            downloaded_bytes: 0,
            uploaded_bytes: 0,
            speed_bps: 0,
            upload_speed_bps: 0,
            status: DownloadStatus::Queued,
            backend: DownloadBackendKind::Matrix,
            watched: false,
            error_message: String::new(),
            updated_at: 0,
            source_label: String::new(),
            blake3_hex: String::new(),
            sequential: false,
            quarantine_ack: false,
            priority_order: 0,
            files_json: String::new(),
            magnet_uri: String::new(),
        }
    }
}

impl OfflineDownloadRecord {
    pub fn is_on_disk(&self) -> bool {
        matches!(self.status, DownloadStatus::Completed | DownloadStatus::Seeding)
    }

    pub fn progress_pct(&self) -> f32 {
        if self.is_on_disk() {
            return 100.0;
        }
        if self.size_bytes == 0 {
            return 0.0;
        }
        ((self.downloaded_bytes as f64 / self.size_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32
    }

    pub fn ratio(&self) -> f64 {
        let denom = self.size_bytes.max(self.downloaded_bytes);
        if denom == 0 {
            0.0
        } else {
            self.uploaded_bytes as f64 / denom as f64
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadSettings {
    pub backend: DownloadBackendKind,
    /// 0 = unlimited; otherwise 5, 10, 20 MB/s.
    pub speed_limit_mbps: u32,
    /// Unified upload rate limit (MB/s) for seeding (`librqbit` & `aria2c`): 0 = unlimited, or 1, 2, 5, 10.
    pub aria2_upload_limit_mbps: u32,
    /// 1..=3 parallel downloads for `librqbit` / `aria2c` (MatriX backend is always sequential 1).
    pub aria2_parallel: u8,
    /// Global master switch: help seed downloaded files (movies, series, music). Default OFF.
    pub seeding_enabled: bool,
    /// Android-only guard: allow seeding strictly on unmetered Wi-Fi.
    pub seeding_wifi_only: bool,
    /// Auto-stop time window (minutes) when `SeedingMode::TimedHours` is active (default 120 = 2 h).
    pub seeding_time_limit_mins: u32,
    /// Unified seeding stop policy (`Off`, `Ratio1`, `Ratio2`, `TimedHours`, `UntilExit`).
    pub aria2_seeding_mode: SeedingMode,
    pub aria2_seed_time_zero: bool,
    /// true = `file-allocation=trunc`, false = `file-allocation=none`.
    pub aria2_file_alloc_trunc: bool,
    pub aria2_dht_pex: bool,
    /// Automatically pause downloads/seeding while video streaming is active in TorrServer.
    pub aria2_auto_pause_on_play: bool,
    /// Automatically fall back to MatriX if primary download engine fails or binary is missing.
    pub aria2_fallback_matrix: bool,
    pub aria2_custom_path: String,
    pub aria2_rpc_port: u16,
    pub aria2_bt_port: u16,
    /// Dedicated BitTorrent listen port for built-in `librqbit` (distinct from TorrServer 8090 & aria2 51413).
    pub rqbit_bt_port: u16,
    /// Enable UPnP/NAT-PMP port mapping in `librqbit` for higher seeding reachability.
    pub rqbit_upnp_enabled: bool,
    /// Enable DHT + PEX + Local Service Discovery in `librqbit`.
    pub rqbit_dht_pex_enabled: bool,
    pub custom_downloads_dir: String,
    pub wake_lock_enabled: bool,
    pub wake_lock_on_lan_stream: bool,
    pub refresh_lan_on_wake: bool,
    pub check_matrix_releases_on_start: bool,
    /// Smart LAN Bridge for Lampa / Smart TV (`http://<LAN_IP>:8091` + `/offline.m3u`).
    pub lan_bridge_enabled: bool,
    pub lan_bridge_port: u16,
    /// When true, files downloaded to disk appear in Lampa even if removed from TorrServer.
    pub lan_bridge_expose_offline_only: bool,
    /// Automatically mark series/files as viewed across TVs when streamed via Smart LAN Bridge.
    pub lan_bridge_auto_mark_viewed: bool,
    /// Built-in UPnP/DLNA MediaServer on the Smart LAN Bridge (for older Samsung Orsay/Tizen TVs).
    pub dlna_server_enabled: bool,
    /// Remembered UDN of the preferred DLNA MediaRenderer TV for 1-click casting.
    pub preferred_tv_udn: String,
    /// Organize downloads automatically into category subfolders (`Фильмы`, `Сериалы`, `Музыка`, ...).
    pub category_folders: bool,
    /// Apply quiet daytime download cap (`09:00..23:00`).
    pub quiet_schedule_enabled: bool,
    pub quiet_limit_mbps: u32,
    pub on_complete_action: crate::DownloadsOnCompleteAction,
    pub search_history: Vec<String>,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            backend: DownloadBackendKind::Hybrid,
            speed_limit_mbps: 0,
            aria2_upload_limit_mbps: 2,
            aria2_parallel: 2,
            seeding_enabled: false,
            seeding_wifi_only: true,
            seeding_time_limit_mins: 120,
            aria2_seeding_mode: SeedingMode::Ratio1,
            aria2_seed_time_zero: false,
            aria2_file_alloc_trunc: true,
            aria2_dht_pex: true,
            aria2_auto_pause_on_play: true,
            aria2_fallback_matrix: true,
            aria2_custom_path: String::new(),
            aria2_rpc_port: 16800,
            aria2_bt_port: 51413,
            rqbit_bt_port: 51513,
            rqbit_upnp_enabled: true,
            rqbit_dht_pex_enabled: true,
            custom_downloads_dir: String::new(),
            wake_lock_enabled: true,
            wake_lock_on_lan_stream: true,
            refresh_lan_on_wake: true,
            check_matrix_releases_on_start: true,
            lan_bridge_enabled: true,
            lan_bridge_port: 8091,
            lan_bridge_expose_offline_only: true,
            lan_bridge_auto_mark_viewed: true,
            dlna_server_enabled: true,
            preferred_tv_udn: String::new(),
            category_folders: true,
            quiet_schedule_enabled: false,
            quiet_limit_mbps: 5,
            on_complete_action: crate::DownloadsOnCompleteAction::Nothing,
            search_history: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineTrafficStats {
    pub total_downloaded_bytes: u64,
    pub total_uploaded_bytes: u64,
    pub active_seeding_count: u32,
    pub live_down_bps: u64,
    pub live_up_bps: u64,
}

impl OfflineTrafficStats {
    pub fn ratio(&self) -> f64 {
        if self.total_downloaded_bytes == 0 {
            0.0
        } else {
            self.total_uploaded_bytes as f64 / self.total_downloaded_bytes as f64
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageUsageSummary {
    pub downloads_bytes: u64,
    pub watched_downloads_bytes: u64,
    pub music_bytes: u64,
    pub music_cache_bytes: u64,
    pub posters_bytes: u64,
    pub ts_cache_bytes: u64,
    pub backups_bytes: u64,
    pub free_disk_bytes: u64,
    #[serde(default)]
    pub categories: Vec<crate::StorageCategoryStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LampaSyncRow {
    pub kind: String,
    pub key: String,
    pub payload_json: String,
    pub updated_at: i64,
}

/// Exact playback position in seconds for a torrent file (synced from PC MPV/VLC IPC and Lampa).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackPosition {
    pub hash: String,
    pub file_id: i32,
    pub position_secs: u64,
    pub duration_secs: u64,
    pub updated_at: i64,
}

impl PlaybackPosition {
    pub fn progress_pct(&self) -> u8 {
        if self.duration_secs == 0 {
            return 0;
        }
        ((self.position_secs.saturating_mul(100)) / self.duration_secs).min(100) as u8
    }

    pub fn should_resume(&self) -> bool {
        if self.position_secs < 10 {
            return false;
        }
        if self.duration_secs > 0 && self.progress_pct() >= 92 {
            return false;
        }
        true
    }
}

pub fn format_mmss(total_secs: u64) -> String {
    let hrs = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hrs > 0 {
        format!("{hrs}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

