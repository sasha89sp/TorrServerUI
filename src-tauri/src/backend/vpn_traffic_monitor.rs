//! Live VPN speed, session/total traffic & active host monitor via `amnezia-box` Clash API.
//! Polls loopback `GET http://127.0.0.1:{socks_port + 4}/connections` ONLY while `amnezia_box`
//! is running. Persists accumulated VPN bytes (`month_*` / `total_*`) every 60s and on stop.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::Value;
use tauri::AppHandle;

use crate::backend::activity::emit_activity;
use crate::backend::vpn_state::{load_tauri_vpn_settings, save_tauri_vpn_settings};
pub use crate::backend::vpn_traffic_types::{
    VpnHostTrafficItem, VpnLiveSnapshot, VpnTrafficDetailsPayload,
};
use crate::backend::vpn_traffic_types::{
    classify_chains, controller_port_for, extract_host, RouteKind,
};

const POLL_MIN_GAP: Duration = Duration::from_millis(1800);
const FLUSH_INTERVAL: Duration = Duration::from_secs(60);
const FLUSH_MIN_BYTES_LOG: u64 = 1024 * 1024;
const MAX_TRACKED_HOSTS: usize = 64;
const TOP_HOSTS_RETURN: usize = 8;

struct PrevConn {
    rx: u64,
    tx: u64,
}

struct HostAccum {
    rx: u64,
    tx: u64,
    active: bool,
    last_seen_ms: i64,
}

struct Tracker {
    last_poll: Option<Instant>,
    last_flush: Instant,
    last_port: Option<u16>,
    prev_conns: HashMap<String, PrevConn>,
    hosts: HashMap<String, HostAccum>,
    pending_rx: u64,
    pending_tx: u64,
    snap: VpnLiveSnapshot,
    logged_ok_port: Option<u16>,
    consec_fail: u32,
    warned_fail: bool,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            last_poll: None,
            last_flush: Instant::now(),
            last_port: None,
            prev_conns: HashMap::new(),
            hosts: HashMap::new(),
            pending_rx: 0,
            pending_tx: 0,
            snap: VpnLiveSnapshot::default(),
            logged_ok_port: None,
            consec_fail: 0,
            warned_fail: false,
        }
    }
}

static TRACKER: OnceLock<Mutex<Tracker>> = OnceLock::new();
static LOCAL_HTTP: OnceLock<Client> = OnceLock::new();

fn tracker() -> &'static Mutex<Tracker> {
    TRACKER.get_or_init(|| Mutex::new(Tracker::default()))
}

fn local_http() -> &'static Client {
    LOCAL_HTTP.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_millis(500))
            .timeout(Duration::from_millis(900))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

pub fn current_snapshot() -> VpnLiveSnapshot {
    tracker().lock().map(|t| t.snap.clone()).unwrap_or_default()
}

pub fn flush_pending_traffic(userdata_dir: &Path, app: Option<&AppHandle>, force_log: bool) {
    let (rx, tx) = {
        let Ok(mut t) = tracker().lock() else { return };
        let res = (t.pending_rx, t.pending_tx);
        t.pending_rx = 0;
        t.pending_tx = 0;
        t.last_flush = Instant::now();
        res
    };
    if rx == 0 && tx == 0 {
        return;
    }
    let mut cfg = load_tauri_vpn_settings(userdata_dir);
    let cur_month = torrserver_core::vpn_traffic::current_month_key();
    let now_unix = chrono::Utc::now().timestamp();
    cfg.base.traffic.ensure_current_month(&cur_month);
    cfg.base.traffic.month_rx_bytes = cfg.base.traffic.month_rx_bytes.saturating_add(rx);
    cfg.base.traffic.month_tx_bytes = cfg.base.traffic.month_tx_bytes.saturating_add(tx);
    cfg.base.traffic.total_rx_bytes = cfg.base.traffic.total_rx_bytes.saturating_add(rx);
    cfg.base.traffic.total_tx_bytes = cfg.base.traffic.total_tx_bytes.saturating_add(tx);
    cfg.base.traffic.updated_at = now_unix;
    if let Err(err) = save_tauri_vpn_settings(userdata_dir, &cfg) {
        if let Ok(mut t) = tracker().lock() {
            t.pending_rx = t.pending_rx.saturating_add(rx);
            t.pending_tx = t.pending_tx.saturating_add(tx);
        }
        if let Some(a) = app {
            emit_activity(a, userdata_dir, "VPN", "warn", "Ошибка сохранения трафика VPN", &err, "TrafficMonitor", 0, None);
        }
    } else if force_log || rx.saturating_add(tx) >= FLUSH_MIN_BYTES_LOG {
        if let Some(a) = app {
            emit_activity(a, userdata_dir, "VPN", "ok", "Трафик VPN сохранён", &format!("+rx={rx}B +tx={tx}B month={cur_month}"), "TrafficMonitor", 0, None);
        }
    }
}

pub fn reset_in_memory_stats() {
    if let Ok(mut t) = tracker().lock() {
        t.pending_rx = 0;
        t.pending_tx = 0;
        t.hosts.clear();
        t.prev_conns.clear();
        t.snap.vpn_dl_bps = 0;
        t.snap.vpn_ul_bps = 0;
        t.snap.vpn_session_rx = 0;
        t.snap.vpn_session_tx = 0;
        t.snap.direct_session_rx = 0;
        t.snap.direct_session_tx = 0;
        t.snap.tor_session_rx = 0;
        t.snap.tor_session_tx = 0;
        t.snap.active_vpn_conns = 0;
        t.last_flush = Instant::now();
    }
}

pub fn handle_vpn_stopped(userdata_dir: &Path, app: Option<&AppHandle>) {
    flush_pending_traffic(userdata_dir, app, false);
    if let Ok(mut t) = tracker().lock() {
        t.prev_conns.clear();
        t.last_poll = None;
        t.last_port = None;
        t.consec_fail = 0;
        t.warned_fail = false;
        t.logged_ok_port = None;
        for h in t.hosts.values_mut() {
            h.active = false;
        }
        t.snap.vpn_running = false;
        t.snap.clash_api_ok = false;
        t.snap.vpn_dl_bps = 0;
        t.snap.vpn_ul_bps = 0;
        t.snap.active_vpn_conns = 0;
    }
}

pub async fn tick_vpn_traffic(app: Option<&AppHandle>, userdata_dir: &Path, vpn_running: bool, force: bool) {
    if !vpn_running {
        handle_vpn_stopped(userdata_dir, app);
        return;
    }
    let port = controller_port_for(userdata_dir);
    let now = Instant::now();
    let skip = tracker()
        .lock()
        .map(|t| !force && t.last_port == Some(port) && t.last_poll.is_some_and(|p| now.duration_since(p) < POLL_MIN_GAP))
        .unwrap_or(false);
    if skip {
        return;
    }

    let url = format!("http://127.0.0.1:{port}/connections");
    let body = match local_http().get(&url).send().await {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.map_err(|e| e.to_string()),
        Ok(r) => Err(format!("HTTP {}", r.status().as_u16())),
        Err(e) => Err(e.to_string()),
    };

    match body {
        Ok(json) => {
            let (first_ok, should_flush) = apply_connections_snapshot(&json, port, now, chrono::Utc::now().timestamp_millis());
            if first_ok {
                if let Some(a) = app {
                    emit_activity(a, userdata_dir, "VPN", "ok", "Монитор трафика VPN подключён", &format!("clash_api=127.0.0.1:{port}/connections"), "TrafficMonitor", 0, None);
                }
            }
            if should_flush {
                flush_pending_traffic(userdata_dir, app, false);
            }
        }
        Err(err) => {
            let emit_warn = tracker().lock().map(|mut t| {
                t.snap.vpn_running = true;
                t.snap.controller_port = port;
                t.snap.clash_api_ok = false;
                t.snap.vpn_dl_bps = 0;
                t.snap.vpn_ul_bps = 0;
                t.snap.active_vpn_conns = 0;
                t.last_poll = Some(now);
                t.last_port = Some(port);
                t.consec_fail = t.consec_fail.saturating_add(1);
                if t.consec_fail >= 3 && !t.warned_fail { t.warned_fail = true; true } else { false }
            }).unwrap_or(false);
            if emit_warn {
                if let Some(a) = app {
                    emit_activity(a, userdata_dir, "VPN", "warn", "clash_api VPN недоступен", &format!("port={port} err={err}"), "TrafficMonitor", 0, None);
                }
            }
        }
    }
}

fn apply_connections_snapshot(json: &Value, port: u16, now: Instant, now_ms: i64) -> (bool, bool) {
    let Ok(mut t) = tracker().lock() else { return (false, false) };
    let port_changed = t.last_port != Some(port);
    if port_changed {
        t.prev_conns.clear();
        t.last_poll = None;
        t.last_port = Some(port);
    }
    let elapsed_secs = t.last_poll.map(|p| now.duration_since(p).as_secs_f64()).unwrap_or(0.0);
    let has_rate_base = elapsed_secs >= 0.4 && !port_changed;

    let mut next_conns: HashMap<String, PrevConn> = HashMap::new();
    let (mut vpn_drx, mut vpn_dtx, mut dir_drx, mut dir_dtx, mut tor_drx, mut tor_dtx) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut active_vpn_conns = 0usize;
    for h in t.hosts.values_mut() {
        h.active = false;
    }

    if let Some(arr) = json.get("connections").and_then(Value::as_array) {
        for conn in arr {
            let id = conn.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            if id.is_empty() {
                continue;
            }
            let rx = conn.get("download").and_then(Value::as_u64).unwrap_or(0);
            let tx = conn.get("upload").and_then(Value::as_u64).unwrap_or(0);
            let chains: Vec<String> = conn
                .get("chains")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
                .unwrap_or_default();
            let (drx, dtx) = match t.prev_conns.get(&id) {
                Some(prev) => (if rx >= prev.rx { rx - prev.rx } else { rx }, if tx >= prev.tx { tx - prev.tx } else { tx }),
                None => (rx, tx),
            };
            match classify_chains(&chains) {
                RouteKind::Vpn => {
                    active_vpn_conns += 1;
                    vpn_drx = vpn_drx.saturating_add(drx);
                    vpn_dtx = vpn_dtx.saturating_add(dtx);
                    let host = extract_host(conn);
                    if !host.is_empty() {
                        let e = t.hosts.entry(host).or_insert(HostAccum { rx: 0, tx: 0, active: true, last_seen_ms: now_ms });
                        e.rx = e.rx.saturating_add(drx);
                        e.tx = e.tx.saturating_add(dtx);
                        e.active = true;
                        e.last_seen_ms = now_ms;
                    }
                }
                RouteKind::Direct => { dir_drx = dir_drx.saturating_add(drx); dir_dtx = dir_dtx.saturating_add(dtx); }
                RouteKind::Tor => { tor_drx = tor_drx.saturating_add(drx); tor_dtx = tor_dtx.saturating_add(dtx); }
            }
            next_conns.insert(id, PrevConn { rx, tx });
        }
    }

    if t.hosts.len() > MAX_TRACKED_HOSTS {
        let mut keys: Vec<(String, bool, u64)> = t.hosts.iter().map(|(k, v)| (k.clone(), v.active, v.rx.saturating_add(v.tx))).collect();
        keys.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
        for (k, _, _) in keys.into_iter().skip(MAX_TRACKED_HOSTS) {
            t.hosts.remove(&k);
        }
    }

    t.prev_conns = next_conns;
    t.last_poll = Some(now);
    t.consec_fail = 0;
    t.warned_fail = false;
    t.pending_rx = t.pending_rx.saturating_add(vpn_drx);
    t.pending_tx = t.pending_tx.saturating_add(vpn_dtx);

    t.snap.vpn_running = true;
    t.snap.clash_api_ok = true;
    t.snap.controller_port = port;
    t.snap.active_vpn_conns = active_vpn_conns;
    t.snap.vpn_session_rx = t.snap.vpn_session_rx.saturating_add(vpn_drx);
    t.snap.vpn_session_tx = t.snap.vpn_session_tx.saturating_add(vpn_dtx);
    t.snap.direct_session_rx = t.snap.direct_session_rx.saturating_add(dir_drx);
    t.snap.direct_session_tx = t.snap.direct_session_tx.saturating_add(dir_dtx);
    t.snap.tor_session_rx = t.snap.tor_session_rx.saturating_add(tor_drx);
    t.snap.tor_session_tx = t.snap.tor_session_tx.saturating_add(tor_dtx);
    t.snap.vpn_dl_bps = if has_rate_base { (vpn_drx as f64 / elapsed_secs).round().max(0.0) as u64 } else { 0 };
    t.snap.vpn_ul_bps = if has_rate_base { (vpn_dtx as f64 / elapsed_secs).round().max(0.0) as u64 } else { 0 };

    let first_ok = t.logged_ok_port != Some(port);
    if first_ok { t.logged_ok_port = Some(port); }
    let should_flush = (t.pending_rx > 0 || t.pending_tx > 0) && t.last_flush.elapsed() >= FLUSH_INTERVAL;
    (first_ok, should_flush)
}

pub fn build_details_payload(userdata_dir: &Path) -> VpnTrafficDetailsPayload {
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let mut persisted = cfg.base.traffic.clone();
    persisted.ensure_current_month(&torrserver_core::vpn_traffic::current_month_key());
    let active_profile_name = cfg.base.configs_meta.iter().find(|m| m.id == cfg.base.active_config_id).map(|m| m.name.clone()).unwrap_or_default();
    let route_mode = format!("{:?}", cfg.base.route_mode).to_lowercase();

    let (snap, pending_rx, pending_tx, hosts) = tracker().lock().map(|t| {
        let mut list: Vec<VpnHostTrafficItem> = t.hosts.iter().map(|(host, h)| VpnHostTrafficItem {
            host: host.clone(), rx_bytes: h.rx, tx_bytes: h.tx, active: h.active, last_seen_ms: h.last_seen_ms,
        }).collect();
        list.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| b.rx_bytes.saturating_add(b.tx_bytes).cmp(&a.rx_bytes.saturating_add(a.tx_bytes))));
        list.truncate(TOP_HOSTS_RETURN);
        (t.snap.clone(), t.pending_rx, t.pending_tx, list)
    }).unwrap_or_else(|_| (VpnLiveSnapshot::default(), 0, 0, Vec::new()));

    VpnTrafficDetailsPayload {
        vpn_running: snap.vpn_running,
        clash_api_ok: snap.clash_api_ok,
        controller_port: if snap.controller_port > 0 { snap.controller_port } else { controller_port_for(userdata_dir) },
        active_profile_name,
        route_mode,
        vpn_dl_bps: snap.vpn_dl_bps,
        vpn_ul_bps: snap.vpn_ul_bps,
        session_vpn_rx: snap.vpn_session_rx,
        session_vpn_tx: snap.vpn_session_tx,
        session_direct_rx: snap.direct_session_rx,
        session_direct_tx: snap.direct_session_tx,
        session_tor_rx: snap.tor_session_rx,
        session_tor_tx: snap.tor_session_tx,
        month_rx_bytes: persisted.month_rx_bytes.saturating_add(pending_rx),
        month_tx_bytes: persisted.month_tx_bytes.saturating_add(pending_tx),
        total_rx_bytes: persisted.total_rx_bytes.saturating_add(pending_rx),
        total_tx_bytes: persisted.total_tx_bytes.saturating_add(pending_tx),
        active_vpn_conns: snap.active_vpn_conns,
        hosts,
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
    }
}
