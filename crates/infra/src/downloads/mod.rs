pub mod aria2;
pub mod aria2_installer;
pub mod aria2_rpc;
pub mod dlna_cast;
pub mod dlna_cast_ctrl;
pub mod dlna_server;
pub mod lan_bridge;
mod lan_bridge_conn;
pub mod lan_bridge_http;
pub mod lan_bridge_lampa;
mod lan_bridge_lampa_js;
pub mod lan_bridge_msx;
pub mod lan_bridge_proxy;
pub mod lan_bridge_telemetry;
pub mod matrix_dl;
pub mod security;
pub mod tv_remux;

pub use aria2::{Aria2Manager, Aria2RuntimeState};
pub use aria2_installer::download_aria2_binary_with_proxy;
pub use aria2_rpc::{
    match_aria2_file_index, merge_magnet_trackers, Aria2FileEntry, Aria2TaskStatus,
};
pub use dlna_cast::{
    cast_audio_to_renderer, cast_media_to_renderer, cast_stream_to_renderer, discover_tv_renderers,
    get_renderer_transport_state, is_dlna_connection_error, stop_renderer, DlnaRendererDevice,
};
pub use dlna_cast_ctrl::{
    format_dlna_hms, get_renderer_position_info, get_renderer_volume, parse_dlna_hms,
    pause_renderer, resume_renderer, seek_renderer, set_renderer_mute, set_renderer_volume,
    DlnaPositionInfo,
};
pub use lan_bridge::{LanBridgeManager, LanBridgeState, LanMusicEntry, LanOfflineEntry};
pub use lan_bridge_http::LanViewedEvent;
pub use lan_bridge_lampa::LampaSyncStore;
pub use lan_bridge_telemetry::{LanBridgeTelemetry, StreamWakeGuard};
pub use matrix_dl::{
    download_via_matrix_http, MatrixDownloadOutcome, MatrixDownloadRequest, MatrixProgressUpdate,
};
pub use security::{
    compute_file_blake3_hex, effective_download_limit_mbps, resolve_category_download_dir,
};
pub use tv_remux::{TvRemuxRegistry, TvRemuxSpec};

use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{OfflineDownloadRecord, StorageUsageSummary};
use torrserver_platform::{free_disk_space_bytes, DataPaths};

/// Resolves the exact final save path on disk:
/// multi-file torrents are organized inside a sanitized torrent subfolder; single-file torrents directly in `downloads_dir`.
pub fn resolve_download_target_path(
    downloads_dir: &Path,
    torrent_title: &str,
    file_name: &str,
    is_multi_file: bool,
) -> PathBuf {
    let base_file = Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);
    let safe_file = sanitize_fs_segment(base_file);
    if is_multi_file {
        let safe_dir = sanitize_fs_segment(torrent_title);
        downloads_dir.join(safe_dir).join(safe_file)
    } else {
        downloads_dir.join(safe_file)
    }
}

pub fn sanitize_fs_segment(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                || c.is_control()
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']).to_string();
    if trimmed.is_empty() {
        "media_file".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

/// Computes total disk usage for Downloads, Posters Cache, TorrServer Cache, DB Backups, and free volume space.
pub fn compute_storage_usage(
    paths: &DataPaths,
    downloads_dir: &Path,
    records: &[OfflineDownloadRecord],
) -> StorageUsageSummary {
    let downloads_bytes = directory_size_bytes(downloads_dir);
    let watched_downloads_bytes = records
        .iter()
        .filter(|r| r.is_on_disk() && r.watched)
        .map(|r| {
            fs::metadata(&r.save_path)
                .map(|m| m.len())
                .unwrap_or(r.size_bytes)
        })
        .sum();
    let posters_bytes = directory_size_bytes(&paths.posters_dir);
    let ts_cache_bytes = directory_size_bytes(&paths.ts_cache_dir);
    let backups_bytes = directory_size_bytes(&paths.backups_dir);
    let free_disk_bytes = free_disk_space_bytes(downloads_dir);

    StorageUsageSummary {
        downloads_bytes,
        watched_downloads_bytes,
        music_bytes: 0,
        music_cache_bytes: 0,
        posters_bytes,
        ts_cache_bytes,
        backups_bytes,
        free_disk_bytes,
        categories: Vec::new(),
    }
}

/// Clears cached posters and metadata JSONs inside `posters_dir` returning reclaimed bytes.
pub fn clear_poster_cache(paths: &DataPaths) -> Result<u64, String> {
    let before = directory_size_bytes(&paths.posters_dir);
    if paths.posters_dir.exists() {
        for entry in fs::read_dir(&paths.posters_dir)
            .map_err(|e| format!("Не удалось прочитать каталог постеров: {e}"))?
            .flatten()
        {
            let p = entry.path();
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
    }
    let after = directory_size_bytes(&paths.posters_dir);
    Ok(before.saturating_sub(after))
}

/// Deletes completed offline download files marked as watched and returns `(removed_ids, freed_bytes)`.
pub fn delete_watched_downloads(records: &[OfflineDownloadRecord]) -> (Vec<String>, u64) {
    let mut removed_ids = Vec::new();
    let mut freed = 0u64;
    for rec in records {
        if rec.is_on_disk() && rec.watched {
            let p = Path::new(&rec.save_path);
            if p.is_file() {
                let sz = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(p).is_ok() {
                    freed = freed.saturating_add(sz);
                }
            }
            removed_ids.push(rec.id.clone());
        }
    }
    (removed_ids, freed)
}

pub fn directory_size_bytes(dir: &Path) -> u64 {
    if !dir.exists() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(curr) = stack.pop() {
        let Ok(entries) = fs::read_dir(&curr) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}
