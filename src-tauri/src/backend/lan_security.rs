//! Shared URL, origin, path-traversal, and concurrency guards for local HTTP bridges (`:8091`, `:18765`).

use std::net::IpAddr;
use std::sync::OnceLock;
use tokio::sync::Semaphore;

pub fn is_allowed_remux_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
            IpAddr::V6(v6) => v6.is_loopback(),
        };
    }
    false
}

pub fn remux_semaphore() -> &'static Semaphore {
    static REMUX_SEM: OnceLock<Semaphore> = OnceLock::new();
    REMUX_SEM.get_or_init(|| Semaphore::new(3))
}

const TRUSTED_LAMPA_HOSTS: &[&str] = &[
    "lampa.mx",
    "cub.rip",
    "cub.red",
    "lampa.app",
    "lampa.land",
    "lampac.pro",
    "lampa.ru",
];

fn is_trusted_lampa_host(host: &str) -> bool {
    let low = host.trim_end_matches('.').to_ascii_lowercase();
    TRUSTED_LAMPA_HOSTS
        .iter()
        .any(|d| low == *d || low.ends_with(&format!(".{d}")))
}

pub fn is_trusted_lan_origin(origin: Option<&str>) -> bool {
    let Some(orig) = origin.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let low = orig.to_ascii_lowercase();
    if low.starts_with("tauri://")
        || low.starts_with("http://tauri.localhost")
        || low.starts_with("https://tauri.localhost")
        || low == "null"
    {
        return true;
    }
    if let Ok(parsed) = url::Url::parse(orig) {
        if !matches!(parsed.scheme(), "http" | "https") {
            return false;
        }
        if let Some(host) = parsed.host_str() {
            if host.eq_ignore_ascii_case("localhost") || is_trusted_lampa_host(host) {
                return true;
            }
            if let Ok(ip) = host.parse::<IpAddr>() {
                return match ip {
                    IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
                    IpAddr::V6(v6) => v6.is_loopback(),
                };
            }
        }
    }
    false
}

pub fn is_public_http_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let low = host.to_ascii_lowercase();
    if low == "localhost" || low.ends_with(".localhost") || low.ends_with(".local") {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                !(v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_broadcast()
                    || v4.is_unspecified()
                    || v4.is_multicast())
            }
            IpAddr::V6(v6) => !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()),
        };
    }
    true
}

pub fn has_path_traversal(path: &str, raw_target: &str) -> bool {
    let lower_path = path.to_ascii_lowercase();
    let lower_raw = raw_target.to_ascii_lowercase();
    let decoded_path = lower_path
        .replace("%2e", ".")
        .replace("%2f", "/")
        .replace("%5c", "\\");
    let decoded_raw = lower_raw
        .replace("%2e", ".")
        .replace("%2f", "/")
        .replace("%5c", "\\");
    decoded_path.contains("..")
        || decoded_path.contains('\\')
        || decoded_path.contains("//")
        || decoded_raw.contains("/../")
        || decoded_raw.contains("/..")
        || decoded_raw.contains("\\..")
}
