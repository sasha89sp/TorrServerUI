//! Unified Split-Tunneling rule matcher for Rust `reqwest` modules and the built-in browser.
//! Reuses user-configured `custom_direct_domains` / `custom_proxy_domains` and `routing_scope`
//! from `UserData/amnezia_settings.json` (`TauriVpnSettings`).

use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use torrserver_core::vpn_types::VpnRoutingScope;

use crate::backend::vpn_state::load_tauri_vpn_settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDecision {
    ForceDirect,
    ForceProxy,
    Auto,
}

fn split_domains(raw: &str) -> Vec<String> {
    raw.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(|s| {
            s.trim()
                .to_ascii_lowercase()
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_start_matches('.')
                .split('/')
                .next()
                .unwrap_or("")
                .to_string()
        })
        .filter(|s| !s.is_empty() && s.contains('.'))
        .collect()
}

fn extract_host(url_or_host: &str) -> String {
    let trimmed = url_or_host.trim().to_ascii_lowercase();
    let no_scheme = trimmed
        .split("://")
        .nth(1)
        .unwrap_or(trimmed.as_str());
    no_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_string()
}

fn host_matches(host: &str, rule: &str) -> bool {
    host == rule || host.ends_with(&format!(".{rule}"))
}

fn is_ru_domain(host: &str) -> bool {
    host.ends_with(".ru")
        || host.ends_with(".su")
        || host.ends_with(".xn--p1ai")
        || host.ends_with(".by")
        || host.ends_with(".kz")
}

fn is_lan_host(host: &str) -> bool {
    let norm = host.trim_start_matches('[').trim_end_matches(']');
    if norm == "localhost" || norm == "127.0.0.1" || norm == "::1" || norm.ends_with(".local") {
        return true;
    }
    if norm.starts_with("192.168.") || norm.starts_with("10.") || norm.starts_with("169.254.") {
        return true;
    }
    if let Some(rest) = norm.strip_prefix("172.") {
        if let Some(octet) = rest.split('.').next().and_then(|s| s.parse::<u8>().ok()) {
            if (16..=31).contains(&octet) {
                return true;
            }
        }
    }
    false
}

pub fn read_proxy_ports(userdata_dir: &Path) -> (u16, u16) {
    let cfg = load_tauri_vpn_settings(userdata_dir);
    (cfg.base.local_socks_port, cfg.base.tor.local_socks_port)
}

pub fn is_loopback_port_open(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(80)).is_ok()
}

/// Evaluates `custom_direct_domains`, `custom_proxy_domains`, and `routing_scope` for any URL or host.
pub fn resolve_route_for_url(userdata_dir: &Path, url_or_host: &str) -> SplitDecision {
    let host = extract_host(url_or_host);
    if host.is_empty() || is_lan_host(&host) {
        return SplitDecision::ForceDirect;
    }
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let direct_rules = split_domains(&cfg.base.custom_direct_domains);
    if direct_rules.iter().any(|r| host_matches(&host, r)) {
        return SplitDecision::ForceDirect;
    }
    let proxy_rules = split_domains(&cfg.base.custom_proxy_domains);
    if proxy_rules.iter().any(|r| host_matches(&host, r)) {
        return SplitDecision::ForceProxy;
    }
    match cfg.base.routing_scope {
        VpnRoutingScope::BypassRuLan => {
            if is_ru_domain(&host) {
                SplitDecision::ForceDirect
            } else {
                SplitDecision::ForceProxy
            }
        }
        VpnRoutingScope::ProxyListOnly => SplitDecision::ForceDirect,
        VpnRoutingScope::All => SplitDecision::Auto,
    }
}

/// Returns true only when `url_or_host` is a LAN address or explicitly listed in `custom_direct_domains`.
pub fn is_explicitly_direct_domain(userdata_dir: &Path, url_or_host: &str) -> bool {
    let host = extract_host(url_or_host);
    if host.is_empty() || is_lan_host(&host) {
        return true;
    }
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let direct_rules = split_domains(&cfg.base.custom_direct_domains);
    direct_rules.iter().any(|r| host_matches(&host, r))
}

/// Returns `(proxy_url, route_mode, badge_label)` for isolated built-in browser windows.
/// Uses `http://127.0.0.1:<awg_port>` for `amnezia-box` (mixed HTTP+SOCKS5) or
/// `socks5://127.0.0.1:<tor_port>` for `Tor`, without changing Windows system proxy.
pub fn resolve_browser_proxy(userdata_dir: &Path) -> (Option<String>, &'static str, String) {
    let (awg_port, tor_port) = read_proxy_ports(userdata_dir);
    if is_loopback_port_open(awg_port) {
        return (
            Some(format!("http://127.0.0.1:{awg_port}")),
            "vpn",
            format!("AWG :{awg_port}"),
        );
    }
    if is_loopback_port_open(tor_port) {
        return (
            Some(format!("socks5://127.0.0.1:{tor_port}")),
            "tor",
            format!("Tor :{tor_port}"),
        );
    }
    (None, "direct", "Прямое".to_string())
}
