//! Local poster proxy & portable disk cache (`GET /api/poster-proxy?url=...&imdb=...`).
//! Bypasses WebView2 Referer/hotlink blocks, tries AWG/Tor SOCKS5 when listening,
//! falls back from Kinopoisk `iphone360` <-> `film_big` and Stremio `metahub.space`,
//! and logs failures to Real-Time Monitor with a bounded session budget.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, Proxy};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;

use crate::backend::hum_audio_proxy::log_module_event;
use crate::backend::lan_bridge_http::{query_param, write_simple_response, ParsedHttpRequest};
use crate::backend::metadata_match::{is_bogus_poster_url, BROWSER_UA};

const THUMB_TTL_SECS: u64 = 14 * 86_400;
const MIN_IMAGE_BYTES: usize = 512;
const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
static POSTER_ERR_LOG_BUDGET: AtomicUsize = AtomicUsize::new(0);
static POSTER_TMP_SEQ: AtomicUsize = AtomicUsize::new(1);
static FAILED_POSTERS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>> =
    std::sync::OnceLock::new();
const FAILED_POSTER_TTL_SECS: u64 = 600;
const MAX_FAILED_POSTERS: usize = 500;

fn is_poster_neg_cached(stem: &str) -> bool {
    let map = FAILED_POSTERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if let Some(ts) = g.get(stem) {
            if ts.elapsed().as_secs() < FAILED_POSTER_TTL_SECS {
                return true;
            }
            g.remove(stem);
        }
    }
    false
}

fn mark_poster_neg_cached(stem: String) {
    let map = FAILED_POSTERS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if g.len() >= MAX_FAILED_POSTERS {
            g.retain(|_, ts| ts.elapsed().as_secs() < FAILED_POSTER_TTL_SECS);
            if g.len() >= MAX_FAILED_POSTERS {
                g.clear();
            }
        }
        g.insert(stem, std::time::Instant::now());
    }
}

fn thumbs_dir(userdata_dir: &Path) -> PathBuf {
    userdata_dir.join("cache").join("posters").join("thumbs")
}

fn cache_stem(key: &str) -> String {
    let mut h = Sha256::new();
    h.update(key.trim().as_bytes());
    let hex = format!("{:x}", h.finalize());
    hex[..24].to_string()
}

fn read_cached_thumb(userdata_dir: &Path, stem: &str) -> Option<(&'static str, Vec<u8>)> {
    let dir = thumbs_dir(userdata_dir);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    for (ext, mime) in [("jpg", "image/jpeg"), ("png", "image/png"), ("webp", "image/webp")] {
        let p = dir.join(format!("{stem}.{ext}"));
        let Ok(meta) = fs::metadata(&p) else { continue; };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now.saturating_sub(modified) > THUMB_TTL_SECS {
            let _ = fs::remove_file(&p);
            continue;
        }
        if let Ok(bytes) = fs::read(&p) {
            if bytes.len() >= MIN_IMAGE_BYTES && is_image_complete(ext, &bytes) {
                return Some((mime, bytes));
            }
            let _ = fs::remove_file(&p);
            log_poster_fail(&format!("cache:{stem}.{ext}"), "corrupt_or_truncated_cached_image");
        }
    }
    None
}

fn write_cached_thumb(userdata_dir: &Path, stem: &str, ext: &str, bytes: &[u8]) {
    let dir = thumbs_dir(userdata_dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let seq = POSTER_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{stem}.{seq}.tmp"));
    let dst = dir.join(format!("{stem}.{ext}"));
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, &dst);
    }
}

fn is_image_complete(ext: &str, bytes: &[u8]) -> bool {
    if bytes.len() < MIN_IMAGE_BYTES {
        return false;
    }
    match ext {
        "jpg" => {
            if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                return false;
            }
            let tail_start = bytes.len().saturating_sub(1024);
            bytes[tail_start..].windows(2).any(|w| w == [0xFF, 0xD9])
        }
        "png" => {
            if !bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
                return false;
            }
            let tail_start = bytes.len().saturating_sub(64);
            bytes[tail_start..].windows(4).any(|w| w == b"IEND")
        }
        "webp" => {
            if bytes.len() <= 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
                return false;
            }
            let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
            riff_size > 0 && bytes.len() >= riff_size.saturating_add(8)
        }
        _ => true,
    }
}

fn ext_and_mime_for_image(content_type: &str, bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let ct = content_type.to_ascii_lowercase();
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || ct.contains("image/jpeg") || ct.contains("image/jpg") {
        return Some(("jpg", "image/jpeg"));
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) || ct.contains("image/png") {
        return Some(("png", "image/png"));
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" || ct.contains("image/webp") {
        return Some(("webp", "image/webp"));
    }
    None
}

async fn build_poster_clients(userdata_dir: &Path, direct: &Client, url: &str) -> Vec<(&'static str, Client)> {
    let decision = crate::backend::vpn_split::resolve_route_for_url(userdata_dir, url);
    let (awg_port, tor_port) = crate::backend::vpn_split::read_proxy_ports(userdata_dir);
    let mut proxy_clients = Vec::new();
    for (label, port) in [("AWG", awg_port), ("Tor", tor_port)] {
        let addr = format!("127.0.0.1:{port}");
        let alive = tokio::time::timeout(Duration::from_millis(80), TcpStream::connect(&addr))
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
        if alive {
            if let Ok(proxy) = Proxy::all(format!("socks5h://{addr}")) {
                if let Ok(c) = Client::builder()
                    .proxy(proxy)
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(4))
                    .timeout(Duration::from_secs(8))
                    .build()
                {
                    proxy_clients.push((label, c));
                }
            }
        }
    }
    let mod_vpn = crate::backend::module_vpn::load_module_vpn_mode(userdata_dir, "lampa");
    let direct_no_redir = {
        static NO_REDIR_CLIENT: std::sync::OnceLock<Client> = std::sync::OnceLock::new();
        NO_REDIR_CLIENT
            .get_or_init(|| {
                Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(Duration::from_secs(4))
                    .timeout(Duration::from_secs(8))
                    .build()
                    .unwrap_or_else(|_| direct.clone())
            })
            .clone()
    };
    let mut out = Vec::new();
    if mod_vpn == "direct"
        || (mod_vpn == "auto" && decision == crate::backend::vpn_split::SplitDecision::ForceDirect)
    {
        out.push(("Direct", direct_no_redir.clone()));
        if mod_vpn == "auto" {
            out.extend(proxy_clients);
        }
    } else if mod_vpn == "vpn" {
        out.extend(proxy_clients);
    } else {
        out.extend(proxy_clients);
        out.push(("Direct", direct_no_redir));
    }
    out
}

fn build_candidate_urls(primary: &str, imdb_id: Option<&str>) -> Vec<String> {
    let mut urls = Vec::new();
    if !primary.is_empty() && !is_bogus_poster_url(primary) && crate::backend::lan_security::is_public_http_url(primary) {
        urls.push(primary.to_string());
        if primary.contains("st.kp.yandex.net/images/film_iphone/iphone360_") {
            urls.push(primary.replace("/film_iphone/iphone360_", "/film_big/"));
        } else if primary.contains("st.kp.yandex.net/images/film_big/") {
            urls.push(primary.replace("/film_big/", "/film_iphone/iphone360_"));
        }
    }
    if let Some(tt) = imdb_id.map(str::trim).filter(|s| s.starts_with("tt") && s.len() >= 6) {
        let mh = format!("https://images.metahub.space/poster/medium/{tt}/img");
        if !urls.iter().any(|u| u == &mh) {
            urls.push(mh);
        }
    }
    urls
}

fn log_poster_fail(url: &str, reason: &str) {
    if POSTER_ERR_LOG_BUDGET.fetch_add(1, Ordering::Relaxed) < 60 {
        let short_u: String = url.chars().take(90).collect();
        log_module_event(
            "Метаданные",
            "warn",
            "Прокси постера: ошибка",
            &format!("Не удалось загрузить постер ({reason})"),
            Some(short_u),
        );
    }
}

pub async fn handle_poster_proxy_route(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    http: &Client,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> std::io::Result<bool> {
    if req.path != "/api/poster-proxy" {
        return Ok(false);
    }
    let raw_url = query_param(&req.query, "url").unwrap_or_default();
    let imdb = query_param(&req.query, "imdb").filter(|s| !s.trim().is_empty());
    let candidates = build_candidate_urls(raw_url.trim(), imdb.as_deref());
    if candidates.is_empty() {
        write_simple_response(stream, "400 Bad Request", "text/plain; charset=utf-8", b"Missing poster url", head_only).await?;
        return Ok(true);
    }

    let key = if !raw_url.trim().is_empty() {
        format!("u:{}", raw_url.trim())
    } else {
        format!("tt:{}", imdb.as_deref().unwrap_or_default())
    };
    let stem = cache_stem(&key);
    if let Some((mime, bytes)) = read_cached_thumb(userdata_dir, &stem) {
        write_simple_response(stream, "200 OK", mime, &bytes, head_only).await?;
        return Ok(true);
    }
    if is_poster_neg_cached(&stem) {
        write_simple_response(stream, "404 Not Found", "text/plain; charset=utf-8", b"Poster unavailable (cached)", head_only).await?;
        return Ok(true);
    }

    let clients = build_poster_clients(userdata_dir, http, &candidates[0]).await;
    let mut errs: Vec<String> = Vec::new();
    for url in &candidates {
        for (label, client) in &clients {
            // Manual redirect loop (max 3 hops) validating every hop against SSRF.
            let mut cur_url = url.clone();
            let mut final_resp = None;
            let mut req_err: Option<String> = None;
            for hop in 0..=3 {
                if !crate::backend::lan_security::is_public_http_url(&cur_url) {
                    req_err = Some(format!("{label}:blocked_redirect"));
                    break;
                }
                let r = match client
                    .get(&cur_url)
                    .header("User-Agent", BROWSER_UA)
                    .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
                    .timeout(Duration::from_secs(7))
                    .send()
                    .await
                {
                    Ok(r) => r,
                    Err(e) => {
                        req_err = Some(format!("{label}:err({e})"));
                        break;
                    }
                };
                if r.status().is_redirection() {
                    if hop >= 3 {
                        req_err = Some(format!("{label}:too_many_redirects"));
                        break;
                    }
                    let Some(loc) = r.headers().get("location").and_then(|v| v.to_str().ok()) else {
                        req_err = Some(format!("{label}:bad_redirect"));
                        break;
                    };
                    let next = match reqwest::Url::parse(&cur_url).and_then(|b| b.join(loc)) {
                        Ok(u) => u.to_string(),
                        Err(_) => {
                            req_err = Some(format!("{label}:invalid_redirect"));
                            break;
                        }
                    };
                    cur_url = next;
                    continue;
                }
                final_resp = Some(r);
                break;
            }
            let Some(mut resp) = final_resp else {
                if let Some(e) = req_err {
                    errs.push(e);
                }
                continue;
            };
            let code = resp.status().as_u16();
            if !resp.status().is_success() {
                errs.push(format!("{label}:HTTP {code}"));
                continue;
            }
            let ct = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_string();
            let expected_cl = resp.content_length();
            if let Some(cl) = expected_cl {
                if cl > MAX_IMAGE_BYTES as u64 {
                    errs.push(format!("{label}:too_large({cl})"));
                    continue;
                }
            }
            // Stream response with hard cap so chunked bodies cannot exhaust RAM.
            let mut bytes: Vec<u8> = Vec::with_capacity(
                expected_cl.unwrap_or(65_536).min(MAX_IMAGE_BYTES as u64) as usize,
            );
            let mut read_failed = false;
            loop {
                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        if bytes.len().saturating_add(chunk.len()) > MAX_IMAGE_BYTES {
                            errs.push(format!("{label}:too_large_stream"));
                            read_failed = true;
                            break;
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    Ok(None) => break,
                    Err(_) => {
                        errs.push(format!("{label}:body_err"));
                        read_failed = true;
                        break;
                    }
                }
            }
            if read_failed {
                continue;
            }
            if bytes.len() < MIN_IMAGE_BYTES || bytes.len() > MAX_IMAGE_BYTES {
                errs.push(format!("{label}:bad_size({})", bytes.len()));
                continue;
            }
            if let Some(cl) = expected_cl {
                if (bytes.len() as u64) < cl {
                    errs.push(format!("{label}:truncated({}/{cl})", bytes.len()));
                    continue;
                }
            }
            if let Some((ext, mime)) = ext_and_mime_for_image(&ct, &bytes) {
                if !is_image_complete(ext, &bytes) {
                    errs.push(format!("{label}:incomplete_{ext}({})", bytes.len()));
                    continue;
                }
                write_cached_thumb(userdata_dir, &stem, ext, &bytes);
                write_simple_response(stream, "200 OK", mime, &bytes, head_only).await?;
                return Ok(true);
            }
            errs.push(format!("{label}:not_image({ct})"));
        }
    }

    let reason = errs.into_iter().take(4).collect::<Vec<_>>().join(" | ");
    mark_poster_neg_cached(stem);
    log_poster_fail(&candidates[0], &reason);
    write_simple_response(stream, "404 Not Found", "text/plain; charset=utf-8", b"Poster unavailable", head_only).await?;
    Ok(true)
}
