//! Opt-in MatriX lifecycle management:
//! 1) Idle auto-stop (`idle_autostop_mins > 0`) while keeping LAN Bridge (`:8091`) alive.
//! 2) Post-stream automatic RAM cache drop (`auto_drop_cache_after_stream`).
//! 3) Active LAN stream RAII tracking + single-flight wake-on-LAN flag sync.
//! All behaviors are disabled by default so existing always-on MatriX behavior is preserved.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::AppHandle;
use torrserver_core::settings::EngineMode;

use crate::backend::activity::emit_activity;
use crate::backend::settings_modules::{drop_matrix_cache, load_section, EngineSettingsExt};
use crate::backend::BackendState;

const LAN_BROWSE_GRACE_SECS: u64 = 120;
const POST_STREAM_DROP_DELAY_SECS: u64 = 60;
const IDLE_PROBE_INTERVAL_SECS: u64 = 15;

static CFG_INITIALIZED: AtomicBool = AtomicBool::new(false);
static IDLE_AUTOSTOP_MINS: AtomicU32 = AtomicU32::new(0);
static WAKE_ON_LAN_ENABLED: AtomicBool = AtomicBool::new(false);
static AUTO_DROP_CACHE_ENABLED: AtomicBool = AtomicBool::new(false);
static IS_LOCAL_ENGINE: AtomicBool = AtomicBool::new(true);

static ACTIVE_LAN_STREAMS: AtomicUsize = AtomicUsize::new(0);
static LAST_LAN_ACTIVITY_SECS: AtomicU64 = AtomicU64::new(0);
static HAD_STREAM_ACTIVITY: AtomicBool = AtomicBool::new(false);

static MATRIX_IDLE_SINCE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static POST_STREAM_IDLE_SINCE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static LAST_IDLE_PROBE_AT: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Syncs the in-memory atomic cache from `EngineSettingsExt` (called on boot & save).
pub fn apply_engine_lifecycle_prefs(cfg: &EngineSettingsExt) {
    IDLE_AUTOSTOP_MINS.store(cfg.idle_autostop_mins, Ordering::Release);
    WAKE_ON_LAN_ENABLED.store(cfg.wake_on_lan_request, Ordering::Release);
    AUTO_DROP_CACHE_ENABLED.store(cfg.auto_drop_cache_after_stream, Ordering::Release);
    IS_LOCAL_ENGINE.store(cfg.base.mode == EngineMode::Local, Ordering::Release);
    CFG_INITIALIZED.store(true, Ordering::Release);
    if cfg.idle_autostop_mins == 0 {
        clear_slot(&MATRIX_IDLE_SINCE);
    }
    if !cfg.auto_drop_cache_after_stream {
        clear_slot(&POST_STREAM_IDLE_SINCE);
    }
}

pub fn init_from_userdata(userdata_dir: &Path) {
    let cfg: EngineSettingsExt = load_section(userdata_dir, "engine_settings.json", "engine");
    apply_engine_lifecycle_prefs(&cfg.normalized());
}

fn ensure_loaded(userdata_dir: &Path) {
    if !CFG_INITIALIZED.load(Ordering::Acquire) {
        init_from_userdata(userdata_dir);
    }
}

pub fn is_wake_on_lan_enabled(userdata_dir: &Path) -> bool {
    ensure_loaded(userdata_dir);
    WAKE_ON_LAN_ENABLED.load(Ordering::Acquire) && IS_LOCAL_ENGINE.load(Ordering::Acquire)
}

pub fn touch_lan_activity() {
    LAST_LAN_ACTIVITY_SECS.store(now_unix_secs(), Ordering::Release);
}

pub fn mark_stream_activity() {
    HAD_STREAM_ACTIVITY.store(true, Ordering::Release);
    touch_lan_activity();
    clear_slot(&POST_STREAM_IDLE_SINCE);
    clear_slot(&MATRIX_IDLE_SINCE);
}

pub fn active_lan_streams_count() -> usize {
    ACTIVE_LAN_STREAMS.load(Ordering::Acquire)
}

/// RAII guard held for the lifetime of an active LAN stream (`/stream*`, `/play/*`, `/tv-remux/*`).
pub struct LanStreamActiveGuard {
    _private: (),
}

impl LanStreamActiveGuard {
    pub fn enter() -> Self {
        ACTIVE_LAN_STREAMS.fetch_add(1, Ordering::AcqRel);
        mark_stream_activity();
        Self { _private: () }
    }
}

impl Drop for LanStreamActiveGuard {
    fn drop(&mut self) {
        ACTIVE_LAN_STREAMS.fetch_sub(1, Ordering::AcqRel);
        touch_lan_activity();
    }
}

fn clear_slot(slot: &OnceLock<Mutex<Option<Instant>>>) {
    if let Ok(mut g) = slot.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
}

fn advance_timer_if_elapsed(slot: &OnceLock<Mutex<Option<Instant>>>, threshold_secs: u64) -> bool {
    let cell = slot.get_or_init(|| Mutex::new(None));
    let Ok(mut g) = cell.lock() else {
        return false;
    };
    match *g {
        None => {
            *g = Some(Instant::now());
            false
        }
        Some(since) => {
            if since.elapsed().as_secs() >= threshold_secs {
                *g = None;
                true
            } else {
                false
            }
        }
    }
}

fn should_probe_idle_now() -> bool {
    let cell = LAST_IDLE_PROBE_AT.get_or_init(|| Mutex::new(None));
    let Ok(mut g) = cell.lock() else {
        return true;
    };
    let due = match *g {
        None => true,
        Some(ts) => ts.elapsed() >= Duration::from_secs(IDLE_PROBE_INTERVAL_SECS),
    };
    if due {
        *g = Some(Instant::now());
    }
    due
}

/// Background lifecycle tick invoked every 5s from `telemetry.rs` (works even while minimized to tray).
/// Immediately returns with zero I/O when all opt-in lifecycle options are disabled.
pub async fn tick_matrix_lifecycle(app: &AppHandle, backend: &BackendState) {
    ensure_loaded(&backend.userdata_dir);
    let idle_mins = IDLE_AUTOSTOP_MINS.load(Ordering::Acquire);
    let drop_cache = AUTO_DROP_CACHE_ENABLED.load(Ordering::Acquire);
    if idle_mins == 0 && !drop_cache {
        return;
    }
    if !IS_LOCAL_ENGINE.load(Ordering::Acquire) || !backend.process_mgr.is_running("matrix") {
        clear_slot(&MATRIX_IDLE_SINCE);
        clear_slot(&POST_STREAM_IDLE_SINCE);
        HAD_STREAM_ACTIVITY.store(false, Ordering::Release);
        return;
    }

    let lan_streams = ACTIVE_LAN_STREAMS.load(Ordering::Acquire);
    let hls_streams = crate::backend::tv_remux_hls::active_hls_count();
    let player_busy = crate::backend::player_tracker::query_tracked_player_status().connected;
    if lan_streams > 0 || hls_streams > 0 || player_busy {
        HAD_STREAM_ACTIVITY.store(true, Ordering::Release);
        touch_lan_activity();
        clear_slot(&POST_STREAM_IDLE_SINCE);
        clear_slot(&MATRIX_IDLE_SINCE);
        return;
    }

    if !should_probe_idle_now() {
        return;
    }

    let matrix_url = backend.matrix_url.read().await.clone();
    let mtx_idle = crate::backend::matrix::is_matrix_idle(&backend.http, &matrix_url).await;
    if !mtx_idle {
        HAD_STREAM_ACTIVITY.store(true, Ordering::Release);
        clear_slot(&POST_STREAM_IDLE_SINCE);
        clear_slot(&MATRIX_IDLE_SINCE);
        return;
    }

    let now_s = now_unix_secs();
    let last_lan = LAST_LAN_ACTIVITY_SECS.load(Ordering::Acquire);
    let recent_lan = last_lan > 0 && now_s.saturating_sub(last_lan) < LAN_BROWSE_GRACE_SECS;

    // 1. Optional post-stream RAM cache drop (does not stop MatriX).
    if drop_cache && HAD_STREAM_ACTIVITY.load(Ordering::Acquire) {
        if advance_timer_if_elapsed(&POST_STREAM_IDLE_SINCE, POST_STREAM_DROP_DELAY_SECS) {
            HAD_STREAM_ACTIVITY.store(false, Ordering::Release);
            match drop_matrix_cache(&backend.http, &matrix_url).await {
                Ok(msg) => {
                    emit_activity(
                        app,
                        &backend.userdata_dir,
                        "MatriX",
                        "ok",
                        "Автосброс RAM-кэша MatriX",
                        &format!("{msg} (после завершения просмотра)"),
                        "Lifecycle",
                        0,
                        None,
                    );
                }
                Err(err) => {
                    emit_activity(
                        app,
                        &backend.userdata_dir,
                        "MatriX",
                        "warn",
                        "Не удалось автосбросить кэш MatriX",
                        &err,
                        "Lifecycle",
                        0,
                        None,
                    );
                }
            }
        }
    } else if !drop_cache {
        clear_slot(&POST_STREAM_IDLE_SINCE);
    }

    // 2. Optional idle auto-stop (frees RAM/DHT sockets while LAN Bridge :8091 stays alive).
    if idle_mins > 0 {
        if recent_lan {
            clear_slot(&MATRIX_IDLE_SINCE);
            return;
        }
        let threshold_secs = (idle_mins as u64).saturating_mul(60);
        if advance_timer_if_elapsed(&MATRIX_IDLE_SINCE, threshold_secs) {
            let wake_on = WAKE_ON_LAN_ENABLED.load(Ordering::Acquire);
            let t0 = Instant::now();
            let res = backend.process_mgr.stop(&backend.userdata_dir, "matrix");
            HAD_STREAM_ACTIVITY.store(false, Ordering::Release);
            clear_slot(&POST_STREAM_IDLE_SINCE);
            emit_activity(
                app,
                &backend.userdata_dir,
                "MatriX",
                if res.is_ok() { "ok" } else { "warn" },
                "Автоостановка MatriX (простой)",
                &match res {
                    Ok(stopped) => format!(
                        "MatriX остановлен после {idle_mins} мин простоя (stopped={stopped}) · LAN-мост активен · wake_on_lan={wake_on}"
                    ),
                    Err(e) => format!("Ошибка автоостановки MatriX после {idle_mins} мин простоя: {e}"),
                },
                "Lifecycle",
                t0.elapsed().as_millis() as u64,
                None,
            );
        }
    }
}
