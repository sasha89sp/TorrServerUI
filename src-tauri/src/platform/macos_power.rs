//! macOS sleep & idle prevention (`caffeinate -i -m -s -w <pid>`) so DLNA/MatriX/downloads
//! are never interrupted after ~10 minutes of screen/user inactivity.

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, OnceLock};

    use tauri::AppHandle;

    use crate::backend::activity::emit_activity;

    static KEEPALIVE_CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

    fn store() -> &'static Mutex<Option<Child>> {
        KEEPALIVE_CHILD.get_or_init(|| Mutex::new(None))
    }

    pub fn sync_keepalive(
        app: Option<&AppHandle>,
        userdata_dir: &Path,
        should_keep_awake: bool,
        reason: &str,
    ) {
        let Ok(mut guard) = store().lock() else {
            return;
        };

        let mut is_alive = false;
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => is_alive = true,
                _ => {
                    *guard = None;
                }
            }
        }

        if should_keep_awake && !is_alive {
            let pid_str = std::process::id().to_string();
            match Command::new("/usr/bin/caffeinate")
                .args(["-i", "-m", "-s", "-w", &pid_str])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => {
                    let cpid = child.id();
                    *guard = Some(child);
                    if let Some(handle) = app {
                        emit_activity(
                            handle,
                            userdata_dir,
                            "Система",
                            "ok",
                            "macOS анти-сон (DLNA/медиа)",
                            &format!("Запущен caffeinate (PID {cpid}, защита от сна: {reason})"),
                            "PowerGuard",
                            0,
                            None,
                        );
                    }
                }
                Err(err) => {
                    if let Some(handle) = app {
                        emit_activity(
                            handle,
                            userdata_dir,
                            "Система",
                            "warn",
                            "macOS анти-сон недоступен",
                            &format!("Не удалось запустить /usr/bin/caffeinate: {err}"),
                            "PowerGuard",
                            0,
                            None,
                        );
                    }
                }
            }
        } else if !should_keep_awake && is_alive {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(handle) = app {
                    emit_activity(
                        handle,
                        userdata_dir,
                        "Система",
                        "ok",
                        "macOS анти-сон отключён",
                        "Активные потоки DLNA/загрузок остановлены — режим сна возвращён",
                        "PowerGuard",
                        0,
                        None,
                    );
                }
            }
        }
    }

    pub fn stop_keepalive() {
        if let Ok(mut guard) = store().lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use std::path::Path;
    use tauri::AppHandle;

    pub fn sync_keepalive(
        _app: Option<&AppHandle>,
        _userdata_dir: &Path,
        _should_keep_awake: bool,
        _reason: &str,
    ) {
    }

    pub fn stop_keepalive() {}
}

pub use imp::{stop_keepalive, sync_keepalive};

pub fn refresh_backend_keepalive(
    app: Option<&tauri::AppHandle>,
    backend: &crate::backend::BackendState,
) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let lan_up = backend.lan_bridge.is_running();
    let lg_up = backend.libreget_bridge.status(&backend.userdata_dir).running;
    let mtx_up = backend.process_mgr.is_running("matrix");
    let rq_up = backend.process_mgr.is_running("rqbit");
    let a2_up = backend.process_mgr.is_running("aria2c");
    let active = lan_up || lg_up || mtx_up || rq_up || a2_up;
    let mut parts = Vec::new();
    if lan_up {
        parts.push("LAN/DLNA");
    }
    if mtx_up {
        parts.push("MatriX");
    }
    if rq_up {
        parts.push("rqbit");
    }
    if a2_up {
        parts.push("aria2c");
    }
    if lg_up {
        parts.push("LibreGet");
    }
    let reason = if parts.is_empty() {
        "idle".to_string()
    } else {
        parts.join(", ")
    };
    sync_keepalive(app, &backend.userdata_dir, active, &reason);
}
