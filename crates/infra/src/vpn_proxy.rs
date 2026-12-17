//! Shared HTTP/SOCKS5h client helpers, tunnel probe, and compatibility re-exports for `crate::vpn`.

use reqwest::Client;
use std::time::Duration;
use torrserver_core::{AmneziaConfigEntry, AmneziaMode, AmneziaSettings};

pub use crate::vpn::{HybridVpnManager as AmneziaProxyManager, TorRuntimeStatus, VpnRuntimeStatus};

/// Orders configs so the user's preferred config comes first, followed by priority #1 -> #2 -> #3.
pub fn select_ordered_configs(
    cfg: &AmneziaSettings,
    configs: &[AmneziaConfigEntry],
) -> Vec<AmneziaConfigEntry> {
    let mut ordered = configs.to_vec();
    ordered.sort_by_key(|c| {
        let preferred = if !cfg.active_config_id.is_empty() && c.id == cfg.active_config_id {
            0u8
        } else {
            1u8
        };
        (preferred, c.priority)
    });
    ordered
}

/// Builds a `reqwest::Client` that strictly enforces `socks5h://` (DNS over VPN/Tor) when a proxy is given.
pub fn build_search_http_client(
    proxy_url: Option<&str>,
    connect_secs: u64,
    total_secs: u64,
) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(connect_secs))
        .timeout(Duration::from_secs(total_secs))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) TorrServerUI/1.5");

    if let Some(raw) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let normalized = if let Some(rest) = raw.strip_prefix("socks5://") {
            format!("socks5h://{rest}")
        } else {
            raw.to_string()
        };
        let proxy = reqwest::Proxy::all(&normalized)
            .map_err(|e| format!("Invalid proxy URL ({normalized}): {e}"))?;
        builder = builder.proxy(proxy);
    }

    builder
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

/// Verifies real end-to-end traffic through a local `socks5h://` AmneziaWG or Tor tunnel using
/// Cloudflare's lightweight `/cdn-cgi/trace` endpoint (returns tunnel IP/country/WARP status).
pub async fn probe_vpn_tunnel(socks5h_url: &str) -> Result<String, String> {
    let client = build_search_http_client(Some(socks5h_url), 8, 12)?;
    let resp = client
        .get("https://1.1.1.1/cdn-cgi/trace")
        .send()
        .await
        .map_err(|e| format!("Туннель не отвечает через {socks5h_url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Проверка туннеля вернула HTTP {}",
            resp.status().as_u16()
        ));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения ответа туннеля: {e}"))?;
    let mut ip = "";
    let mut loc = "";
    let mut warp = "";
    for line in body.lines() {
        if let Some(v) = line.strip_prefix("ip=") {
            ip = v.trim();
        } else if let Some(v) = line.strip_prefix("loc=") {
            loc = v.trim();
        } else if let Some(v) = line.strip_prefix("warp=") {
            warp = v.trim();
        }
    }
    let mut parts = Vec::new();
    if !ip.is_empty() {
        parts.push(ip.to_string());
    }
    if !loc.is_empty() {
        parts.push(loc.to_string());
    }
    if warp == "on" || warp == "plus" {
        parts.push(format!("WARP {warp}"));
    }
    if parts.is_empty() {
        Ok("HTTP 200 OK".to_string())
    } else {
        Ok(parts.join(" • "))
    }
}

/// Verifies real end-to-end exit connectivity through Tor's local `socks5h://` tunnel.
/// Uses `check.torproject.org/api/ip` (with `api.ipify.org` fallback) and generous Tor circuit timeouts
/// instead of `1.1.1.1` bare-IP Cloudflare endpoints which frequently drop Tor Exit traffic.
pub async fn probe_tor_tunnel(socks5h_url: &str) -> Result<String, String> {
    let client = build_search_http_client(Some(socks5h_url), 15, 25)?;
    if let Ok(resp) = client
        .get("https://check.torproject.org/api/ip")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                let is_tor = json.get("IsTor").and_then(|v| v.as_bool()).unwrap_or(false);
                let ip = json.get("IP").and_then(|v| v.as_str()).unwrap_or("").trim();
                return Ok(if !ip.is_empty() && is_tor {
                    format!("{ip} • Tor Exit")
                } else if !ip.is_empty() {
                    ip.to_string()
                } else {
                    "Tor Exit OK".to_string()
                });
            }
            return Ok("check.torproject.org OK".to_string());
        }
    }

    let resp = client
        .get("https://api.ipify.org?format=json")
        .send()
        .await
        .map_err(|e| format!("Выходной узел Tor не ответил через {socks5h_url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Проверка Tor вернула HTTP {}",
            resp.status().as_u16()
        ));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения ответа Tor: {e}"))?;
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
        if let Some(ip) = json.get("ip").and_then(|v| v.as_str()).map(str::trim) {
            if !ip.is_empty() {
                return Ok(format!("{ip} • Tor"));
            }
        }
    }
    Ok("Tor HTTP 200 OK".to_string())
}

/// Phase-2 readiness helper: fetches a lightweight remote resource (e.g. `DynamicConfig` / `bootstrap.json`)
/// through Direct -> AmneziaWG -> Embedded Tor fallback without ever touching streaming/downloads.
pub async fn fetch_text_via_vpn_fallback(
    url: &str,
    vpn: &crate::vpn::HybridVpnManager,
    cfg: &AmneziaSettings,
    configs: &[AmneziaConfigEntry],
) -> Result<String, String> {
    if torrserver_core::is_onion_url(url) {
        let tor_socks = vpn.ensure_tor_started(&cfg.tor).await?;
        let client = build_search_http_client(Some(&tor_socks), 12, 20)?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Tor fetch error: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        return resp
            .text()
            .await
            .map_err(|e| format!("Tor response read error: {e}"));
    }

    if cfg.mode != AmneziaMode::Always {
        if let Ok(client) = build_search_http_client(None, 4, 6) {
            if let Ok(resp) = client.get(url).send().await {
                if resp.status().is_success() {
                    if let Ok(txt) = resp.text().await {
                        return Ok(txt);
                    }
                }
            }
        }
        if cfg.mode == AmneziaMode::Off {
            return Err(format!("Прямой запрос к {url} не удался (VPN выключен)."));
        }
    }

    for entry in select_ordered_configs(cfg, configs) {
        if let Ok(socks) = vpn.ensure_started_for_config_with_backend(&entry, cfg.backend) {
            if let Ok(client) = build_search_http_client(Some(&socks), 6, 10) {
                if let Ok(resp) = client.get(url).send().await {
                    if resp.status().is_success() {
                        if let Ok(txt) = resp.text().await {
                            return Ok(txt);
                        }
                    }
                }
            }
        }
    }

    if cfg.tor.enabled {
        let tor_socks = vpn.ensure_tor_started(&cfg.tor).await?;
        let client = build_search_http_client(Some(&tor_socks), 12, 20)?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Tor fallback fetch error: {e}"))?;
        if resp.status().is_success() {
            return resp
                .text()
                .await
                .map_err(|e| format!("Tor fallback read error: {e}"));
        }
    }

    Err(format!("Не удалось загрузить {url} ни напрямую, ни через AWG/Tor."))
}
