//! On-demand `MatriX` (TorrServer) auto-start helper.
//! Prevents `connection refused` errors in `add_matrix_torrent` and immediate `mpv` exit code 2
//! / dead VLC playback when `restore_last` left `MatriX` stopped at startup.

use std::time::{Duration, Instant};

use reqwest::Client;
use tauri::AppHandle;

use crate::backend::activity::emit_activity;
use crate::backend::BackendState;

fn extract_host_port(url: &str) -> Option<(String, u16)> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let port = parsed.port_or_known_default()?;
    Some((host, port))
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

/// Returns `true` when `target_url` points at a local loopback `MatriX` endpoint
/// (same host class and port as configured `matrix_base_url`).
pub fn is_local_matrix_url(target_url: &str, matrix_base_url: &str) -> bool {
    let Some((t_host, t_port)) = extract_host_port(target_url) else {
        return false;
    };
    let Some((m_host, m_port)) = extract_host_port(matrix_base_url) else {
        return false;
    };
    is_loopback_host(&m_host) && is_loopback_host(&t_host) && t_port == m_port
}

async fn is_matrix_echo_ready(http: &Client, base_url: &str) -> bool {
    let echo = format!("{}/echo", base_url.trim().trim_end_matches('/'));
    matches!(
        http.get(&echo).timeout(Duration::from_millis(650)).send().await,
        Ok(resp) if resp.status().is_success()
    )
}

/// Ensures a local loopback `MatriX` instance is running and answering `/echo`.
/// Returns `Ok(true)` if it had to start `MatriX` on demand, `Ok(false)` if already online
/// or if `matrix_url` is a remote server.
pub async fn ensure_matrix_running(
    app: &AppHandle,
    backend: &BackendState,
    reason: &str,
) -> Result<bool, String> {
    let matrix_url = backend.matrix_url.read().await.clone();
    let Some((m_host, _)) = extract_host_port(&matrix_url) else {
        return Ok(false);
    };
    if !is_loopback_host(&m_host) {
        return Ok(false);
    }
    if is_matrix_echo_ready(&backend.http, &matrix_url).await {
        return Ok(false);
    }
    let t0 = Instant::now();
    let started = backend.process_mgr.start(&backend.userdata_dir, "matrix")?;
    backend.matrix_skipped_at_boot.store(false, std::sync::atomic::Ordering::Release);
    emit_activity(
        app,
        &backend.userdata_dir,
        "MatriX",
        "ok",
        "Автозапуск MatriX по требованию",
        &format!("reason={reason} | pid={} | url={matrix_url}", started.pid),
        "MatriX",
        t0.elapsed().as_millis() as u64,
        None,
    );
    for _ in 0..24 {
        if is_matrix_echo_ready(&backend.http, &matrix_url).await {
            let ms = t0.elapsed().as_millis() as u64;
            emit_activity(
                app,
                &backend.userdata_dir,
                "MatriX",
                "ok",
                "MatriX готов",
                &format!("reason={reason} | pid={} | готов за {ms}мс", started.pid),
                "MatriX",
                ms,
                None,
            );
            return Ok(true);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let ms = t0.elapsed().as_millis() as u64;
    emit_activity(
        app,
        &backend.userdata_dir,
        "MatriX",
        "warn",
        "MatriX не ответил после автозапуска",
        &format!("reason={reason} | pid={} | ожидание={ms}мс | url={matrix_url}", started.pid),
        "MatriX",
        ms,
        None,
    );
    Err(format!("MatriX запущен (PID {}), но не ответил на {matrix_url}/echo за 6с", started.pid))
}
