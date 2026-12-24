use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Operational mode for the built-in AmneziaWG local proxy (search & metadata only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmneziaMode {
    Off,
    Auto,
    Always,
}

impl Default for AmneziaMode {
    fn default() -> Self {
        Self::Auto
    }
}

impl AmneziaMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::Auto,
            Self::Auto => Self::Always,
            Self::Always => Self::Off,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::Auto => 1,
            Self::Always => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::Off,
            2 => Self::Always,
            _ => Self::Auto,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::Auto => "Авто",
            Self::Always => "Всегда",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Auto => "Auto",
            Self::Always => "Always",
        }
    }
}

/// Non-secret metadata for a configured AmneziaWG profile stored in `settings.json`.
/// Raw private keys and tunnel payloads live strictly in `SecretBundle.amnezia_configs_json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AmneziaConfigMeta {
    pub id: String,
    pub name: String,
    pub priority: u8,
    pub endpoint: String,
    pub protocol_tag: String,
}

impl Default for AmneziaConfigMeta {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "AmneziaWG".to_string(),
            priority: 1,
            endpoint: String::new(),
            protocol_tag: "AWG".to_string(),
        }
    }
}

/// Full AmneziaWG profile including secret tunnel config, serialized inside `SecretBundle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AmneziaConfigEntry {
    pub id: String,
    pub name: String,
    pub priority: u8,
    pub endpoint: String,
    pub raw_config: String,
    pub source_kind: String,
}

impl Default for AmneziaConfigEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "AmneziaWG".to_string(),
            priority: 1,
            endpoint: String::new(),
            raw_config: String::new(),
            source_kind: "conf".to_string(),
        }
    }
}

impl AmneziaConfigEntry {
    pub fn to_meta(&self) -> AmneziaConfigMeta {
        let sk = self.source_kind.to_ascii_lowercase();
        let protocol_tag = if sk.contains("vless") {
            "VLESS"
        } else if sk.contains("vmess") {
            "VMESS"
        } else if sk.contains("trojan") {
            "TROJAN"
        } else if sk.contains("hy2") || sk.contains("hysteria") {
            "HY2"
        } else if sk == "ss" || sk.ends_with("_ss") {
            "SS"
        } else if sk == "wg" || sk.ends_with("_wg") {
            "WG"
        } else if sk == "vpn_uri" {
            "vpn://"
        } else if sk.starts_with("json") {
            "JSON"
        } else {
            "AWG"
        };
        AmneziaConfigMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            priority: self.priority,
            endpoint: self.endpoint.clone(),
            protocol_tag: protocol_tag.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AmneziaSettings {
    pub mode: AmneziaMode,
    /// Selected AmneziaWG engine (External Go proxy, Embedded Rust, or Auto).
    pub backend: crate::vpn_types::VpnBackendKind,
    /// In `Always` mode, optionally allow falling back to direct network if all configs fail (OFF by default).
    pub fallback_to_direct: bool,
    /// Loopback SOCKS5h port used by the local AmneziaWG proxy (no UAC / no system TUN).
    pub local_socks_port: u16,
    /// Selected preferred config ID (empty = follow priority order #1 -> #2 -> #3).
    pub active_config_id: String,
    /// Non-secret metadata list mirrored from SecretStore for fast UI rendering before unlock.
    pub configs_meta: Vec<AmneziaConfigMeta>,
    /// Embedded On-Demand Tor (`arti-client`) settings & optional bridges.
    pub tor: crate::vpn_types::TorSettings,
    /// Persistent byte counters exclusively for search/browse/metadata traffic via VPN/Tor.
    pub traffic: crate::vpn_traffic::VpnTrafficStats,
    /// Preferred upstream tunnel (AmneziaWG or Tor) when sharing via Windows System Proxy.
    pub sys_proxy_target: crate::vpn_types::SysProxyTarget,
    /// Local HTTP-CONNECT bridge port for Windows System Proxy (default 10810).
    pub sys_proxy_port: u16,
    /// Routing entry mode (`proxy` without admin, `system_proxy`, or full `tun`).
    pub route_mode: crate::vpn_types::VpnRouteMode,
    /// Split-tunneling scope (`all`, `bypass_ru_lan`, or `proxy_list_only`).
    pub routing_scope: crate::vpn_types::VpnRoutingScope,
    /// Always route private/LAN CIDRs directly (keeps Smart TV DLNA & MatriX reachable).
    pub bypass_lan: bool,
    /// DNS resolver strategy inside `amnezia-box` (`doh`, `udp`, or `system`).
    pub dns_mode: String,
    /// TUN stack implementation (`mixed`, `system`, or `gvisor`).
    pub tun_stack: String,
    /// Strict route flag for `tun` inbound (`false` preserves LAN discovery).
    pub tun_strict_route: bool,
    /// Newline/comma separated domains always routed via VPN.
    pub custom_proxy_domains: String,
    /// Newline/comma separated domains always routed directly.
    pub custom_direct_domains: String,
}

impl Default for AmneziaSettings {
    fn default() -> Self {
        Self {
            mode: AmneziaMode::Auto,
            backend: crate::vpn_types::VpnBackendKind::default(),
            fallback_to_direct: false,
            local_socks_port: 10808,
            active_config_id: String::new(),
            configs_meta: Vec::new(),
            tor: crate::vpn_types::TorSettings::default(),
            traffic: crate::vpn_traffic::VpnTrafficStats::default(),
            sys_proxy_target: crate::vpn_types::SysProxyTarget::Awg,
            sys_proxy_port: 10810,
            route_mode: crate::vpn_types::VpnRouteMode::Proxy,
            routing_scope: crate::vpn_types::VpnRoutingScope::All,
            bypass_lan: true,
            dns_mode: "doh".to_string(),
            tun_stack: "mixed".to_string(),
            tun_strict_route: false,
            custom_proxy_domains: "rutracker.org\nmusic.youtube.com\nyoutube.com\nyoutu.be\ngooglevideo.com".to_string(),
            custom_direct_domains: "lampa.mx\nkinopoisk.ru".to_string(),
        }
    }
}

impl AmneziaSettings {
    pub fn socks5h_url(&self) -> String {
        let port = if self.local_socks_port < 1024 {
            10808
        } else {
            self.local_socks_port
        };
        format!("socks5h://127.0.0.1:{port}")
    }
}

/// Session-scoped memory of trackers that timed out or returned 403/block directly.
/// Avoids wasting 3-4s direct probes on every search for 20 minutes (within the 15-30m spec).
#[derive(Debug, Clone, Default)]
pub struct TrackerFailCache {
    blocked_until_unix: HashMap<String, i64>,
}

pub const TRACKER_DIRECT_TTL_SECS: i64 = 20 * 60;

impl TrackerFailCache {
    pub fn mark_direct_failed(&mut self, host_key: &str, now_unix: i64) {
        let key = normalize_host_key(host_key);
        if !key.is_empty() {
            self.blocked_until_unix
                .insert(key, now_unix.saturating_add(TRACKER_DIRECT_TTL_SECS));
        }
    }

    pub fn should_skip_direct(&self, host_key: &str, now_unix: i64) -> bool {
        let key = normalize_host_key(host_key);
        self.blocked_until_unix
            .get(&key)
            .map(|until| *until > now_unix)
            .unwrap_or(false)
    }

    pub fn clear(&mut self) {
        self.blocked_until_unix.clear();
    }

    pub fn prune_expired(&mut self, now_unix: i64) {
        self.blocked_until_unix.retain(|_, until| *until > now_unix);
    }
}

fn normalize_host_key(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    without_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_string()
}

/// Parses an AmneziaWG import payload from a `.conf` file, clipboard text, or `vpn://...` URI.
pub fn parse_amnezia_import(
    raw_input: &str,
    suggested_name: Option<&str>,
    next_priority: u8,
) -> Result<AmneziaConfigEntry, String> {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return Err("Пустые данные конфига AmneziaWG.".to_string());
    }

    let id = format!(
        "awg-{:x}-{}",
        chrono::Utc::now().timestamp_millis(),
        next_priority
    );

    if let Some(payload) = trimmed.strip_prefix("vpn://") {
        let token = payload.trim();
        if token.len() < 12 {
            return Err("Некорректная строка vpn:// (слишком короткий ключ).".to_string());
        }
        let name = suggested_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("Amnezia vpn:// #{next_priority}"));
        let preview = &token[..token.len().min(14)];
        return Ok(AmneziaConfigEntry {
            id,
            name,
            priority: next_priority.clamp(1, 3),
            endpoint: format!("vpn://{preview}..."),
            raw_config: trimmed.to_string(),
            source_kind: "vpn_uri".to_string(),
        });
    }

    let has_interface = trimmed.contains("[Interface]");
    let has_peer = trimmed.contains("[Peer]");
    if !has_interface || !has_peer {
        return Err(
            "Ожидается WireGuard/AmneziaWG .conf ([Interface] и [Peer]) или ссылка vpn://..."
                .to_string(),
        );
    }

    let mut endpoint = String::new();
    let mut has_private_key = false;
    for line in trimmed.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "endpoint" && !val.is_empty() {
                endpoint = val.to_string();
            } else if key == "privatekey" && !val.is_empty() {
                has_private_key = true;
            }
        }
    }

    if !has_private_key {
        return Err("В конфиге [Interface] не найден PrivateKey.".to_string());
    }
    if endpoint.is_empty() {
        endpoint = "endpoint:51820".to_string();
    }

    let name = suggested_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            let host = endpoint.split(':').next().unwrap_or("AWG");
            format!("AWG #{next_priority} ({host})")
        });

    Ok(AmneziaConfigEntry {
        id,
        name,
        priority: next_priority.clamp(1, 3),
        endpoint,
        raw_config: trimmed.to_string(),
        source_kind: "conf".to_string(),
    })
}

pub fn parse_secret_vpn_configs(json_raw: &str) -> Vec<AmneziaConfigEntry> {
    if json_raw.trim().is_empty() {
        return Vec::new();
    }
    let mut list: Vec<AmneziaConfigEntry> = serde_json::from_str(json_raw).unwrap_or_default();
    list.sort_by_key(|c| c.priority);
    list
}

/// Well-known Cloudflare WARP WireGuard public key used by official & third-party WARP generators.
pub const CLOUDFLARE_WARP_PUBKEY: &str = "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=";

/// Curated set of direct IPv4 Cloudflare WARP endpoints (no DNS dependency).
pub const CLOUDFLARE_WARP_ENDPOINTS: &[&str] = &[
    "162.159.192.1:2408",
    "162.159.193.1:2408",
    "188.114.96.1:2408",
    "188.114.97.1:2408",
    "188.114.98.1:2408",
    "188.114.99.1:2408",
    "162.159.195.1:4500",
    "188.114.96.3:4500",
];

pub fn is_cloudflare_warp_config(raw: &str, name_hint: &str) -> bool {
    raw.contains(CLOUDFLARE_WARP_PUBKEY)
        || raw.to_ascii_lowercase().contains("cloudflareclient.com")
        || name_hint.to_ascii_lowercase().contains("warp")
}

pub fn extract_config_endpoint(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim().eq_ignore_ascii_case("endpoint") {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

pub fn replace_endpoint_in_config(raw: &str, new_endpoint: &str) -> String {
    let mut replaced = false;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') && !trimmed.starts_with(';') {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim().eq_ignore_ascii_case("endpoint") {
                    out.push(format!("Endpoint = {new_endpoint}"));
                    replaced = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    if !replaced {
        out.push(format!("Endpoint = {new_endpoint}"));
    }
    out.join("\n")
}

pub fn split_host_port(endpoint: &str) -> Option<(&str, &str)> {
    let trimmed = endpoint.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = after.strip_prefix(':')?;
        return Some((host, port));
    }
    let (host, port) = trimmed.rsplit_once(':')?;
    if host.is_empty() || port.is_empty() {
        None
    } else {
        Some((host, port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_conf_and_vpn_uri() {
        let conf = "[Interface]\nPrivateKey = AAAA123456=\nJc = 4\n[Peer]\nPublicKey = BBBB=\nEndpoint = 185.10.20.30:51820\n";
        let parsed = parse_amnezia_import(conf, Some("DE Frankfurt"), 1).expect("parse conf");
        assert_eq!(parsed.name, "DE Frankfurt");
        assert_eq!(parsed.endpoint, "185.10.20.30:51820");
        assert_eq!(parsed.priority, 1);

        let uri = "vpn://AAAA1234567890abcdef";
        let parsed_uri = parse_amnezia_import(uri, None, 2).expect("parse vpn uri");
        assert_eq!(parsed_uri.source_kind, "vpn_uri");
        assert_eq!(parsed_uri.priority, 2);
    }

    #[test]
    fn tracker_fail_cache_remembers_within_ttl() {
        let mut cache = TrackerFailCache::default();
        cache.mark_direct_failed("https://rutracker.org/forum/tracker.php", 1000);
        assert!(cache.should_skip_direct("rutracker.org", 1500));
        assert!(!cache.should_skip_direct("rutracker.org", 1000 + TRACKER_DIRECT_TTL_SECS + 1));
    }

    #[test]
    fn replaces_endpoint_and_detects_warp() {
        let sample = "[Interface]\nPrivateKey = AAAA=\n[Peer]\nPublicKey = bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=\nEndpoint = tel.pl.tribukvy.ltd:4500\n";
        assert!(is_cloudflare_warp_config(sample, "WARP"));
        let updated = replace_endpoint_in_config(sample, "162.159.192.1:2408");
        assert!(updated.contains("Endpoint = 162.159.192.1:2408"));
        assert!(!updated.contains("tribukvy"));
    }
}
