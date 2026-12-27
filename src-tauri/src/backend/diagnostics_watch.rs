//! Sidecar unexpected-exit watcher & session passport generator for unified diagnostics.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::backend::activity::{emit_activity_detailed, get_activity_ring, read_log_source_lines};
use crate::backend::sidecars::inspect_all_sidecars;
use crate::backend::BackendState;

struct ExitNote {
    id: String,
    pid: u32,
    exit_code: Option<i32>,
    detected_at: Instant,
}

static PENDING_EXITS: OnceLock<Mutex<Vec<ExitNote>>> = OnceLock::new();
static LAST_WATCH_SEEN: OnceLock<Mutex<HashMap<String, (u32, Instant)>>> = OnceLock::new();

fn pending_exits() -> &'static Mutex<Vec<ExitNote>> {
    PENDING_EXITS.get_or_init(|| Mutex::new(Vec::new()))
}

fn last_seen() -> &'static Mutex<HashMap<String, (u32, Instant)>> {
    LAST_WATCH_SEEN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Called from `ProcessManager::list_running` when a managed child exits without explicit `stop()`.
pub(crate) fn note_unexpected_child_exit(id: &str, pid: u32, exit_code: Option<i32>) {
    if let Ok(mut q) = pending_exits().lock() {
        if q.len() >= 64 {
            q.remove(0);
        }
        q.push(ExitNote {
            id: id.to_string(),
            pid,
            exit_code,
            detected_at: Instant::now(),
        });
    }
}

fn tail_key_for_sidecar(id: &str) -> Option<&'static str> {
    match id {
        "tor" | "lyrebird" => Some("tor"),
        "amnezia_box" => Some("vpn"),
        _ => None,
    }
}

fn module_for_sidecar(id: &str) -> &'static str {
    match id {
        "tor" | "lyrebird" => "Tor",
        "amnezia_box" => "VPN",
        "matrix" => "MatriX",
        "rqbit" => "rqbit",
        "aria2c" => "aria2c",
        "asrx_p2p" => "P2P",
        _ => "Система",
    }
}

/// Periodically drains unexpected sidecar exits and logs exit code, uptime, and log tail.
/// Also runs a lightweight idle CPU/RAM anomaly check every ~60 s (no spam when healthy).
pub fn spawn_sidecar_exit_watcher(app: AppHandle, backend: std::sync::Arc<BackendState>) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(4));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut tick_count: u64 = 0;
        let mut baseline_ram_mb: Option<f64> = None;
        let mut last_anomaly_ram_mb: f64 = 0.0;
        let mut last_anomaly_at: Option<Instant> = None;
        loop {
            ticker.tick().await;
            tick_count = tick_count.wrapping_add(1);
            crate::platform::macos_power::refresh_backend_keepalive(Some(&app), &backend);
            let running = backend.process_mgr.list_running(&backend.userdata_dir);
            let now = Instant::now();
            let mut uptimes: HashMap<String, u64> = HashMap::new();
            if let Ok(mut map) = last_seen().lock() {
                for r in &running {
                    let entry = map.entry(r.id.clone()).or_insert((r.pid, now));
                    if entry.0 != r.pid {
                        *entry = (r.pid, now);
                    }
                    uptimes.insert(r.id.clone(), entry.1.elapsed().as_secs());
                }
            }
            let drained: Vec<ExitNote> = match pending_exits().lock() {
                Ok(mut q) => q.drain(..).collect(),
                Err(_) => Vec::new(),
            };
            for note in drained {
                let uptime_s = last_seen()
                    .lock()
                    .ok()
                    .and_then(|mut m| m.remove(&note.id).map(|(_, t)| note.detected_at.saturating_duration_since(t).as_secs()))
                    .or_else(|| uptimes.get(&note.id).copied())
                    .unwrap_or(0);
                let code_txt = note
                    .exit_code
                    .map(|c| format!("код {c}"))
                    .unwrap_or_else(|| "код неизвестен".to_string());
                let details = tail_key_for_sidecar(&note.id).and_then(|key| {
                    let lines = read_log_source_lines(&backend.userdata_dir, key, 10);
                    if lines.is_empty() {
                        None
                    } else {
                        Some(format!("{key}.log: {}", lines.join(" / ")))
                    }
                });
                let msg = format!(
                    "Процесс {} (PID {}) завершился неожиданно ({code_txt}, аптайм ~{uptime_s} с)",
                    note.id, note.pid
                );
                emit_activity_detailed(
                    &app,
                    &backend.userdata_dir,
                    module_for_sidecar(&note.id),
                    "error",
                    &format!("Падение сайдкара {}", note.id),
                    &msg,
                    "ExitWatcher",
                    0,
                    None,
                    details,
                    None,
                );
            }

            // Every ~60 s check targeted process tree for abnormal idle RAM growth or UI CPU spike.
            if tick_count % 15 == 0 {
                let tree = crate::backend::diagnostics_procs::measure_process_tree(&backend);
                let base = *baseline_ram_mb.get_or_insert(tree.total_ram_mb);
                let ui_cpu = tree
                    .processes
                    .iter()
                    .find(|p| p.role == "UI")
                    .map(|p| p.cpu_pct)
                    .unwrap_or(0.0);
                let ram_jump = tree.total_ram_mb - base;
                let anomaly_ram = ram_jump >= 350.0 || tree.total_ram_mb >= 1800.0;
                let anomaly_cpu = ui_cpu >= 20.0;
                let cooldown_ok = last_anomaly_at
                    .map(|t| t.elapsed() >= Duration::from_secs(300))
                    .unwrap_or(true)
                    || (tree.total_ram_mb - last_anomaly_ram_mb >= 250.0);
                if (anomaly_ram || anomaly_cpu) && cooldown_ok {
                    last_anomaly_at = Some(now);
                    last_anomaly_ram_mb = tree.total_ram_mb;
                    // Drift baseline upward gradually after reporting so legitimate steady cache growth doesn't re-alert forever.
                    if anomaly_ram && tree.total_ram_mb < 1800.0 {
                        baseline_ram_mb = Some(tree.total_ram_mb);
                    }
                    let mut top_procs = tree.processes.clone();
                    top_procs.sort_by(|a, b| b.ram_mb.partial_cmp(&a.ram_mb).unwrap_or(std::cmp::Ordering::Equal));
                    let details = top_procs
                        .iter()
                        .take(5)
                        .map(|p| format!("{}({}) cpu={:.1}% ram={:.0}MB", p.name, p.role, p.cpu_pct, p.ram_mb))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    emit_activity_detailed(
                        &app,
                        &backend.userdata_dir,
                        "Диагностика",
                        "warn",
                        "Аномалия ресурсов",
                        &format!(
                            "Группа AsrX: RAM {:.0} MB (база {:.0}, Δ{:+.0} MB) · UI CPU {:.1}% · всего CPU {:.1}%",
                            tree.total_ram_mb, base, ram_jump, ui_cpu, tree.total_cpu_pct
                        ),
                        "ResourceWatch",
                        0,
                        None,
                        Some(details),
                        None,
                    );
                }
            }
        }
    });
}

/// Builds a compact system/sidecar/activity passport for the top of unified log exports.
pub fn build_session_passport_text(backend: &BackendState) -> String {
    let sidecars = inspect_all_sidecars(&backend.userdata_dir);
    let running = backend.process_mgr.list_running(&backend.userdata_dir);
    let running_map: HashMap<&str, u32> = running.iter().map(|r| (r.id.as_str(), r.pid)).collect();
    let found_count = sidecars.iter().filter(|s| s.found).count();
    let (db_mem, db_err) = backend.db.storage_status();

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let (ram_used, ram_total) = backend
        .sys
        .lock()
        .map(|s| {
            let u = (s.used_memory() as f64) / 1_073_741_824.0;
            let t = (s.total_memory() as f64) / 1_073_741_824.0;
            (u, t)
        })
        .unwrap_or((0.0, 0.0));

    let ring = get_activity_ring();
    let start_idx = ring
        .iter()
        .rposition(|e| e.action_title.contains("=== Старт AsrX") || e.message.contains("=== Старт AsrX"))
        .unwrap_or(0);
    let session = if ring.is_empty() { &[][..] } else { &ring[start_idx..] };
    let errors = session.iter().filter(|e| e.status == "error").count();
    let warns = session.iter().filter(|e| e.status == "warn" || e.status == "retry").count();
    let slow_ipc = session.iter().filter(|e| e.action_title.starts_with("Медленный IPC")).count();
    let long_tasks = session.iter().filter(|e| e.action_title.starts_with("Подвисание UI")).count();

    let mut slow_ops: Vec<(&str, &str, u64)> = session
        .iter()
        .filter(|e| e.duration_ms > 0)
        .map(|e| (e.module.as_str(), e.action_title.as_str(), e.duration_ms))
        .collect();
    slow_ops.sort_by(|a, b| b.2.cmp(&a.2));
    let top5 = slow_ops
        .into_iter()
        .take(5)
        .map(|(m, t, ms)| format!("{m}/{t}: {ms} ms"))
        .collect::<Vec<_>>()
        .join(" | ");

    let mut sidecar_lines = Vec::with_capacity(sidecars.len());
    for sc in &sidecars {
        let pid_txt = running_map
            .get(sc.id.as_str())
            .map(|p| format!("RUN pid={p}"))
            .unwrap_or_else(|| if sc.found { "READY".into() } else { "MISSING".into() });
        sidecar_lines.push(format!("  - {}: {pid_txt} ({:.1} MB, {})", sc.id, sc.size_mb, sc.source));
    }

    let db_line = if db_mem {
        format!("IN-MEMORY ({})", db_err.unwrap_or_else(|| "err".into()))
    } else {
        "WAL file OK".into()
    };

    let mut out = String::with_capacity(1200);
    out.push_str("=== 0. ПАСПОРТ СЕССИИ ===\n");
    out.push_str(&format!(
        "AsrX v{} | portable={} | {}/{} | CPU cores={} | RAM {:.1}/{:.1} GB\n",
        env!("CARGO_PKG_VERSION"),
        backend.portable_mode,
        std::env::consts::OS,
        std::env::consts::ARCH,
        cores,
        ram_used,
        ram_total
    ));
    out.push_str(&format!(
        "SQLite: {db_line} | Сайдкары: {found_count}/{} (активно {}) | Мосты: lan={} lg={}\n",
        sidecars.len(),
        running.len(),
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running
    ));
    out.push_str(&format!(
        "Событий в сессии: {} | ERRORS={errors} | WARNS={warns} | SlowIPC={slow_ipc} | LongTasks={long_tasks}\n",
        session.len()
    ));
    if !top5.is_empty() {
        out.push_str(&format!("Топ-5 медленных: {top5}\n"));
    }
    out.push_str("Сайдкары:\n");
    for line in sidecar_lines {
        out.push_str(&line);
        out.push('\n');
    }
    out
}
