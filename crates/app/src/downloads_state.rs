use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use torrserver_core::{
    DownloadSettings, DownloadStatus, OfflineDownloadRecord, StorageUsageSummary,
};
use torrserver_infra::{AppDatabase, Aria2Manager};
use torrserver_platform::{
    resolve_portable_path, set_android_foreground_service, WakeLockGuard,
};

pub struct DownloadsContext {
    pub aria2: Aria2Manager,
    pub app_root: PathBuf,
    pub records: Mutex<Vec<OfflineDownloadRecord>>,
    pub cancel_pause: Mutex<HashMap<String, (Arc<AtomicBool>, Arc<AtomicBool>)>>,
    pub aria2_gids: Mutex<HashMap<String, String>>,
    pub speed_limit_mbps: Arc<AtomicU32>,
    pub wake_lock: Mutex<Option<WakeLockGuard>>,
    pub matrix_worker_busy: Arc<AtomicBool>,
    pub storage_usage: Mutex<StorageUsageSummary>,
}

impl DownloadsContext {
    pub fn bootstrap(db: &AppDatabase, aria2_dir: PathBuf, cfg: &DownloadSettings) -> Self {
        let app_root = aria2_dir
            .parent()
            .and_then(|m| m.parent())
            .and_then(|u| u.parent())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| aria2_dir.clone());
        let mut records = db.list_offline_downloads().unwrap_or_default();
        for rec in &mut records {
            let mut changed = false;
            if !rec.save_path.trim().is_empty() {
                let resolved = resolve_portable_path(&app_root, &rec.save_path);
                let resolved_str = resolved.display().to_string();
                if resolved_str != rec.save_path {
                    rec.save_path = resolved_str;
                    changed = true;
                }
            }
            if rec.status == DownloadStatus::Downloading {
                rec.status = DownloadStatus::Paused;
                rec.speed_bps = 0;
                changed = true;
            }
            if changed {
                let _ = db.upsert_offline_download(rec);
            }
        }
        Self {
            aria2: Aria2Manager::new(aria2_dir, cfg.aria2_rpc_port, cfg.aria2_bt_port),
            app_root,
            records: Mutex::new(records),
            cancel_pause: Mutex::new(HashMap::new()),
            aria2_gids: Mutex::new(HashMap::new()),
            speed_limit_mbps: Arc::new(AtomicU32::new(cfg.speed_limit_mbps)),
            wake_lock: Mutex::new(None),
            matrix_worker_busy: Arc::new(AtomicBool::new(false)),
            storage_usage: Mutex::new(StorageUsageSummary::default()),
        }
    }

    pub fn effective_downloads_dir(&self, cfg: &DownloadSettings, default_dir: &Path) -> PathBuf {
        let custom = cfg.custom_downloads_dir.trim();
        if custom.is_empty() {
            default_dir.to_path_buf()
        } else {
            resolve_portable_path(&self.app_root, custom)
        }
    }

    pub fn is_torrent_downloaded(&self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|r| {
            r.torrent_hash.eq_ignore_ascii_case(&h)
                && r.status == DownloadStatus::Completed
                && Path::new(&r.save_path).is_file()
        })
    }

    pub fn is_torrent_queued(&self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|r| {
            r.torrent_hash.eq_ignore_ascii_case(&h)
                && matches!(
                    r.status,
                    DownloadStatus::Queued
                        | DownloadStatus::Downloading
                        | DownloadStatus::Paused
                        | DownloadStatus::PausedStream
                )
        })
    }

    pub fn is_file_downloaded(&self, hash: &str, file_id: i32) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|r| {
            r.torrent_hash.eq_ignore_ascii_case(&h)
                && r.file_id == file_id
                && r.status == DownloadStatus::Completed
                && Path::new(&r.save_path).is_file()
        })
    }

    pub fn is_file_queued(&self, hash: &str, file_id: i32) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|r| {
            r.torrent_hash.eq_ignore_ascii_case(&h)
                && r.file_id == file_id
                && matches!(
                    r.status,
                    DownloadStatus::Queued
                        | DownloadStatus::Downloading
                        | DownloadStatus::Paused
                        | DownloadStatus::PausedStream
                )
        })
    }

    pub fn find_completed_path(&self, hash: &str, file_id: Option<i32>) -> Option<String> {
        let h = hash.trim().to_ascii_lowercase();
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .find(|r| {
                r.torrent_hash.eq_ignore_ascii_case(&h)
                    && file_id.map(|fid| r.file_id == fid).unwrap_or(true)
                    && r.status == DownloadStatus::Completed
                    && Path::new(&r.save_path).is_file()
            })
            .map(|r| r.save_path.clone())
    }

    pub fn has_active_downloads(&self) -> bool {
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .any(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued))
    }

    pub fn update_wake_lock(&self, enabled: bool) -> bool {
        let need_lock = enabled && self.has_active_downloads();
        let mut guard = self.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        if need_lock && guard.is_none() {
            *guard = Some(WakeLockGuard::acquire());
            set_android_foreground_service(true, "Offline download active");
        } else if !need_lock && guard.is_some() {
            *guard = None;
            set_android_foreground_service(false, "Downloads idle");
        }
        guard.as_ref().map(WakeLockGuard::is_active).unwrap_or(false)
    }

    pub fn shutdown_all(&self) {
        if let Ok(flags) = self.cancel_pause.lock() {
            for (_, pause) in flags.values() {
                pause.store(true, Ordering::Relaxed);
            }
        }
        self.aria2.force_kill_sync();
        if let Ok(mut wl) = self.wake_lock.lock() {
            *wl = None;
        }
        set_android_foreground_service(false, "App shutdown");
    }
}
