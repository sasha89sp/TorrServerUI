//! Android embedded media tools adapter (`youtubedl-android`, bundled Python `gallery-dl`, `libffmpeg.so`).
//! Bridges LibreGet probe/search/queue, Hum/Music audio resolution, and Sidecar Hub checks to `LocalBridgeServer`.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::backend::activity::emit_activity;
use crate::backend::libreget_probe::{
    looks_like_gallery_url, parse_gallerydl_probe_json, parse_ytdlp_probe_json,
};
use crate::backend::libreget_runner_args::{build_runner_args, parse_ytdlp_progress_line};
use crate::backend::libreget_search::{parse_ytdlp_search_output, LibreGetSearchResult};
use crate::backend::libreget_types::{
    find_cookie_file_for_url, load_libreget_config, LibreGetProbeResult, LibreGetTask,
};
use crate::backend::sidecars::SidecarInfo;
use crate::backend::sidecars_update::ToolUpdateInfo;
use crate::backend::BackendState;
use crate::platform::android_bridge::bridge_call_json;

#[derive(Debug, Clone, Default)]
pub struct AndroidToolsState {
    pub ytdlp_ready: bool,
    pub ytdlp_version: String,
    pub ffmpeg_ready: bool,
    pub ffmpeg_path: String,
    pub gallerydl_ready: bool,
    pub python_path: String,
    pub init_error: String,
}

pub fn tools_info() -> AndroidToolsState {
    let Ok(v) = bridge_call_json("GET", "/tools/info", None, 6) else {
        return AndroidToolsState::default();
    };
    AndroidToolsState {
        ytdlp_ready: v.get("ytdlp_ready").and_then(Value::as_bool).unwrap_or(false),
        ytdlp_version: v.get("ytdlp_version").and_then(Value::as_str).unwrap_or("").to_string(),
        ffmpeg_ready: v.get("ffmpeg_ready").and_then(Value::as_bool).unwrap_or(false),
        ffmpeg_path: v.get("ffmpeg_path").and_then(Value::as_str).unwrap_or("").to_string(),
        gallerydl_ready: v.get("gallerydl_ready").and_then(Value::as_bool).unwrap_or(false),
        python_path: v.get("python_path").and_then(Value::as_str).unwrap_or("").to_string(),
        init_error: v.get("init_error").and_then(Value::as_str).unwrap_or("").to_string(),
    }
}

pub fn ytdlp_available() -> bool {
    tools_info().ytdlp_ready
}

pub fn gallerydl_available() -> bool {
    tools_info().gallerydl_ready
}

pub fn inspect_android_extra_sidecars() -> Vec<SidecarInfo> {
    let info = tools_info();
    let gdl_dir = std::env::var("ASRX_GALLERYDL_DIR").unwrap_or_default();
    vec![
        SidecarInfo {
            id: "ytdlp".to_string(),
            label: "Видео/Аудио yt-dlp".to_string(),
            binary_name: "youtubedl-android".to_string(),
            found: info.ytdlp_ready,
            source: if info.ytdlp_ready {
                if info.ytdlp_version.is_empty() {
                    "Android Runtime".to_string()
                } else {
                    format!("Android ({})", info.ytdlp_version)
                }
            } else if !info.init_error.is_empty() {
                format!("Ошибка: {}", info.init_error)
            } else {
                "Не инициализирован".to_string()
            },
            path: info.python_path.clone(),
            size_mb: 0.0,
        },
        SidecarInfo {
            id: "gallerydl".to_string(),
            label: "Галереи gallery-dl".to_string(),
            binary_name: "gallery_dl (Python)".to_string(),
            found: info.gallerydl_ready,
            source: if info.gallerydl_ready {
                "Bundled Python".to_string()
            } else {
                "Распаковка / недоступен".to_string()
            },
            path: gdl_dir,
            size_mb: 0.0,
        },
    ]
}

pub async fn check_android_tool_update(
    http: &reqwest::Client,
    tool_id: &str,
) -> Result<ToolUpdateInfo, String> {
    let info = tokio::task::spawn_blocking(tools_info)
        .await
        .map_err(|e| e.to_string())?;
    let (found, local_ver, path, source, api_url) = match tool_id {
        "ytdlp" => (
            info.ytdlp_ready,
            info.ytdlp_version,
            info.python_path,
            "Android (youtubedl-android)",
            "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
        ),
        "gallerydl" => (
            info.gallerydl_ready,
            "bundled".to_string(),
            std::env::var("ASRX_GALLERYDL_DIR").unwrap_or_default(),
            "Android (Bundled Python)",
            "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest",
        ),
        _ => return Err(format!("Неизвестный инструмент: {tool_id}")),
    };
    let mut latest_ver = String::new();
    if let Ok(resp) = http
        .get(api_url)
        .header("Accept", "application/json")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(tag) = v.get("tag_name").and_then(Value::as_str) {
                    latest_ver = tag.to_string();
                }
            }
        }
    }
    let lv = local_ver.trim().trim_start_matches(['v', 'V']);
    let rv = latest_ver.trim().trim_start_matches(['v', 'V']);
    let update_available = tool_id == "ytdlp" && found && !lv.is_empty() && !rv.is_empty() && lv != rv;
    let note = if !found {
        "Встроенный Android-модуль инициализируется или не найден".to_string()
    } else if tool_id == "gallerydl" {
        format!("Встроен в APK (последний релиз: {})", if latest_ver.is_empty() { "—" } else { &latest_ver })
    } else if update_available {
        format!("Доступно обновление yt-dlp: {local_ver} → {latest_ver}")
    } else {
        format!("Актуальная версия ({})", if local_ver.is_empty() { &latest_ver } else { &local_ver })
    };
    Ok(ToolUpdateInfo {
        tool_id: tool_id.to_string(),
        found,
        path,
        source: source.to_string(),
        local_version: local_ver,
        latest_version: latest_ver,
        update_available,
        note,
    })
}

pub async fn update_ytdlp_runtime() -> Result<String, String> {
    tokio::task::spawn_blocking(|| {
        let val = bridge_call_json(
            "POST",
            "/tools/ytdlp/update",
            Some(json!({ "channel": "STABLE" })),
            180,
        )?;
        if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
            let ver = val.get("version").and_then(Value::as_str).unwrap_or("");
            let st = val.get("status").and_then(Value::as_str).unwrap_or("DONE");
            Ok(format!("yt-dlp ({st}) · версия {ver}"))
        } else {
            Err(val
                .get("error")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("Не удалось обновить yt-dlp на Android")
                .to_string())
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

fn exec_tool_sync(route: &str, urls: Vec<String>, args: Vec<String>, timeout_secs: u64) -> Result<String, String> {
    let val = bridge_call_json(
        "POST",
        route,
        Some(json!({ "urls": urls, "args": args, "timeout_secs": timeout_secs })),
        timeout_secs + 10,
    )?;
    if val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        Ok(val.get("out").and_then(Value::as_str).unwrap_or("").to_string())
    } else {
        let err = val.get("err").and_then(Value::as_str).unwrap_or("").trim();
        let out = val.get("out").and_then(Value::as_str).unwrap_or("").trim();
        let msg = if !err.is_empty() { err } else if !out.is_empty() { out } else { "Ошибка выполнения инструмента" };
        Err(msg.lines().rfind(|l| !l.trim().is_empty()).unwrap_or(msg).trim().to_string())
    }
}

pub async fn probe_via_android_tools(
    userdata_dir: &Path,
    url: &str,
    preferred_tool: Option<&str>,
    proxy: Option<&str>,
    already_downloaded_path: Option<String>,
) -> Result<LibreGetProbeResult, String> {
    let prefer_gdl = preferred_tool == Some("gallerydl")
        || (preferred_tool != Some("ytdlp") && looks_like_gallery_url(url));
    let ck = find_cookie_file_for_url(userdata_dir, url).map(|p| p.to_string_lossy().to_string());
    let u = url.to_string();
    let px = proxy.map(ToString::to_string);

    let mut res = tokio::task::spawn_blocking(move || {
        let run_yt = || -> Result<LibreGetProbeResult, String> {
            let mut args = vec![
                "--dump-single-json".into(), "--flat-playlist".into(), "--no-warnings".into(), "--ignore-config".into(),
            ];
            if let Some(ref p) = px { args.extend(["--proxy".into(), p.clone()]); }
            if let Some(ref c) = ck { args.extend(["--cookies".into(), c.clone()]); }
            let out = exec_tool_sync("/tools/ytdlp/exec", vec![u.clone()], args, 40)?;
            parse_ytdlp_probe_json(&u, out.as_bytes(), px.as_deref())
        };
        let run_gdl = || -> Result<LibreGetProbeResult, String> {
            let mut args = vec!["--dump-json".into(), "--range".into(), "1-5".into(), "--no-colors".into()];
            if let Some(ref p) = px { args.extend(["--proxy".into(), p.clone()]); }
            if let Some(ref c) = ck { args.extend(["--cookies".into(), c.clone()]); }
            let out = exec_tool_sync("/tools/gallerydl/exec", vec![u.clone()], args, 35)?;
            Ok(parse_gallerydl_probe_json(&u, &out, px.as_deref()))
        };
        if prefer_gdl {
            match run_gdl() {
                Ok(r) => Ok(r),
                Err(ge) => run_yt().map_err(|_| ge),
            }
        } else {
            match run_yt() {
                Ok(r) => Ok(r),
                Err(ye) => run_gdl().map_err(|_| ye),
            }
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))??;

    res.already_downloaded_path = already_downloaded_path;
    Ok(res)
}

pub async fn search_via_android_ytdlp(
    userdata_dir: &Path,
    query: &str,
    provider: Option<&str>,
    limit: usize,
    proxy: Option<&str>,
) -> Result<Vec<LibreGetSearchResult>, String> {
    let lim = limit.clamp(1, 50);
    let prov = provider.unwrap_or("auto").to_ascii_lowercase();
    let (search_arg, provider_label) = match prov.as_str() {
        "soundcloud" | "sc" => (format!("scsearch{lim}:{query}"), "SoundCloud"),
        _ => (format!("ytsearch{lim}:{query}"), "YouTube"),
    };
    let ck = find_cookie_file_for_url(userdata_dir, "https://www.youtube.com")
        .map(|p| p.to_string_lossy().to_string());
    let px = proxy.map(ToString::to_string);
    let out = tokio::task::spawn_blocking(move || {
        let mut args = vec![
            "--dump-single-json".into(), "--flat-playlist".into(), "--no-warnings".into(),
            "--ignore-errors".into(), "--skip-download".into(), "--socket-timeout".into(), "15".into(),
        ];
        if let Some(p) = px { args.extend(["--proxy".into(), p]); }
        if let Some(c) = ck { args.extend(["--cookies".into(), c]); }
        exec_tool_sync("/tools/ytdlp/exec", vec![search_arg], args, 40)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))??;
    parse_ytdlp_search_output(&out, provider_label)
}

pub fn resolve_ytdlp_audio_stream_url_sync(
    page_url: &str,
    proxy: Option<&str>,
    extractor_args: Option<&str>,
) -> Result<(String, u64), String> {
    let mut args = vec![
        "--no-warnings".into(), "--no-playlist".into(), "--force-ipv4".into(),
        "--socket-timeout".into(), "8".into(),
        "-f".into(), "bestaudio[acodec=opus]/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio".into(),
        "--print".into(), "%(duration)s\t%(url)s".into(),
    ];
    if let Some(ea) = extractor_args { args.extend(["--extractor-args".into(), ea.to_string()]); }
    if let Some(p) = proxy { args.extend(["--proxy".into(), p.to_string()]); }
    let out = exec_tool_sync("/tools/ytdlp/exec", vec![page_url.to_string()], args, 20)?;
    for line in out.lines().map(str::trim) {
        if let Some((dur_raw, url_raw)) = line.split_once('\t') {
            let u = url_raw.trim();
            if u.starts_with("http://") || u.starts_with("https://") {
                let dur = dur_raw.trim().parse::<f64>().unwrap_or(0.0).max(0.0) as u64;
                return Ok((u.to_string(), dur));
            }
        }
        if line.starts_with("http://") || line.starts_with("https://") {
            return Ok((line.to_string(), 0));
        }
    }
    Err("yt-dlp (Android) не вернул прямую ссылку аудиопотока".to_string())
}

#[allow(clippy::too_many_arguments)]
pub async fn run_android_libreget_task(
    app: AppHandle,
    backend: std::sync::Arc<BackendState>,
    task: &mut LibreGetTask,
    target_dir: PathBuf,
    format_id: Option<String>,
    embed_subs: bool,
    referer: Option<String>,
    user_agent: Option<String>,
) {
    let cfg = load_libreget_config(&backend.userdata_dir);
    let is_gdl = task.tool == "gallerydl";
    let proxy = crate::backend::libreget_probe::resolve_libreget_proxy(&backend);
    let cookies = find_cookie_file_for_url(&backend.userdata_dir, &task.url);
    let ffmpeg_dummy = tools_info().ffmpeg_ready.then(|| PathBuf::from("/system/ffmpeg/libffmpeg.so"));
    let mut args = build_runner_args(
        is_gdl, &target_dir, task, &cfg, format_id.as_deref(), embed_subs,
        ffmpeg_dummy.as_ref(), proxy.as_deref(), cookies.as_ref(),
        referer.as_deref(), user_agent.as_deref(),
    );
    if args.last().map(|s| s == &task.url).unwrap_or(false) { args.pop(); }
    if let Some(pos) = args.iter().position(|a| a == "--ffmpeg-location") {
        args.remove(pos);
        if pos < args.len() { args.remove(pos); }
    }

    let route_prefix = if is_gdl { "/tools/gallerydl" } else { "/tools/ytdlp" };
    let task_id = task.id.clone();
    let urls = vec![task.url.clone()];
    let start_res = tokio::task::spawn_blocking(move || {
        bridge_call_json(
            "POST",
            &format!("{route_prefix}/start"),
            Some(json!({ "task_id": task_id, "urls": urls, "args": args })),
            10,
        )
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);

    if let Err(err) = start_res.and_then(|v| {
        if v.get("ok").and_then(Value::as_bool).unwrap_or(false) { Ok(()) }
        else { Err(v.get("error").and_then(Value::as_str).unwrap_or("Не удалось запустить задачу").to_string()) }
    }) {
        task.status = "error".to_string();
        task.error_msg = err;
        let _ = backend.db.libreget_upsert_task(task);
        let _ = app.emit("asrx://libreget-progress", &*task);
        return;
    }

    let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
    backend.libreget_runner.register_android(&task.id, cancel_tx);
    let mut cancelled = false;
    let mut exit_code: i64 = -1;
    let mut out_snapshot = String::new();
    let mut err_snapshot = String::new();
    let mut last_emit = Instant::now();

    loop {
        tokio::select! {
            _ = &mut cancel_rx => {
                cancelled = true;
                let tid = task.id.clone();
                let rp = route_prefix;
                let _ = tokio::task::spawn_blocking(move || {
                    let _ = bridge_call_json("POST", &format!("{rp}/cancel"), Some(json!({ "task_id": tid })), 5);
                }).await;
                break;
            }
            _ = tokio::time::sleep(Duration::from_millis(350)) => {
                let tid = task.id.clone();
                let rp = route_prefix;
                let Ok(Ok(st)) = tokio::task::spawn_blocking(move || {
                    bridge_call_json("GET", &format!("{rp}/status?task_id={tid}"), None, 6)
                }).await else { continue; };

                let pct = st.get("progress").and_then(Value::as_f64).unwrap_or(0.0);
                if pct > task.progress_pct { task.progress_pct = pct.clamp(0.0, 100.0); }
                let eta_s = st.get("eta_secs").and_then(Value::as_i64).unwrap_or(-1);
                if eta_s >= 0 { task.eta_text = format!("{eta_s}s"); }
                let last_line = st.get("last_line").and_then(Value::as_str).unwrap_or("");
                if let Some((lp, sp, et)) = parse_ytdlp_progress_line(last_line) {
                    task.progress_pct = lp;
                    if !sp.is_empty() { task.speed_text = sp; }
                    if !et.is_empty() { task.eta_text = et; }
                }
                out_snapshot = st.get("out").and_then(Value::as_str).unwrap_or("").to_string();
                err_snapshot = st.get("err").and_then(Value::as_str).unwrap_or("").to_string();
                for line in out_snapshot.lines().map(str::trim) {
                    if let Some(t) = line.strip_prefix("ASRX_META_TITLE:") {
                        if !t.trim().is_empty() { task.title = t.trim().to_string(); }
                    } else if let Some(fp) = line.strip_prefix("ASRX_FINAL_FILE:") {
                        let clean = fp.trim();
                        if !clean.is_empty() {
                            task.file_path = clean.to_string();
                            if let Some(ext) = Path::new(clean).extension().and_then(|e| e.to_str()) {
                                task.ext = ext.to_string();
                            }
                        }
                    } else if is_gdl && Path::new(line.trim_start_matches("# ")).is_file() {
                        task.file_path = line.trim_start_matches("# ").to_string();
                    }
                }
                if last_emit.elapsed() >= Duration::from_millis(350) {
                    last_emit = Instant::now();
                    let _ = backend.db.libreget_upsert_task(task);
                    let _ = app.emit("asrx://libreget-progress", &*task);
                }
                if st.get("done").and_then(Value::as_bool).unwrap_or(false) {
                    cancelled = st.get("cancelled").and_then(Value::as_bool).unwrap_or(false);
                    exit_code = st.get("exit_code").and_then(Value::as_i64).unwrap_or(-1);
                    break;
                }
            }
        }
    }

    backend.libreget_runner.unregister_android(&task.id);
    if cancelled {
        task.status = "paused".to_string();
        task.speed_text.clear();
        task.eta_text.clear();
    } else if exit_code == 0 {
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
            backend.db.libreget_record_archive(&task.url, &task.title, &task.file_path);
        } else if is_gdl {
            task.file_path = target_dir.to_string_lossy().to_string();
            task.ext = "gallery".to_string();
        }
        emit_activity(&app, &backend.userdata_dir, "LibreGet", "ok", "Загрузка завершена (Android)", &task.title, &task.tool, 180, None);
    } else {
        task.status = "error".to_string();
        task.speed_text.clear();
        task.eta_text.clear();
        let last_err = err_snapshot.lines().chain(out_snapshot.lines()).rfind(|l| !l.trim().is_empty()).unwrap_or("Ошибка загрузки");
        task.error_msg = last_err.trim().to_string();
        emit_activity(&app, &backend.userdata_dir, "LibreGet", "error", "Ошибка загрузки (Android)", &format!("{}: {}", task.title, task.error_msg), &task.tool, 0, None);
    }
    let _ = backend.db.libreget_upsert_task(task);
    let _ = app.emit("asrx://libreget-progress", &*task);
}
