//! Async download queue runner for LibreGet (`yt-dlp` & `gallery-dl` + `ffmpeg` merge).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::Utc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::backend::activity::emit_activity;
use crate::backend::libreget_probe::resolve_libreget_proxy_for_url;
use crate::backend::libreget_runner_args::{
    build_runner_args, detect_tool_for_req, parse_ytdlp_progress_line,
};
use crate::backend::libreget_types::{
    domain_from_url, find_cookie_file_for_url, load_libreget_config, resolve_libreget_save_dir,
    resolve_libreget_target_subdir, write_domain_cookies_txt, LibreGetDownloadRequest, LibreGetTask,
};
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::BackendState;

pub struct LibreGetRunnerState {
    active_cancels: Mutex<HashMap<String, (u32, oneshot::Sender<()>)>>,
}

impl Default for LibreGetRunnerState {
    fn default() -> Self {
        Self {
            active_cancels: Mutex::new(HashMap::new()),
        }
    }
}

impl LibreGetRunnerState {
    fn register(&self, id: &str, pid: u32, tx: oneshot::Sender<()>) {
        if let Ok(mut guard) = self.active_cancels.lock() {
            guard.insert(id.to_string(), (pid, tx));
        }
    }

    fn unregister(&self, id: &str) {
        if let Ok(mut guard) = self.active_cancels.lock() {
            guard.remove(id);
        }
    }

    pub(crate) fn register_android(&self, id: &str, tx: oneshot::Sender<()>) {
        self.register(id, 0, tx);
    }

    pub(crate) fn unregister_android(&self, id: &str) {
        self.unregister(id);
    }

    pub fn cancel_task(&self, id: &str) -> bool {
        let entry = self.active_cancels.lock().ok().and_then(|mut g| g.remove(id));
        let Some((pid, tx)) = entry else {
            return false;
        };
        let _ = tx.send(());
        kill_process_tree(pid);
        true
    }
}

fn kill_process_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

pub fn spawn_libreget_download(
    app: AppHandle,
    backend: std::sync::Arc<BackendState>,
    req: LibreGetDownloadRequest,
) -> Result<LibreGetTask, String> {
    let url = req.url.trim().to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Поддерживаются только http:// и https:// ссылки".to_string());
    }

    let cfg = load_libreget_config(&backend.userdata_dir);
    let dom = domain_from_url(&url);
    if req.cookies_netscape.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
        || req.cookies_header.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
    {
        let _ = write_domain_cookies_txt(
            &backend.userdata_dir,
            &dom,
            req.cookies_netscape.as_deref(),
            req.cookies_header.as_deref(),
        );
    }

    let tool = detect_tool_for_req(&backend.userdata_dir, &url, &req);
    let quality = req
        .quality
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| cfg.default_quality.clone());

    if cfg.dedup_archive {
        if let Some(existing) = backend.db.libreget_has_archive(&url) {
            if Path::new(&existing).is_file() {
                let mut dup_task = LibreGetTask {
                    id: format!("lg_{}", Utc::now().timestamp_millis()),
                    url,
                    tool,
                    title: req.title.unwrap_or_else(|| "Уже скачано".to_string()),
                    extractor: req.extractor.unwrap_or_else(|| dom.clone()),
                    quality,
                    ext: Path::new(&existing)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_string(),
                    status: "done".to_string(),
                    progress_pct: 100.0,
                    speed_text: "Архив".to_string(),
                    eta_text: "00:00".to_string(),
                    size_bytes: std::fs::metadata(&existing).map(|m| m.len()).unwrap_or(0),
                    downloaded_bytes: std::fs::metadata(&existing).map(|m| m.len()).unwrap_or(0),
                    file_path: existing,
                    output_dir: String::new(),
                    thumb_url: req.thumb_url.unwrap_or_default(),
                    cookie_domain: dom,
                    error_msg: String::new(),
                    created_at: Utc::now().timestamp(),
                    finished_at: Utc::now().timestamp(),
                };
                dup_task.output_dir = Path::new(&dup_task.file_path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                let _ = backend.db.libreget_upsert_task(&dup_task);
                let _ = app.emit("asrx://libreget-progress", &dup_task);
                return Ok(dup_task);
            }
        }
    }

    let base_dir = resolve_libreget_save_dir(&backend.userdata_dir, &cfg);
    let target_dir = resolve_libreget_target_subdir(&base_dir, &cfg, &tool, &quality);
    let now = Utc::now().timestamp();
    static LG_TASK_SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = LG_TASK_SEQ.fetch_add(1, Ordering::Relaxed);
    let task_id = format!("lg_{}_{seq}", Utc::now().timestamp_millis());
    let title = req
        .title
        .clone()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Загрузка ({dom})"));

    let task = LibreGetTask {
        id: task_id,
        url,
        tool,
        title,
        extractor: req.extractor.clone().unwrap_or_else(|| dom.clone()),
        quality,
        ext: String::new(),
        status: "downloading".to_string(),
        progress_pct: 0.0,
        speed_text: String::new(),
        eta_text: String::new(),
        size_bytes: 0,
        downloaded_bytes: 0,
        file_path: String::new(),
        output_dir: target_dir.to_string_lossy().to_string(),
        thumb_url: req.thumb_url.clone().unwrap_or_default(),
        cookie_domain: dom,
        error_msg: String::new(),
        created_at: now,
        finished_at: 0,
    };

    backend.db.libreget_upsert_task(&task)?;
    let _ = app.emit("asrx://libreget-progress", &task);

    let embed_subs = req.embed_subs.unwrap_or(cfg.embed_subs);
    let format_id = req.format_id.clone();
    let referer = req.referer.clone();
    let ua = req.user_agent.clone();
    let mut initial_task = task.clone();

    tauri::async_runtime::spawn(async move {
        run_task_worker(
            app,
            backend,
            &mut initial_task,
            target_dir,
            format_id,
            embed_subs,
            referer,
            ua,
        )
        .await;
    });

    Ok(task)
}

#[allow(clippy::too_many_arguments)]
async fn run_task_worker(
    app: AppHandle,
    backend: std::sync::Arc<BackendState>,
    task: &mut LibreGetTask,
    target_dir: PathBuf,
    format_id: Option<String>,
    embed_subs: bool,
    referer: Option<String>,
    user_agent: Option<String>,
) {
    if cfg!(target_os = "android") {
        crate::platform::android_tools::run_android_libreget_task(
            app, backend, task, target_dir, format_id, embed_subs, referer, user_agent,
        )
        .await;
        return;
    }

    let cfg = load_libreget_config(&backend.userdata_dir);
    let yt_names = if cfg!(target_os = "windows") { &["yt-dlp.exe"][..] } else { &["yt-dlp"][..] };
    let gdl_names = if cfg!(target_os = "windows") { &["gallery-dl.exe"][..] } else { &["gallery-dl"][..] };
    let ff_names = if cfg!(target_os = "windows") { &["ffmpeg.exe"][..] } else { &["ffmpeg"][..] };

    let bin = if task.tool == "gallerydl" {
        find_binary_on_disk(&backend.userdata_dir, gdl_names)
            .or_else(|| find_binary_on_disk(&backend.userdata_dir, yt_names))
    } else {
        find_binary_on_disk(&backend.userdata_dir, yt_names)
            .or_else(|| find_binary_on_disk(&backend.userdata_dir, gdl_names))
    };

    let Some((bin_path, _)) = bin else {
        task.status = "error".to_string();
        task.error_msg = "Не найден yt-dlp / gallery-dl. Нажмите «Установить».".to_string();
        let _ = backend.db.libreget_upsert_task(task);
        let _ = app.emit("asrx://libreget-progress", &*task);
        return;
    };

    let is_gdl = bin_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase().contains("gallery-dl"))
        .unwrap_or(false);
    if is_gdl {
        task.tool = "gallerydl".to_string();
    }

    let proxy = resolve_libreget_proxy_for_url(&backend, &task.url);
    let cookies = find_cookie_file_for_url(&backend.userdata_dir, &task.url);
    let ffmpeg_bin = find_binary_on_disk(&backend.userdata_dir, ff_names).map(|(p, _)| p);
    let args = build_runner_args(
        is_gdl,
        &target_dir,
        task,
        &cfg,
        format_id.as_deref(),
        embed_subs,
        ffmpeg_bin.as_ref(),
        proxy.as_deref(),
        cookies.as_ref(),
        referer.as_deref(),
        user_agent.as_deref(),
    );

    let mut cmd = Command::new(&bin_path);
    cmd.args(&args)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            task.status = "error".to_string();
            task.error_msg = format!("Ошибка запуска {}: {e}", bin_path.display());
            let _ = backend.db.libreget_upsert_task(task);
            let _ = app.emit("asrx://libreget-progress", &*task);
            return;
        }
    };

    let pid = child.id().unwrap_or(0);
    if pid > 0 {
        crate::platform::process_guard::assign_pid(pid, true);
    }
    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    backend.libreget_runner.register(&task.id, pid, cancel_tx);

    let (line_tx, mut line_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    if let Some(out) = child.stdout.take() {
        let tx = line_tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let _ = tx.send(l);
            }
        });
    }
    if let Some(err) = child.stderr.take() {
        let tx = line_tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let _ = tx.send(l);
            }
        });
    }
    drop(line_tx);

    let mut cancelled = false;
    let mut last_emit = Instant::now();
    let mut last_err_line = String::new();
    let mut gdl_files = 0usize;

    loop {
        tokio::select! {
            _ = &mut cancel_rx => {
                cancelled = true;
                let _ = child.kill().await;
                break;
            }
            maybe_line = line_rx.recv() => {
                let Some(line) = maybe_line else { break; };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(meta_title) = trimmed.strip_prefix("ASRX_META_TITLE:") {
                    let clean = meta_title.trim();
                    if !clean.is_empty() { task.title = clean.to_string(); }
                } else if let Some(fp) = trimmed.strip_prefix("ASRX_FINAL_FILE:") {
                    let clean = fp.trim();
                    if !clean.is_empty() {
                        task.file_path = clean.to_string();
                        if let Some(ext) = Path::new(clean).extension().and_then(|e| e.to_str()) {
                            task.ext = ext.to_string();
                        }
                    }
                } else if let Some((pct, speed, eta)) = parse_ytdlp_progress_line(trimmed) {
                    task.progress_pct = pct;
                    if !speed.is_empty() { task.speed_text = speed; }
                    if !eta.is_empty() { task.eta_text = eta; }
                } else if is_gdl {
                    let cand = Path::new(trimmed.trim_start_matches("# "));
                    if cand.is_file() {
                        gdl_files += 1;
                        task.file_path = cand.to_string_lossy().to_string();
                        task.progress_pct = (task.progress_pct + 15.0).min(95.0);
                        task.speed_text = format!("{gdl_files} файл.");
                    } else if trimmed.starts_with('[') && (trimmed.contains("error") || trimmed.contains("Error")) {
                        last_err_line = trimmed.to_string();
                    }
                } else if trimmed.starts_with("ERROR:") {
                    last_err_line = trimmed.trim_start_matches("ERROR:").trim().to_string();
                }

                if last_emit.elapsed() >= Duration::from_millis(160) {
                    last_emit = Instant::now();
                    let _ = backend.db.libreget_upsert_task(task);
                    let _ = app.emit("asrx://libreget-progress", &*task);
                }
            }
        }
    }

    let status_res = child.wait().await;
    backend.libreget_runner.unregister(&task.id);

    if cancelled {
        task.status = "paused".to_string();
        task.speed_text.clear();
        task.eta_text.clear();
        let _ = backend.db.libreget_upsert_task(task);
        let _ = app.emit("asrx://libreget-progress", &*task);
        return;
    }

    if status_res.map(|s| s.success()).unwrap_or(false) {
        task.status = "done".to_string();
        task.progress_pct = 100.0;
        task.speed_text.clear();
        task.eta_text = "Готово".to_string();
        task.finished_at = Utc::now().timestamp();
        if !task.file_path.is_empty() {
            if let Ok(meta) = std::fs::metadata(Path::new(&task.file_path)) {
                task.size_bytes = meta.len();
                task.downloaded_bytes = meta.len();
            }
            if is_gdl && gdl_files > 1 {
                task.speed_text = format!("{gdl_files} файлов");
            }
            backend.db.libreget_record_archive(&task.url, &task.title, &task.file_path);
        } else if is_gdl {
            task.file_path = target_dir.to_string_lossy().to_string();
            task.ext = "gallery".to_string();
        }
        emit_activity(
            &app, &backend.userdata_dir, "LibreGet", "ok",
            "Загрузка завершена", &task.title, &task.tool, 180, None,
        );
    } else {
        task.status = "error".to_string();
        task.speed_text.clear();
        task.eta_text.clear();
        task.error_msg = if last_err_line.is_empty() {
            "Ошибка скачивания (проверьте ссылку, прокси или cookies)".to_string()
        } else {
            last_err_line
        };
        emit_activity(
            &app,
            &backend.userdata_dir,
            "LibreGet",
            "error",
            "Ошибка загрузки",
            &format!("{}: {} · dir={}", task.title, task.error_msg, target_dir.display()),
            &task.tool,
            0,
            None,
        );
    }

    let _ = backend.db.libreget_upsert_task(task);
    let _ = app.emit("asrx://libreget-progress", &*task);
}
