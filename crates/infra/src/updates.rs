use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Local, Utc};
use flate2::read::ZlibDecoder;
use reqwest::Client;
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;
use torrserver_core::{
    extract_config_endpoint, is_newer_version, replace_endpoint_in_config, split_host_port,
    AppUpdateInfo, CrashLogStatus,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppReleaseDetails {
    pub info: AppUpdateInfo,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size_bytes: u64,
    pub checksums_url: Option<String>,
    pub html_url: String,
    pub install_supported: bool,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubLatestRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubReleaseAsset>,
}

fn select_os_release_asset(assets: &[GithubReleaseAsset]) -> Option<&GithubReleaseAsset> {
    let pick = |predicate: &dyn Fn(&str) -> bool| {
        assets
            .iter()
            .find(|a| !a.browser_download_url.is_empty() && predicate(&a.name.to_ascii_lowercase()))
    };
    for kw in torrserver_core::expected_os_asset_keywords(std::env::consts::OS, std::env::consts::ARCH) {
        if let Some(found) = pick(&|n| n.contains(kw)) {
            return Some(found);
        }
    }
    #[cfg(target_os = "windows")]
    {
        return pick(&|n| {
            n.ends_with(".zip") && (n.contains("portable") || n.contains("win") || n.contains("x64"))
        })
        .or_else(|| pick(&|n| n.ends_with(".exe")));
    }
    #[cfg(target_os = "macos")]
    {
        return pick(&|n| n.ends_with(".zip") && n.contains("macos"))
            .or_else(|| pick(&|n| n.ends_with(".dmg") && n.contains("universal")))
            .or_else(|| pick(&|n| n.ends_with(".dmg")));
    }
    #[cfg(target_os = "android")]
    {
        return pick(&|n| n.ends_with(".apk"));
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        return pick(&|n| n.contains("linux") || n.ends_with(".appimage") || n.ends_with(".tar.gz"));
    }
}

fn is_asset_directly_installable(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    #[cfg(target_os = "windows")]
    return lower.ends_with(".zip") || lower.ends_with(".exe");
    #[cfg(target_os = "macos")]
    return lower.ends_with(".zip");
    #[cfg(target_os = "android")]
    return lower.ends_with(".apk");
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    return false;
}

/// Fetches full GitHub release metadata including OS asset URL and optional `checksums.txt`.
pub async fn fetch_github_release_details(
    repo_slug: &str,
    current_version: &str,
) -> Result<AppReleaseDetails, String> {
    fetch_github_release_details_with_channel(repo_slug, current_version, false).await
}

/// Fetches GitHub release metadata optionally including pre-release (`-rc-`) tags.
pub async fn fetch_github_release_details_with_channel(
    repo_slug: &str,
    current_version: &str,
    include_prereleases: bool,
) -> Result<AppReleaseDetails, String> {
    let slug = torrserver_core::normalize_update_repo(repo_slug)?;
    if slug.is_empty() {
        return Err("Репозиторий обновлений не указан".to_string());
    }

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .user_agent("AsrX-Updater/1.5")
        .build()
        .map_err(|e| format!("Update HTTP client error: {e}"))?;

    let pick_best_release = |items: Vec<GithubLatestRelease>| -> Result<GithubLatestRelease, String> {
        let valid: Vec<GithubLatestRelease> = items
            .into_iter()
            .filter(|r| !r.draft && !r.tag_name.trim().is_empty())
            .collect();

        let pick_matching = |allow_pre: bool, require_os_asset: bool| -> Option<GithubLatestRelease> {
            let mut best: Option<GithubLatestRelease> = None;
            for cand in &valid {
                if !allow_pre && cand.prerelease {
                    continue;
                }
                if require_os_asset && select_os_release_asset(&cand.assets).is_none() {
                    continue;
                }
                match &best {
                    None => best = Some(GithubLatestRelease {
                        tag_name: cand.tag_name.clone(),
                        html_url: cand.html_url.clone(),
                        body: cand.body.clone(),
                        draft: cand.draft,
                        prerelease: cand.prerelease,
                        assets: cand.assets.iter().map(|a| GithubReleaseAsset {
                            name: a.name.clone(),
                            browser_download_url: a.browser_download_url.clone(),
                            size: a.size,
                        }).collect(),
                    }),
                    Some(cur) if is_newer_version(&cur.tag_name, &cand.tag_name) => {
                        best = Some(GithubLatestRelease {
                            tag_name: cand.tag_name.clone(),
                            html_url: cand.html_url.clone(),
                            body: cand.body.clone(),
                            draft: cand.draft,
                            prerelease: cand.prerelease,
                            assets: cand.assets.iter().map(|a| GithubReleaseAsset {
                                name: a.name.clone(),
                                browser_download_url: a.browser_download_url.clone(),
                                size: a.size,
                            }).collect(),
                        });
                    }
                    _ => {}
                }
            }
            best
        };

        pick_matching(include_prereleases, true)
            .or_else(|| pick_matching(true, true))
            .or_else(|| pick_matching(include_prereleases, false))
            .or_else(|| pick_matching(true, false))
            .ok_or_else(|| "В репозитории пока нет опубликованных релизов GitHub.".to_string())
    };

    let list_url = format!("https://api.github.com/repos/{slug}/releases?per_page=20");
    let list_resp = client
        .get(&list_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("GitHub update check failed: {e}"))?;
    if !list_resp.status().is_success() {
        return Err(format!("GitHub API HTTP {}", list_resp.status().as_u16()));
    }
    let items: Vec<GithubLatestRelease> = list_resp
        .json()
        .await
        .map_err(|e| format!("GitHub release JSON error: {e}"))?;
    let rel: GithubLatestRelease = pick_best_release(items)?;

    let latest = rel.tag_name.trim().to_string();
    let update_available = is_newer_version(current_version, &latest);
    let matched_asset = select_os_release_asset(&rel.assets);
    let checksums_url = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("checksums.txt") && !a.browser_download_url.is_empty())
        .map(|a| a.browser_download_url.clone());
    let (asset_name, download_url, asset_size_bytes) = match matched_asset {
        Some(a) => (a.name.clone(), a.browser_download_url.clone(), a.size),
        None => (String::new(), String::new(), 0),
    };
    let html_url = if rel.html_url.trim().is_empty() {
        torrserver_core::releases_page_url(&slug)
    } else {
        rel.html_url.clone()
    };
    let release_url = if !download_url.is_empty() {
        download_url.clone()
    } else {
        html_url.clone()
    };
    let body_notes = rel
        .body
        .lines()
        .take(36)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let notes = if !asset_name.is_empty() && !body_notes.is_empty() {
        format!("Файл для вашей ОС: {asset_name}\n\n{body_notes}")
    } else if !asset_name.is_empty() {
        format!("Файл для вашей ОС: {asset_name}")
    } else {
        body_notes
    };
    let install_supported = !download_url.is_empty() && is_asset_directly_installable(&asset_name);

    Ok(AppReleaseDetails {
        info: AppUpdateInfo {
            current_version: current_version.to_string(),
            latest_version: latest,
            update_available,
            release_url,
            notes,
        },
        asset_name,
        download_url,
        asset_size_bytes,
        checksums_url,
        html_url,
        install_supported,
    })
}

/// Checks GitHub Releases API for the newest version of the application.
pub async fn check_github_app_update(
    repo_slug: &str,
    current_version: &str,
) -> Result<AppUpdateInfo, String> {
    fetch_github_release_details(repo_slug, current_version)
        .await
        .map(|d| d.info)
}

/// Reads `UserData/crash.log` status and tail preview without failing on missing files.
pub fn inspect_crash_log(crash_path: &Path) -> CrashLogStatus {
    let Ok(meta) = fs::metadata(crash_path) else {
        return CrashLogStatus::default();
    };
    let modified_label = meta
        .modified()
        .ok()
        .map(|st| {
            let dt: DateTime<Local> = st.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_else(|| "unknown".to_string());
    let content = fs::read_to_string(crash_path).unwrap_or_default();
    let preview = content
        .lines()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");

    CrashLogStatus {
        exists: true,
        size_bytes: meta.len(),
        modified_label,
        preview,
    }
}

pub fn clear_crash_log(crash_path: &Path, read_only: bool) -> Result<(), String> {
    if read_only {
        return Err("Cannot clear crash.log in Read-Only mode".to_string());
    }
    if crash_path.exists() {
        fs::remove_file(crash_path).map_err(|e| format!("Failed to clear crash.log: {e}"))?;
    }
    Ok(())
}

/// Atomically writes a diagnostic or profiler export artifact inside `UserData/Exports/`.
pub fn export_text_artifact(
    exports_dir: &Path,
    prefix: &str,
    ext: &str,
    content: &str,
    read_only: bool,
) -> Result<PathBuf, String> {
    if read_only {
        return Err("Cannot export file in Read-Only mode".to_string());
    }
    fs::create_dir_all(exports_dir).map_err(|e| format!("Create Exports dir failed: {e}"))?;
    let safe_prefix: String = prefix
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let safe_ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let dest = exports_dir.join(format!("{safe_prefix}_{stamp}.{safe_ext}"));
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, content).map_err(|e| format!("Write export temp file failed: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| format!("Finalize export file failed: {e}"))?;
    Ok(dest)
}

/// Queries VLC's local ephemeral HTTP status endpoint (`127.0.0.1:<port>/requests/status.json`)
/// for `(position_secs, duration_secs)`.
pub async fn poll_vlc_http_position(port: u16, password: &str) -> Option<(u64, u64)> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(3))
        .no_proxy()
        .build()
        .ok()?;
    let url = format!("http://127.0.0.1:{port}/requests/status.json");
    let resp = client
        .get(&url)
        .basic_auth("", Some(password))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let time = val
        .get("time")
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))?;
    let length = val
        .get("length")
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))
        .unwrap_or(0);
    Some((time, length))
}

/// Decodes an Amnezia `vpn://...` URI (URL-safe base64 + 4-byte Qt qCompress header + zlib JSON)
/// into a standard `[Interface] / [Peer]` WireGuard/AmneziaWG INI configuration string.
pub fn decode_amnezia_vpn_uri(uri: &str) -> Result<String, String> {
    let payload = uri.trim().strip_prefix("vpn://")
        .ok_or_else(|| "Строка не начинается с vpn://".to_string())?.trim();
    let compressed = URL_SAFE_NO_PAD.decode(payload)
        .or_else(|_| URL_SAFE.decode(payload))
        .or_else(|_| STANDARD_NO_PAD.decode(payload))
        .or_else(|_| STANDARD.decode(payload))
        .map_err(|e| format!("Не удалось декодировать base64 в vpn://: {e}"))?;
    if compressed.len() < 6 {
        return Err("Слишком короткий пакет vpn://.".to_string());
    }
    let zlib_slice = if compressed[4] == 0x78 { &compressed[4..] } else { &compressed[..] };
    let mut decoder = ZlibDecoder::new(zlib_slice);
    let mut json_text = String::new();
    decoder.read_to_string(&mut json_text)
        .map_err(|e| format!("Не удалось распаковать zlib из vpn://: {e}"))?;
    let root: serde_json::Value = serde_json::from_str(&json_text)
        .map_err(|e| format!("Некорректный JSON внутри vpn://: {e}"))?;
    if let Some(containers) = root.get("containers").and_then(|v| v.as_array()) {
        for container in containers {
            for proto in ["awg", "wireguard"] {
                if let Some(last_cfg) = container.get(proto).and_then(|p| p.get("last_config")).and_then(|v| v.as_str()) {
                    if let Ok(inner) = serde_json::from_str::<serde_json::Value>(last_cfg) {
                        if let Some(cfg) = inner.get("config").and_then(|v| v.as_str()) {
                            let t = cfg.trim();
                            if t.contains("[Interface]") && t.contains("[Peer]") { return Ok(t.to_string()); }
                        }
                    } else if last_cfg.contains("[Interface]") && last_cfg.contains("[Peer]") {
                        return Ok(last_cfg.trim().to_string());
                    }
                }
            }
        }
    }
    if let Some(cfg) = root.get("config").and_then(|v| v.as_str()) {
        let t = cfg.trim();
        if t.contains("[Interface]") && t.contains("[Peer]") { return Ok(t.to_string()); }
    }
    Err("Внутри vpn:// не найден INI-конфиг AmneziaWG/WireGuard (возможно, это Xray/OpenVPN).".to_string())
}

/// Resolves a domain `Endpoint` to an IPv4 address via DNS-over-HTTPS (`1.1.1.1`, `1.0.0.1`, `dns.google`)
/// to bypass ISP DNS blocks before passing the config to `awg-proxy`.
pub fn resolve_endpoint_host_via_doh_blocking(endpoint: &str) -> Result<Option<String>, String> {
    let Some((host, port)) = split_host_port(endpoint) else { return Ok(None); };
    if host.parse::<IpAddr>().is_ok() { return Ok(None); }
    let host_owned = host.to_string();
    let port_owned = port.to_string();
    let resolved_ip = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()
            .and_then(|rt| rt.block_on(query_doh_ipv4(&host_owned)))
    })
    .join().ok().flatten();
    if let Some(ip) = resolved_ip {
        Ok(Some(format!("{ip}:{port_owned}")))
    } else {
        Err(host.to_string())
    }
}

async fn query_doh_ipv4(host: &str) -> Option<String> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(4))
        .build()
        .ok()?;
    let providers = [
        format!("https://1.1.1.1/dns-query?name={host}&type=A"),
        format!("https://1.0.0.1/dns-query?name={host}&type=A"),
        format!("https://dns.google/resolve?name={host}&type=A"),
    ];
    for url in providers {
        let Ok(resp) = client.get(&url).header("Accept", "application/dns-json").send().await else { continue; };
        if !resp.status().is_success() { continue; }
        let Ok(json) = resp.json::<serde_json::Value>().await else { continue; };
        if let Some(answers) = json.get("Answer").and_then(|v| v.as_array()) {
            for ans in answers {
                if ans.get("type").and_then(|v| v.as_u64()).unwrap_or(0) == 1 {
                    if let Some(data) = ans.get("data").and_then(|v| v.as_str()) {
                        let ip = data.trim();
                        if ip.parse::<std::net::Ipv4Addr>().is_ok() { return Some(ip.to_string()); }
                    }
                }
            }
        }
    }
    None
}

/// Prepares a WireGuard/AWG config for `awg-proxy` (`vpn://...` decoding + DoH Endpoint lookup).
pub fn prepare_wireproxy_ini(raw: &str) -> Result<(String, Option<String>), String> {
    let trimmed = raw.trim();
    let ini = if trimmed.starts_with("vpn://") { decode_amnezia_vpn_uri(trimmed)? } else { trimmed.to_string() };
    let Some(endpoint) = extract_config_endpoint(&ini) else { return Ok((ini, None)); };
    match resolve_endpoint_host_via_doh_blocking(&endpoint) {
        Ok(Some(resolved)) => Ok((replace_endpoint_in_config(&ini, &resolved), None)),
        Ok(None) => Ok((ini, None)),
        Err(unresolved_host) => Ok((ini, Some(unresolved_host))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn decodes_amnezia_vpn_uri_with_qt_header() {
        let inner = serde_json::json!({
            "config": "[Interface]\nPrivateKey = TEST=\n[Peer]\nPublicKey = PUB=\nEndpoint = 1.2.3.4:51820"
        }).to_string();
        let outer = serde_json::json!({ "containers": [{ "awg": { "last_config": inner } }] }).to_string();
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(outer.as_bytes()).unwrap();
        let compressed = enc.finish().unwrap();
        let mut payload = (outer.len() as u32).to_be_bytes().to_vec();
        payload.extend_from_slice(&compressed);
        let uri = format!("vpn://{}", URL_SAFE_NO_PAD.encode(&payload));
        let ini = decode_amnezia_vpn_uri(&uri).expect("decode vpn://");
        assert!(ini.contains("Endpoint = 1.2.3.4:51820"));
    }
}

