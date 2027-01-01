//! Proxy-aware GitHub HTTP helper and Atom feed fallback for the in-app updater.

use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use reqwest::{Client, Proxy, Response};

pub struct AtomReleaseEntry {
    pub tag: String,
    pub release_url: String,
    pub title: String,
    pub updated_at: String,
}

fn port_open(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok()
}

/// Returns an active local SOCKS5h proxy URL (`amnezia-box` or `Tor`) if listening on loopback.
pub fn resolve_active_socks_proxy(userdata_dir: Option<&Path>) -> Option<String> {
    let mut awg_port = 10808u16;
    let mut tor_port = 10809u16;
    if let Some(dir) = userdata_dir {
        if let Ok(raw) = std::fs::read_to_string(dir.join("amnezia_settings.json")) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(p) = v.get("local_socks_port").and_then(|x| x.as_u64()) {
                    if (1024..=65535).contains(&p) {
                        awg_port = p as u16;
                    }
                }
                if let Some(p) = v
                    .get("tor")
                    .and_then(|t| t.get("local_socks_port"))
                    .and_then(|x| x.as_u64())
                {
                    if (1024..=65535).contains(&p) {
                        tor_port = p as u16;
                    }
                }
            }
        }
    }
    for port in [awg_port, tor_port] {
        if port_open(port) {
            return Some(format!("socks5h://127.0.0.1:{port}"));
        }
    }
    None
}

fn build_proxy_client(proxy_url: &str, timeout: Duration) -> Option<Client> {
    let px = Proxy::all(proxy_url).ok()?;
    Client::builder()
        .proxy(px)
        .user_agent("AsrX/1.7.2 (Tauri v2)")
        .connect_timeout(Duration::from_secs(8))
        .timeout(timeout)
        .build()
        .ok()
}

/// Performs a GET request directly first; if it fails due to network error/timeout or
/// HTTP 403/429/5xx, retries via local `amnezia-box` / `Tor` SOCKS5h proxy when available.
pub async fn github_get_with_proxy_fallback(
    http: &Client,
    userdata_dir: Option<&Path>,
    url: &str,
    accept: Option<&str>,
    timeout: Duration,
) -> Result<Response, String> {
    let route = userdata_dir.map(|d| crate::backend::vpn_split::resolve_route_detailed(d, url));
    let force_proxy = route
        .map(|r| r.decision == crate::backend::vpn_split::SplitDecision::ForceProxy)
        .unwrap_or(false);
    if force_proxy {
        if let Some(proxy_url) = resolve_active_socks_proxy(userdata_dir) {
            if let Some(client) = build_proxy_client(&proxy_url, timeout) {
                let mut req = client.get(url);
                if let Some(a) = accept {
                    req = req.header("Accept", a);
                }
                if let Ok(resp) = req.send().await {
                    if resp.status().is_success() {
                        return Ok(resp);
                    }
                }
            }
        }
    }

    let mut direct_req = http.get(url).timeout(timeout);
    if let Some(a) = accept {
        direct_req = direct_req.header("Accept", a);
    }
    direct_req = direct_req.header("User-Agent", "AsrX/1.7.2 (Tauri v2)");

    let direct_err = match direct_req.send().await {
        Ok(resp) => {
            let code = resp.status().as_u16();
            if resp.status().is_success() || (code != 403 && code != 429 && code < 500) {
                return Ok(resp);
            }
            format!("HTTP {code}")
        }
        Err(err) => err.to_string(),
    };

    if let Some(proxy_url) = resolve_active_socks_proxy(userdata_dir) {
        if let Some(px_client) = build_proxy_client(&proxy_url, timeout.max(Duration::from_secs(20))) {
            let mut px_req = px_client.get(url);
            if let Some(a) = accept {
                px_req = px_req.header("Accept", a);
            }
            if let Ok(resp) = px_req.send().await {
                if resp.status().is_success() {
                    if crate::backend::vpn_route_rules::is_direct_block_error(&direct_err) {
                        crate::backend::vpn_route_rules::record_learned_route(
                            url,
                            crate::backend::vpn_route_rules::LearnedRouteKind::NeedsVpn,
                            &direct_err,
                        );
                    }
                    return Ok(resp);
                }
            }
        }
    }

    Err(direct_err)
}

fn extract_tag_content<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)?;
    Some(xml[start..start + end].trim())
}

fn extract_link_href(xml: &str) -> Option<String> {
    let idx = xml.find("<link ")?;
    let rest = &xml[idx..];
    let end = rest.find('>')?;
    let elem = &rest[..end];
    let href_idx = elem.find("href=\"")? + 6;
    let href_rest = &elem[href_idx..];
    let href_end = href_rest.find('"')?;
    Some(href_rest[..href_end].replace("&amp;", "&"))
}

/// Parses GitHub's public `releases.atom` feed as a fallback when `api.github.com` is
/// rate-limited (HTTP 403) or unreachable.
pub async fn fetch_releases_atom_fallback(
    http: &Client,
    userdata_dir: Option<&Path>,
    slug: &str,
) -> Result<Vec<AtomReleaseEntry>, String> {
    let url = format!("https://github.com/{slug}/releases.atom");
    let resp = github_get_with_proxy_fallback(
        http,
        userdata_dir,
        &url,
        Some("application/atom+xml, application/xml, text/xml"),
        Duration::from_secs(12),
    )
    .await?;
    if !resp.status().is_success() {
        return Err(format!("releases.atom HTTP {}", resp.status().as_u16()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    let mut cursor = body.as_str();
    while let Some(start) = cursor.find("<entry>") {
        let rest = &cursor[start + 7..];
        let Some(end) = rest.find("</entry>") else {
            break;
        };
        let chunk = &rest[..end];
        let release_url = extract_link_href(chunk).unwrap_or_default();
        let tag = release_url
            .rsplit('/')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                extract_tag_content(chunk, "id")
                    .and_then(|id| id.rsplit('/').next())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_default();
        if !tag.is_empty() {
            entries.push(AtomReleaseEntry {
                tag,
                release_url,
                title: extract_tag_content(chunk, "title").unwrap_or("").to_string(),
                updated_at: extract_tag_content(chunk, "updated").unwrap_or("").to_string(),
            });
        }
        cursor = &rest[end + 8..];
    }
    Ok(entries)
}

pub fn default_os_asset_name() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some("AsrX-tauri-windows-x64-portable.zip")
    } else if cfg!(target_os = "macos") {
        Some("AsrX-tauri-macos-arm64.dmg")
    } else if cfg!(target_os = "android") {
        Some("AsrX-tauri-android-arm64.apk")
    } else {
        None
    }
}
