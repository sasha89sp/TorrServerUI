//! Built-in Russian-direct / VPN-default routing dictionary and TTL learned-route cache.
//! Single source of truth shared by `vpn_split.rs` (in-app Rust HTTP clients) and
//! `amnezia_box_builder.rs` (`sing-box` route & DNS rules).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;

pub const LEARNED_ROUTE_TTL: Duration = Duration::from_secs(12 * 60 * 60);

/// ccTLDs treated as Russian/CIS direct by default in `auto` mode.
pub const RU_DIRECT_TLDS: &[&str] = &[".ru", ".su", ".xn--p1ai", ".by", ".kz"];

/// Popular Russian services & CDNs on non-`.ru` TLDs that work faster and cleaner directly.
/// Never include blocked domains here (blocked overrides live in `FORCE_VPN_DOMAINS`).
pub const RU_DIRECT_DOMAINS: &[&str] = &[
    "yandex.com",
    "yandex.net",
    "yastatic.net",
    "yandexcloud.net",
    "ya.cc",
    "vk.com",
    "vk.me",
    "vk.cc",
    "vkuservideo.net",
    "vkuseraudio.net",
    "vk-portal.net",
    "userapi.com",
    "mycdn.me",
    "imgsmail.ru",
    "2gis.com",
    "habr.com",
    "hsto.org",
    "okko.tv",
    "premier.one",
    "more.tv",
    "avito.st",
    "wbbasket.ru",
    "rutube.net",
    "hitmotop.com",
    "sefon.pro",
    "drivemusic.club",
    "sberdevices.ru",
    "t-static.ru",
    "tbank-static.ru",
];

/// Priority VPN domains checked before RU-direct rules so blocked trackers, video/music APIs,
/// and open metadata providers always go via VPN in `auto` mode (unless bot-cooldown overrides).
pub const FORCE_VPN_DOMAINS: &[&str] = &[
    "rutracker.org",
    "rutracker.net",
    "rutracker.nl",
    "rutor.info",
    "rutor.is",
    "nnmclub.to",
    "nnm-club.me",
    "lostfilm.tv",
    "lostfilm.run",
    "lostfilm.download",
    "kinozal.tv",
    "kinozal.me",
    "megapeer.vip",
    "rustorka.com",
    "jacred.xyz",
    "jac.red",
    "youtube.com",
    "youtu.be",
    "googlevideo.com",
    "ytimg.com",
    "instagram.com",
    "cdninstagram.com",
    "facebook.com",
    "fbcdn.net",
    "twitter.com",
    "x.com",
    "twimg.com",
    "discord.com",
    "discordapp.com",
    "themoviedb.org",
    "tmdb.org",
    "imdb.com",
    "media-amazon.com",
    "wikidata.org",
    "wikimedia.org",
    "wikipedia.org",
    "spotify.com",
    "scdn.co",
    "soundcloud.com",
    "sndcdn.com",
    "deezer.com",
    "dzcdn.net",
    "github.com",
    "githubusercontent.com",
    "ghcr.io",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LearnedRouteKind {
    NeedsVpn,
    PreferDirect,
}

#[derive(Debug, Clone, Serialize)]
pub struct LearnedRouteEntry {
    pub host: String,
    pub route: LearnedRouteKind,
    pub reason: String,
    pub remaining_secs: u64,
}

struct StoredLearnedRoute {
    route: LearnedRouteKind,
    reason: String,
    expires_at: Instant,
}

fn learned_map() -> &'static Mutex<HashMap<String, StoredLearnedRoute>> {
    static MAP: OnceLock<Mutex<HashMap<String, StoredLearnedRoute>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn normalize_rule_host(url_or_host: &str) -> String {
    let trimmed = url_or_host.trim().to_ascii_lowercase();
    let no_scheme = trimmed.split("://").nth(1).unwrap_or(trimmed.as_str());
    no_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_matches('.')
        .trim_start_matches("www.")
        .to_string()
}

pub fn host_matches_suffix(host: &str, rule: &str) -> bool {
    let clean = rule.trim().to_ascii_lowercase();
    let clean = clean.trim_start_matches('.');
    if clean.is_empty() {
        return false;
    }
    host == clean || host.ends_with(&format!(".{clean}"))
}

pub fn is_onion_host(host: &str) -> bool {
    host.ends_with(".onion")
}

pub fn is_force_vpn_host(host: &str) -> bool {
    FORCE_VPN_DOMAINS
        .iter()
        .any(|rule| host_matches_suffix(host, rule))
}

pub fn is_ru_direct_host(host: &str) -> bool {
    if RU_DIRECT_TLDS.iter().any(|tld| host.ends_with(tld)) {
        return true;
    }
    RU_DIRECT_DOMAINS
        .iter()
        .any(|rule| host_matches_suffix(host, rule))
}

/// Suffix list formatted for `sing-box` `domain_suffix` rules bypassing VPN directly.
pub fn singbox_ru_direct_suffixes() -> Vec<String> {
    let mut out = Vec::with_capacity(RU_DIRECT_TLDS.len() + RU_DIRECT_DOMAINS.len());
    for tld in RU_DIRECT_TLDS {
        out.push((*tld).to_string());
    }
    for dom in RU_DIRECT_DOMAINS {
        out.push((*dom).to_string());
    }
    out
}

/// Suffix list formatted for `sing-box` `domain_suffix` rules forced through `vpn-out`.
pub fn singbox_force_vpn_suffixes() -> Vec<String> {
    FORCE_VPN_DOMAINS
        .iter()
        .map(|dom| (*dom).to_string())
        .collect()
}

/// Records a temporary learned route override for a domain (TTL = 12h) and logs quietly to Monitor.
pub fn record_learned_route(url_or_host: &str, route: LearnedRouteKind, reason: &str) {
    let host = normalize_rule_host(url_or_host);
    if host.is_empty() || host == "localhost" || host == "127.0.0.1" {
        return;
    }
    let clean_reason: String = reason.trim().chars().take(80).collect();
    if let Ok(mut guard) = learned_map().lock() {
        let now = Instant::now();
        guard.retain(|_, v| v.expires_at > now);
        let unchanged = guard
            .get(&host)
            .map(|existing| existing.route == route)
            .unwrap_or(false);
        guard.insert(
            host.clone(),
            StoredLearnedRoute {
                route,
                reason: clean_reason.clone(),
                expires_at: now + LEARNED_ROUTE_TTL,
            },
        );
        if !unchanged {
            let route_tag = match route {
                LearnedRouteKind::NeedsVpn => "vpn(learned)",
                LearnedRouteKind::PreferDirect => "direct(learned)",
            };
            crate::backend::hum_audio_proxy::log_module_event(
                "VPN",
                "info",
                &format!("Автообучение маршрута: {host} → {route_tag}"),
                &format!("reason={clean_reason} · TTL=12ч"),
                None,
            );
        }
    }
}

pub fn get_learned_route(url_or_host: &str) -> Option<(LearnedRouteKind, String)> {
    let host = normalize_rule_host(url_or_host);
    if host.is_empty() {
        return None;
    }
    let mut guard = learned_map().lock().ok()?;
    let now = Instant::now();
    guard.retain(|_, v| v.expires_at > now);
    guard
        .get(&host)
        .map(|entry| (entry.route, entry.reason.clone()))
}

pub fn list_learned_routes() -> Vec<LearnedRouteEntry> {
    let Ok(mut guard) = learned_map().lock() else {
        return Vec::new();
    };
    let now = Instant::now();
    guard.retain(|_, v| v.expires_at > now);
    let mut out: Vec<LearnedRouteEntry> = guard
        .iter()
        .map(|(host, entry)| LearnedRouteEntry {
            host: host.clone(),
            route: entry.route,
            reason: entry.reason.clone(),
            remaining_secs: entry.expires_at.saturating_duration_since(now).as_secs(),
        })
        .collect();
    out.sort_by(|a, b| a.host.cmp(&b.host));
    out
}

pub fn clear_learned_routes() -> usize {
    let Ok(mut guard) = learned_map().lock() else {
        return 0;
    };
    let count = guard.len();
    guard.clear();
    count
}

/// Heuristic check for errors that typically indicate ISP blocking / geo-restriction on direct path.
pub fn is_direct_block_error(err_text: &str) -> bool {
    let low = err_text.to_ascii_lowercase();
    low.contains("timed out")
        || low.contains("timeout")
        || low.contains("connection reset")
        || low.contains("connection refused")
        || low.contains("tls")
        || low.contains("handshake")
        || low.contains("unexpected eof")
        || low.contains("http 403")
        || low.contains("http 451")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_ru_direct_and_force_vpn_hosts() {
        assert!(is_ru_direct_host("kinopoisk.ru"));
        assert!(is_ru_direct_host("avatars.mds.yandex.net"));
        assert!(is_ru_direct_host("rus.hitmotop.com"));
        assert!(is_ru_direct_host("vk.com"));
        assert!(is_force_vpn_host("rutracker.org"));
        assert!(is_force_vpn_host("www.youtube.com".trim_start_matches("www.")));
        assert!(is_force_vpn_host("rustorka.com"));
        assert!(!is_ru_direct_host("example.com"));
        assert!(!is_force_vpn_host("example.com"));
    }

    #[test]
    fn learned_route_cache_round_trip() {
        let host = "unit-test-route.example.org";
        record_learned_route(host, LearnedRouteKind::NeedsVpn, "http_403");
        let got = get_learned_route(&format!("https://{host}/path"));
        assert_eq!(got.map(|(r, _)| r), Some(LearnedRouteKind::NeedsVpn));
        let _ = clear_learned_routes();
        assert!(get_learned_route(host).is_none());
    }
}
