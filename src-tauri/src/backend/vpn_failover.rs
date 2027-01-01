//! Multi-VPN priority failover, direct internet fallback + WinProxy auto-disable,
//! unified Notification Center event emitter, and periodic tunnel watchdog.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use torrserver_core::vpn::AmneziaMode;
use torrserver_core::vpn_types::VpnRouteMode;

use crate::backend::activity::{emit_activity, emit_activity_detailed, read_log_source_lines};
use crate::backend::awg_config::load_vpn_entries;
use crate::backend::os_utils::{disable_system_proxy_if_active, set_system_proxy_tracked};
use crate::backend::process_mgr::ProcessManager;
use crate::backend::vpn_check::check_proxy_external_ip;
use crate::backend::vpn_state::{load_tauri_vpn_settings, ordered_enabled_entries, save_tauri_vpn_settings};
use crate::backend::BackendState;

static VPN_EXPECTED_RUNNING: AtomicBool = AtomicBool::new(false);
static DIRECT_FALLBACK_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_PROBE_EPOCH_SECS: AtomicU64 = AtomicU64::new(0);
static CONSECUTIVE_HEALTH_FAILS: AtomicU32 = AtomicU32::new(0);
static FAILOVER_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
pub struct AppNotificationPayload {
    pub id: String,
    pub module: String,
    pub level: String,
    pub title: String,
    pub message: String,
    pub timestamp_ms: i64,
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn emit_app_notification(
    app: &AppHandle,
    module: &str,
    level: &str,
    title: &str,
    message: &str,
) {
    let ts = chrono::Utc::now().timestamp_millis();
    let payload = AppNotificationPayload {
        id: format!("ntf-{ts}-{}", module.to_ascii_lowercase()),
        module: module.to_string(),
        level: level.to_string(),
        title: title.to_string(),
        message: message.to_string(),
        timestamp_ms: ts,
    };
    let _ = app.emit("asrx://notification", &payload);
}

pub fn emit_vpn_state_changed(app: &AppHandle) {
    let _ = app.emit("asrx://vpn-state-changed", true);
}

pub fn set_vpn_expected_running(expected: bool) {
    VPN_EXPECTED_RUNNING.store(expected, Ordering::Relaxed);
    if !expected {
        CONSECUTIVE_HEALTH_FAILS.store(0, Ordering::Relaxed);
        DIRECT_FALLBACK_ACTIVE.store(false, Ordering::Relaxed);
    }
}

pub fn is_direct_fallback_active() -> bool {
    DIRECT_FALLBACK_ACTIVE.load(Ordering::Relaxed)
}

fn apply_direct_fallback(
    app: Option<&AppHandle>,
    userdata_dir: &Path,
    pm: &ProcessManager,
    cfg: &mut crate::backend::vpn_state::TauriVpnSettings,
    reason: &str,
    details: Option<String>,
) {
    let _ = pm.stop(userdata_dir, "amnezia_box");
    crate::platform::android_bridge::stop_vpn_tun();
    let proxy_disabled = disable_system_proxy_if_active(userdata_dir);
    if proxy_disabled || cfg.sys_proxy_enabled {
        cfg.sys_proxy_enabled = false;
        let _ = save_tauri_vpn_settings(userdata_dir, cfg);
    }
    VPN_EXPECTED_RUNNING.store(false, Ordering::Relaxed);
    DIRECT_FALLBACK_ACTIVE.store(true, Ordering::Relaxed);
    CONSECUTIVE_HEALTH_FAILS.store(0, Ordering::Relaxed);

    let proxy_note = if proxy_disabled {
        format!("{} отключён, выполнен переход на прямой интернет (direct).", crate::backend::os_utils::system_proxy_label())
    } else {
        "Выполнен переход на обычный интернет (direct).".to_string()
    };
    let full_msg = format!("{reason}. {proxy_note}");
    if let Some(a) = app {
        emit_activity_detailed(
            a,
            userdata_dir,
            "VPN",
            "warn",
            "VPN отключён → переход на прямой интернет",
            &full_msg,
            "Failover",
            0,
            None,
            details,
            None,
        );
        emit_app_notification(
            a,
            "VPN",
            "warn",
            "VPN недоступен — обычный интернет",
            &full_msg,
        );
        emit_vpn_state_changed(a);
    }
}

/// Starts `amnezia-box` trying enabled profiles in priority order.
/// When `auto_failover` is ON, automatically fails over `#1 -> #2 -> ...`.
/// When no profile succeeds (or only 1 profile exists), stops `amnezia-box`, disables WinProxy,
/// falls back to direct internet, and records both a Monitor trace and a Notification.
pub async fn start_vpn_with_failover(
    app: Option<&AppHandle>,
    userdata_dir: &Path,
    pm: &Arc<ProcessManager>,
    reason: &str,
    verify_remote_connectivity: bool,
) -> Result<String, String> {
    let mut cfg = load_tauri_vpn_settings(userdata_dir);
    if cfg.base.mode == AmneziaMode::Off {
        let _ = pm.stop(userdata_dir, "amnezia_box");
        set_vpn_expected_running(false);
        return Ok("VPN отключён в настройках".to_string());
    }
    let entries = load_vpn_entries(userdata_dir);
    let mut candidates = ordered_enabled_entries(&cfg, &entries);
    if candidates.is_empty() {
        let err_msg = if entries.is_empty() {
            "Нет добавленных VPN-профилей"
        } else {
            "Все VPN-профили отключены пользователем"
        };
        apply_direct_fallback(app, userdata_dir, pm, &mut cfg, err_msg, None);
        return Err(err_msg.to_string());
    }
    if !cfg.auto_failover && candidates.len() > 1 {
        candidates.truncate(1);
    }

    let socks_port = cfg.base.local_socks_port;
    let initial_id = candidates[0].id.clone();
    let initial_name = candidates[0].name.clone();
    let mut errors: Vec<String> = Vec::new();

    for entry in candidates {
        let ud = userdata_dir.to_path_buf();
        let pm_c = Arc::clone(pm);
        let entry_c = entry.clone();
        let base_cfg = cfg.base.clone();
        let spawn_res = tokio::task::spawn_blocking(move || {
            pm_c.start_amnezia_entry(&ud, Some(&entry_c), Some(&base_cfg))
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);

        let info = match spawn_res {
            Ok(i) => i,
            Err(err) => {
                errors.push(format!("{}: {err}", entry.name));
                continue;
            }
        };

        if verify_remote_connectivity {
            let probe = check_proxy_external_ip(Some(socks_port), Some(&entry.name)).await;
            if !probe.reachable {
                let p_err = probe
                    .error
                    .unwrap_or_else(|| "таймаут проверки туннеля".to_string());
                errors.push(format!("{}: {p_err}", entry.name));
                let _ = pm.stop(userdata_dir, "amnezia_box");
                continue;
            }
        }

        // Success with `entry`.
        let switched = entry.id != initial_id;
        cfg.base.active_config_id = entry.id.clone();
        cfg.last_working_config_id = entry.id.clone();
        let should_sys_proxy =
            cfg.sys_proxy_enabled || cfg.base.route_mode == VpnRouteMode::SystemProxy;
        if should_sys_proxy {
            let hp = format!("127.0.0.1:{socks_port}");
            if let Err(proxy_err) = set_system_proxy_tracked(userdata_dir, true, &hp) {
                let p_lbl = crate::backend::os_utils::system_proxy_label();
                if let Some(a) = app {
                    emit_activity(
                        a,
                        userdata_dir,
                        "VPN",
                        "warn",
                        &format!("Не удалось включить {p_lbl}"),
                        &format!("{hp}: {proxy_err}"),
                        "OS Proxy",
                        0,
                        None,
                    );
                    emit_app_notification(
                        a,
                        "VPN",
                        "warn",
                        &format!("{p_lbl}: ошибка включения"),
                        &format!("Внутренний VPN AsrX работает ({hp}), но {p_lbl} не включился: {proxy_err}"),
                    );
                }
            }
        }
        let _ = save_tauri_vpn_settings(userdata_dir, &cfg);

        VPN_EXPECTED_RUNNING.store(true, Ordering::Relaxed);
        DIRECT_FALLBACK_ACTIVE.store(false, Ordering::Relaxed);
        CONSECUTIVE_HEALTH_FAILS.store(0, Ordering::Relaxed);
        LAST_PROBE_EPOCH_SECS.store(now_epoch_secs(), Ordering::Relaxed);
        crate::backend::youtube_route::reset_youtube_vpn_cooldown();

        let chk_tail = read_log_source_lines(userdata_dir, "vpn_check", 6);
        let details = if chk_tail.is_empty() && errors.is_empty() {
            None
        } else {
            let mut parts = Vec::new();
            if !errors.is_empty() {
                parts.push(format!("Отказы: {}", errors.join(" | ")));
            }
            if !chk_tail.is_empty() {
                parts.push(chk_tail.join(" / "));
            }
            Some(parts.join("\n"))
        };

        let msg = if switched {
            format!(
                "Переключено на «{}» (:{socks_port}, PID {}) — «{initial_name}» не отвечал",
                entry.name, info.pid
            )
        } else {
            format!("Профиль «{}» · mixed 127.0.0.1:{socks_port} · PID {}", entry.name, info.pid)
        };

        if let Some(a) = app {
            emit_activity_detailed(
                a,
                userdata_dir,
                "VPN",
                if switched { "warn" } else { "ok" },
                if switched {
                    "Автопереключение VPN-профиля"
                } else {
                    "amnezia-box запущен"
                },
                &format!("{reason}: {msg}"),
                "amnezia-box",
                0,
                None,
                details,
                None,
            );
            if switched {
                emit_app_notification(
                    a,
                    "VPN",
                    "warn",
                    "VPN переключён на резервный профиль",
                    &msg,
                );
            }
            if let Some(bk) = a.try_state::<Arc<BackendState>>() {
                crate::backend::engine_restore::save_running_engines_snapshot(
                    userdata_dir,
                    pm,
                    bk.lan_bridge.is_running(),
                    bk.libreget_bridge.status(userdata_dir).running,
                );
            }
            emit_vpn_state_changed(a);
        }

        return Ok(format!("amnezia-box запущен ({msg})"));
    }

    // All candidates failed -> direct internet fallback + WinProxy off.
    let err_joined = if errors.is_empty() {
        "Не удалось запустить amnezia-box".to_string()
    } else {
        errors.join(" | ")
    };
    let tail = read_log_source_lines(userdata_dir, "vpn", 8);
    let details = Some(if tail.is_empty() {
        err_joined.clone()
    } else {
        format!("{err_joined}\namnezia-box.log: {}", tail.join(" / "))
    });
    apply_direct_fallback(
        app,
        userdata_dir,
        pm,
        &mut cfg,
        &format!("{reason}: ни один активный VPN-профиль не сработал"),
        details,
    );
    Err(err_joined)
}

/// Called periodically from `telemetry.rs` (~5 s tick) to detect dropped VPN processes
/// or dead tunnels and trigger automatic failover / direct fallback.
pub async fn run_watchdog_tick(app: &AppHandle, backend: &BackendState) {
    if !VPN_EXPECTED_RUNNING.load(Ordering::Relaxed) {
        return;
    }
    let cfg = load_tauri_vpn_settings(&backend.userdata_dir);
    if cfg.base.mode == AmneziaMode::Off {
        set_vpn_expected_running(false);
        return;
    }
    let proc_alive = backend.process_mgr.is_running("amnezia_box");
    let now = now_epoch_secs();
    let last_probe = LAST_PROBE_EPOCH_SECS.load(Ordering::Relaxed);

    let need_failover = if !proc_alive {
        true
    } else if now.saturating_sub(last_probe) >= 35 {
        LAST_PROBE_EPOCH_SECS.store(now, Ordering::Relaxed);
        let probe = check_proxy_external_ip(Some(cfg.base.local_socks_port), Some("watchdog")).await;
        if probe.reachable {
            CONSECUTIVE_HEALTH_FAILS.store(0, Ordering::Relaxed);
            false
        } else {
            let strikes = CONSECUTIVE_HEALTH_FAILS.fetch_add(1, Ordering::Relaxed) + 1;
            strikes >= 2
        }
    } else {
        false
    };

    if need_failover
        && FAILOVER_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        struct FailoverGuard;
        impl Drop for FailoverGuard {
            fn drop(&mut self) {
                FAILOVER_IN_PROGRESS.store(false, Ordering::SeqCst);
            }
        }
        let _guard = FailoverGuard;
        let reason = if !proc_alive {
            "Процесс amnezia-box завершился"
        } else {
            "Туннель VPN перестал отвечать"
        };
        if !cfg.auto_failover {
            let mut cfg_mut = cfg;
            apply_direct_fallback(
                Some(app),
                &backend.userdata_dir,
                &backend.process_mgr,
                &mut cfg_mut,
                &format!("{reason} (автоперебор профилей выключен)"),
                None,
            );
            return;
        }
        let _ = start_vpn_with_failover(
            Some(app),
            &backend.userdata_dir,
            &backend.process_mgr,
            reason,
            true,
        )
        .await;
    }
}
