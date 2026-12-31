//! Bounded Range chunked streamer for Google CDN (`googlevideo.com`) & HTTP Range parsing.
//! YouTube CDN (`c=IOS` / `ANDROID_VR`) rejects open-ended `Range: bytes=0-` with HTTP 403
//! while allowing bounded sub-requests (`bytes=start-end`, e.g. 512 KiB chunks).

use std::time::Duration;

use reqwest::Client;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use crate::backend::hum_audio_proxy::{format_err_chain, log_module_event, url_host_only};

pub const CHUNK_SIZE: u64 = 524_288;

pub fn is_googlevideo_url(url: &str) -> bool {
    url.to_ascii_lowercase().contains("googlevideo.com")
}

pub fn extract_clen_from_url(url: &str) -> Option<u64> {
    let query = url.split('?').nth(1)?;
    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("clen=") {
            if let Ok(n) = val.parse::<u64>() {
                if n > 0 {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub fn parse_byte_range(hdr: Option<&str>) -> Option<(u64, Option<u64>)> {
    let raw = hdr?.trim().strip_prefix("bytes=")?;
    let first = raw.split(',').next()?.trim();
    let (s_raw, e_raw) = first.split_once('-')?;
    let start = s_raw.trim().parse::<u64>().ok()?;
    let end = if e_raw.trim().is_empty() {
        None
    } else {
        e_raw.trim().parse::<u64>().ok()
    };
    Some((start, end))
}

fn parse_total_from_content_range(cr: &str) -> Option<u64> {
    let total_str = cr.rsplit('/').next()?.trim();
    total_str.parse::<u64>().ok().filter(|&n| n > 0)
}

async fn fetch_chunk(
    http: &Client,
    url: &str,
    ua: &str,
    referer: Option<&str>,
    start: u64,
    end: u64,
) -> Result<reqwest::Response, String> {
    let mut b = http
        .get(url)
        .header("User-Agent", ua)
        .header("Accept-Encoding", "identity")
        .header("Range", format!("bytes={start}-{end}"))
        .timeout(Duration::from_secs(30));
    if let Some(rf) = referer {
        b = b.header("Referer", rf);
    }
    b.send().await.map_err(|e| format_err_chain(&e))
}

/// Streams a `googlevideo.com` URL using bounded 512 KiB upstream chunks so open `bytes=0-` or
/// `HEAD` requests from WebView2 / mpv never trigger HTTP 403 from Google CDN.
pub async fn stream_googlevideo_chunked(
    stream: &mut TcpStream,
    http: &Client,
    upstream_url: &str,
    user_agent: &str,
    referer: Option<&str>,
    fallback_mime: &str,
    token: &str,
    log_module: &str,
    logged_start: &std::sync::atomic::AtomicBool,
    method: &str,
    range_hdr: Option<&str>,
) -> std::io::Result<bool> {
    let head_only = method == "HEAD";
    let (req_start, req_end_opt) = parse_byte_range(range_hdr).unwrap_or((0, None));
    let clen_hint = extract_clen_from_url(upstream_url);

    // Bounded initial chunk (64 KiB for HEAD or unknown total, up to 512 KiB otherwise).
    let init_span = if head_only { 1023 } else { CHUNK_SIZE - 1 };
    let first_end = match (req_end_opt, clen_hint) {
        (Some(re), Some(tot)) => re.min(req_start.saturating_add(init_span)).min(tot.saturating_sub(1)),
        (Some(re), None) => re.min(req_start.saturating_add(init_span)),
        (None, Some(tot)) => req_start.saturating_add(init_span).min(tot.saturating_sub(1)),
        (None, None) => req_start.saturating_add(init_span),
    };
    if first_end < req_start {
        return Ok(false);
    }

    let host = url_host_only(upstream_url);
    let mut first_resp = match fetch_chunk(http, upstream_url, user_agent, referer, req_start, first_end).await {
        Ok(r) => r,
        Err(chain) => {
            log_module_event(
                log_module,
                "error",
                "Аудио-прокси: сбой запроса к CDN",
                &format!("{token} ({host}) → 502: {chain}"),
                Some(format!("chunked_range=bytes={req_start}-{first_end}")),
            );
            let _ = stream
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 14\r\nConnection: close\r\n\r\nUpstream error")
                .await;
            return Ok(true);
        }
    };

    let code = first_resp.status();
    if !code.is_success() {
        let ctype = first_resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("none")
            .to_string();
        log_module_event(
            log_module,
            "error",
            "Аудио-прокси: CDN отклонил поток",
            &format!("{token} ({host}) → HTTP {}", code.as_u16()),
            Some(format!(
                "method={method}, chunked_range=bytes={req_start}-{first_end}, ctype={ctype}"
            )),
        );
        let msg = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: text/plain\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            code.as_u16(),
            code.canonical_reason().unwrap_or("Error")
        );
        let _ = stream.write_all(msg.as_bytes()).await;
        return Ok(true);
    }

    let total_len = clen_hint.or_else(|| {
        first_resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_total_from_content_range)
    });
    let raw_ctype = first_resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let content_type = if !raw_ctype.is_empty() && !raw_ctype.contains("octet-stream") {
        raw_ctype
    } else {
        fallback_mime.to_string()
    };

    if !head_only && !logged_start.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log_module_event(
            log_module,
            "ok",
            "Аудио-прокси: чанковая отдача потока",
            &format!("{token} ({host}) → HTTP {} ({content_type})", code.as_u16()),
            Some(format!(
                "req_range={}, total_len={}",
                range_hdr.unwrap_or("none"),
                total_len.map(|n| n.to_string()).unwrap_or_else(|| "unknown".into())
            )),
        );
    }

    let target_end = match (req_end_opt, total_len) {
        (Some(re), Some(tot)) => Some(re.min(tot.saturating_sub(1))),
        (Some(re), None) => Some(re),
        (None, Some(tot)) => Some(tot.saturating_sub(1)),
        (None, None) => None,
    };

    let upstream_is_206 = first_resp.status().as_u16() == 206;
    let is_partial = range_hdr.is_some() && upstream_is_206 && total_len.is_some();
    let status_line = if is_partial { "206 Partial Content" } else { "200 OK" };
    let mut hdr = format!(
        "HTTP/1.1 {status_line}\r\n\
         Content-Type: {content_type}\r\n\
         Accept-Ranges: bytes\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: *\r\n\
         Cache-Control: no-cache\r\n\
         Connection: close\r\n"
    );
    if let (Some(te), Some(tot)) = (target_end, total_len) {
        let out_start = if is_partial { req_start } else { 0 };
        let out_len = if is_partial {
            te.saturating_sub(req_start).saturating_add(1)
        } else {
            tot
        };
        hdr.push_str(&format!("Content-Length: {out_len}\r\n"));
        if is_partial {
            hdr.push_str(&format!("Content-Range: bytes {out_start}-{te}/{tot}\r\n"));
        }
    }
    hdr.push_str("\r\n");
    stream.write_all(hdr.as_bytes()).await?;
    if head_only {
        stream.flush().await?;
        return Ok(true);
    }

    let mut cur_pos = if upstream_is_206 { req_start } else { 0 };
    while let Some(chunk) = match first_resp.chunk().await {
        Ok(c) => c,
        Err(_) => None,
    } {
        cur_pos = cur_pos.saturating_add(chunk.len() as u64);
        if stream.write_all(&chunk).await.is_err() {
            return Ok(true);
        }
    }

    let final_end = target_end.unwrap_or(u64::MAX);
    while cur_pos <= final_end {
        let next_end = cur_pos.saturating_add(CHUNK_SIZE - 1).min(final_end);
        let mut resp = match fetch_chunk(http, upstream_url, user_agent, referer, cur_pos, next_end).await {
            Ok(r) => r,
            Err(chain) => {
                log_module_event(
                    log_module,
                    "error",
                    "Аудио-прокси: сбой чанка",
                    &format!("{token} ({host}) на {cur_pos} Б → {chain}"),
                    Some(format!("bytes={cur_pos}-{next_end}")),
                );
                break;
            }
        };
        if !resp.status().is_success() {
            log_module_event(
                log_module,
                "error",
                "Аудио-прокси: обрыв потока CDN",
                &format!("{token} ({host}) на {cur_pos} Б → HTTP {}", resp.status().as_u16()),
                Some(format!("bytes={cur_pos}-{next_end}")),
            );
            break;
        }
        let mut received = 0u64;
        while let Ok(Some(chunk)) = resp.chunk().await {
            if chunk.is_empty() {
                continue;
            }
            received = received.saturating_add(chunk.len() as u64);
            if stream.write_all(&chunk).await.is_err() {
                return Ok(true);
            }
        }
        if received == 0 {
            break;
        }
        cur_pos = cur_pos.saturating_add(received);
        if target_end.is_none() && received < (next_end.saturating_sub(cur_pos).saturating_add(received) + 1) / 2 {
            break;
        }
    }
    stream.flush().await?;
    Ok(true)
}
