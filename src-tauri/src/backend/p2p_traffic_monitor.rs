//! Live P2P traffic monitor (MatriX + rqbit) with session & monthly persistence.
//! Accumulates downloaded/uploaded bytes from real telemetry rates and persists
//! monthly/total counters in `UserData/p2p_traffic.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::backend::activity::emit_activity;
use crate::backend::BackendState;

const FLUSH_INTERVAL: Duration = Duration::from_secs(30);
const FLUSH_MIN_BYTES: u64 = 1024 * 1024;
const MAX_SAMPLE_GAP_SECS: f64 = 12.0;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct P2pTrafficPersisted {
    #[serde(default)]
    pub month_key: String,
    #[serde(default)]
    pub month_rx_bytes: u64,
    #[serde(default)]
    pub month_tx_bytes: u64,
    #[serde(default)]
    pub total_rx_bytes: u64,
    #[serde(default)]
    pub total_tx_bytes: u64,
    #[serde(default)]
    pub updated_at: i64,
}

impl P2pTrafficPersisted {
    pub fn ensure_current_month(&mut self, cur_month: &str) {
        if self.month_key != cur_month {
            self.month_key = cur_month.to_string();
            self.month_rx_bytes = 0;
            self.month_tx_bytes = 0;
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct P2pLiveSnapshot {
    pub dl_bps: u64,
    pub ul_bps: u64,
    pub matrix_dl_bps: u64,
    pub matrix_ul_bps: u64,
    pub rqbit_dl_bps: u64,
    pub rqbit_ul_bps: u64,
    pub session_rx: u64,
    pub session_tx: u64,
    pub month_rx: u64,
    pub month_tx: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct P2pTrafficDetailsPayload {
    pub matrix_online: bool,
    pub rqbit_online: bool,
    pub server_url: String,
    pub ping_ms: u64,
    pub cache_bytes: u64,
    pub free_disk_gb: f64,
    pub active_torrents: usize,
    pub offline_count: usize,
    pub dl_bps: u64,
    pub ul_bps: u64,
    pub matrix_dl_bps: u64,
    pub matrix_ul_bps: u64,
    pub rqbit_dl_bps: u64,
    pub rqbit_ul_bps: u64,
    pub peak_dl_bps: u64,
    pub peak_ul_bps: u64,
    pub session_rx_bytes: u64,
    pub session_tx_bytes: u64,
    pub session_matrix_rx: u64,
    pub session_matrix_tx: u64,
    pub session_rqbit_rx: u64,
    pub session_rqbit_tx: u64,
    pub month_key: String,
    pub month_rx_bytes: u64,
    pub month_tx_bytes: u64,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub awg_mode: String,
    pub tor_on: bool,
    pub updated_at_ms: i64,
}

struct Tracker {
    last_tick: Option<Instant>,
    last_flush: Instant,
    persisted_loaded: bool,
    persisted: P2pTrafficPersisted,
    pending_rx: u64,
    pending_tx: u64,
    session_mtx_rx: u64,
    session_mtx_tx: u64,
    session_rq_rx: u64,
    session_rq_tx: u64,
    peak_dl_bps: u64,
    peak_ul_bps: u64,
    matrix_dl_bps: u64,
    matrix_ul_bps: u64,
    rqbit_dl_bps: u64,
    rqbit_ul_bps: u64,
    matrix_online: bool,
    rqbit_online: bool,
    ping_ms: u64,
    cache_bytes: u64,
    active_torrents: usize,
    offline_count: usize,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            last_tick: None,
            last_flush: Instant::now(),
            persisted_loaded: false,
            persisted: P2pTrafficPersisted::default(),
            pending_rx: 0,
            pending_tx: 0,
            session_mtx_rx: 0,
            session_mtx_tx: 0,
            session_rq_rx: 0,
            session_rq_tx: 0,
            peak_dl_bps: 0,
            peak_ul_bps: 0,
            matrix_dl_bps: 0,
            matrix_ul_bps: 0,
            rqbit_dl_bps: 0,
            rqbit_ul_bps: 0,
            matrix_online: false,
            rqbit_online: false,
            ping_ms: 0,
            cache_bytes: 0,
            active_torrents: 0,
            offline_count: 0,
        }
    }
}

static TRACKER: OnceLock<Mutex<Tracker>> = OnceLock::new();

fn tracker() -> &'static Mutex<Tracker> {
    TRACKER.get_or_init(|| Mutex::new(Tracker::default()))
}

fn storage_path(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("p2p_traffic.json")
}

fn load_persisted_file(userdata_dir: &Path) -> P2pTrafficPersisted {
    let p = storage_path(userdata_dir);
    let mut item = fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<P2pTrafficPersisted>(&s).ok())
        .unwrap_or_default();
    item.ensure_current_month(&torrserver_core::vpn_traffic::current_month_key());
    item
}

fn save_persisted_file(userdata_dir: &Path, data: &P2pTrafficPersisted) -> Result<(), String> {
    let p = storage_path(userdata_dir);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("p2p_traffic dir: {e}"))?;
    }
    let tmp = p.with_extension("json.tmp");
    let encoded = serde_json::to_vec_pretty(data).map_err(|e| format!("p2p_traffic json: {e}"))?;
    fs::write(&tmp, encoded).map_err(|e| format!("p2p_traffic tmp write: {e}"))?;
    if p.exists() {
        let _ = fs::remove_file(&p);
    }
    fs::rename(&tmp, &p).map_err(|e| format!("p2p_traffic rename: {e}"))
}

fn ensure_loaded_locked(t: &mut Tracker, userdata_dir: &Path) {
    if !t.persisted_loaded {
        t.persisted = load_persisted_file(userdata_dir);
        t.persisted_loaded = true;
    } else {
        t.persisted
            .ensure_current_month(&torrserver_core::vpn_traffic::current_month_key());
    }
}

pub fn tick_p2p_traffic(
    userdata_dir: &Path,
    mtx_dl_bps: u64,
    mtx_ul_bps: u64,
    rq_dl_bps: u64,
    rq_ul_bps: u64,
    matrix_online: bool,
    rqbit_online: bool,
    ping_ms: u64,
    cache_bytes: u64,
    active_torrents: usize,
    offline_count: usize,
) -> P2pLiveSnapshot {
    let now = Instant::now();
    let cur_month = torrserver_core::vpn_traffic::current_month_key();
    let mut to_flush: Option<P2pTrafficPersisted> = None;

    let snap = {
        let Ok(mut t) = tracker().lock() else {
            return P2pLiveSnapshot::default();
        };
        ensure_loaded_locked(&mut t, userdata_dir);

        let dt = t
            .last_tick
            .map(|prev| now.duration_since(prev).as_secs_f64().clamp(0.0, MAX_SAMPLE_GAP_SECS))
            .unwrap_or(0.0);
        t.last_tick = Some(now);

        if dt > 0.05 {
            let add_mtx_rx = ((mtx_dl_bps as f64) * dt).round().max(0.0) as u64;
            let add_mtx_tx = ((mtx_ul_bps as f64) * dt).round().max(0.0) as u64;
            let add_rq_rx = ((rq_dl_bps as f64) * dt).round().max(0.0) as u64;
            let add_rq_tx = ((rq_ul_bps as f64) * dt).round().max(0.0) as u64;
            let add_rx = add_mtx_rx.saturating_add(add_rq_rx);
            let add_tx = add_mtx_tx.saturating_add(add_rq_tx);

            t.session_mtx_rx = t.session_mtx_rx.saturating_add(add_mtx_rx);
            t.session_mtx_tx = t.session_mtx_tx.saturating_add(add_mtx_tx);
            t.session_rq_rx = t.session_rq_rx.saturating_add(add_rq_rx);
            t.session_rq_tx = t.session_rq_tx.saturating_add(add_rq_tx);
            t.pending_rx = t.pending_rx.saturating_add(add_rx);
            t.pending_tx = t.pending_tx.saturating_add(add_tx);
        }

        let total_dl = mtx_dl_bps.saturating_add(rq_dl_bps);
        let total_ul = mtx_ul_bps.saturating_add(rq_ul_bps);
        if total_dl > t.peak_dl_bps {
            t.peak_dl_bps = total_dl;
        }
        if total_ul > t.peak_ul_bps {
            t.peak_ul_bps = total_ul;
        }

        t.matrix_dl_bps = mtx_dl_bps;
        t.matrix_ul_bps = mtx_ul_bps;
        t.rqbit_dl_bps = rq_dl_bps;
        t.rqbit_ul_bps = rq_ul_bps;
        t.matrix_online = matrix_online;
        t.rqbit_online = rqbit_online;
        t.ping_ms = ping_ms;
        t.cache_bytes = cache_bytes;
        t.active_torrents = active_torrents;
        t.offline_count = offline_count;

        let pending_sum = t.pending_rx.saturating_add(t.pending_tx);
        if pending_sum > 0 && (t.last_flush.elapsed() >= FLUSH_INTERVAL || pending_sum >= FLUSH_MIN_BYTES) {
            t.persisted.ensure_current_month(&cur_month);
            t.persisted.month_rx_bytes = t.persisted.month_rx_bytes.saturating_add(t.pending_rx);
            t.persisted.month_tx_bytes = t.persisted.month_tx_bytes.saturating_add(t.pending_tx);
            t.persisted.total_rx_bytes = t.persisted.total_rx_bytes.saturating_add(t.pending_rx);
            t.persisted.total_tx_bytes = t.persisted.total_tx_bytes.saturating_add(t.pending_tx);
            t.persisted.updated_at = Utc::now().timestamp();
            t.pending_rx = 0;
            t.pending_tx = 0;
            t.last_flush = now;
            to_flush = Some(t.persisted.clone());
        }

        P2pLiveSnapshot {
            dl_bps: total_dl,
            ul_bps: total_ul,
            matrix_dl_bps: mtx_dl_bps,
            matrix_ul_bps: mtx_ul_bps,
            rqbit_dl_bps: rq_dl_bps,
            rqbit_ul_bps: rq_ul_bps,
            session_rx: t.session_mtx_rx.saturating_add(t.session_rq_rx),
            session_tx: t.session_mtx_tx.saturating_add(t.session_rq_tx),
            month_rx: t.persisted.month_rx_bytes.saturating_add(t.pending_rx),
            month_tx: t.persisted.month_tx_bytes.saturating_add(t.pending_tx),
        }
    };

    if let Some(ref persisted) = to_flush {
        let _ = save_persisted_file(userdata_dir, persisted);
    }
    snap
}

pub fn current_snapshot(userdata_dir: &Path) -> P2pLiveSnapshot {
    let Ok(mut t) = tracker().lock() else {
        return P2pLiveSnapshot::default();
    };
    ensure_loaded_locked(&mut t, userdata_dir);
    P2pLiveSnapshot {
        dl_bps: t.matrix_dl_bps.saturating_add(t.rqbit_dl_bps),
        ul_bps: t.matrix_ul_bps.saturating_add(t.rqbit_ul_bps),
        matrix_dl_bps: t.matrix_dl_bps,
        matrix_ul_bps: t.matrix_ul_bps,
        rqbit_dl_bps: t.rqbit_dl_bps,
        rqbit_ul_bps: t.rqbit_ul_bps,
        session_rx: t.session_mtx_rx.saturating_add(t.session_rq_rx),
        session_tx: t.session_mtx_tx.saturating_add(t.session_rq_tx),
        month_rx: t.persisted.month_rx_bytes.saturating_add(t.pending_rx),
        month_tx: t.persisted.month_tx_bytes.saturating_add(t.pending_tx),
    }
}

pub async fn build_details_payload(backend: &BackendState) -> P2pTrafficDetailsPayload {
    let telem = crate::backend::telemetry::sample_telemetry(backend).await;
    let Ok(mut t) = tracker().lock() else {
        return P2pTrafficDetailsPayload {
            matrix_online: telem.online,
            rqbit_online: backend.process_mgr.is_running("rqbit"),
            server_url: telem.server_url,
            ping_ms: telem.ping_ms,
            cache_bytes: telem.cache_bytes,
            free_disk_gb: telem.free_disk_gb,
            active_torrents: telem.active_torrents,
            offline_count: telem.offline_count,
            dl_bps: telem.dl_bps,
            ul_bps: telem.ul_bps,
            matrix_dl_bps: telem.matrix_dl_bps,
            matrix_ul_bps: telem.matrix_ul_bps,
            rqbit_dl_bps: telem.rqbit_dl_bps,
            rqbit_ul_bps: telem.rqbit_ul_bps,
            peak_dl_bps: telem.dl_bps,
            peak_ul_bps: telem.ul_bps,
            session_rx_bytes: 0,
            session_tx_bytes: 0,
            session_matrix_rx: 0,
            session_matrix_tx: 0,
            session_rqbit_rx: 0,
            session_rqbit_tx: 0,
            month_key: torrserver_core::vpn_traffic::current_month_key(),
            month_rx_bytes: 0,
            month_tx_bytes: 0,
            total_rx_bytes: 0,
            total_tx_bytes: 0,
            awg_mode: telem.awg_mode,
            tor_on: telem.tor_on,
            updated_at_ms: Utc::now().timestamp_millis(),
        };
    };
    ensure_loaded_locked(&mut t, &backend.userdata_dir);
    let session_rx_bytes = t.session_mtx_rx.saturating_add(t.session_rq_rx);
    let session_tx_bytes = t.session_mtx_tx.saturating_add(t.session_rq_tx);
    P2pTrafficDetailsPayload {
        matrix_online: telem.online,
        rqbit_online: backend.process_mgr.is_running("rqbit") || telem.offline_count > 0,
        server_url: telem.server_url,
        ping_ms: telem.ping_ms,
        cache_bytes: telem.cache_bytes,
        free_disk_gb: telem.free_disk_gb,
        active_torrents: telem.active_torrents,
        offline_count: telem.offline_count,
        dl_bps: telem.dl_bps,
        ul_bps: telem.ul_bps,
        matrix_dl_bps: telem.matrix_dl_bps,
        matrix_ul_bps: telem.matrix_ul_bps,
        rqbit_dl_bps: telem.rqbit_dl_bps,
        rqbit_ul_bps: telem.rqbit_ul_bps,
        peak_dl_bps: t.peak_dl_bps,
        peak_ul_bps: t.peak_ul_bps,
        session_rx_bytes,
        session_tx_bytes,
        session_matrix_rx: t.session_mtx_rx,
        session_matrix_tx: t.session_mtx_tx,
        session_rqbit_rx: t.session_rq_rx,
        session_rqbit_tx: t.session_rq_tx,
        month_key: t.persisted.month_key.clone(),
        month_rx_bytes: t.persisted.month_rx_bytes.saturating_add(t.pending_rx),
        month_tx_bytes: t.persisted.month_tx_bytes.saturating_add(t.pending_tx),
        total_rx_bytes: t.persisted.total_rx_bytes.saturating_add(t.pending_rx),
        total_tx_bytes: t.persisted.total_tx_bytes.saturating_add(t.pending_tx),
        awg_mode: telem.awg_mode,
        tor_on: telem.tor_on,
        updated_at_ms: Utc::now().timestamp_millis(),
    }
}

pub fn reset_stats(
    app: Option<&AppHandle>,
    userdata_dir: &Path,
    reset_all: bool,
) -> Result<(), String> {
    let cur_month = torrserver_core::vpn_traffic::current_month_key();
    let persisted_to_save = {
        let Ok(mut t) = tracker().lock() else {
            return Err("P2P tracker lock poisoned".to_string());
        };
        ensure_loaded_locked(&mut t, userdata_dir);
        t.session_mtx_rx = 0;
        t.session_mtx_tx = 0;
        t.session_rq_rx = 0;
        t.session_rq_tx = 0;
        t.peak_dl_bps = 0;
        t.peak_ul_bps = 0;
        t.pending_rx = 0;
        t.pending_tx = 0;
        t.last_flush = Instant::now();
        if reset_all {
            t.persisted = P2pTrafficPersisted {
                month_key: cur_month.clone(),
                month_rx_bytes: 0,
                month_tx_bytes: 0,
                total_rx_bytes: 0,
                total_tx_bytes: 0,
                updated_at: Utc::now().timestamp(),
            };
            Some(t.persisted.clone())
        } else {
            None
        }
    };
    if let Some(ref p) = persisted_to_save {
        save_persisted_file(userdata_dir, p)?;
    }
    if let Some(a) = app {
        emit_activity(
            a,
            userdata_dir,
            "Система",
            "ok",
            if reset_all {
                "Сброс счётчика трафика P2P (полный)"
            } else {
                "Сброс счётчика трафика P2P (сессия)"
            },
            &format!("month={cur_month} reset_all={reset_all}"),
            "P2pTraffic",
            0,
            None,
        );
    }
    Ok(())
}
