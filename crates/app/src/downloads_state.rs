use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use torrserver_core::{
    DownloadBackendKind, DownloadSettings, DownloadStatus, OfflineDownloadRecord, SearchResult,
    SeedingMode, StorageUsageSummary,
};
use torrserver_infra::{
    AppDatabase, Aria2Manager, DlnaRendererDevice, LanBridgeManager, MediaAudioTrackInfo,
};
use torrserver_platform::{
    resolve_portable_path, set_android_foreground_service, WakeLockGuard,
};
use torrserver_rqbit::RqbitManager;

#[derive(Debug, Clone)]
pub struct SeriesEpisodeTarget {
    pub file_id: i32,
    pub file_name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct PendingSeriesDownload {
    pub hash: String,
    pub torrent_title: String,
    pub all_targets: Vec<SeriesEpisodeTarget>,
    pub next_target: SeriesEpisodeTarget,
}

#[derive(Debug, Clone, Default)]
pub struct SharePayload {
    pub title: String,
    pub kind_label: String,
    pub meta: String,
    pub formatted_text: String,
    pub telegram_text: String,
    pub magnet: String,
    pub lan_url: String,
    pub web_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct TvCastSessionState {
    pub active: bool,
    pub expanded: bool,
    pub session_id: String,
    pub generation: u64,
    pub device: DlnaRendererDevice,
    pub title: String,
    pub direct_url: String,
    pub direct_mime: String,
    pub poster_url: Option<String>,
    pub remux_source_input: String,
    pub remux_auth_header: Option<String>,
    pub using_remux: bool,
    pub legacy_compat_mode: bool,
    pub remux_offset_secs: u64,
    pub position_secs: u64,
    pub duration_secs: u64,
    pub transport_state: String,
    pub volume: u8,
    pub muted: bool,
    pub selected_audio_index: usize,
    pub tracks: Vec<MediaAudioTrackInfo>,
    pub probing_tracks: bool,
    pub ffmpeg_installing: bool,
    pub status_hint: String,
}

pub fn record_path_exists(rec: &OfflineDownloadRecord) -> bool {
    let p = Path::new(&rec.save_path);
    p.is_file() || (rec.file_id == 0 && p.is_dir())
}

pub struct DownloadsContext {
    pub rqbit: RqbitManager,
    pub aria2: Aria2Manager,
    pub lan_bridge: LanBridgeManager,
    pub app_root: PathBuf,
    pub records: Mutex<Vec<OfflineDownloadRecord>>,
    pub cancel_pause: Mutex<HashMap<String, (Arc<AtomicBool>, Arc<AtomicBool>)>>,
    pub aria2_gids: Mutex<HashMap<String, String>>,
    /// Active `librqbit` tasks mapped by record ID -> `(torrent_id, selected_file_index)`.
    pub rqbit_tasks: Mutex<HashMap<String, (usize, Option<usize>)>>,
    /// Active music track seeding mapped by track ID -> `(torrent_id, saved_path)`.
    pub music_seeding_tasks: Mutex<HashMap<String, (usize, String)>>,
    pub speed_limit_mbps: Arc<AtomicU32>,
    pub aria2_total_downloaded: AtomicU64,
    pub aria2_total_uploaded: AtomicU64,
    pub wake_lock: Mutex<Option<WakeLockGuard>>,
    pub matrix_worker_busy: Arc<AtomicBool>,
    pub storage_usage: Mutex<StorageUsageSummary>,
    pub tv_devices: Mutex<Vec<DlnaRendererDevice>>,
    pub tv_scanning: Arc<AtomicBool>,
    pub tv_remote: Mutex<TvCastSessionState>,
    pub pending_series_prompt: Mutex<Option<PendingSeriesDownload>>,
    pub active_filter: AtomicI32,
    pub pending_delete_id: Mutex<Option<String>>,
    pub direct_magnets: Mutex<HashMap<String, String>>,
    pub universal_search_results: Mutex<Vec<SearchResult>>,
    pub universal_search_cat: AtomicI32,
    pub universal_search_sort: AtomicI32,
    pub share_payload: Mutex<SharePayload>,
    pub selected_ids: Mutex<HashSet<String>>,
    pub inspected_id: Mutex<Option<String>>,
    pub alert_banner: Mutex<(String, String, String)>,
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
            } else if rec.status == DownloadStatus::Seeding {
                rec.speed_bps = 0;
                rec.upload_speed_bps = 0;
                if !cfg.seeding_enabled
                    || cfg.aria2_seeding_mode == SeedingMode::Off
                    || !record_path_exists(rec)
                {
                    rec.status = DownloadStatus::Completed;
                    changed = true;
                }
            }
            if changed {
                let _ = db.upsert_offline_download(rec);
            }
        }

        let (mut tot_dl, mut tot_ul) = db.load_aria2_traffic_totals();
        if tot_dl == 0 && tot_ul == 0 {
            for r in &records {
                if matches!(r.backend, DownloadBackendKind::Aria2 | DownloadBackendKind::Rqbit) {
                    tot_dl = tot_dl.saturating_add(r.downloaded_bytes);
                    tot_ul = tot_ul.saturating_add(r.uploaded_bytes);
                }
            }
            if tot_dl > 0 || tot_ul > 0 {
                db.save_aria2_traffic_totals(tot_dl, tot_ul);
            }
        }

        let mut rq_dirs = vec![app_root.join("UserData").join("rqbit")];
        if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
            rq_dirs.push(native_dir);
        }
        torrserver_rqbit::register_rqbit_search_dirs(rq_dirs);
        fn on_rqbit_spawn(child: &std::process::Child) {
            torrserver_platform::register_sidecar_child("rqbit", child, true);
        }
        fn on_rqbit_stop() {
            torrserver_platform::unregister_sidecar_pid("rqbit");
        }
        torrserver_rqbit::register_rqbit_process_hooks(on_rqbit_spawn, on_rqbit_stop);

        Self {
            rqbit: RqbitManager::new(),
            aria2: Aria2Manager::new(aria2_dir, cfg.aria2_rpc_port, cfg.aria2_bt_port),
            lan_bridge: LanBridgeManager::new(),
            app_root,
            records: Mutex::new(records),
            cancel_pause: Mutex::new(HashMap::new()),
            aria2_gids: Mutex::new(HashMap::new()),
            rqbit_tasks: Mutex::new(HashMap::new()),
            music_seeding_tasks: Mutex::new(HashMap::new()),
            speed_limit_mbps: Arc::new(AtomicU32::new(cfg.speed_limit_mbps)),
            aria2_total_downloaded: AtomicU64::new(tot_dl),
            aria2_total_uploaded: AtomicU64::new(tot_ul),
            wake_lock: Mutex::new(None),
            matrix_worker_busy: Arc::new(AtomicBool::new(false)),
            storage_usage: Mutex::new(StorageUsageSummary::default()),
            tv_devices: Mutex::new(Vec::new()),
            tv_scanning: Arc::new(AtomicBool::new(false)),
            tv_remote: Mutex::new(TvCastSessionState::default()),
            pending_series_prompt: Mutex::new(None),
            active_filter: AtomicI32::new(0),
            pending_delete_id: Mutex::new(None),
            direct_magnets: Mutex::new(HashMap::new()),
            universal_search_results: Mutex::new(Vec::new()),
            universal_search_cat: AtomicI32::new(0),
            universal_search_sort: AtomicI32::new(0),
            share_payload: Mutex::new(SharePayload::default()),
            selected_ids: Mutex::new(HashSet::new()),
            inspected_id: Mutex::new(None),
            alert_banner: Mutex::new((String::new(), String::new(), String::new())),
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

    pub fn add_aria2_traffic_delta(&self, dl_delta: u64, ul_delta: u64) -> (u64, u64) {
        let dl = if dl_delta > 0 {
            self.aria2_total_downloaded
                .fetch_add(dl_delta, Ordering::Relaxed)
                .saturating_add(dl_delta)
        } else {
            self.aria2_total_downloaded.load(Ordering::Relaxed)
        };
        let ul = if ul_delta > 0 {
            self.aria2_total_uploaded
                .fetch_add(ul_delta, Ordering::Relaxed)
                .saturating_add(ul_delta)
        } else {
            self.aria2_total_uploaded.load(Ordering::Relaxed)
        };
        (dl, ul)
    }

    pub fn aria2_traffic_totals(&self) -> (u64, u64) {
        (
            self.aria2_total_downloaded.load(Ordering::Relaxed),
            self.aria2_total_uploaded.load(Ordering::Relaxed),
        )
    }

    pub fn is_torrent_downloaded(&self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .any(|r| r.torrent_hash.eq_ignore_ascii_case(&h) && r.is_on_disk() && record_path_exists(r))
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
                && r.is_on_disk()
                && record_path_exists(r)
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
                    && r.is_on_disk()
                    && record_path_exists(r)
            })
            .map(|r| r.save_path.clone())
    }

    pub fn has_active_downloads(&self) -> bool {
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .any(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued))
    }

    /// Returns `true` while any `aria2c` task is downloading, queued, or actively seeding.
    pub fn has_active_aria2_tasks(&self) -> bool {
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|r| {
            r.backend == DownloadBackendKind::Aria2
                && matches!(
                    r.status,
                    DownloadStatus::Downloading | DownloadStatus::Queued | DownloadStatus::Seeding
                )
        })
    }

    /// Returns `true` while any `librqbit` download or movie/music seeding task is active.
    pub fn has_active_rqbit_tasks(&self) -> bool {
        let has_music_seed = self
            .music_seeding_tasks
            .lock()
            .map(|m| !m.is_empty())
            .unwrap_or(false);
        if has_music_seed {
            return true;
        }
        let guard = self.records.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().any(|r| {
            matches!(
                r.status,
                DownloadStatus::Downloading | DownloadStatus::Queued | DownloadStatus::Seeding
            ) && (matches!(r.backend, DownloadBackendKind::Rqbit | DownloadBackendKind::Hybrid)
                || self
                    .rqbit_tasks
                    .lock()
                    .map(|m| m.contains_key(&r.id))
                    .unwrap_or(false))
        })
    }

    pub fn update_wake_lock(&self, enabled: bool) -> bool {
        let dl_active = self.has_active_downloads();
        let tv_streaming = self.lan_bridge.is_streaming_active();
        let need_lock = enabled && (dl_active || tv_streaming);
        let mut guard = self.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        if need_lock && guard.is_none() {
            *guard = Some(WakeLockGuard::acquire());
            let reason = if tv_streaming && dl_active {
                "Стрим на ТВ и офлайн-загрузка активны"
            } else if tv_streaming {
                "Стрим на ТВ через LAN-мост активен"
            } else {
                "Офлайн-загрузка активна"
            };
            set_android_foreground_service(true, reason);
        } else if !need_lock && guard.is_some() {
            *guard = None;
            set_android_foreground_service(false, "Downloads idle");
        }
        guard.as_ref().map(WakeLockGuard::is_active).unwrap_or(false)
    }

    pub fn shutdown_all(&self) {
        self.lan_bridge.stop();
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
