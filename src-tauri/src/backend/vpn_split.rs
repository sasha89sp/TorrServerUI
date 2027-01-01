//! Unified Split-Tunneling rule matcher for Rust `reqwest` modules and the built-in browser.
//! Reuses user-configured `custom_direct_domains` / `custom_proxy_domains`, `routing_scope`,
//! the built-in RU-direct / VPN-default dictionary (`vpn_route_rules.rs`), and learned overrides.

use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use torrserver_core::vpn_types::VpnRoutingScope;

use crate::backend::vpn_route_rules::{
    get_learned_route, host_matches_suffix, is_force_vpn_host, is_onion_host, is_ru_direct_host,
    normalize_rule_host, LearnedRouteKind,
};
use crate::backend::vpn_state::load_tauri_vpn_settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDecision {
    ForceDirect,
    ForceProxy,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteReason {
    Lan,
    UserDirect,
    UserProxy,
    Onion,
    ForceVpnDict,
    RuDirectDict,
    LearnedVpn,
    LearnedDirect,
    DefaultVpn,
    ProxyListDirect,
}

impl RouteReason {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Lan => "direct(lan)",
            Self::UserDirect => "direct(user_rule)",
            Self::UserProxy => "vpn(user_rule)",
            Self::Onion => "tor(onion)",
            Self::ForceVpnDict => "vpn(dict)",
            Self::RuDirectDict => "direct(ru_dict)",
            Self::LearnedVpn => "vpn(learned)",
            Self::LearnedDirect => "direct(learned)",
            Self::DefaultVpn => "vpn(default)",
            Self::ProxyListDirect => "direct(proxy_list_only)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteDecision {
    pub decision: SplitDecision,
    pub reason: RouteReason,
    pub tag: &'static str,
}

impl RouteDecision {
    fn new(decision: SplitDecision, reason: RouteReason) -> Self {
        Self {
            decision,
            reason,
            tag: reason.tag(),
        }
    }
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

/// Detailed route evaluation in `auto` mode:
/// - LAN & user `custom_direct_domains` -> Direct
/// - `.onion` & user `custom_proxy_domains` -> Proxy
/// - `ProxyListOnly` -> Direct for everything outside user proxy list
/// - Learned overrides (TTL 12h) -> VPN if blocked direct, Direct if bot-checked on VPN
/// - Built-in `FORCE_VPN_DOMAINS` -> VPN (takes priority over RU TLDs)
/// - Built-in Russian TLDs/services (`RU_DIRECT_TLDS` / `RU_DIRECT_DOMAINS`) -> Direct
/// - All other / unknown domains -> VPN by default
pub fn resolve_route_detailed(userdata_dir: &Path, url_or_host: &str) -> RouteDecision {
    let host = normalize_rule_host(url_or_host);
    if host.is_empty() || is_lan_host(&host) {
        return RouteDecision::new(SplitDecision::ForceDirect, RouteReason::Lan);
    }
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let direct_rules = split_domains(&cfg.base.custom_direct_domains);
    if direct_rules.iter().any(|r| host_matches_suffix(&host, r)) {
        return RouteDecision::new(SplitDecision::ForceDirect, RouteReason::UserDirect);
    }
    if is_onion_host(&host) {
        return RouteDecision::new(SplitDecision::ForceProxy, RouteReason::Onion);
    }
    let proxy_rules = split_domains(&cfg.base.custom_proxy_domains);
    if proxy_rules.iter().any(|r| host_matches_suffix(&host, r)) {
        return RouteDecision::new(SplitDecision::ForceProxy, RouteReason::UserProxy);
    }
    if cfg.base.routing_scope == VpnRoutingScope::ProxyListOnly {
        return RouteDecision::new(SplitDecision::ForceDirect, RouteReason::ProxyListDirect);
    }
    if let Some((learned, _)) = get_learned_route(&host) {
        return match learned {
            LearnedRouteKind::NeedsVpn => {
                RouteDecision::new(SplitDecision::ForceProxy, RouteReason::LearnedVpn)
            }
            LearnedRouteKind::PreferDirect => {
                RouteDecision::new(SplitDecision::ForceDirect, RouteReason::LearnedDirect)
            }
        };
    }
    if is_force_vpn_host(&host) {
        return RouteDecision::new(SplitDecision::ForceProxy, RouteReason::ForceVpnDict);
    }
    if is_ru_direct_host(&host) {
        return RouteDecision::new(SplitDecision::ForceDirect, RouteReason::RuDirectDict);
    }
    RouteDecision::new(SplitDecision::ForceProxy, RouteReason::DefaultVpn)
}

/// Evaluates `custom_direct_domains`, `custom_proxy_domains`, `routing_scope`, and built-in rules.
pub fn resolve_route_for_url(userdata_dir: &Path, url_or_host: &str) -> SplitDecision {
    resolve_route_detailed(userdata_dir, url_or_host).decision
}

/// Returns true only when `url_or_host` is a LAN address or explicitly listed in `custom_direct_domains`.
pub fn is_explicitly_direct_domain(userdata_dir: &Path, url_or_host: &str) -> bool {
    let host = normalize_rule_host(url_or_host);
    if host.is_empty() || is_lan_host(&host) {
        return true;
    }
    let cfg = load_tauri_vpn_settings(userdata_dir);
    let direct_rules = split_domains(&cfg.base.custom_direct_domains);
    direct_rules.iter().any(|r| host_matches_suffix(&host, r))
}

/// Returns `(proxy_url, route_mode, badge_label)` for isolated built-in browser windows.
/// Uses `http://127.0.0.1:<awg_port>` for `amnezia-box` (mixed HTTP+SOCKS5) or
/// `socks5://127.0.0.1:<tor_port>` for `Tor`, without changing OS system proxy.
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
