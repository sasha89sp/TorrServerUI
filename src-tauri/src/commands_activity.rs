//! Tauri IPC commands for the unified 10,000-event monitor, sidecar log tails, and single-file export.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::backend::activity::{
    emit_client_activity, get_activity_ring, read_log_source_lines, write_unified_log_bundle,
    ClientActivityPayload, TauriActivityEvent,
};
use crate::backend::diagnostics::{collect_diagnostics_snapshot, run_system_self_check};
use crate::backend::screenshot::{
    capture_and_record_screenshot, copy_session_screenshots_to_clipboard,
    list_session_screenshots, read_screenshot_data_url_safe, ScreenshotContext,
    ScreenshotCopyResult, SessionScreenshotMeta,
};
use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize)]
pub struct UnifiedLogExportResult {
    pub path: String,
    pub events_count: usize,
    pub size_bytes: u64,
}

#[tauri::command]
pub fn record_ui_activity(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    payload: ClientActivityPayload,
) -> TauriActivityEvent {
    emit_client_activity(&app, &backend.userdata_dir, payload)
}

#[tauri::command]
pub fn read_log_source_tail(
    backend: State<'_, Arc<BackendState>>,
    source: String,
    max_lines: Option<usize>,
) -> Vec<String> {
    read_log_source_lines(&backend.userdata_dir, &source, max_lines.unwrap_or(250))
}

#[tauri::command]
pub async fn export_unified_log_bundle(
    backend: State<'_, Arc<BackendState>>,
) -> Result<UnifiedLogExportResult, String> {
    let snap = collect_diagnostics_snapshot(&backend).await;
    let checks = run_system_self_check(&backend).await;
    let passport = crate::backend::diagnostics_watch::build_session_passport_text(&backend);
    let mut header = format!(
        "{passport}\nCPU total: {:.1}% (UI {:.1}%) | RAM total WS: {:.1} MB (Private: {:?}) | Free disk: {:.1} GB\nMatriX: {} ({} ms, RAM {:.1} MB, cache {:.1} MB) | rqbit: {} ({} torrents)\n",
        snap.total_cpu_pct,
        snap.ui_cpu_pct,
        snap.total_ram_mb,
        snap.total_private_ram_mb,
        snap.free_disk_gb,
        if snap.matrix_online { "online" } else { "offline" },
        snap.matrix_ping_ms,
        snap.matrix_ram_mb,
        snap.matrix_cache_mb,
        if snap.rqbit_online { "online" } else { "offline" },
        snap.rqbit_count,
    );
    if !checks.is_empty() {
        header.push_str("Self-check:\n");
        for c in checks {
            header.push_str(&format!("  [{}] {}: {}\n", c.status, c.label, c.detail));
        }
    }
    let events = get_activity_ring();
    let ud = backend.userdata_dir.clone();
    let (path, events_count, size_bytes) =
        tokio::task::spawn_blocking(move || write_unified_log_bundle(&ud, &events, &header))
            .await
            .map_err(|e| e.to_string())??;
    Ok(UnifiedLogExportResult {
        path,
        events_count,
        size_bytes,
    })
}

#[tauri::command]
pub async fn capture_monitor_screenshot(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    context: Option<ScreenshotContext>,
) -> Result<SessionScreenshotMeta, String> {
    let ud = backend.userdata_dir.clone();
    let ctx = context.unwrap_or_default();
    let app_c = app.clone();
    tokio::task::spawn_blocking(move || capture_and_record_screenshot(&app_c, &ud, ctx))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn list_session_screenshots_cmd(since_ms: Option<i64>) -> Vec<SessionScreenshotMeta> {
    list_session_screenshots(since_ms)
}

#[tauri::command]
pub async fn copy_session_screenshots_clipboard(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    since_ms: Option<i64>,
) -> Result<ScreenshotCopyResult, String> {
    let ud = backend.userdata_dir.clone();
    let app_c = app.clone();
    tokio::task::spawn_blocking(move || copy_session_screenshots_to_clipboard(&app_c, &ud, since_ms))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn read_screenshot_data_url(
    backend: State<'_, Arc<BackendState>>,
    file_path: String,
) -> Result<String, String> {
    read_screenshot_data_url_safe(&backend.userdata_dir, &file_path)
}

#[tauri::command]
pub async fn get_session_passport(backend: State<'_, Arc<BackendState>>) -> Result<String, String> {
    let b = backend.inner().clone();
    tokio::task::spawn_blocking(move || crate::backend::diagnostics_watch::build_session_passport_text(&b))
        .await
        .map_err(|e| e.to_string())
}
