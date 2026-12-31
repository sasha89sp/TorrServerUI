//! Lightweight HTTP REST client for the built-in `rqbit` sidecar daemon (`127.0.0.1:3030`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const DEFAULT_RQBIT_ADDR: &str = "http://127.0.0.1:3030";

#[derive(Debug, Clone, Default)]
pub struct RqbitTotals {
    pub online: bool,
    pub count: usize,
    pub dl_bps: u64,
    pub ul_bps: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RqbitTorrentDetail {
    pub id: u64,
    pub name: String,
    pub output_folder: String,
    pub files: Vec<String>,
    pub file_lengths: Vec<u64>,
    pub finished: bool,
}

pub async fn probe_rqbit(http: &Client) -> bool {
    let tcp_ok = tokio::time::timeout(
        Duration::from_millis(120),
        tokio::net::TcpStream::connect("127.0.0.1:3030"),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false);
    if !tcp_ok {
        return false;
    }
    http.get(format!("{DEFAULT_RQBIT_ADDR}/torrents"))
        .timeout(Duration::from_millis(800))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

pub async fn get_rqbit_torrent_detail(
    http: &Client,
    id_or_hash: &str,
) -> Result<RqbitTorrentDetail, String> {
    let id = id_or_hash.trim();
    let resp = http
        .get(format!("{DEFAULT_RQBIT_ADDR}/torrents/{id}"))
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map_err(|e| format!("rqbit detail request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("rqbit /torrents/{id} HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Некорректный JSON деталей rqbit: {e}"))?;
    let output_folder = body
        .get("output_folder")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let name = body
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Загрузка rqbit")
        .to_string();
    let mut files = Vec::new();
    let mut file_lengths = Vec::new();
    if let Some(arr) = body.get("files").and_then(|v| v.as_array()) {
        for f in arr {
            if let Some(fname) = f.get("name").and_then(|v| v.as_str()) {
                files.push(fname.to_string());
                file_lengths.push(f.get("length").and_then(|v| v.as_u64()).unwrap_or(0));
            }
        }
    }
    let finished = body
        .get("stats")
        .and_then(|s| s.get("finished"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok(RqbitTorrentDetail {
        id: body.get("id").and_then(|v| v.as_u64()).unwrap_or(0),
        name,
        output_folder,
        files,
        file_lengths,
        finished,
    })
}

pub fn resolve_rqbit_local_file(
    detail: &RqbitTorrentDetail,
    file_index: usize,
) -> Option<PathBuf> {
    if detail.output_folder.trim().is_empty() {
        return None;
    }
    let rel = detail.files.get(file_index).or_else(|| detail.files.first())?;
    let candidate = Path::new(&detail.output_folder).join(rel);
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub async fn get_rqbit_stats_totals(http: &Client) -> RqbitTotals {
    let Ok(resp) = http
        .get(format!("{DEFAULT_RQBIT_ADDR}/torrents"))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    else {
        return RqbitTotals::default();
    };
    if !resp.status().is_success() {
        return RqbitTotals::default();
    }
    let Ok(body) = resp.json::<Value>().await else {
        return RqbitTotals::default();
    };
    let arr = body
        .get("torrents")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut totals = RqbitTotals {
        online: true,
        count: arr.len(),
        dl_bps: 0,
        ul_bps: 0,
    };
    for item in arr.iter().take(20) {
        let id_num = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Ok(r) = http
            .get(format!("{DEFAULT_RQBIT_ADDR}/torrents/{id_num}/stats/v1"))
            .timeout(Duration::from_secs(1))
            .send()
            .await
        {
            if let Ok(st) = r.json::<Value>().await {
                let dl_mbps = st
                    .get("live")
                    .and_then(|l| l.get("download_speed"))
                    .and_then(|s| s.get("mbps"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let ul_mbps = st
                    .get("live")
                    .and_then(|l| l.get("upload_speed"))
                    .and_then(|s| s.get("mbps"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                totals.dl_bps = totals.dl_bps.saturating_add((dl_mbps * 125_000.0).max(0.0) as u64);
                totals.ul_bps = totals.ul_bps.saturating_add((ul_mbps * 125_000.0).max(0.0) as u64);
            }
        }
    }
    totals
}

pub async fn list_rqbit_torrents(http: &Client) -> Result<Vec<Value>, String> {
    let resp = http
        .get(format!("{DEFAULT_RQBIT_ADDR}/torrents"))
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map_err(|e| format!("rqbit недоступен ({DEFAULT_RQBIT_ADDR}): {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("rqbit /torrents HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Некорректный JSON от rqbit: {e}"))?;
    let arr = body
        .get("torrents")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let id_num = item.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
        let info_hash = item
            .get("info_hash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Загрузка rqbit");
        let (clean, year_opt) = torrserver_core::clean_media_title(name);
        let detail_opt = get_rqbit_torrent_detail(http, &id_num.to_string()).await.ok();
        let output_folder = detail_opt
            .as_ref()
            .map(|d| d.output_folder.clone())
            .unwrap_or_default();
        let files = detail_opt
            .as_ref()
            .map(|d| d.files.iter().take(48).cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let stats = http
            .get(format!("{DEFAULT_RQBIT_ADDR}/torrents/{id_num}/stats/v1"))
            .timeout(Duration::from_secs(2))
            .send()
            .await
            .ok();
        let st_json: Value = match stats {
            Some(r) if r.status().is_success() => r.json().await.unwrap_or_else(|_| json!({})),
            _ => json!({}),
        };
        let state_str = st_json
            .get("state")
            .and_then(|v| v.as_str())
            .unwrap_or("initializing");
        let total = st_json.get("total_bytes").and_then(|v| v.as_u64()).unwrap_or(0);
        let progress_bytes = st_json
            .get("progress_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let uploaded_bytes = st_json
            .get("uploaded_bytes")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let finished = st_json
            .get("finished")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let live = st_json.get("live");
        let dl_mb = live
            .and_then(|l| l.get("download_speed"))
            .and_then(|s| s.get("mbps"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let ul_mb = live
            .and_then(|l| l.get("upload_speed"))
            .and_then(|s| s.get("mbps"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let peers_seen = live
            .and_then(|l| l.get("snapshot"))
            .and_then(|s| s.get("peer_stats"))
            .and_then(|p| p.get("live"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        let progress_pct = if finished {
            100.0
        } else if total > 0 {
            (((progress_bytes as f64 / total as f64) * 1000.0).round() / 10.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let audio_files = files
            .iter()
            .filter(|f| {
                let fl = f.to_lowercase();
                fl.ends_with(".flac")
                    || fl.ends_with(".mp3")
                    || fl.ends_with(".wav")
                    || fl.ends_with(".m4a")
                    || fl.ends_with(".ogg")
                    || fl.ends_with(".opus")
                    || fl.ends_with(".ape")
                    || fl.ends_with(".wv")
            })
            .count();
        let video_files = files
            .iter()
            .filter(|f| {
                let fl = f.to_lowercase();
                fl.ends_with(".mkv")
                    || fl.ends_with(".mp4")
                    || fl.ends_with(".avi")
                    || fl.ends_with(".mov")
                    || fl.ends_with(".ts")
                    || fl.ends_with(".m2ts")
                    || fl.ends_with(".webm")
            })
            .count();
        let lower = name.to_lowercase();
        let media_type = if audio_files > 0 && video_files == 0 {
            if audio_files >= 2 { "Альбом" } else { "Трек" }
        } else if lower.contains("s0") || lower.contains("сезон") || lower.contains("серии") {
            "Сериал"
        } else {
            "Фильм"
        };
        let status_label = match state_str {
            "paused" if finished => "Офлайн",
            "paused" => "Пауза",
            "error" => "Ошибка",
            _ if finished && ul_mb > 0.01 => "Раздаётся",
            _ if finished => "Офлайн",
            _ => "Загрузка",
        };
        let poster_code: String = clean
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let quality = if media_type == "Альбом" || media_type == "Трек" {
            if files.iter().any(|f| f.to_lowercase().ends_with(".flac")) {
                "FLAC"
            } else {
                "MP3"
            }
        } else if lower.contains("2160p") || lower.contains("4k") {
            "2160p"
        } else if lower.contains("1080p") {
            "1080p"
        } else if lower.contains("720p") {
            "720p"
        } else {
            "HD"
        };
        let ratio = if progress_bytes > 0 {
            ((uploaded_bytes as f64 / progress_bytes as f64) * 100.0).round() / 100.0
        } else {
            0.0
        };

        out.push(json!({
            "id": format!("rq-{id_num}"),
            "rqbit_id": id_num,
            "output_folder": output_folder,
            "title": if clean.is_empty() { name } else { clean.as_str() },
            "year": year_opt.unwrap_or(0),
            "type": media_type,
            "raw_name": name,
            "studio": "rqbit",
            "tracker": "rqbit",
            "playlist": "Офлайн",
            "quality": quality,
            "hdr": if lower.contains("dv") { "DV" } else if lower.contains("hdr") { "HDR10" } else { "SDR" },
            "kp": Value::Null,
            "imdb": Value::Null,
            "seeds": peers_seen,
            "leechers": 0,
            "peers": peers_seen,
            "size_gb": ((total as f64 / 1_073_741_824.0) * 100.0).round() / 100.0,
            "downloaded_gb": ((progress_bytes as f64 / 1_073_741_824.0) * 100.0).round() / 100.0,
            "speed_dl_mb": ((dl_mb * 125_000.0 / 1_048_576.0) * 10.0).round() / 10.0,
            "speed_ul_mb": ((ul_mb * 125_000.0 / 1_048_576.0) * 10.0).round() / 10.0,
            "progress": progress_pct,
            "ratio": ratio,
            "eta": if finished { "Готово" } else { "rqbit" },
            "status": status_label,
            "paused": state_str == "paused",
            "date_ts": chrono::Utc::now().timestamp_millis(),
            "in_lib": false,
            "watched": false,
            "resume": "—",
            "opens": 0,
            "poster_tint": "52, 211, 153",
            "poster_code": if poster_code.is_empty() { "RQ".to_string() } else { poster_code },
            "infohash": if info_hash.is_empty() { format!("rq-{id_num}") } else { info_hash },
            "note": "",
            "files": files,
            "description": format!("Офлайн-загрузчик rqbit (ID #{id_num})"),
        }));
    }
    Ok(out)
}

pub async fn add_rqbit_torrent(http: &Client, link: &str) -> Result<Value, String> {
    let trimmed = link.trim();
    if trimmed.is_empty() {
        return Err("Пустая ссылка для rqbit".to_string());
    }
    let resp = http
        .post(format!("{DEFAULT_RQBIT_ADDR}/torrents?overwrite=true"))
        .header("content-type", "text/plain")
        .body(trimmed.to_string())
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Ошибка добавления в rqbit: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("rqbit HTTP {status}: {}", text.trim()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Некорректный ответ rqbit: {e}"))
}

pub async fn upload_rqbit_torrent_file(http: &Client, file_path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(file_path)
        .map_err(|e| format!("Не удалось прочитать .torrent файл: {e}"))?;
    let resp = http
        .post(format!("{DEFAULT_RQBIT_ADDR}/torrents?overwrite=true"))
        .header("content-type", "application/x-bittorrent")
        .body(bytes)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Ошибка загрузки .torrent в rqbit: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("rqbit HTTP {status}: {}", text.trim()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Некорректный ответ rqbit: {e}"))
}

pub async fn control_rqbit_torrent(
    http: &Client,
    id_or_hash: &str,
    action: &str,
) -> Result<(), String> {
    let id = id_or_hash.trim();
    let endpoint = match action {
        "pause" => format!("{DEFAULT_RQBIT_ADDR}/torrents/{id}/pause"),
        "start" => format!("{DEFAULT_RQBIT_ADDR}/torrents/{id}/start"),
        "delete" => format!("{DEFAULT_RQBIT_ADDR}/torrents/{id}/delete"),
        "forget" => format!("{DEFAULT_RQBIT_ADDR}/torrents/{id}/forget"),
        _ => return Err(format!("Неизвестное действие rqbit: {action}")),
    };
    let resp = http
        .post(endpoint)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("Ошибка команды rqbit {action}: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let body_short: String = body.trim().chars().take(120).collect();
        if status.as_u16() == 400 && matches!(action, "pause" | "start") {
            return Ok(());
        }
        return Err(if body_short.is_empty() {
            format!("rqbit {action} HTTP {status}")
        } else {
            format!("rqbit {action} HTTP {status}: {body_short}")
        });
    }
    Ok(())
}
