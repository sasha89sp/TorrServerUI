//! Shared DTOs and pure routing helpers for `vpn_traffic_monitor`.

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::backend::vpn_state::load_tauri_vpn_settings;

#[derive(Debug, Clone, Default, Serialize)]
pub struct VpnHostTrafficItem {
    pub host: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub active: bool,
    pub last_seen_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct VpnLiveSnapshot {
    pub vpn_running: bool,
    pub clash_api_ok: bool,
    pub controller_port: u16,
    pub vpn_dl_bps: u64,
    pub vpn_ul_bps: u64,
    pub vpn_session_rx: u64,
    pub vpn_session_tx: u64,
    pub direct_session_rx: u64,
    pub direct_session_tx: u64,
    pub tor_session_rx: u64,
    pub tor_session_tx: u64,
    pub active_vpn_conns: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct VpnTrafficDetailsPayload {
    pub vpn_running: bool,
    pub clash_api_ok: bool,
    pub controller_port: u16,
    pub active_profile_name: String,
    pub route_mode: String,
    pub vpn_dl_bps: u64,
    pub vpn_ul_bps: u64,
    pub session_vpn_rx: u64,
    pub session_vpn_tx: u64,
    pub session_direct_rx: u64,
    pub session_direct_tx: u64,
    pub session_tor_rx: u64,
    pub session_tor_tx: u64,
    pub month_rx_bytes: u64,
    pub month_tx_bytes: u64,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub active_vpn_conns: usize,
    pub hosts: Vec<VpnHostTrafficItem>,
    pub updated_at_ms: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RouteKind {
    Vpn,
    Direct,
    Tor,
}

pub fn controller_port_for(userdata_dir: &Path) -> u16 {
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let socks = if cfg.base.local_socks_port < 1024 { 10808 } else { cfg.base.local_socks_port };
    socks.saturating_add(4)
}

pub fn classify_chains(chains: &[String]) -> RouteKind {
    if chains.iter().any(|c| c == "vpn-out") {
        return RouteKind::Vpn;
    }
    if chains.iter().any(|c| c == "tor-out") {
        return RouteKind::Tor;
    }
    if chains.iter().any(|c| c == "direct" || c == "dns-out" || c == "block") {
        return RouteKind::Direct;
    }
    if chains.is_empty() { RouteKind::Direct } else { RouteKind::Vpn }
}

pub fn extract_host(conn: &Value) -> String {
    let meta = conn.get("metadata");
    let raw = meta
        .and_then(|m| m.get("host"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| meta.and_then(|m| m.get("destinationIP")).and_then(Value::as_str).filter(|s| !s.trim().is_empty()))
        .unwrap_or("");
    let cleaned = raw.split('@').next_back().unwrap_or(raw).trim();
    cleaned.chars().take(72).collect()
}
