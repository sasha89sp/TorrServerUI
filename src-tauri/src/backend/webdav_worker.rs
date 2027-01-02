//! Background auto-sync scheduler for WebDAV across desktop and mobile platforms.
//! Periodically polls remote manifest revision, applies safe merges, and emits live status events.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::backend::activity::emit_activity;
use crate::backend::webdav_sync::{
    read_local_revision, webdav_check_remote_revision, webdav_download_profile, WebDavRevisionCheck,
};
use crate::backend::BackendState;

static SYNC_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavWorkerConfig {
    pub enabled: bool,
    pub provider: String,
    pub schedule: String,
    pub url: String,
    pub folder: String,
    pub username: String,
    pub password: String,
}

impl Default for WebDavWorkerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "yandex".to_string(),
            schedule: "15m".to_string(),
            url: "https://webdav.yandex.ru".to_string(),
            folder: "/AsrX/sync".to_string(),
            username: String::new(),
            password: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavLiveStatus {
    pub enabled: bool,
    pub schedule: String,
    pub last_sync_at: i64,
    pub local_rev: u64,
    pub remote_rev: u64,
    pub in_flight: bool,
    pub message: String,
}

static WEBDAV_CFG_CACHE: OnceLock<Mutex<Option<(Option<SystemTime>, Option<SystemTime>, WebDavWorkerConfig)>>> =
    OnceLock::new();

fn file_mtime(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).ok().and_then(|m| m.modified().ok())
}

pub fn load_webdav_config(userdata_dir: &Path) -> WebDavWorkerConfig {
    let path = userdata_dir.join("webdav_prefs.json");
    let settings_path = userdata_dir.join("settings.json");
    let m1 = file_mtime(&path);
    let m2 = file_mtime(&settings_path);
    let slot = WEBDAV_CFG_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock() {
        if let Some((cm1, cm2, ref cached)) = *guard {
            if cm1 == m1 && cm2 == m2 {
                return cached.clone();
            }
        }
    }
    let loaded = load_webdav_config_from_disk(&path, &settings_path);
    if let Ok(mut guard) = slot.lock() {
        *guard = Some((m1, m2, loaded.clone()));
    }
    loaded
}

fn load_webdav_config_from_disk(path: &Path, settings_path: &Path) -> WebDavWorkerConfig {
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<WebDavWorkerConfig>(&raw) {
            return cfg;
        }
    }
    // Fallback: check settings.json
    if let Ok(raw) = fs::read_to_string(settings_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(wd) = val.get("webdav") {
                let mut def = WebDavWorkerConfig::default();
                if let Some(en) = wd.get("enabled").and_then(|v| v.as_bool()) {
                    def.enabled = en;
                }
                if let Some(u) = wd.get("url").and_then(|v| v.as_str()) {
                    def.url = u.to_string();
                }
                if let Some(f) = wd.get("folder").and_then(|v| v.as_str()) {
                    def.folder = f.to_string();
                }
                if let Some(usr) = wd.get("user").and_then(|v| v.as_str()) {
                    def.username = usr.to_string();
                }
                return def;
            }
        }
    }
    WebDavWorkerConfig::default()
}

pub fn save_webdav_config(userdata_dir: &Path, cfg: &WebDavWorkerConfig) -> Result<(), String> {
    let path = userdata_dir.join("webdav_prefs.json");
    let raw = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&path, raw).map_err(|e| e.to_string())?;
    if let Some(slot) = WEBDAV_CFG_CACHE.get() {
        if let Ok(mut guard) = slot.lock() {
            *guard = None;
        }
    }
    Ok(())
}

fn schedule_to_seconds(sched: &str) -> Option<u64> {
    match sched.trim() {
        "5m" => Some(300),
        "15m" => Some(900),
        "30m" => Some(1800),
        "1h" => Some(3600),
        _ => None,
    }
}

pub fn spawn_webdav_worker(app: AppHandle, backend: Arc<BackendState>) {
    tauri::async_runtime::spawn(async move {
        // Startup delay: let core services and databases initialize first.
        tokio::time::sleep(Duration::from_secs(12)).await;

        let mut last_run_ts = 0i64;
        let mut startup_checked = false;

        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;

            let cfg = load_webdav_config(&backend.userdata_dir);
            if !cfg.enabled || cfg.url.trim().is_empty() {
                continue;
            }

            let now = Utc::now().timestamp();
            let full_url = format!(
                "{}/{}",
                cfg.url.trim().trim_end_matches('/'),
                cfg.folder.trim().trim_start_matches('/')
            );

            let should_run = if !startup_checked && (cfg.schedule == "startup" || cfg.schedule != "manual") {
                startup_checked = true;
                true
            } else if let Some(secs) = schedule_to_seconds(&cfg.schedule) {
                (now - last_run_ts) >= (secs as i64)
            } else {
                false
            };

            if !should_run {
                continue;
            }

            if SYNC_IN_PROGRESS.swap(true, Ordering::SeqCst) {
                continue;
            }

            last_run_ts = now;
            let manifest_path = backend.userdata_dir.join("sync_manifest.json");

            match webdav_check_remote_revision(
                &backend.http,
                &full_url,
                &cfg.username,
                &cfg.password,
                &manifest_path,
            )
            .await
            {
                Ok(WebDavRevisionCheck { needs_download: true, remote_rev, .. }) => {
                    emit_activity(
                        &app,
                        &backend.userdata_dir,
                        "WebDAV",
                        "ok",
                        "Автосинхронизация WebDAV",
                        &format!("Обнаружена новая ревизия rev. {remote_rev}, выполняется загрузка…"),
                        "SYNC",
                        30,
                        None,
                    );

                    match webdav_download_profile(
                        &backend.http,
                        &backend.userdata_dir,
                        &backend.db,
                        &full_url,
                        &cfg.username,
                        &cfg.password,
                    )
                    .await
                    {
                        Ok(rep) => {
                            emit_activity(
                                &app,
                                &backend.userdata_dir,
                                "WebDAV",
                                if rep.errors.is_empty() { "ok" } else { "warn" },
                                "Синхронизация завершена",
                                &format!(
                                    "Файлов: {}, плейлистов: {}, связей: {}, заметок: {}, серий: {} · rev. {}",
                                    rep.files_synced,
                                    rep.playlists_merged,
                                    rep.links_merged,
                                    rep.notes_merged,
                                    rep.episode_progress_merged,
                                    rep.current_revision
                                ),
                                "SYNC",
                                100,
                                None,
                            );
                            let _ = app.emit("asrx://webdav-synced", rep);
                        }
                        Err(err) => {
                            emit_activity(
                                &app,
                                &backend.userdata_dir,
                                "WebDAV",
                                "warn",
                                "Сбой автосинхронизации",
                                &err,
                                "SYNC",
                                0,
                                None,
                            );
                        }
                    }
                }
                Ok(_) => {
                    // Up to date
                }
                Err(err) => {
                    eprintln!("WebDAV background poll check failed: {err}");
                }
            }

            SYNC_IN_PROGRESS.store(false, Ordering::SeqCst);
        }
    });
}

pub fn get_webdav_live_status(userdata_dir: &Path) -> WebDavLiveStatus {
    let cfg = load_webdav_config(userdata_dir);
    let local_rev = read_local_revision(userdata_dir);
    let in_flight = SYNC_IN_PROGRESS.load(Ordering::Relaxed);

    WebDavLiveStatus {
        enabled: cfg.enabled,
        schedule: cfg.schedule,
        last_sync_at: Utc::now().timestamp(),
        local_rev,
        remote_rev: local_rev,
        in_flight,
        message: if in_flight {
            "Синхронизация в процессе…".to_string()
        } else if cfg.enabled {
            format!("Активно (rev. {local_rev})")
        } else {
            "Отключено".to_string()
        },
    }
}
