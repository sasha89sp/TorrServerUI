//! Live process profiler, system self-check, one-click repair, and disk diagnostics export.

use std::fs;
use std::path::Path;
use std::time::Duration;

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::backend::activity::{emit_activity, read_app_log_tail, read_crash_log};
use crate::backend::diagnostics_procs::{measure_process_tree, ProcessMetricItem};
use crate::backend::matrix::{probe_matrix, sample_telemetry_bundle};
use crate::backend::rqbit_client::probe_rqbit;
use crate::backend::sidecars::find_binary_on_disk;
use crate::backend::BackendState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticsSnapshot {
    pub ui_cpu_pct: f32,
    pub ui_ram_mb: u64,
    pub total_cpu_pct: f32,
    pub total_ram_mb: f64,
    pub total_private_ram_mb: Option<f64>,
    pub system_ram_used_gb: f64,
    pub system_ram_total_gb: f64,
    pub matrix_online: bool,
    pub matrix_ping_ms: u64,
    pub matrix_version: String,
    pub matrix_ram_mb: u64,
    pub matrix_cache_mb: f64,
    pub rqbit_online: bool,
    pub rqbit_ram_mb: u64,
    pub rqbit_count: usize,
    pub dl_bps: u64,
    pub ul_bps: u64,
    pub free_disk_gb: f64,
    pub running_sidecars_count: usize,
    pub processes: Vec<ProcessMetricItem>,
    pub crash_log_exists: bool,
    pub crash_log_content: String,
    pub app_log_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfCheckItem {
    pub id: String,
    pub label: String,
    pub status: String, // "OK" | "WARN" | "ERROR"
    pub detail: String,
}

pub async fn collect_diagnostics_snapshot(backend: &BackendState) -> DiagnosticsSnapshot {
    let (telemetry, probe, rqbit_online) = sample_telemetry_bundle(backend).await;
    let tree = measure_process_tree(backend);
    let (crash_log_exists, crash_log_content) = read_crash_log(&backend.userdata_dir);
    let app_log_lines = read_app_log_tail(&backend.userdata_dir, 140);

    DiagnosticsSnapshot {
        ui_cpu_pct: telemetry.cpu_pct,
        ui_ram_mb: telemetry.ram_mb,
        total_cpu_pct: tree.total_cpu_pct,
        total_ram_mb: tree.total_ram_mb,
        total_private_ram_mb: tree.total_private_ram_mb,
        system_ram_used_gb: tree.system_ram_used_gb,
        system_ram_total_gb: tree.system_ram_total_gb,
        matrix_online: probe.online,
        matrix_ping_ms: telemetry.ping_ms,
        matrix_version: probe.version,
        matrix_ram_mb: tree.matrix_ram_mb,
        matrix_cache_mb: ((telemetry.cache_bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        rqbit_online,
        rqbit_ram_mb: tree.rqbit_ram_mb,
        rqbit_count: telemetry.offline_count,
        dl_bps: telemetry.dl_bps,
        ul_bps: telemetry.ul_bps,
        free_disk_gb: telemetry.free_disk_gb,
        running_sidecars_count: tree.running_sidecars_count,
        processes: tree.processes,
        crash_log_exists,
        crash_log_content,
        app_log_lines,
    }
}

pub async fn run_system_self_check(backend: &BackendState) -> Vec<SelfCheckItem> {
    let mut items = Vec::new();

    // 1. SQLite app_data.db
    let (is_in_memory, open_error) = backend.db.storage_status();
    let (db_ok, tables, read_only) = backend.db.check_health();
    let db_size_kb = fs::metadata(backend.userdata_dir.join("app_data.db"))
        .map(|m| m.len() / 1024)
        .unwrap_or(0);
    items.push(SelfCheckItem {
        id: "db".into(),
        label: "SQLite app_data.db (WAL)".into(),
        status: if is_in_memory {
            "ERROR"
        } else if db_ok && !read_only {
            "OK"
        } else if db_ok {
            "WARN"
        } else {
            "ERROR"
        }
        .into(),
        detail: if is_in_memory {
            format!(
                "ВНИМАНИЕ: база работает В ПАМЯТИ — плейлисты и история не сохранятся! ({})",
                open_error.unwrap_or_else(|| "не удалось открыть файл БД".into())
            )
        } else if db_ok {
            format!("Таблиц: {tables} · {db_size_kb} КБ · read_only={read_only}")
        } else {
            "Не удалось прочитать структуру базы данных".into()
        },
    });

    // 2. UserData write access
    let probe_file = backend.userdata_dir.join(".diag_write_probe");
    let ud_ok = fs::write(&probe_file, b"ok").is_ok();
    let _ = fs::remove_file(&probe_file);
    items.push(SelfCheckItem {
        id: "userdata".into(),
        label: "Папка UserData (запись)".into(),
        status: if ud_ok { "OK" } else { "ERROR" }.into(),
        detail: if ud_ok {
            format!("Доступна для записи ({})", backend.userdata_dir.display())
        } else {
            format!("Нет прав на запись в {}", backend.userdata_dir.display())
        },
    });

    // 3. MatriX engine
    let url = backend.matrix_url.read().await.clone();
    let mtx = probe_matrix(&backend.http, &url).await;
    items.push(SelfCheckItem {
        id: "matrix".into(),
        label: "Движок MatriX".into(),
        status: if mtx.online { "OK" } else { "ERROR" }.into(),
        detail: if mtx.online {
            format!("{} ({url}) · /echo {} мс · раздач: {}", mtx.version, mtx.ping_ms, mtx.active_torrents)
        } else {
            mtx.error.unwrap_or_else(|| format!("Не отвечает по адресу {url}"))
        },
    });

    // 4. rqbit offline engine
    let rq_ok = probe_rqbit(&backend.http).await;
    let rq_bin = find_binary_on_disk(&backend.userdata_dir, &["rqbit.exe", "librqbit_bin.so", "rqbit"]);
    items.push(SelfCheckItem {
        id: "rqbit".into(),
        label: "Офлайн-загрузчик rqbit (:3030)".into(),
        status: if rq_ok { "OK" } else { "WARN" }.into(),
        detail: if rq_ok {
            "HTTP API активен на 127.0.0.1:3030".into()
        } else if rq_bin.is_some() {
            "Бинарник найден, процесс спит (запустится при загрузке)".into()
        } else {
            "Бинарник rqbit не найден рядом с программой".into()
        },
    });

    // 5. Video player (mpv / Android ExoPlayer)
    if cfg!(target_os = "android") {
        let bridge_ok = crate::platform::android_bridge::is_bridge_available();
        items.push(SelfCheckItem {
            id: "mpv".into(),
            label: "Видеоплеер ExoPlayer (Media3)".into(),
            status: if bridge_ok { "OK" } else { "WARN" }.into(),
            detail: if bridge_ok {
                "Встроенный Media3 ExoPlayer готов (с автопродолжением позиции)".into()
            } else {
                "Android bridge не активен — используется внешний плеер".into()
            },
        });
    } else {
        let mpv_bin = find_binary_on_disk(&backend.userdata_dir, &["mpv.exe", "mpv"]);
        items.push(SelfCheckItem {
            id: "mpv".into(),
            label: "Видеоплеер mpv".into(),
            status: if mpv_bin.is_some() { "OK" } else { "WARN" }.into(),
            detail: match mpv_bin {
                Some((p, src)) => format!("Найден ({src}): {}", p.file_name().and_then(|n| n.to_str()).unwrap_or("mpv")),
                None => "mpv не найден — будет использован системный плеер".into(),
            },
        });
    }

    // 6. Tunnels (amnezia-box / Tor)
    let awg_on = backend.process_mgr.is_running("amnezia_box");
    let tor_on = backend.process_mgr.is_running("tor");
    items.push(SelfCheckItem {
        id: "vpn".into(),
        label: "Туннели amnezia-box / Tor".into(),
        status: if awg_on || tor_on { "OK" } else { "WARN" }.into(),
        detail: match (awg_on, tor_on) {
            (true, true) => "amnezia-box и Tor активны".into(),
            (true, false) => "amnezia-box активен · Tor выключен".into(),
            (false, true) => "Tor активен · amnezia-box выключен".into(),
            (false, false) => "Отключены (прямое соединение)".into(),
        },
    });

    // 7. Search / RuTor availability (lightweight DNS/HEAD check)
    let search_ok = backend
        .http
        .head("https://api.github.com")
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map(|r| r.status().as_u16() > 0)
        .unwrap_or(false);
    items.push(SelfCheckItem {
        id: "net".into(),
        label: "Внешняя сеть (HTTPS / GitHub)".into(),
        status: if search_ok { "OK" } else { "WARN" }.into(),
        detail: if search_ok {
            "Внешние HTTPS-запросы проходят".into()
        } else {
            "Нет ответа от внешнего HTTPS (проверьте сеть или включите AWG/Tor)".into()
        },
    });

    items
}

pub async fn run_one_click_fix(app: &AppHandle, backend: &BackendState) -> Result<String, String> {
    let mut actions = Vec::new();

    // 1. SQLite WAL checkpoint
    if backend.db.checkpoint_truncate().is_ok() {
        actions.push("WAL-журнал БД синхронизирован");
    }

    // 2. Clean stale .tmp / .part files in UserData
    let mut cleaned_tmp = 0usize;
    if let Ok(rd) = fs::read_dir(&backend.userdata_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("tmp") && fs::remove_file(&p).is_ok() {
                cleaned_tmp += 1;
            }
        }
    }
    if let Ok(rd) = fs::read_dir(backend.userdata_dir.join("Updates")) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("part") && fs::remove_file(&p).is_ok() {
                cleaned_tmp += 1;
            }
        }
    }
    if cleaned_tmp > 0 {
        actions.push("удалены временные .tmp/.part файлы");
    }

    // 3. Ensure MatriX is alive (restart if offline)
    let url = backend.matrix_url.read().await.clone();
    if !probe_matrix(&backend.http, &url).await.online {
        let _ = backend.process_mgr.stop(&backend.userdata_dir, "matrix");
        if backend.process_mgr.start(&backend.userdata_dir, "matrix").is_ok() {
            for _ in 0..12 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if probe_matrix(&backend.http, &url).await.online {
                    break;
                }
            }
            actions.push("движок MatriX перезапущен");
        }
    }

    // 4. rqbit is strictly On-Demand: only keep running if already active; do not wake unnecessarily.
    if probe_rqbit(&backend.http).await {
        // already alive
    }

    let summary = if actions.is_empty() {
        "Система исправна: службы отвечают, временных зависаний не найдено".to_string()
    } else {
        format!("Автопочинка выполнена: {}", actions.join(", "))
    };

    emit_activity(
        app,
        &backend.userdata_dir,
        "Диагностика",
        "ok",
        "Автопочинка системы",
        &summary,
        "Diagnostics",
        40,
        None,
    );
    Ok(summary)
}

pub async fn export_diagnostics_file(
    backend: &BackendState,
    format: &str,
    extra_events_count: usize,
) -> Result<String, String> {
    let logs_dir = backend.userdata_dir.join("Logs");
    fs::create_dir_all(&logs_dir).map_err(|e| format!("Cannot create Logs dir: {e}"))?;
    let snap = collect_diagnostics_snapshot(backend).await;
    let checks = run_system_self_check(backend).await;
    let stamp = Local::now().format("%Y%m%d_%H%M%S");

    if format.eq_ignore_ascii_case("json") {
        let out_path = logs_dir.join(format!("profiler_{stamp}.json"));
        let payload = serde_json::json!({
            "exported_at": Local::now().to_rfc3339(),
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "snapshot": snap,
            "checks": checks,
            "monitor_events_count": extra_events_count,
        });
        let raw = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
        fs::write(&out_path, raw.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(out_path.to_string_lossy().to_string());
    }

    let out_path = logs_dir.join(format!("diagnostics_{stamp}.md"));
    let mut md = String::new();
    md.push_str(&format!("# Отчёт диагностики AsrX v{}\n\n", env!("CARGO_PKG_VERSION")));
    md.push_str(&format!("- Дата: {}\n", Local::now().format("%Y-%m-%d %H:%M:%S")));
    md.push_str(&format!("- ОС: {} / {}\n", std::env::consts::OS, std::env::consts::ARCH));
    let priv_note = match snap.total_private_ram_mb {
        Some(pm) => format!(" · Private {:.1} МБ", pm),
        None => String::new(),
    };
    md.push_str(&format!(
        "- Всего группа AsrX: CPU {:.1}% · RAM (Working Set) {:.1} МБ{} (ОС: {:.1} / {:.1} ГБ)\n",
        snap.total_cpu_pct, snap.total_ram_mb, priv_note, snap.system_ram_used_gb, snap.system_ram_total_gb
    ));
    md.push_str(&format!("- UI: CPU {:.1}% · RAM {} МБ\n", snap.ui_cpu_pct, snap.ui_ram_mb));
    if !snap.processes.is_empty() {
        md.push_str("\n## Процессы и память (дерево AsrX)\n\n");
        md.push_str("| PID | PPID | Процесс | Роль | CPU % | Private МБ | WS МБ | Вирт. МБ |\n");
        md.push_str("|---:|---:|---|---|---:|---:|---:|---:|\n");
        for p in &snap.processes {
            let pm = p.private_mb.map(|v| format!("{:.1}", v)).unwrap_or_else(|| "—".into());
            md.push_str(&format!(
                "| {} | {} | {} | {} | {:.1}% | {} | {:.1} | {:.1} |\n",
                p.pid, p.parent_pid, p.name, p.role, p.cpu_pct, pm, p.ram_mb, p.virtual_mb
            ));
        }
    }
    md.push_str(&format!(
        "- MatriX: {} ({} мс, RAM {} МБ, кэш {:.1} МБ)\n",
        if snap.matrix_online { "Online" } else { "Offline" },
        snap.matrix_ping_ms,
        snap.matrix_ram_mb,
        snap.matrix_cache_mb
    ));
    md.push_str(&format!(
        "- rqbit: {} (RAM {} МБ, раздач: {})\n",
        if snap.rqbit_online { "Online" } else { "Offline" },
        snap.rqbit_ram_mb,
        snap.rqbit_count
    ));
    md.push_str(&format!("- Свободно на диске: {:.1} ГБ\n\n", snap.free_disk_gb));
    md.push_str("## Автопроверка системы\n\n");
    for c in &checks {
        md.push_str(&format!("- **[{}]** {}: {}\n", c.status, c.label, c.detail));
    }
    if snap.crash_log_exists {
        md.push_str("\n## crash.log\n\n```\n");
        md.push_str(&snap.crash_log_content);
        md.push_str("\n```\n");
    }
    if !snap.app_log_lines.is_empty() {
        md.push_str("\n## Последние строки torrserver-ui.log\n\n```\n");
        for l in snap.app_log_lines.iter().rev().take(40).rev() {
            md.push_str(l);
            md.push('\n');
        }
        md.push_str("```\n");
    }
    fs::write(&out_path, md.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Path::new(&out_path).to_string_lossy().to_string())
}
