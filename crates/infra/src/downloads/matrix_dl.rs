use reqwest::header::{HeaderValue, RANGE};
use reqwest::Client;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use torrserver_platform::free_disk_space_bytes;

#[derive(Debug, Clone)]
pub struct MatrixDownloadRequest {
    pub stream_url: String,
    pub basic_auth: Option<(String, String)>,
    pub target_path: PathBuf,
    pub expected_size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct MatrixProgressUpdate {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatrixDownloadOutcome {
    Completed { final_path: PathBuf, total_bytes: u64 },
    Paused { downloaded_bytes: u64 },
    Cancelled,
}

fn is_loopback_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("://127.0.0.1")
        || lower.contains("://localhost")
        || lower.contains("://[::1]")
}

async fn wait_for_flag_tick() {
    tokio::time::sleep(Duration::from_millis(200)).await;
}

/// Streams a single media file directly from local/remote TorrServer (`/stream/...`)
/// to `<target>.part` with HTTP `Range` resume, loopback proxy bypass,
/// pre-flight free disk space validation, responsive cancel/pause during MatriX preload,
/// optional live speed throttling, and atomic rename upon completion.
pub async fn download_via_matrix_http<F>(
    req: MatrixDownloadRequest,
    cancel_flag: Arc<AtomicBool>,
    pause_flag: Arc<AtomicBool>,
    speed_limit_mbps: Arc<AtomicU32>,
    mut on_progress: F,
) -> Result<MatrixDownloadOutcome, String>
where
    F: FnMut(MatrixProgressUpdate),
{
    if let Some(parent) = req.target_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Не удалось создать папку загрузок: {e}"))?;
    }

    let part_path = PathBuf::from(format!("{}.part", req.target_path.display()));
    let mut existing_bytes = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);

    // Pre-flight disk free-space validation (leave at least 64 MB safety headroom).
    let remaining_expected = req.expected_size_bytes.saturating_sub(existing_bytes);
    if remaining_expected > 0 {
        let free = free_disk_space_bytes(req.target_path.parent().unwrap_or(&req.target_path));
        if free > 0 && free < remaining_expected.saturating_add(64 * 1024 * 1024) {
            return Err(format!(
                "Недостаточно места на диске: требуется {:.2} ГБ, свободно {:.2} ГБ.",
                remaining_expected as f64 / 1_073_741_824.0,
                free as f64 / 1_073_741_824.0
            ));
        }
    }

    // Direct client: local TorrServer traffic MUST bypass system/VPN proxies.
    let mut client_builder = Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .user_agent("TorrServerUI-OfflineMatriX/1.1");
    if is_loopback_url(&req.stream_url) {
        client_builder = client_builder.no_proxy();
    }
    let client = client_builder
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    // Attempt request (retrying once from byte 0 if server rejects stale Range with 416).
    let mut resp = loop {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&part_path);
            return Ok(MatrixDownloadOutcome::Cancelled);
        }
        if pause_flag.load(Ordering::Relaxed) {
            return Ok(MatrixDownloadOutcome::Paused {
                downloaded_bytes: existing_bytes,
            });
        }

        let mut builder = client.get(&req.stream_url);
        if let Some((user, pass)) = &req.basic_auth {
            if !user.is_empty() || !pass.is_empty() {
                builder = builder.basic_auth(user, Some(pass));
            }
        }
        if existing_bytes > 0 {
            let range_val = format!("bytes={existing_bytes}-");
            if let Ok(hdr) = HeaderValue::from_str(&range_val) {
                builder = builder.header(RANGE, hdr);
            }
        }

        let send_started = Instant::now();
        let send_fut = builder.send();
        tokio::pin!(send_fut);

        let response = loop {
            tokio::select! {
                res = &mut send_fut => {
                    break res.map_err(|e| format!("Ошибка подключения к TorrServer: {e}"))?;
                }
                _ = wait_for_flag_tick() => {
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = fs::remove_file(&part_path);
                        return Ok(MatrixDownloadOutcome::Cancelled);
                    }
                    if pause_flag.load(Ordering::Relaxed) {
                        return Ok(MatrixDownloadOutcome::Paused {
                            downloaded_bytes: existing_bytes,
                        });
                    }
                    if send_started.elapsed() >= Duration::from_secs(60) {
                        return Err("Таймаут ожидания ответа от TorrServer (нет пиров или метаданных).".into());
                    }
                }
            }
        };

        let status = response.status();
        if status.as_u16() == 416 && existing_bytes > 0 {
            let _ = fs::remove_file(&part_path);
            existing_bytes = 0;
            continue;
        }
        if !status.is_success() && status.as_u16() != 206 {
            return Err(format!("TorrServer вернул HTTP {}", status.as_u16()));
        }
        break response;
    };

    let resuming = existing_bytes > 0 && resp.status().as_u16() == 206;
    let mut downloaded = if resuming { existing_bytes } else { 0 };
    let total_bytes = if let Some(cl) = resp.content_length() {
        if resuming {
            existing_bytes.saturating_add(cl)
        } else {
            cl
        }
    } else {
        req.expected_size_bytes
    };

    // Emit initial progress immediately upon headers so UI shows real total size right away.
    on_progress(MatrixProgressUpdate {
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.max(downloaded),
        speed_bps: 0,
    });

    let mut file = if resuming {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part_path)
            .map_err(|e| format!("Не удалось открыть .part для докачки: {e}"))?
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part_path)
            .map_err(|e| format!("Не удалось создать .part: {e}"))?
    };

    let mut window_started = Instant::now();
    let mut window_bytes = 0u64;
    let mut last_emit = Instant::now();

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            drop(resp);
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Ok(MatrixDownloadOutcome::Cancelled);
        }
        if pause_flag.load(Ordering::Relaxed) {
            let _ = file.flush();
            drop(resp);
            return Ok(MatrixDownloadOutcome::Paused {
                downloaded_bytes: downloaded,
            });
        }

        let chunk_wait_started = Instant::now();
        let next_chunk = {
            let chunk_fut = resp.chunk();
            tokio::pin!(chunk_fut);
            loop {
                tokio::select! {
                    res = &mut chunk_fut => {
                        break res.map_err(|e| format!("Сбой потока TorrServer: {e}"))?;
                    }
                    _ = wait_for_flag_tick() => {
                        if cancel_flag.load(Ordering::Relaxed) {
                            drop(file);
                            let _ = fs::remove_file(&part_path);
                            return Ok(MatrixDownloadOutcome::Cancelled);
                        }
                        if pause_flag.load(Ordering::Relaxed) {
                            let _ = file.flush();
                            return Ok(MatrixDownloadOutcome::Paused {
                                downloaded_bytes: downloaded,
                            });
                        }
                        if chunk_wait_started.elapsed() >= Duration::from_secs(45) {
                            let _ = file.flush();
                            return Err("Поток TorrServer остановился (нет данных 45 сек — проверьте сиды).".into());
                        }
                    }
                }
            }
        };

        let Some(chunk) = next_chunk else {
            break;
        };

        file.write_all(&chunk)
            .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
        let n = chunk.len() as u64;
        downloaded = downloaded.saturating_add(n);
        window_bytes = window_bytes.saturating_add(n);

        // Live speed limit pacing (MB/s -> bytes/sec).
        let limit_mb = speed_limit_mbps.load(Ordering::Relaxed) as u64;
        if limit_mb > 0 {
            let limit_bps = limit_mb.saturating_mul(1024 * 1024);
            let elapsed = window_started.elapsed().as_secs_f64().max(0.001);
            let expected_secs = window_bytes as f64 / limit_bps as f64;
            if expected_secs > elapsed {
                let sleep_ms = ((expected_secs - elapsed) * 1000.0).min(500.0) as u64;
                if sleep_ms > 5 {
                    tokio::time::sleep(Duration::from_millis(sleep_ms)).await;
                }
            }
        }

        if last_emit.elapsed() >= Duration::from_millis(350) {
            let secs = window_started.elapsed().as_secs_f64().max(0.1);
            let speed_bps = (window_bytes as f64 / secs) as u64;
            on_progress(MatrixProgressUpdate {
                downloaded_bytes: downloaded,
                total_bytes: total_bytes.max(downloaded),
                speed_bps,
            });
            window_started = Instant::now();
            window_bytes = 0;
            last_emit = Instant::now();
        }
    }

    if cancel_flag.load(Ordering::Relaxed) {
        drop(file);
        let _ = fs::remove_file(&part_path);
        return Ok(MatrixDownloadOutcome::Cancelled);
    }

    if downloaded == 0 {
        drop(file);
        let _ = fs::remove_file(&part_path);
        return Err("TorrServer закрыл поток с 0 Б (проверьте наличие сидов или метаданных).".into());
    }

    file.sync_all()
        .map_err(|e| format!("Не удалось сбросить буфер файла: {e}"))?;
    drop(file);

    if req.target_path.exists() {
        let _ = fs::remove_file(&req.target_path);
    }
    fs::rename(&part_path, &req.target_path)
        .map_err(|e| format!("Не удалось переименовать завершённый файл: {e}"))?;

    Ok(MatrixDownloadOutcome::Completed {
        final_path: req.target_path,
        total_bytes: total_bytes.max(downloaded),
    })
}
