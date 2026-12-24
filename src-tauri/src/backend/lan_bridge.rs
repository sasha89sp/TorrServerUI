//! Smart LAN Bridge (`:8091`) for Lampa, MSX, and Smart TV streaming.
//! Exposes `/echo`, `/all.m3u`, `/msx/start.json`, `/lampa-sync.js`, and proxies `/stream` to MatriX.

use std::net::{IpAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::backend::process_mgr::resolve_downloads_dir;
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::tv_remux::build_legacy_tv_remux_args;

#[derive(Debug, Clone, Serialize)]
pub struct LanBridgeStatus {
    pub running: bool,
    pub port: u16,
    pub lan_ip: String,
    pub base_url: String,
    pub m3u_url: String,
    pub msx_url: String,
    pub lampa_plugin_url: String,
}

pub struct LanBridgeState {
    running: AtomicBool,
    port: u16,
    shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

impl Default for LanBridgeState {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            port: 8091,
            shutdown_tx: Mutex::new(None),
        }
    }
}

pub fn detect_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(local) = sock.local_addr() {
                if let IpAddr::V4(ip) = local.ip() {
                    if !ip.is_loopback() {
                        return ip.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

impl LanBridgeState {
    pub fn status(&self) -> LanBridgeStatus {
        let ip = detect_lan_ip();
        let base = format!("http://{ip}:{}", self.port);
        LanBridgeStatus {
            running: self.running.load(Ordering::Relaxed),
            port: self.port,
            lan_ip: ip,
            m3u_url: format!("{base}/all.m3u"),
            msx_url: format!("{base}/msx/start.json"),
            lampa_plugin_url: format!("{base}/lampa-sync.js"),
            base_url: base,
        }
    }

    pub async fn start(
        self: &Arc<Self>,
        matrix_url: String,
        userdata_dir: PathBuf,
    ) -> Result<LanBridgeStatus, String> {
        if self.running.load(Ordering::Relaxed) {
            return Ok(self.status());
        }
        let listener = TcpListener::bind(("0.0.0.0", self.port))
            .await
            .map_err(|e| format!("Не удалось открыть порт {}: {e}", self.port))?;
        let (tx, mut rx) = tokio::sync::oneshot::channel::<()>();
        *self.shutdown_tx.lock().await = Some(tx);
        self.running.store(true, Ordering::Relaxed);

        let me = self.clone();
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_default();

        tauri::async_runtime::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    accept_res = listener.accept() => {
                        let Ok((stream, _)) = accept_res else { break; };
                        let mtx = matrix_url.clone();
                        let udir = userdata_dir.clone();
                        let cli = http.clone();
                        let port = me.port;
                        tokio::spawn(async move {
                            let _ = handle_conn(stream, &mtx, &udir, &cli, port).await;
                        });
                    }
                }
            }
            me.running.store(false, Ordering::Relaxed);
        });

        Ok(self.status())
    }

    pub async fn stop(&self) {
        if let Some(tx) = self.shutdown_tx.lock().await.take() {
            let _ = tx.send(());
        }
        self.running.store(false, Ordering::Relaxed);
    }
}

async fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Private-Network: true\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

async fn stream_ffmpeg_remux(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    query_str: &str,
) -> std::io::Result<()> {
    let mut media_url = String::new();
    let mut seek_secs = 0u64;
    let mut audio_idx = 0usize;
    if let Ok(parsed) = url::Url::parse(&format!("http://localhost/?{query_str}")) {
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "url" => media_url = v.into_owned(),
                "ss" => seek_secs = v.parse::<u64>().unwrap_or(0),
                "audio" => audio_idx = v.parse::<usize>().unwrap_or(0),
                _ => {}
            }
        }
    }
    if !media_url.starts_with("http://") && !media_url.starts_with("https://") {
        return write_response(stream, "400 Bad Request", "text/plain; charset=utf-8", b"Missing url param").await;
    }
    let Some((bin_path, _)) = find_binary_on_disk(userdata_dir, &["ffmpeg.exe", "ffmpeg"]) else {
        return write_response(stream, "503 Service Unavailable", "text/plain; charset=utf-8", b"ffmpeg not found").await;
    };

    let args = build_legacy_tv_remux_args(&media_url, seek_secs, audio_idx);
    let mut cmd = Command::new(bin_path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut child) = cmd.spawn() else {
        return write_response(stream, "500 Internal Server Error", "text/plain; charset=utf-8", b"ffmpeg spawn failed").await;
    };
    if let Some(pid) = child.id() {
        crate::platform::process_guard::assign_pid(pid, true);
    }
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill().await;
        return write_response(stream, "500 Internal Server Error", "text/plain; charset=utf-8", b"ffmpeg stdout failed").await;
    };

    let header = "HTTP/1.1 200 OK\r\n\
                  Content-Type: video/mp2t\r\n\
                  Access-Control-Allow-Origin: *\r\n\
                  Access-Control-Allow-Private-Network: true\r\n\
                  Cache-Control: no-cache\r\n\
                  Connection: close\r\n\r\n";
    stream.write_all(header.as_bytes()).await?;
    let mut buf = [0u8; 16384];
    loop {
        match stdout.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = child.kill().await;
    Ok(())
}

async fn handle_conn(
    mut stream: TcpStream,
    matrix_url: &str,
    userdata_dir: &Path,
    http: &reqwest::Client,
    port: u16,
) -> std::io::Result<()> {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).await?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");

    if method == "OPTIONS" {
        return write_response(&mut stream, "204 No Content", "text/plain", b"").await;
    }

    let ip = detect_lan_ip();
    let base = format!("http://{ip}:{port}");

    if path == "/echo" || path == "/" {
        let body = format!("AsrX LAN Bridge OK ({base})");
        return write_response(&mut stream, "200 OK", "text/plain; charset=utf-8", body.as_bytes()).await;
    }

    if path == "/msx/start.json" {
        let json_body = serde_json::json!({
            "name": "AsrX Media",
            "version": "1.5.1",
            "parameter": format!("menu:{base}/msx/menu.json"),
        })
        .to_string();
        return write_response(&mut stream, "200 OK", "application/json; charset=utf-8", json_body.as_bytes()).await;
    }

    let lampa_pl_id = read_lampa_playlist_filter(userdata_dir);
    let allowed_hashes = if lampa_pl_id.is_empty() {
        None
    } else {
        load_playlist_hashes_from_db(userdata_dir, &lampa_pl_id)
    };
    if path == "/lampa-sync.js" {
        let js = format!(
            "(function(){{console.log('AsrX LAN Bridge ready: {base}', 'playlist={lampa_pl_id}');}})();\n"
        );
        return write_response(&mut stream, "200 OK", "application/javascript; charset=utf-8", js.as_bytes()).await;
    }
    if path == "/torrents" && method.eq_ignore_ascii_case("POST") {
        let req_body = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("{\"action\":\"list\"}");
        let list_url = format!("{}/torrents", matrix_url.trim_end_matches('/'));
        let parsed_body: serde_json::Value = serde_json::from_str(req_body).unwrap_or_else(|_| serde_json::json!({ "action": "list" }));
        let is_list = parsed_body.get("action").and_then(|v| v.as_str()) == Some("list");
        if let Ok(resp) = http.post(&list_url).json(&parsed_body).send().await {
            if is_list {
                if let Ok(mut items) = resp.json::<Vec<serde_json::Value>>().await {
                    if let Some(allowed) = &allowed_hashes {
                        items.retain(|it| {
                            let h = it.get("hash").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
                            allowed.contains(&h)
                        });
                    }
                    let body = serde_json::to_vec(&items).unwrap_or_else(|_| b"[]".to_vec());
                    return write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &body).await;
                }
            } else if let Ok(bytes) = resp.bytes().await {
                return write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &bytes).await;
            }
        }
        return write_response(&mut stream, "502 Bad Gateway", "application/json; charset=utf-8", b"[]").await;
    }
    if path == "/all.m3u" {
        let mut m3u = String::from("#EXTM3U\n");
        let list_url = format!("{}/torrents", matrix_url.trim_end_matches('/'));
        if let Ok(resp) = http.post(&list_url).json(&serde_json::json!({ "action": "list" })).send().await {
            if let Ok(items) = resp.json::<Vec<serde_json::Value>>().await {
                for it in items {
                    let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("Video");
                    let hash = it.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                    let hlow = hash.to_lowercase();
                    if !hash.is_empty() && allowed_hashes.as_ref().is_none_or(|s| s.contains(&hlow)) {
                        m3u.push_str(&format!("#EXTINF:-1,{title}\n{}/stream/?link={hash}&index=1&play\n", matrix_url.trim_end_matches('/')));
                    }
                }
            }
        }
        return write_response(&mut stream, "200 OK", "audio/x-mpegurl; charset=utf-8", m3u.as_bytes()).await;
    }

    if path == "/offline.m3u" {
        let mut m3u = String::from("#EXTM3U\n");
        let dl_dir = resolve_downloads_dir(userdata_dir);
        if let Ok(rd) = std::fs::read_dir(&dl_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                if matches!(ext.as_str(), "mkv" | "mp4" | "avi" | "mov" | "ts" | "mp3" | "flac" | "m4a" | "ogg") {
                    let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                    m3u.push_str(&format!("#EXTINF:-1,{fname}\nfile://{}\n", p.to_string_lossy()));
                }
            }
        }
        return write_response(&mut stream, "200 OK", "audio/x-mpegurl; charset=utf-8", m3u.as_bytes()).await;
    }

    // Live MPEG-TS/AAC remux endpoint for older Smart TVs: `/tv-remux/stream.ts?url=...&ss=0&audio=0`
    if path.starts_with("/tv-remux/") && path.contains("stream.ts") {
        let q = path.split_once('?').map(|(_, qs)| qs).unwrap_or("");
        return stream_ffmpeg_remux(&mut stream, userdata_dir, q).await;
    }

    // Redirect stream requests straight to MatriX so Smart TVs get direct high-speed Range 206.
    if path.starts_with("/stream") || path.starts_with("/play/") {
        let loc = format!("{}{path}", matrix_url.trim_end_matches('/'));
        let resp = format!(
            "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
        );
        return stream.write_all(resp.as_bytes()).await;
    }

    write_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found").await
}

fn read_lampa_playlist_filter(userdata_dir: &Path) -> String {
    let path = userdata_dir.join("lampa_tv_prefs.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return String::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return String::new();
    };
    val.get("lampa_playlist_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn load_playlist_hashes_from_db(
    userdata_dir: &Path,
    playlist_id: &str,
) -> Option<std::collections::HashSet<String>> {
    let db_path = userdata_dir.join("app_data.db");
    if !db_path.is_file() {
        return None;
    }
    let conn = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    let mut stmt = conn
        .prepare("SELECT torrent_hash FROM playlist_torrents WHERE playlist_id = ?1")
        .ok()?;
    let rows = stmt
        .query_map(rusqlite::params![playlist_id], |r| r.get::<_, String>(0))
        .ok()?;
    let mut set = std::collections::HashSet::new();
    for h in rows.flatten() {
        set.insert(h.trim().to_lowercase());
    }
    Some(set)
}
