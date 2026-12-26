//! Engine startup mode & last-session snapshot persistence.
//! Saves all running sidecars + internal bridges (`lan_bridge`, `libreget_bridge`) on exit
//! so the next launch can restore the exact active set (default: `restore_last`).

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static EXIT_SNAPSHOT_SAVED: AtomicBool = AtomicBool::new(false);

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::backend::process_mgr::ProcessManager;

pub const ENGINE_RESTORE_MODE_LAST: &str = "restore_last";
pub const ENGINE_RESTORE_MODE_DEFAULTS: &str = "defaults";

pub const TRACKED_SIDECARS: &[&str] = &[
    "matrix",
    "rqbit",
    "aria2c",
    "tor",
    "asrx_p2p",
    "amnezia_box",
    "lyrebird",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EngineRestoreSettings {
    #[serde(default = "default_mode")]
    pub mode: String,
}

fn default_mode() -> String {
    ENGINE_RESTORE_MODE_LAST.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineSessionSnapshot {
    pub engines: Vec<String>,
    pub saved_at: i64,
}

fn settings_path(userdata_dir: &Path) -> std::path::PathBuf {
    userdata_dir.join("engine_restore_settings.json")
}

fn snapshot_path(userdata_dir: &Path) -> std::path::PathBuf {
    userdata_dir.join("engines_last_session.json")
}

pub fn load_engine_restore_mode(userdata_dir: &Path) -> String {
    let raw = match fs::read_to_string(settings_path(userdata_dir)) {
        Ok(s) => s,
        Err(_) => return default_mode(),
    };
    let parsed: EngineRestoreSettings = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return default_mode(),
    };
    if parsed.mode == ENGINE_RESTORE_MODE_DEFAULTS {
        ENGINE_RESTORE_MODE_DEFAULTS.to_string()
    } else {
        ENGINE_RESTORE_MODE_LAST.to_string()
    }
}

pub fn save_engine_restore_mode(userdata_dir: &Path, mode: &str) -> Result<String, String> {
    let normalized = if mode == ENGINE_RESTORE_MODE_DEFAULTS {
        ENGINE_RESTORE_MODE_DEFAULTS
    } else {
        ENGINE_RESTORE_MODE_LAST
    };
    let payload = EngineRestoreSettings {
        mode: normalized.to_string(),
    };
    let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| format!("serialize error: {e}"))?;
    let p = settings_path(userdata_dir);
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("write tmp error: {e}"))?;
    if p.exists() {
        let _ = fs::remove_file(&p);
    }
    fs::rename(&tmp, &p).map_err(|e| format!("rename error: {e}"))?;
    Ok(normalized.to_string())
}

pub fn save_running_engines_snapshot(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    lan_bridge_on: bool,
    libreget_bridge_on: bool,
) -> Vec<String> {
    let running = process_mgr.list_running(userdata_dir);
    let mut engines: Vec<String> = Vec::new();
    for id in TRACKED_SIDECARS {
        if running.iter().any(|r| r.id == *id) || process_mgr.is_running(id) {
            engines.push((*id).to_string());
        }
    }
    if lan_bridge_on {
        engines.push("lan_bridge".to_string());
    }
    if libreget_bridge_on {
        engines.push("libreget_bridge".to_string());
    }
    let snap = EngineSessionSnapshot {
        engines: engines.clone(),
        saved_at: Utc::now().timestamp(),
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&snap) {
        let p = snapshot_path(userdata_dir);
        let tmp = p.with_extension("json.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            if p.exists() {
                let _ = fs::remove_file(&p);
            }
            let _ = fs::rename(&tmp, &p);
        }
    }
    engines
}

pub fn save_exit_snapshot_once(
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    lan_bridge_on: bool,
    libreget_bridge_on: bool,
) -> Vec<String> {
    if EXIT_SNAPSHOT_SAVED.swap(true, Ordering::SeqCst) {
        return Vec::new();
    }
    save_running_engines_snapshot(userdata_dir, process_mgr, lan_bridge_on, libreget_bridge_on)
}

pub fn load_running_engines_snapshot(userdata_dir: &Path) -> Option<EngineSessionSnapshot> {
    let raw = fs::read_to_string(snapshot_path(userdata_dir)).ok()?;
    serde_json::from_str::<EngineSessionSnapshot>(&raw).ok()
}
