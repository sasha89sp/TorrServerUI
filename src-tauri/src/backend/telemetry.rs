//! Cached live host telemetry & adaptive background loop for AsrX Tauri v2.
//! Avoids duplicate MatriX list fetches, N+1 rqbit polling, repeated volume scans,
//! and SQLite DDL inside the telemetry timer.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
#[cfg(desktop)]
use tauri::Manager;

use crate::backend::matrix::{probe_matrix_with_totals, MatrixProbeResult};
use crate::backend::rqbit_client::RqbitTotals;
use crate::backend::BackendState;

const DISK_CACHE_TTL: Duration = Duration::from_secs(30);
const RQBIT_IDLE_TTL: Duration = Duration::from_secs(15);
const RQBIT_ACTIVE_TTL: Duration = Duration::from_secs(5);
const REV_CACHE_TTL: Duration = Duration::from_secs(15);

static DISK_CACHE: OnceLock<Mutex<Option<(Instant, f64)>>> = OnceLock::new();
static RQBIT_CACHE: OnceLock<Mutex<Option<(Instant, RqbitTotals)>>> = OnceLock::new();
static REV_CACHE: OnceLock<Mutex<Option<(Instant, u64)>>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiveTelemetryPayload {
    pub online: bool,
    pub server_url: String,
    pub dl_bps: u64,
    pub ul_bps: u64,
    pub cache_bytes: u64,
    pub ping_ms: u64,
    pub cpu_pct: f32,
    pub ram_mb: u64,
    pub awg_mode: String,
    pub tor_on: bool,
    pub webdav_rev: u64,
    pub active_torrents: usize,
    pub offline_count: usize,
    pub free_disk_gb: f64,
    pub vpn_dl_bps: u64,
    pub vpn_ul_bps: u64,
    pub vpn_session_bytes: u64,
    pub vpn_active_conns: usize,
    pub matrix_dl_bps: u64,
    pub matrix_ul_bps: u64,
    pub rqbit_dl_bps: u64,
    pub rqbit_ul_bps: u64,
    pub p2p_session_bytes: u64,
    pub p2p_month_bytes: u64,
}

async fn get_cached_rqbit_totals(http: &Client) -> RqbitTotals {
    let cache = RQBIT_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((ts, ref cached)) = *guard {
            let ttl = if cached.dl_bps > 0 || cached.ul_bps > 0 {
                RQBIT_ACTIVE_TTL
            } else {
                RQBIT_IDLE_TTL
            };
            if ts.elapsed() < ttl {
                return cached.clone();
            }
        }
    }
    let fresh = crate::backend::rqbit_client::get_rqbit_stats_totals(http).await;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

fn get_cached_free_disk_gb(backend: &BackendState) -> f64 {
    let cache = DISK_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((ts, gb)) = *guard {
            if ts.elapsed() < DISK_CACHE_TTL {
                return gb;
            }
        }
    }
    let gb = if let Ok(mut disks) = backend.disks.lock() {
        disks.refresh(true);
        let target_path = std::fs::canonicalize(&backend.userdata_dir)
            .unwrap_or_else(|_| backend.userdata_dir.clone());
        let matched = disks
            .list()
            .iter()
            .filter(|d| target_path.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len())
            .map(|d| d.available_space());
        matched
            .or_else(|| disks.list().iter().map(|d| d.available_space()).max())
            .map(|b| (b as f64) / (1024.0 * 1024.0 * 1024.0))
            .unwrap_or(0.0)
    } else {
        0.0
    };
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), gb));
    }
    gb
}

fn get_cached_playlist_revisions(backend: &BackendState) -> u64 {
    let cache = REV_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((ts, rev)) = *guard {
            if ts.elapsed() < REV_CACHE_TTL {
                return rev;
            }
        }
    }
    let rev = backend.db.sum_playlist_revisions();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), rev));
    }
    rev
}

pub async fn sample_telemetry_bundle(
    backend: &BackendState,
) -> (LiveTelemetryPayload, MatrixProbeResult, bool) {
    let url = backend.matrix_url.read().await.clone();
    let (probe, mtx_dl, mtx_ul, mtx_cache) = probe_matrix_with_totals(&backend.http, &url).await;
    let rq_totals = if backend.process_mgr.is_running("rqbit") {
        get_cached_rqbit_totals(&backend.http).await
    } else {
        RqbitTotals::default()
    };

    let (cpu_pct, ram_mb) = if let Ok(mut sys) = backend.sys.lock() {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as f32)
            .unwrap_or(1.0);
        sysinfo::get_current_pid()
            .ok()
            .and_then(|pid| {
                sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
                sys.process(pid).map(|p| {
                    let proc_cpu = (p.cpu_usage() / cores).clamp(0.0, 100.0);
                    (proc_cpu, p.memory() / (1024 * 1024))
                })
            })
            .unwrap_or((0.0, 0))
    } else {
        (0.0, 0)
    };

    let free_disk_gb = get_cached_free_disk_gb(backend);
    let (awg_px, tor_px) = crate::backend::search_smart::resolve_active_proxies(
        &backend.userdata_dir,
        &backend.process_mgr,
        "",
    );
    let tor_on = backend.process_mgr.is_running("tor") || tor_px.is_some();
    let awg_on = backend.process_mgr.is_running("amnezia_box") || awg_px.is_some();
    let webdav_rev = get_cached_playlist_revisions(backend);

    let vpn_snap = crate::backend::vpn_traffic_monitor::current_snapshot();
    let p2p_snap = crate::backend::p2p_traffic_monitor::tick_p2p_traffic(
        &backend.userdata_dir,
        mtx_dl,
        mtx_ul,
        rq_totals.dl_bps,
        rq_totals.ul_bps,
        probe.online,
        rq_totals.online,
        probe.ping_ms,
        mtx_cache,
        probe.active_torrents,
        rq_totals.count,
    );

    let payload = LiveTelemetryPayload {
        online: probe.online,
        server_url: probe.url.clone(),
        dl_bps: mtx_dl.saturating_add(rq_totals.dl_bps),
        ul_bps: mtx_ul.saturating_add(rq_totals.ul_bps),
        cache_bytes: mtx_cache,
        ping_ms: probe.ping_ms,
        cpu_pct: (cpu_pct * 10.0).round() / 10.0,
        ram_mb,
        awg_mode: if awg_on { "on" } else { "off" }.to_string(),
        tor_on,
        webdav_rev,
        active_torrents: probe.active_torrents,
        offline_count: rq_totals.count,
        free_disk_gb: (free_disk_gb * 10.0).round() / 10.0,
        vpn_dl_bps: vpn_snap.vpn_dl_bps,
        vpn_ul_bps: vpn_snap.vpn_ul_bps,
        vpn_session_bytes: vpn_snap.vpn_session_rx.saturating_add(vpn_snap.vpn_session_tx),
        vpn_active_conns: vpn_snap.active_vpn_conns,
        matrix_dl_bps: mtx_dl,
        matrix_ul_bps: mtx_ul,
        rqbit_dl_bps: rq_totals.dl_bps,
        rqbit_ul_bps: rq_totals.ul_bps,
        p2p_session_bytes: p2p_snap.session_rx.saturating_add(p2p_snap.session_tx),
        p2p_month_bytes: p2p_snap.month_rx.saturating_add(p2p_snap.month_tx),
    };
    (payload, probe, rq_totals.online)
}

const RQBIT_IDLE_AUTOSTOP_SECS: u64 = 600;
static RQBIT_IDLE_SINCE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

pub async fn sample_telemetry(backend: &BackendState) -> LiveTelemetryPayload {
    sample_telemetry_bundle(backend).await.0
}

fn check_rqbit_idle_autostop(app: &AppHandle, backend: &BackendState, payload: &LiveTelemetryPayload) {
    let slot = RQBIT_IDLE_SINCE.get_or_init(|| Mutex::new(None));
    let running = backend.process_mgr.is_running("rqbit");
    let busy = payload.offline_count > 0 || payload.dl_bps > 0 || payload.ul_bps > 0;
    if !running || busy {
        if let Ok(mut g) = slot.lock() {
            *g = None;
        }
        return;
    }
    let should_stop = if let Ok(mut g) = slot.lock() {
        match *g {
            None => {
                *g = Some(Instant::now());
                false
            }
            Some(since) => {
                if since.elapsed().as_secs() >= RQBIT_IDLE_AUTOSTOP_SECS {
                    *g = None;
                    true
                } else {
                    false
                }
            }
        }
    } else {
        false
    };
    if should_stop {
        let stopped = backend.process_mgr.stop(&backend.userdata_dir, "rqbit");
        crate::backend::activity::emit_activity(
            app,
            &backend.userdata_dir,
            "rqbit",
            if stopped.is_ok() { "ok" } else { "warn" },
            "Автоостановка rqbit (простой)",
            "rqbit остановлен после 10 мин простоя без активных раздач",
            "IdleGuard",
            0,
            None,
        );
    }
}

pub fn spawn_telemetry_loop(app: AppHandle, backend: Arc<BackendState>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(5000));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_emitted: Option<(Instant, LiveTelemetryPayload)> = None;
        loop {
            interval.tick().await;
            let wd_app = app.clone();
            let wd_backend = backend.clone();
            tauri::async_runtime::spawn(async move {
                crate::backend::vpn_failover::run_watchdog_tick(&wd_app, &wd_backend).await;
            });
            crate::backend::matrix_lifecycle::tick_matrix_lifecycle(&app, &backend).await;
            #[cfg(desktop)]
            {
                crate::backend::webview_suspend::tick_webview_sleep(&app, &backend);
                let hidden = app
                    .get_webview_window("main")
                    .map(|w| !w.is_visible().unwrap_or(true) || w.is_minimized().unwrap_or(false))
                    .unwrap_or(false);
                if hidden {
                    let running = backend.process_mgr.is_running("rqbit");
                    if running {
                        let rq = get_cached_rqbit_totals(&backend.http).await;
                        let slot = RQBIT_IDLE_SINCE.get_or_init(|| Mutex::new(None));
                        let busy = rq.count > 0 || rq.dl_bps > 0 || rq.ul_bps > 0;
                        if busy {
                            if let Ok(mut g) = slot.lock() {
                                *g = None;
                            }
                        } else if let Ok(mut g) = slot.lock() {
                            match *g {
                                None => *g = Some(Instant::now()),
                                Some(since) if since.elapsed().as_secs() >= RQBIT_IDLE_AUTOSTOP_SECS => {
                                    *g = None;
                                    let _ = backend.process_mgr.stop(&backend.userdata_dir, "rqbit");
                                }
                                _ => {}
                            }
                        }
                    }
                    continue;
                }
            }
            let vpn_running = backend.process_mgr.is_running("amnezia_box");
            crate::backend::vpn_traffic_monitor::tick_vpn_traffic(
                Some(&app),
                &backend.userdata_dir,
                vpn_running,
                false,
            )
            .await;
            let payload = sample_telemetry(&backend).await;
            check_rqbit_idle_autostop(&app, &backend, &payload);
            let should_emit = match &last_emitted {
                Some((ts, prev)) if *prev == payload && ts.elapsed() < Duration::from_secs(30) => false,
                _ => true,
            };
            if should_emit {
                last_emitted = Some((Instant::now(), payload.clone()));
                let _ = app.emit("asrx://telemetry", &payload);
            }
        }
    });
}
