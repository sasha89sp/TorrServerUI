//! Minimal dependency-free HTTP/1.1 loopback client for talking to the external `rqbit` sidecar.
//! Supports `GET`/`POST`, `Content-Length`, and `Transfer-Encoding: chunked` with explicit timeouts.

use serde_json::Value;
use std::net::TcpListener as StdTcpListener;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub fn pick_free_loopback_port() -> Result<u16, String> {
    let listener = StdTcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("Не удалось подобрать свободный порт для rqbit: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Ошибка local_addr для rqbit: {e}"))?
        .port();
    drop(listener);
    Ok(port)
}

pub fn url_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(hex_upper(b >> 4));
                out.push(hex_upper(b & 0x0F));
            }
        }
    }
    out
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

pub async fn http_get_json(port: u16, path: &str) -> Result<Value, String> {
    let (status, body) = http_request(port, "GET", path, None, &[]).await?;
    if !(200..300).contains(&status) {
        let text = String::from_utf8_lossy(&body);
        return Err(format!("rqbit HTTP {status} {path}: {}", text.trim()));
    }
    serde_json::from_slice(&body).map_err(|e| format!("Некорректный JSON от rqbit {path}: {e}"))
}

pub async fn http_post_bytes(
    port: u16,
    path: &str,
    content_type: &str,
    body: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    http_request(port, "POST", path, Some(content_type), body).await
}

pub async fn http_post_json(port: u16, path: &str, payload: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(payload)
        .map_err(|e| format!("Ошибка сериализации JSON для rqbit: {e}"))?;
    let (status, body) = http_request(port, "POST", path, Some("application/json"), &bytes).await?;
    if !(200..300).contains(&status) {
        let text = String::from_utf8_lossy(&body);
        return Err(format!("rqbit HTTP {status} {path}: {}", text.trim()));
    }
    Ok(())
}

pub async fn http_post_empty(port: u16, path: &str) -> Result<(), String> {
    let (status, body) = http_request(port, "POST", path, None, &[]).await?;
    if !(200..300).contains(&status) {
        let text = String::from_utf8_lossy(&body);
        return Err(format!("rqbit HTTP {status} {path}: {}", text.trim()));
    }
    Ok(())
}

async fn http_request(
    port: u16,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    let op = async {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .map_err(|e| format!("Нет связи с rqbit (127.0.0.1:{port}): {e}"))?;

        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\n"
        );
        if let Some(ct) = content_type {
            head.push_str(&format!("Content-Type: {ct}\r\n"));
        }
        if !body.is_empty() || method == "POST" {
            head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");

        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|e| format!("Ошибка записи запроса rqbit: {e}"))?;
        if !body.is_empty() {
            stream
                .write_all(body)
                .await
                .map_err(|e| format!("Ошибка записи тела запроса rqbit: {e}"))?;
        }
        let _ = stream.flush().await;

        let mut raw = Vec::with_capacity(4096);
        stream
            .read_to_end(&mut raw)
            .await
            .map_err(|e| format!("Ошибка чтения ответа rqbit: {e}"))?;
        parse_http_response(&raw)
    };

    tokio::time::timeout(REQUEST_TIMEOUT, op)
        .await
        .map_err(|_| format!("Таймаут запроса к rqbit: {method} {path}"))?
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Пустой или некорректный HTTP-ответ от rqbit".to_string())?;
    let head_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head_str.lines();
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("Некорректный статус HTTP от rqbit: {status_line}"))?;

    let is_chunked = lines.any(|line| {
        if let Some((k, v)) = line.split_once(':') {
            k.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        } else {
            false
        }
    });

    let body_slice = &raw[header_end + 4..];
    let body = if is_chunked {
        decode_chunked(body_slice)?
    } else {
        body_slice.to_vec()
    };
    Ok((status, body))
}

fn decode_chunked(input: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < input.len() {
        let Some(rel_crlf) = input[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_str = std::str::from_utf8(&input[pos..pos + rel_crlf])
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| format!("Некорректный chunk-размер rqbit: {size_str}"))?;
        pos += rel_crlf + 2;
        if size == 0 {
            break;
        }
        let end = pos.saturating_add(size).min(input.len());
        out.extend_from_slice(&input[pos..end]);
        pos = end;
        if input.get(pos..pos + 2) == Some(b"\r\n") {
            pos += 2;
        }
    }
    Ok(out)
}
