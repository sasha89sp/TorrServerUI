//! Lightweight local HTTP-CONNECT & HTTP proxy bridging Windows WinINET system proxy
//! requests into an upstream `socks5h://127.0.0.1:<socks_port>` tunnel (AmneziaWG or Tor).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

pub struct LocalHttpToSocksBridge {
    running: Arc<AtomicBool>,
    listen_port: Arc<AtomicU16>,
    stop_tx: Mutex<Option<watch::Sender<bool>>>,
    rt_handle: tokio::runtime::Handle,
}

impl LocalHttpToSocksBridge {
    pub fn new(rt_handle: tokio::runtime::Handle) -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            listen_port: Arc::new(AtomicU16::new(0)),
            stop_tx: Mutex::new(None),
            rt_handle,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn port(&self) -> Option<u16> {
        let p = self.listen_port.load(Ordering::SeqCst);
        (self.is_running() && p > 0).then_some(p)
    }

    pub fn start(&self, preferred_port: u16, upstream_socks_port: u16) -> Result<u16, String> {
        self.stop();

        let bind_port = if preferred_port >= 1024 {
            preferred_port
        } else {
            10810
        };
        let rt = self.rt_handle.clone();
        let listener = rt.block_on(async move {
            match TcpListener::bind(("127.0.0.1", bind_port)).await {
                Ok(l) => Ok(l),
                Err(_) => TcpListener::bind(("127.0.0.1", 0)).await,
            }
        }).map_err(|e| format!("Не удалось открыть локальный HTTP-порт прокси: {e}"))?;

        let actual_port = listener
            .local_addr()
            .map(|a: SocketAddr| a.port())
            .map_err(|e| format!("Не удалось определить локальный порт прокси: {e}"))?;

        let (tx, mut rx) = watch::channel(false);
        if let Ok(mut guard) = self.stop_tx.lock() {
            *guard = Some(tx);
        }
        self.listen_port.store(actual_port, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);

        let running_flag = Arc::clone(&self.running);
        let port_flag = Arc::clone(&self.listen_port);
        self.rt_handle.spawn(async move {
            loop {
                tokio::select! {
                    _ = rx.changed() => {
                        if *rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((client, _)) => {
                                tokio::spawn(async move {
                                    let _ = handle_http_client(client, upstream_socks_port).await;
                                });
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
            running_flag.store(false, Ordering::SeqCst);
            port_flag.store(0, Ordering::SeqCst);
        });

        Ok(actual_port)
    }

    pub fn stop(&self) {
        if let Ok(mut guard) = self.stop_tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(true);
            }
        }
        self.running.store(false, Ordering::SeqCst);
        self.listen_port.store(0, Ordering::SeqCst);
    }
}

async fn handle_http_client(client: TcpStream, upstream_socks_port: u16) -> Result<(), String> {
    let mut reader = BufReader::new(client);
    let mut first_line = String::new();
    let n = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        reader.read_line(&mut first_line),
    )
    .await
    .map_err(|_| "HTTP header timeout".to_string())?
    .map_err(|e| format!("HTTP read error: {e}"))?;
    if n == 0 {
        return Ok(());
    }

    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let version = parts.next().unwrap_or("HTTP/1.1").to_string();
    if method.is_empty() || target.is_empty() {
        return Err("Malformed HTTP proxy request".into());
    }

    let mut headers = Vec::new();
    let mut host_header = String::new();
    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        let len = reader
            .read_line(&mut line)
            .await
            .map_err(|e| format!("Header read error: {e}"))?;
        if len == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("host:") {
            host_header = line[5..].trim().to_string();
        } else if lower.starts_with("content-length:") {
            if let Ok(cl) = line[15..].trim().parse::<usize>() {
                content_length = cl.min(16 * 1024 * 1024);
            }
        }
        if !lower.starts_with("proxy-connection:") && !lower.starts_with("connection:") {
            headers.push(line);
        }
    }

    let mut body_prefix = Vec::new();
    if content_length > 0 && !method.eq_ignore_ascii_case("CONNECT") {
        body_prefix.resize(content_length, 0);
        let read_res = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            reader.read_exact(&mut body_prefix),
        )
        .await;
        if read_res.is_err() {
            body_prefix.clear();
        } else if let Ok(Err(_)) = read_res {
            body_prefix.clear();
        }
    }

    let mut client_stream = reader.into_inner();

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_host_port_default(&target, 443);
        let mut upstream = match connect_socks5_domain(upstream_socks_port, &host, port).await {
            Ok(s) => s,
            Err(err) => {
                send_502_html(&mut client_stream, &host, port, &err).await;
                return Err(err);
            }
        };
        client_stream
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .map_err(|e| format!("CONNECT reply error: {e}"))?;
        let _ = tokio::io::copy_bidirectional(&mut client_stream, &mut upstream).await;
        return Ok(());
    }

    // Plain HTTP request (e.g. GET/POST http://example.onion/path HTTP/1.1)
    let (host, port, path) = parse_plain_http_target(&target, &host_header);
    let mut upstream = match connect_socks5_domain(upstream_socks_port, &host, port).await {
        Ok(s) => s,
        Err(err) => {
            send_502_html(&mut client_stream, &host, port, &err).await;
            return Err(err);
        }
    };

    let mut head_buf = format!("{method} {path} {version}\r\n");
    for h in headers {
        head_buf.push_str(&h);
    }
    head_buf.push_str("Connection: close\r\n\r\n");
    upstream
        .write_all(head_buf.as_bytes())
        .await
        .map_err(|e| format!("Upstream HTTP write failed: {e}"))?;
    if !body_prefix.is_empty() {
        upstream
            .write_all(&body_prefix)
            .await
            .map_err(|e| format!("Upstream HTTP body write failed: {e}"))?;
    }

    let _ = tokio::io::copy_bidirectional(&mut client_stream, &mut upstream).await;
    Ok(())
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

async fn send_502_html(stream: &mut TcpStream, host: &str, port: u16, reason: &str) {
    let is_onion = host.to_ascii_lowercase().ends_with(".onion");
    let safe_host = escape_html(host);
    let safe_reason = escape_html(reason);
    let hint = if is_onion {
        "Соединение с .onion-сервисом через встроенный Tor занимает до 60 сек. \
         Если ошибка повторяется, попробуйте обновить страницу, сменить цепочку Tor \
         или добавить рабочие мосты (obfs4/Snowflake) в настройках VPN/Tor."
    } else {
        "Проверьте соединение с локальным прокси (Tor / AmneziaWG) и повторите попытку."
    };
    let body = format!(
        "<!DOCTYPE html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <title>502 — Ошибка прокси AsrX</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#11151d;color:#e5e7eb;\
         max-width:620px;margin:48px auto;padding:0 20px;line-height:1.5}}\
         .card{{background:#1a202c;border:1px solid #2d3748;border-radius:10px;padding:20px}}\
         code{{background:#0d1117;padding:2px 6px;border-radius:4px;color:#93c5fd}}\
         .hint{{color:#9ca3af;font-size:14px;margin-top:14px}}</style></head>\
         <body><div class=\"card\"><h2>502 Bad Gateway — Не удалось подключиться</h2>\
         <p>Хост: <code>{safe_host}:{port}</code></p>\
         <p>Причина: <code>{safe_reason}</code></p>\
         <p class=\"hint\">{hint}</p></div></body></html>"
    );
    let resp = format!(
        "HTTP/1.1 502 Bad Gateway\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes()).await;
}

async fn connect_socks5_domain(
    socks_port: u16,
    host: &str,
    port: u16,
) -> Result<TcpStream, String> {
    let mut socks = tokio::time::timeout(
        std::time::Duration::from_secs(6),
        TcpStream::connect(("127.0.0.1", socks_port)),
    )
    .await
    .map_err(|_| format!("SOCKS5 port {socks_port} connect timeout"))?
    .map_err(|e| format!("SOCKS5 port {socks_port} connect error: {e}"))?;

    socks
        .write_all(&[0x05, 0x01, 0x00])
        .await
        .map_err(|e| format!("SOCKS5 greeting error: {e}"))?;
    let mut greet = [0u8; 2];
    socks
        .read_exact(&mut greet)
        .await
        .map_err(|e| format!("SOCKS5 greeting ack error: {e}"))?;
    if greet[0] != 0x05 || greet[1] != 0x00 {
        return Err("Upstream SOCKS5 rejected no-auth".to_string());
    }

    let host_bytes = host.as_bytes();
    if host_bytes.is_empty() || host_bytes.len() > 255 {
        return Err("Invalid target hostname".to_string());
    }
    let mut req = Vec::with_capacity(7 + host_bytes.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, host_bytes.len() as u8]);
    req.extend_from_slice(host_bytes);
    req.extend_from_slice(&port.to_be_bytes());
    socks
        .write_all(&req)
        .await
        .map_err(|e| format!("SOCKS5 CONNECT write error: {e}"))?;

    let mut hdr = [0u8; 4];
    socks
        .read_exact(&mut hdr)
        .await
        .map_err(|e| format!("SOCKS5 CONNECT ack error: {e}"))?;
    if hdr[1] != 0x00 {
        return Err(format!("SOCKS5 CONNECT rejected (rep={})", hdr[1]));
    }
    let discard_len = match hdr[3] {
        0x01 => 6,
        0x04 => 18,
        0x03 => {
            let mut l = [0u8; 1];
            socks
                .read_exact(&mut l)
                .await
                .map_err(|e| format!("SOCKS5 bind len error: {e}"))?;
            l[0] as usize + 2
        }
        _ => 0,
    };
    if discard_len > 0 {
        let mut sink = vec![0u8; discard_len];
        let _ = socks.read_exact(&mut sink).await;
    }
    Ok(socks)
}

fn split_host_port_default(raw: &str, default_port: u16) -> (String, u16) {
    if let Some((h, p)) = raw.rsplit_once(':') {
        if !h.contains(']') || raw.starts_with('[') {
            if let Ok(parsed) = p.parse::<u16>() {
                let clean_h = h.trim_start_matches('[').trim_end_matches(']');
                return (clean_h.to_string(), parsed);
            }
        }
    }
    (raw.trim_start_matches('[').trim_end_matches(']').to_string(), default_port)
}

fn parse_plain_http_target(target: &str, host_header: &str) -> (String, u16, String) {
    if let Some(rest) = target.strip_prefix("http://") {
        let (authority, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (h, p) = split_host_port_default(authority, 80);
        return (h, p, path.to_string());
    }
    let (h, p) = split_host_port_default(host_header, 80);
    (h, p, if target.is_empty() { "/".to_string() } else { target.to_string() })
}
