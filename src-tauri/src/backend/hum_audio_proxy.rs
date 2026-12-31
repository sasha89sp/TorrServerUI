//! Verified local HTTP/1.1 loopback audio relay (`127.0.0.1:<ephemeral>`) for Hum & Music.
//! Probes candidate YouTube / CDN audio URLs with Range 0..16383 before playback, proxies
//! Range 206 requests with matched User-Agent, `Accept-Encoding: identity` and active AWG/Tor
//! reqwest Client, and reports every proxy/upstream failure directly to the Real-Time Monitor.

use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

use reqwest::Client;
use tauri::AppHandle;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::OnceCell;

use crate::backend::activity::emit_activity_detailed;
use crate::backend::hum_audio_chunk::{is_googlevideo_url, stream_googlevideo_chunked};
use crate::backend::lan_bridge_http::{read_http_request, write_simple_response};

const MAX_RELAY_ENTRIES: usize = 160;

#[derive(Clone)]
struct RelayLogCtx {
    app: AppHandle,
    userdata_dir: PathBuf,
}

#[derive(Clone)]
struct AudioRelayEntry {
    upstream_url: String,
    user_agent: String,
    referer: Option<String>,
    mime_type: String,
    http: Client,
    log_module: String,
    logged_start: Arc<AtomicBool>,
}

static RELAY_MAP: OnceLock<RwLock<HashMap<String, AudioRelayEntry>>> = OnceLock::new();
static RELAY_ORDER: OnceLock<RwLock<VecDeque<String>>> = OnceLock::new();
static RELAY_PORT: OnceCell<u16> = OnceCell::const_new();
static RELAY_LOG: OnceLock<RelayLogCtx> = OnceLock::new();
static TOKEN_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn init_relay_logger(app: AppHandle, userdata_dir: PathBuf) {
    let _ = RELAY_LOG.set(RelayLogCtx { app, userdata_dir });
}

pub fn get_relay_app_handle() -> Option<AppHandle> {
    RELAY_LOG.get().map(|ctx| ctx.app.clone())
}

pub fn log_module_event(module: &str, status: &str, title: &str, message: &str, details: Option<String>) {
    if let Some(ctx) = RELAY_LOG.get() {
        let source = if module == "Smart TV" { "LanBridge" } else { "AudioProxy" };
        emit_activity_detailed(
            &ctx.app,
            &ctx.userdata_dir,
            module,
            status,
            title,
            message,
            source,
            0,
            None,
            details,
            None,
        );
    }
}

fn log_relay_event(status: &str, title: &str, message: &str, details: Option<String>) {
    log_module_event("Hum", status, title, message, details);
}

pub fn format_err_chain(err: &(dyn Error + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    while let Some(src) = cur {
        let s = src.to_string();
        if !parts.iter().any(|p| p == &s) {
            parts.push(s);
        }
        cur = src.source();
    }
    parts.join(" -> ")
}

pub fn url_host_only(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("unknown")
        .split('?')
        .next()
        .unwrap_or("unknown")
        .to_string()
}

fn ext_for_mime(mime: &str) -> &'static str {
    let low = mime.to_ascii_lowercase();
    if low.contains("webm") {
        "webm"
    } else if low.contains("mpeg") || low.contains("mp3") {
        "mp3"
    } else if low.contains("ogg") || low.contains("opus") {
        "ogg"
    } else if low.contains("flac") {
        "flac"
    } else {
        "m4a"
    }
}

fn relay_map() -> &'static RwLock<HashMap<String, AudioRelayEntry>> {
    RELAY_MAP.get_or_init(|| RwLock::new(HashMap::new()))
}

fn relay_order() -> &'static RwLock<VecDeque<String>> {
    RELAY_ORDER.get_or_init(|| RwLock::new(VecDeque::new()))
}

fn loopback_http_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(90))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

/// Verifies a remote audio URL actually responds with 200/206 audio bytes and returns a diagnostic error on rejection.
pub async fn probe_audio_stream_detailed(
    client: &Client,
    url: &str,
    user_agent: &str,
    referer: Option<&str>,
) -> Result<String, String> {
    let mut req = client
        .get(url)
        .header("User-Agent", user_agent)
        .header("Accept-Encoding", "identity")
        .header("Range", "bytes=0-16383")
        .timeout(Duration::from_secs(6));
    if let Some(rf) = referer {
        req = req.header("Referer", rf);
    }
    let mut resp = req.send().await.map_err(|e| format_err_chain(&e))?;
    let code = resp.status().as_u16();
    if code != 200 && code != 206 {
        return Err(format!("HTTP {code}"));
    }
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/mp4")
        .split(';')
        .next()
        .unwrap_or("audio/mp4")
        .trim()
        .to_string();
    let ctype_low = ctype.to_ascii_lowercase();
    if ctype_low.contains("text/html")
        || ctype_low.contains("mpegurl")
        || ctype_low.contains("application/json")
        || ctype_low.contains("text/plain")
        || ctype_low.contains("xml")
    {
        return Err(format!("bad content-type: {ctype}"));
    }
    match resp.chunk().await {
        Ok(Some(bytes)) if !bytes.is_empty() => {
            if bytes.starts_with(b"#EXTM3U") || bytes.starts_with(b"<!DOCTYPE") || bytes.starts_with(b"<html") {
                return Err("non-audio body (HTML/M3U)".to_string());
            }
            Ok(ctype)
        }
        Ok(_) => Err("empty body".to_string()),
        Err(e) => Err(format!("read error: {}", format_err_chain(&e))),
    }
}

/// Verifies a remote audio URL actually responds with 200/206 audio bytes (not 403 or HTML).
pub async fn probe_audio_stream(
    client: &Client,
    url: &str,
    user_agent: &str,
    referer: Option<&str>,
) -> Option<String> {
    probe_audio_stream_detailed(client, url, user_agent, referer).await.ok()
}

async fn ensure_relay_port() -> Result<u16, String> {
    let port_ref = RELAY_PORT
        .get_or_try_init(|| async {
            let listener = TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|e| format!("Не удалось открыть локальный аудио-прокси: {e}"))?;
            let port = listener
                .local_addr()
                .map_err(|e| format!("Не удалось определить порт аудио-прокси: {e}"))?
                .port();
            tauri::async_runtime::spawn(async move {
                loop {
                    let stream = match listener.accept().await {
                        Ok((s, _)) => s,
                        Err(err) => {
                            log_module_event("Аудио-прокси", "warn", "Ошибка accept() аудио-прокси", &err.to_string(), None);
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            continue;
                        }
                    };
                    tokio::spawn(async move {
                        let _ = handle_relay_conn(stream).await;
                    });
                }
            });
            Ok::<u16, String>(port)
        })
        .await?;
    Ok(*port_ref)
}

pub async fn register_proxied_audio_with_module(
    upstream_url: String,
    user_agent: String,
    referer: Option<String>,
    mime_type: String,
    http: Client,
    log_module: &str,
) -> Result<String, String> {
    let port = ensure_relay_port().await?;
    let seq = TOKEN_SEQ.fetch_add(1, Ordering::Relaxed);
    let token = format!("t{seq}");
    let ext = ext_for_mime(&mime_type);

    let entry = AudioRelayEntry {
        upstream_url,
        user_agent,
        referer,
        mime_type,
        http,
        log_module: log_module.to_string(),
        logged_start: Arc::new(AtomicBool::new(false)),
    };

    if let (Ok(mut map), Ok(mut order)) = (relay_map().write(), relay_order().write()) {
        map.insert(token.clone(), entry);
        order.push_back(token.clone());
        while order.len() > MAX_RELAY_ENTRIES {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
    }

    Ok(format!("http://127.0.0.1:{port}/hum/{token}.{ext}"))
}

pub async fn register_proxied_audio(
    upstream_url: String,
    user_agent: String,
    referer: Option<String>,
    mime_type: String,
    http: Client,
) -> Result<String, String> {
    register_proxied_audio_with_module(upstream_url, user_agent, referer, mime_type, http, "Hum").await
}

async fn handle_relay_conn(mut stream: TcpStream) -> std::io::Result<()> {
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };
    let head_only = req.method == "HEAD";
    if req.method == "OPTIONS" {
        return write_simple_response(&mut stream, "204 No Content", "text/plain", b"", true).await;
    }

    let Some(rest) = req.path.strip_prefix("/hum/") else {
        return write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Not Found", head_only).await;
    };
    let token = rest.split('/').next().unwrap_or("").split('.').next().unwrap_or("");
    let range_hdr = req.headers.get("range").cloned();

    let entry = relay_map().read().ok().and_then(|m| m.get(token).cloned());
    let Some(entry) = entry else {
        log_relay_event("warn", "Аудио-прокси: токен истёк", &format!("{token} → 404 Stream expired"), None);
        return write_simple_response(&mut stream, "404 Not Found", "text/plain", b"Stream expired", head_only).await;
    };

    let host = url_host_only(&entry.upstream_url);
    if is_googlevideo_url(&entry.upstream_url) {
        if stream_googlevideo_chunked(
            &mut stream,
            &entry.http,
            &entry.upstream_url,
            &entry.user_agent,
            entry.referer.as_deref(),
            &entry.mime_type,
            token,
            &entry.log_module,
            &entry.logged_start,
            &req.method,
            range_hdr.as_deref(),
        )
        .await?
        {
            return Ok(());
        }
    }

    let method = if head_only { reqwest::Method::HEAD } else { reqwest::Method::GET };
    let mut builder = entry
        .http
        .request(method, &entry.upstream_url)
        .header("User-Agent", &entry.user_agent)
        .header("Accept-Encoding", "identity")
        .timeout(Duration::from_secs(90));
    if let Some(rf) = entry.referer.as_deref() {
        builder = builder.header("Referer", rf);
    }
    if let Some(range) = range_hdr.as_deref() {
        builder = builder.header("Range", range);
    }

    let mut resp = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            let chain = format_err_chain(&e);
            log_module_event(
                &entry.log_module,
                "error",
                "Аудио-прокси: сбой запроса к CDN",
                &format!("{token} ({host}) → 502: {chain}"),
                range_hdr.map(|r| format!("range={r}")),
            );
            return write_simple_response(&mut stream, "502 Bad Gateway", "text/plain", b"Upstream error", head_only).await;
        }
    };

    let code = resp.status();
    let raw_ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let cl_hdr = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).map(ToOwned::to_owned);
    let cr_hdr = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).map(ToOwned::to_owned);

    if !code.is_success() {
        log_module_event(
            &entry.log_module,
            "error",
            "Аудио-прокси: CDN отклонил поток",
            &format!("{token} ({host}) → HTTP {}", code.as_u16()),
            Some(format!(
                "method={}, range={}, ctype={}, len={}, cr={}",
                req.method,
                range_hdr.as_deref().unwrap_or("none"),
                if raw_ctype.is_empty() { "none" } else { &raw_ctype },
                cl_hdr.as_deref().unwrap_or("none"),
                cr_hdr.as_deref().unwrap_or("none")
            )),
        );
    } else if raw_ctype.to_ascii_lowercase().contains("text/") || raw_ctype.to_ascii_lowercase().contains("html") {
        log_module_event(
            &entry.log_module,
            "warn",
            "Аудио-прокси: неожиданный Content-Type",
            &format!("{token} ({host}) → HTTP {} ({raw_ctype})", code.as_u16()),
            range_hdr.as_deref().map(|r| format!("range={r}")),
        );
    } else if !head_only && !entry.logged_start.swap(true, Ordering::Relaxed) {
        log_module_event(
            &entry.log_module,
            "ok",
            "Аудио-прокси: поток открыт",
            &format!(
                "{token} ({host}) → HTTP {} ({})",
                code.as_u16(),
                if raw_ctype.is_empty() { &entry.mime_type } else { &raw_ctype }
            ),
            Some(format!(
                "range={}, len={}",
                range_hdr.as_deref().unwrap_or("none"),
                cl_hdr.as_deref().unwrap_or("chunked")
            )),
        );
    }

    let status_line = format!("{} {}", code.as_u16(), code.canonical_reason().unwrap_or("OK"));
    let clean_raw_ctype = raw_ctype.split(';').next().unwrap_or("").trim();
    let content_type = if !clean_raw_ctype.is_empty()
        && !clean_raw_ctype.contains("octet-stream")
        && code.is_success()
    {
        clean_raw_ctype
    } else if code.is_success() {
        &entry.mime_type
    } else if !clean_raw_ctype.is_empty() {
        clean_raw_ctype
    } else {
        "text/plain"
    };

    let mut hdr = format!(
        "HTTP/1.1 {status_line}\r\n\
         Content-Type: {content_type}\r\n\
         Accept-Ranges: bytes\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: *\r\n\
         Cache-Control: no-cache\r\n\
         Connection: close\r\n"
    );
    if let Some(cl) = cl_hdr.as_deref() {
        hdr.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = cr_hdr.as_deref() {
        hdr.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    hdr.push_str("\r\n");

    stream.write_all(hdr.as_bytes()).await?;
    if head_only {
        return stream.flush().await;
    }

    let mut sent_bytes: usize = 0;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                sent_bytes += chunk.len();
                if stream.write_all(&chunk).await.is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                if sent_bytes < 65_536 && code.is_success() {
                    log_relay_event(
                        "warn",
                        "Аудио-прокси: обрыв потока в начале",
                        &format!("{token} ({host}) после {sent_bytes} Б: {}", format_err_chain(&e)),
                        range_hdr.as_deref().map(|r| format!("range={r}")),
                    );
                }
                break;
            }
        }
    }
    stream.flush().await
}

pub async fn download_audio_bytes(
    url: &str,
    clients: &[(String, Client, Option<String>)],
) -> Result<Vec<u8>, String> {
    if url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:") {
        let resp = loopback_http_client()
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Ошибка локального аудио-прокси: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Локальный аудио-прокси вернул HTTP {}", resp.status()));
        }
        return resp
            .bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("Ошибка чтения потока: {e}"));
    }

    let mut last_err = String::new();
    for (label, client, _) in clients {
        match client.get(url).timeout(Duration::from_secs(45)).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(bytes) = resp.bytes().await {
                    return Ok(bytes.to_vec());
                }
            }
            Ok(resp) => last_err = format!("{label}: HTTP {}", resp.status()),
            Err(e) => last_err = format!("{label}: {e}"),
        }
    }
    Err(if last_err.is_empty() {
        "Не удалось скачать аудиопоток".to_string()
    } else {
        format!("Ошибка загрузки трека: {last_err}")
    })
}
