use crate::models::TorrentFile;
use crate::torrents_logic::percent_encode_basic;
use serde::{Deserialize, Serialize};

pub const PLAYLIST_ALL_ID: &str = "all";
pub const PLAYLIST_MINE_ID: &str = "mine";
pub const PLAYLIST_SHARED_ID: &str = "shared";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub is_system: bool,
    pub revision: i64,
    pub updated_at: i64,
}

impl Default for Playlist {
    fn default() -> Self {
        Self {
            id: PLAYLIST_MINE_ID.to_string(),
            name: "Мой".to_string(),
            is_system: false,
            revision: 1,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistSettings {
    /// Device-local default playlist shown at startup ("all", "mine", "shared", or custom ID).
    pub default_playlist_id: String,
    /// When enabled, hides other users' playlists on this device (keeps default + shared).
    pub hide_other_playlists: bool,
    /// Default target playlist when adding torrents from Search or Quick Add.
    pub target_add_playlist_id: String,
    /// When enabled, only playlists listed in `published_playlist_ids` are pushed to TorrServer (Lampa / TV).
    pub publish_selected_only: bool,
    /// Playlist IDs published to TorrServer MatriX when `publish_selected_only` is true.
    pub published_playlist_ids: Vec<String>,
}

impl Default for PlaylistSettings {
    fn default() -> Self {
        Self {
            default_playlist_id: PLAYLIST_ALL_ID.to_string(),
            hide_other_playlists: false,
            target_add_playlist_id: PLAYLIST_MINE_ID.to_string(),
            publish_selected_only: false,
            published_playlist_ids: vec![PLAYLIST_MINE_ID.to_string()],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadBackendKind {
    Matrix,
    Aria2,
    Hybrid,
}

impl Default for DownloadBackendKind {
    fn default() -> Self {
        Self::Matrix
    }
}

impl DownloadBackendKind {
    pub fn toggle(self) -> Self {
        match self {
            Self::Matrix => Self::Aria2,
            Self::Aria2 => Self::Hybrid,
            Self::Hybrid => Self::Matrix,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Matrix => 0,
            Self::Aria2 => 1,
            Self::Hybrid => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Aria2,
            2 => Self::Hybrid,
            _ => Self::Matrix,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matrix => "matrix",
            Self::Aria2 => "aria2",
            Self::Hybrid => "hybrid",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aria2" => Self::Aria2,
            "hybrid" => Self::Hybrid,
            _ => Self::Matrix,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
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
            Self::Paused => "paused",
            Self::PausedStream => "paused_stream",
            Self::Completed => "completed",
            Self::Error => "error",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "downloading" => Self::Downloading,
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
    pub speed_bps: u64,
    pub status: DownloadStatus,
    pub backend: DownloadBackendKind,
    pub watched: bool,
    pub error_message: String,
    pub updated_at: i64,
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
            speed_bps: 0,
            status: DownloadStatus::Queued,
            backend: DownloadBackendKind::Matrix,
            watched: false,
            error_message: String::new(),
            updated_at: 0,
        }
    }
}

impl OfflineDownloadRecord {
    pub fn progress_pct(&self) -> f32 {
        if self.status == DownloadStatus::Completed {
            return 100.0;
        }
        if self.size_bytes == 0 {
            return 0.0;
        }
        ((self.downloaded_bytes as f64 / self.size_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadSettings {
    pub backend: DownloadBackendKind,
    /// 0 = unlimited; otherwise 5, 10, 20 MB/s.
    pub speed_limit_mbps: u32,
    /// 1..=3 parallel downloads for aria2c (MatriX backend is always sequential 1).
    pub aria2_parallel: u8,
    pub aria2_seed_time_zero: bool,
    /// true = `file-allocation=trunc`, false = `file-allocation=none`.
    pub aria2_file_alloc_trunc: bool,
    pub aria2_dht_pex: bool,
    /// Automatically pause/throttle aria2c while streaming in TorrServer.
    pub aria2_auto_pause_on_play: bool,
    /// Automatically fall back to MatriX if aria2c binary is missing or fails.
    pub aria2_fallback_matrix: bool,
    pub aria2_custom_path: String,
    pub aria2_rpc_port: u16,
    pub aria2_bt_port: u16,
    pub custom_downloads_dir: String,
    pub wake_lock_enabled: bool,
    pub refresh_lan_on_wake: bool,
    pub check_matrix_releases_on_start: bool,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            backend: DownloadBackendKind::Matrix,
            speed_limit_mbps: 0,
            aria2_parallel: 2,
            aria2_seed_time_zero: true,
            aria2_file_alloc_trunc: true,
            aria2_dht_pex: true,
            aria2_auto_pause_on_play: true,
            aria2_fallback_matrix: true,
            aria2_custom_path: String::new(),
            aria2_rpc_port: 16800,
            aria2_bt_port: 51413,
            custom_downloads_dir: String::new(),
            wake_lock_enabled: true,
            refresh_lan_on_wake: true,
            check_matrix_releases_on_start: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageUsageSummary {
    pub downloads_bytes: u64,
    pub watched_downloads_bytes: u64,
    pub posters_bytes: u64,
    pub ts_cache_bytes: u64,
    pub backups_bytes: u64,
    pub free_disk_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartPlayTarget {
    pub file_id: i32,
    pub file_name: String,
    pub episode_tag: Option<String>,
    pub is_resume: bool,
}

/// Picks the next unwatched video file for series or the primary movie file.
pub fn select_next_unwatched_file(
    files: &[TorrentFile],
    watched_file_ids: &[i32],
) -> Option<SmartPlayTarget> {
    let mut video_files: Vec<&TorrentFile> = files.iter().filter(|f| f.is_video).collect();
    if video_files.is_empty() {
        video_files = files.iter().collect();
    }
    if video_files.is_empty() {
        return None;
    }

    if video_files.len() == 1 {
        let f = video_files[0];
        return Some(SmartPlayTarget {
            file_id: f.id,
            file_name: f.path.clone(),
            episode_tag: extract_episode_code(&f.path),
            is_resume: false,
        });
    }

    let is_episodic = video_files.iter().any(|f| extract_episode_code(&f.path).is_some());
    let next_unwatched = if is_episodic {
        video_files
            .iter()
            .find(|f| !f.watched && !watched_file_ids.contains(&f.id))
            .copied()
            .unwrap_or(video_files[0])
    } else {
        video_files
            .iter()
            .filter(|f| !f.watched && !watched_file_ids.contains(&f.id))
            .max_by_key(|f| f.size_bytes)
            .copied()
            .or_else(|| video_files.iter().max_by_key(|f| f.size_bytes).copied())
            .unwrap_or(video_files[0])
    };

    let has_watched_any = video_files
        .iter()
        .any(|f| f.watched || watched_file_ids.contains(&f.id));

    Some(SmartPlayTarget {
        file_id: next_unwatched.id,
        file_name: next_unwatched.path.clone(),
        episode_tag: extract_episode_code(&next_unwatched.path),
        is_resume: is_episodic && has_watched_any,
    })
}

/// Extracts canonical `S01E05`-style code from a filename when present.
pub fn extract_episode_code(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let len = bytes.len();
    for i in 0..len {
        let b = bytes[i].to_ascii_uppercase();
        if b == b'S' && i + 4 < len && bytes[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < len && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j < len && bytes[j].to_ascii_uppercase() == b'E' {
                let mut k = j + 1;
                while k < len && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1 {
                    let s_num: u32 = path[i + 1..j].parse().unwrap_or(1);
                    let e_num: u32 = path[j + 1..k].parse().unwrap_or(1);
                    return Some(format!("S{s_num:02}E{e_num:02}"));
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistExportItem {
    pub hash: String,
    pub title: String,
    pub magnet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistExportBundle {
    pub playlist_id: String,
    pub playlist_name: String,
    pub exported_at: i64,
    pub items: Vec<PlaylistExportItem>,
}

pub fn export_playlist_json(
    playlist: &Playlist,
    items: &[PlaylistExportItem],
    now_unix: i64,
) -> String {
    let bundle = PlaylistExportBundle {
        playlist_id: playlist.id.clone(),
        playlist_name: playlist.name.clone(),
        exported_at: now_unix,
        items: items.to_vec(),
    };
    serde_json::to_string_pretty(&bundle).unwrap_or_else(|_| "{}".to_string())
}

pub fn export_playlist_m3u(base_url: &str, items: &[PlaylistExportItem]) -> String {
    let base = base_url.trim_end_matches('/');
    let mut out = String::from("#EXTM3U\n");
    for item in items {
        let title = item.title.replace(['\r', '\n'], " ");
        let encoded_name = percent_encode_basic(&title);
        out.push_str(&format!("#EXTINF:-1,{title}\n"));
        out.push_str(&format!(
            "{base}/stream/{encoded_name}?link={}&index=1&play\n",
            item.hash
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_next_unwatched_episode() {
        let files = vec![
            TorrentFile {
                id: 1,
                path: "Show.S01E01.mkv".into(),
                size_bytes: 1000,
                is_video: true,
                watched: true,
                codec: "HEVC".into(),
            },
            TorrentFile {
                id: 2,
                path: "Show.S01E02.mkv".into(),
                size_bytes: 1000,
                is_video: true,
                watched: false,
                codec: "HEVC".into(),
            },
        ];
        let target = select_next_unwatched_file(&files, &[]).expect("target");
        assert_eq!(target.file_id, 2);
        assert_eq!(target.episode_tag.as_deref(), Some("S01E02"));
        assert!(target.is_resume);
    }
}
