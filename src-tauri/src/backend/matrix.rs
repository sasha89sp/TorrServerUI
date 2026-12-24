//! Real TorrServer MatriX HTTP client & live host telemetry sampler.

use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatrixProbeResult {
    pub online: bool,
    pub url: String,
    pub version: String,
    pub ping_ms: u64,
    pub active_torrents: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveTelemetryPayload {
    pub online: bool,
    pub server_url: String,
    pub dl_bps: u64,
    pub ul_bps: u64,
    pub cache_bytes: u64,
    pub ping_ms: u64,
    pub cpu_pct: f32,
    pub ram_mb: u64,
    pub awg_mode: String,
    pub tor_on: bool,
    pub webdav_rev: u64,
    pub active_torrents: usize,
    pub offline_count: usize,
    pub free_disk_gb: f64,
}

pub async fn probe_matrix(http: &Client, base_url: &str) -> MatrixProbeResult {
    let url = base_url.trim().trim_end_matches('/').to_string();
    let t0 = Instant::now();
    let echo_url = format!("{url}/echo");
    match http.get(&echo_url).timeout(Duration::from_secs(4)).send().await {
        Ok(resp) if resp.status().is_success() => {
            let ping_ms = t0.elapsed().as_millis() as u64;
            let version = resp.text().await.unwrap_or_default().trim().to_string();
            let list = list_torrents(http, &url).await.unwrap_or_default();
            MatrixProbeResult {
                online: true,
                url,
                version: if version.is_empty() { "MatriX".to_string() } else { version },
                ping_ms,
                active_torrents: list.len(),
                error: None,
            }
        }
        Ok(resp) => MatrixProbeResult {
            online: false,
            url,
            version: String::new(),
            ping_ms: t0.elapsed().as_millis() as u64,
            active_torrents: 0,
            error: Some(format!("HTTP {}", resp.status())),
        },
        Err(err) => MatrixProbeResult {
            online: false,
            url,
            version: String::new(),
            ping_ms: 0,
            active_torrents: 0,
            error: Some(err.to_string()),
        },
    }
}

pub async fn list_torrents(http: &Client, base_url: &str) -> Result<Vec<Value>, String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "list" }))
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .map_err(|e| format!("MatriX request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX /torrents returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX JSON: {e}"))?;
    let arr = val.as_array().cloned().unwrap_or_default();
    Ok(arr.into_iter().map(matrix_item_to_media_row).collect())
}

pub async fn add_torrent(
    http: &Client,
    base_url: &str,
    link: &str,
    title: &str,
    poster: &str,
    category: &str,
) -> Result<Value, String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let payload = json!({
        "action": "add",
        "link": link.trim(),
        "title": title.trim(),
        "poster": poster.trim(),
        "category": category.trim(),
        "save_to_db": true
    });
    let resp = http
        .post(&endpoint)
        .json(&payload)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("MatriX add failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX add JSON: {e}"))?;
    Ok(matrix_item_to_media_row(val))
}

pub async fn remove_torrent(http: &Client, base_url: &str, hash: &str) -> Result<(), String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "rem", "hash": hash.trim() }))
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("MatriX remove failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX returned HTTP {}", resp.status()));
    }
    Ok(())
}

pub fn build_stream_url(base_url: &str, hash: &str, file_index: usize) -> String {
    let clean = base_url.trim_end_matches('/');
    format!("{clean}/stream?link={}&index={}&play", hash.trim(), file_index.max(1))
}

pub fn matrix_item_to_media_row(item: Value) -> Value {
    let hash = item
        .get("hash")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_lowercase();
    let raw_title = item
        .get("title")
        .or_else(|| item.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("Без названия");
    let (clean, year_opt) = torrserver_core::clean_media_title(raw_title);
    let size_bytes = item.get("torrent_size").and_then(|v| v.as_u64()).unwrap_or(0);
    let size_gb = (size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
    let seeds = item
        .get("connected_seeders")
        .or_else(|| item.get("total_peers"))
        .or_else(|| item.get("seeders"))
        .or_else(|| item.get("seeds"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let peers = item
        .get("active_peers")
        .or_else(|| item.get("total_peers"))
        .or_else(|| item.get("peers"))
        .and_then(|v| v.as_u64())
        .unwrap_or(seeds);
    let poster_url = item
        .get("poster")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(|s| s.to_string());
    let raw_ts = item.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
    let date_ts_ms = if raw_ts <= 0 {
        chrono::Utc::now().timestamp_millis()
    } else if raw_ts > 10_000_000_000 {
        raw_ts
    } else {
        raw_ts.saturating_mul(1000)
    };
    let dl_bps = item.get("download_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let ul_bps = item.get("upload_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let loaded = item.get("loaded_size").and_then(|v| v.as_u64()).unwrap_or(0);
    let progress = if size_bytes > 0 {
        (((loaded as f64 / size_bytes as f64) * 1000.0).round() / 10.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let lower = raw_title.to_lowercase();
    let quality = if lower.contains("2160p") || lower.contains("4k") {
        "2160p"
    } else if lower.contains("1080p") {
        "1080p"
    } else if lower.contains("720p") {
        "720p"
    } else {
        "HD"
    };
    let hdr = if lower.contains("dv") || lower.contains("dolby vision") {
        "DV"
    } else if lower.contains("hdr") {
        "HDR10"
    } else {
        "SDR"
    };
    let files: Vec<String> = item
        .get("file_stats")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|f| f.get("path").and_then(|p| p.as_str()).map(String::from))
                .take(24)
                .collect()
        })
        .unwrap_or_default();
    let poster_code: String = clean
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();

    json!({
        "id": format!("mtx-{hash}"),
        "title": if clean.is_empty() { raw_title } else { clean.as_str() },
        "year": year_opt.unwrap_or(2025),
        "type": if lower.contains("s0") || lower.contains("сезон") { "Сериал" } else { "Фильм" },
        "raw_name": raw_title,
        "studio": "MatriX",
        "tracker": "TorrServer",
        "playlist": item.get("category").and_then(|v| v.as_str()).unwrap_or("Мой"),
        "quality": quality,
        "hdr": hdr,
        "kp": Value::Null,
        "imdb": Value::Null,
        "seeds": seeds,
        "leechers": peers.saturating_sub(seeds),
        "peers": peers,
        "size_gb": (size_gb * 100.0).round() / 100.0,
        "downloaded_gb": ((loaded as f64 / (1024.0 * 1024.0 * 1024.0)) * 100.0).round() / 100.0,
        "speed_dl_mb": ((dl_bps / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        "speed_ul_mb": ((ul_bps / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        "progress": progress,
        "ratio": 1.0,
        "eta": if progress >= 100.0 { "Готово" } else { "Поток" },
        "status": if seeds > 0 { "Раздача" } else { "В сети" },
        "date_ts": date_ts_ms,
        "in_lib": false,
        "watched": false,
        "resume": "00:00",
        "opens": 0,
        "poster_tint": "56, 189, 248",
        "poster_code": if poster_code.is_empty() { "AX".to_string() } else { poster_code },
        "poster_url": poster_url,
        "infohash": hash,
        "note": "",
        "files": files,
        "description": format!("Загружено напрямую из TorrServer MatriX ({hash})."),
    })
}

pub async fn get_torrent_info(http: &Client, base_url: &str, hash: &str) -> Result<Value, String> {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .json(&json!({ "action": "get", "hash": hash.trim() }))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("MatriX get info failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("MatriX returned HTTP {}", resp.status()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX JSON: {e}"))?;
    Ok(matrix_item_to_media_row(val))
}

pub async fn upload_torrent_file(
    http: &Client,
    base_url: &str,
    file_path: &std::path::Path,
    title: &str,
    category: &str,
) -> Result<Value, String> {
    let file_bytes = std::fs::read(file_path)
        .map_err(|e| format!("Не удалось прочитать .torrent файл: {e}"))?;
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("upload.torrent");
    let boundary = format!("----AsrXBoundary{}", chrono::Utc::now().timestamp_millis());
    let mut body: Vec<u8> = Vec::with_capacity(file_bytes.len() + 1024);
    let append_field = |buf: &mut Vec<u8>, name: &str, value: &str| {
        buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        buf.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
        );
    };
    append_field(&mut body, "save", "true");
    if !title.trim().is_empty() {
        append_field(&mut body, "title", title.trim());
    }
    if !category.trim().is_empty() {
        append_field(&mut body, "category", category.trim());
    }
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/x-bittorrent\r\n\r\n",
            file_name.replace('"', "_")
        )
        .as_bytes(),
    );
    body.extend_from_slice(&file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let endpoint = format!("{}/torrent/upload", base_url.trim_end_matches('/'));
    let resp = http
        .post(&endpoint)
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("MatriX upload failed: {e}"))?;
    if !resp.status().is_success() {
        let code = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("MatriX upload HTTP {code}: {}", text.trim()));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid MatriX upload JSON: {e}"))?;
    Ok(matrix_item_to_media_row(val))
}

async fn sample_matrix_totals(http: &Client, base_url: &str) -> (u64, u64, u64) {
    let endpoint = format!("{}/torrents", base_url.trim_end_matches('/'));
    let Ok(resp) = http
        .post(&endpoint)
        .json(&json!({ "action": "list" }))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    else {
        return (0, 0, 0);
    };
    if !resp.status().is_success() {
        return (0, 0, 0);
    }
    let Ok(val) = resp.json::<Value>().await else {
        return (0, 0, 0);
    };
    let Some(arr) = val.as_array() else {
        return (0, 0, 0);
    };
    let mut dl: u64 = 0;
    let mut ul: u64 = 0;
    let mut cache: u64 = 0;
    for item in arr {
        let d = item.get("download_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let u = item.get("upload_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let c = item
            .get("loaded_size")
            .or_else(|| item.get("preload_size"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        dl = dl.saturating_add(d.max(0.0) as u64);
        ul = ul.saturating_add(u.max(0.0) as u64);
        cache = cache.saturating_add(c);
    }
    (dl, ul, cache)
}

pub async fn sample_telemetry(backend: &BackendState) -> LiveTelemetryPayload {
    let url = backend.matrix_url.read().await.clone();
    let probe = probe_matrix(&backend.http, &url).await;
    let (mtx_dl, mtx_ul, mtx_cache) = if probe.online {
        sample_matrix_totals(&backend.http, &url).await
    } else {
        (0, 0, 0)
    };
    let rq_totals = crate::backend::rqbit_client::get_rqbit_stats_totals(&backend.http).await;

    let (cpu_pct, ram_mb) = {
        if let Ok(mut sys) = backend.sys.lock() {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            let cpu = sys.global_cpu_usage();
            let pid_mem = sysinfo::get_current_pid()
                .ok()
                .and_then(|pid| {
                    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
                    sys.process(pid).map(|p| p.memory() / (1024 * 1024))
                })
                .unwrap_or_else(|| (sys.used_memory() / (1024 * 1024)).min(4096));
            (cpu.clamp(0.0, 100.0), pid_mem)
        } else {
            (0.0, 0)
        }
    };

    let free_disk_gb = {
        if let Ok(mut disks) = backend.disks.lock() {
            disks.refresh(true);
            let target_path = std::fs::canonicalize(&backend.userdata_dir)
                .unwrap_or_else(|_| backend.userdata_dir.clone());
            let matched = disks
                .list()
                .iter()
                .filter(|d| target_path.starts_with(d.mount_point()))
                .max_by_key(|d| d.mount_point().as_os_str().len())
                .map(|d| d.available_space());
            matched
                .or_else(|| disks.list().iter().map(|d| d.available_space()).max())
                .map(|b| (b as f64) / (1024.0 * 1024.0 * 1024.0))
                .unwrap_or(0.0)
        } else {
            0.0
        }
    };

    let tor_on = backend.process_mgr.is_running("tor");
    let awg_on = backend.process_mgr.is_running("wireproxy");
    let webdav_rev = backend
        .db
        .list_playlists_state()
        .map(|s| s.playlists.iter().map(|p| p.revision as u64).sum())
        .unwrap_or(0);

    LiveTelemetryPayload {
        online: probe.online,
        server_url: probe.url,
        dl_bps: mtx_dl.saturating_add(rq_totals.dl_bps),
        ul_bps: mtx_ul.saturating_add(rq_totals.ul_bps),
        cache_bytes: mtx_cache,
        ping_ms: probe.ping_ms,
        cpu_pct: (cpu_pct * 10.0).round() / 10.0,
        ram_mb,
        awg_mode: if awg_on { "on" } else { "off" }.to_string(),
        tor_on,
        webdav_rev,
        active_torrents: probe.active_torrents,
        offline_count: rq_totals.count,
        free_disk_gb: (free_disk_gb * 10.0).round() / 10.0,
    }
}

pub fn spawn_telemetry_loop(app: AppHandle, backend: std::sync::Arc<BackendState>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(1500));
        loop {
            interval.tick().await;
            let payload = sample_telemetry(&backend).await;
            let _ = app.emit("asrx://telemetry", &payload);
        }
    });
}
