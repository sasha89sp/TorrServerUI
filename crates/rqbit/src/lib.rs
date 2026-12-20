mod control;
mod manager;
mod snapshot;
#[cfg(not(feature = "engine"))]
mod sidecar;
#[cfg(not(feature = "engine"))]
mod sidecar_http;

pub use manager::RqbitManager;
#[cfg(not(feature = "engine"))]
pub use sidecar::{
    locate_rqbit_binary, register_rqbit_process_hooks, register_rqbit_search_dirs,
};
#[cfg(feature = "engine")]
pub fn register_rqbit_search_dirs(_dirs: Vec<std::path::PathBuf>) {}
#[cfg(feature = "engine")]
pub fn register_rqbit_process_hooks(
    _on_spawn: fn(&std::process::Child),
    _on_stop: fn(),
) {
}
#[cfg(feature = "engine")]
pub fn locate_rqbit_binary(_state_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    None
}

use std::fs;
use std::path::{Path, PathBuf};

/// Idle duration after which the On-Demand `rqbit` session shuts down cleanly (10 min, RAM -> 0 MB).
pub const IDLE_SHUTDOWN_SECS: u64 = 600;

#[derive(Debug, Clone)]
pub struct RqbitConfig {
    pub default_output_dir: PathBuf,
    pub state_dir: PathBuf,
    pub torrents_meta_dir: PathBuf,
    pub bt_port: u16,
    pub upnp_enabled: bool,
    pub dht_pex_enabled: bool,
    pub download_limit_mbps: u32,
    pub upload_limit_mbps: u32,
}

impl RqbitConfig {
    pub fn download_limit_bps(&self) -> Option<std::num::NonZeroU32> {
        mbps_to_bps(self.download_limit_mbps)
    }

    pub fn upload_limit_bps(&self) -> Option<std::num::NonZeroU32> {
        mbps_to_bps(self.upload_limit_mbps)
    }
}

pub fn mbps_to_bps(mbps: u32) -> Option<std::num::NonZeroU32> {
    if mbps == 0 {
        return None;
    }
    let bps = mbps.saturating_mul(1_048_576);
    std::num::NonZeroU32::new(bps)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RqbitRuntimeState {
    Sleeping,
    Starting,
    Active,
    PausedForStream,
    Disabled,
}

#[derive(Debug, Clone)]
pub struct RqbitRuntimeSnapshot {
    pub state: RqbitRuntimeState,
    pub active_downloads: u32,
    pub active_seeding: u32,
    pub live_down_bps: u64,
    pub live_up_bps: u64,
    pub paused_for_stream: bool,
    pub last_error: String,
}

impl Default for RqbitRuntimeSnapshot {
    fn default() -> Self {
        Self {
            state: RqbitRuntimeState::Sleeping,
            active_downloads: 0,
            active_seeding: 0,
            live_down_bps: 0,
            live_up_bps: 0,
            paused_for_stream: false,
            last_error: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RqbitStartRequest {
    pub hash: String,
    pub magnet: String,
    pub output_dir: PathBuf,
    pub target_file_name: String,
    pub target_file_id: i32,
    pub target_file_size: u64,
    pub seeding_only: bool,
    pub extra_trackers: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RqbitStartedTask {
    pub torrent_id: usize,
    pub selected_file_index: Option<usize>,
    pub resolved_disk_path: Option<PathBuf>,
    pub selected_file_len: u64,
}

#[derive(Debug, Clone, Default)]
pub struct RqbitTorrentSnapshot {
    pub torrent_id: usize,
    pub is_live: bool,
    pub is_paused: bool,
    pub is_initializing: bool,
    pub finished: bool,
    pub progress_bytes: u64,
    pub total_bytes: u64,
    pub uploaded_bytes: u64,
    pub down_bps: u64,
    pub up_bps: u64,
    pub error: Option<String>,
}

pub fn normalize_hash(hash: &str) -> String {
    hash.trim().to_ascii_lowercase()
}

pub fn torrent_meta_path(meta_dir: &Path, hash: &str) -> PathBuf {
    let clean: String = normalize_hash(hash)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let stem = if clean.is_empty() {
        "unknown".to_string()
    } else {
        clean
    };
    meta_dir.join(format!("{stem}.torrent"))
}

pub fn save_torrent_meta_bytes(meta_dir: &Path, hash: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    if bytes.is_empty() {
        return Err("empty torrent metadata".to_string());
    }
    fs::create_dir_all(meta_dir)
        .map_err(|e| format!("cannot create torrents_meta dir: {e}"))?;
    let path = torrent_meta_path(meta_dir, hash);
    if !path.is_file() {
        fs::write(&path, bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(path)
}

pub fn load_torrent_meta_bytes(meta_dir: &Path, hash: &str) -> Option<Vec<u8>> {
    let path = torrent_meta_path(meta_dir, hash);
    let data = fs::read(path).ok()?;
    if data.is_empty() { None } else { Some(data) }
}

/// Finds the best matching 0-based file index inside a torrent's file list.
pub fn match_file_index(
    files: &[(PathBuf, u64)],
    target_name: &str,
    target_file_id: i32,
    target_size: u64,
) -> Option<usize> {
    if files.is_empty() {
        return None;
    }
    let needle = target_name
        .trim()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let needle_leaf = needle.rsplit('/').next().unwrap_or(&needle);

    if !needle.is_empty() {
        if let Some(idx) = files.iter().position(|(p, _)| {
            p.to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase()
                == needle
        }) {
            return Some(idx);
        }
        if let Some(idx) = files.iter().position(|(p, _)| {
            p.file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase() == needle_leaf)
                .unwrap_or(false)
        }) {
            return Some(idx);
        }
    }

    if target_size > 0 {
        if let Some(idx) = files.iter().position(|(_, len)| *len == target_size) {
            return Some(idx);
        }
    }

    if target_file_id >= 1 {
        let zero_based = (target_file_id - 1) as usize;
        if zero_based < files.len() {
            return Some(zero_based);
        }
    }
    if files.len() == 1 {
        return Some(0);
    }
    None
}

pub fn is_engine_compiled() -> bool {
    cfg!(feature = "engine") || locate_rqbit_binary(Path::new("")).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_file_by_leaf_size_or_id() {
        let files = vec![
            (PathBuf::from("Album/01 - Intro.flac"), 12_000),
            (PathBuf::from("Album/02 - Main.flac"), 48_000),
        ];
        assert_eq!(match_file_index(&files, "02 - Main.flac", 1, 0), Some(1));
        assert_eq!(match_file_index(&files, "", 0, 48_000), Some(1));
        assert_eq!(match_file_index(&files, "", 1, 0), Some(0));
    }
}
