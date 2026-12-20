//! External `rqbit` sidecar process manager (default backend).
//! Launches the prebuilt `rqbit` binary on `127.0.0.1:<free_port>` with HTTP REST API,
//! caches snapshots/files via a background poller so UI reads never block, and shuts down cleanly on idle/exit.

use crate::sidecar_http::{
    http_get_json, http_post_bytes, http_post_empty, http_post_json, pick_free_loopback_port,
    url_encode_component,
};
use crate::{
    load_torrent_meta_bytes, match_file_index, RqbitConfig, RqbitStartRequest, RqbitStartedTask,
    RqbitTorrentSnapshot,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static EXTRA_SEARCH_DIRS: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
static ON_CHILD_SPAWN: OnceLock<fn(&Child)> = OnceLock::new();
static ON_CHILD_STOP: OnceLock<fn()> = OnceLock::new();

/// Registers extra search directories (e.g. Android `nativeLibraryDir` or `UserData/rqbit`).
pub fn register_rqbit_search_dirs(dirs: Vec<PathBuf>) {
    let cell = EXTRA_SEARCH_DIRS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut g) = cell.lock() {
        *g = dirs;
    }
}

/// Registers host hooks for OS Job Object binding and PID-file cleanup without adding platform deps.
pub fn register_rqbit_process_hooks(on_spawn: fn(&Child), on_stop: fn()) {
    let _ = ON_CHILD_SPAWN.set(on_spawn);
    let _ = ON_CHILD_STOP.set(on_stop);
}

pub fn locate_rqbit_binary(state_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let names: &[&str] = &["rqbit.exe"];
    #[cfg(target_os = "android")]
    let names: &[&str] = &["librqbit_bin.so", "rqbit"];
    #[cfg(all(not(target_os = "windows"), not(target_os = "android")))]
    let names: &[&str] = &["rqbit"];

    // 1. User-updated binary in UserData/rqbit takes precedence.
    for name in names {
        let p = state_dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. Registered platform dirs (e.g. Android W^X nativeLibraryDir).
    if let Some(cell) = EXTRA_SEARCH_DIRS.get() {
        if let Ok(dirs) = cell.lock() {
            for dir in dirs.iter() {
                for name in names {
                    let p = dir.join(name);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }

    // 3. Bundled next to current executable or macOS Contents/Resources.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
            #[cfg(target_os = "macos")]
            if let Some(contents) = dir.parent() {
                let res = contents.join("Resources").join("rqbit");
                if res.is_file() {
                    return Some(res);
                }
            }
        }
    }

    // 4. System PATH fallback.
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            for name in names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    None
}

#[derive(Default)]
pub(crate) struct SidecarCache {
    pub(crate) snapshots: HashMap<usize, RqbitTorrentSnapshot>,
    pub(crate) files: HashMap<usize, Vec<(usize, PathBuf, u64)>>,
    pub(crate) selected_files: HashMap<usize, HashSet<usize>>,
    pub(crate) live_down_bps: u64,
    pub(crate) live_up_bps: u64,
    pub(crate) active_downloads: u32,
    pub(crate) active_seeding: u32,
}

pub(crate) struct SidecarSession {
    pub(crate) port: u16,
    child: Option<Child>,
    poller_abort: Option<tokio::task::AbortHandle>,
    pub(crate) cache: Arc<Mutex<SidecarCache>>,
}

impl SidecarSession {
    pub(crate) fn is_alive(&mut self) -> bool {
        if let Some(ref mut child) = self.child {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.child = None;
                    return false;
                }
            }
        }
        false
    }

    pub(crate) fn stop(&mut self) {
        if let Some(h) = self.poller_abort.take() {
            h.abort();
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(cb) = ON_CHILD_STOP.get() {
            cb();
        }
    }
}

impl Drop for SidecarSession {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) async fn spawn_sidecar(
    cfg: &RqbitConfig,
    seeding_ids: Arc<Mutex<HashSet<usize>>>,
) -> Result<SidecarSession, String> {
    let bin = locate_rqbit_binary(&cfg.state_dir).ok_or_else(|| {
        format!(
            "Бинарник rqbit не найден рядом с приложением или в {}. Установите/обновите его в Настройках или переключитесь на MatriX / aria2c.",
            cfg.state_dir.display()
        )
    })?;

    let _ = std::fs::create_dir_all(&cfg.default_output_dir);
    let _ = std::fs::create_dir_all(&cfg.state_dir);
    let port = pick_free_loopback_port()?;
    let bt_port = if cfg.bt_port == 0 { 51513 } else { cfg.bt_port };

    let mut cmd = Command::new(&bin);
    cmd.arg("--http-api-listen-addr")
        .arg(format!("127.0.0.1:{port}"))
        .arg("server")
        .arg("start")
        .arg(&cfg.default_output_dir)
        .env("RQBIT_LISTEN_PORT", bt_port.to_string())
        .env("RQBIT_UPNP", if cfg.upnp_enabled { "1" } else { "0" })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !cfg.dht_pex_enabled {
        cmd.arg("--disable-dht");
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить rqbit ({}): {e}", bin.display()))?;
    if let Some(cb) = ON_CHILD_SPAWN.get() {
        cb(&child);
    }

    // Wait up to 8s for the local HTTP API to come online.
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut ready = false;
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("Процесс rqbit завершился при запуске ({status})"));
        }
        if http_get_json(port, "/torrents").await.is_ok() {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }

    if !ready {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Таймаут запуска локального HTTP API rqbit (8 с)".to_string());
    }

    let cache = Arc::new(Mutex::new(SidecarCache::default()));
    let poller_abort = spawn_poller(port, Arc::clone(&cache), seeding_ids);

    Ok(SidecarSession {
        port,
        child: Some(child),
        poller_abort: Some(poller_abort),
        cache,
    })
}

fn spawn_poller(
    port: u16,
    cache: Arc<Mutex<SidecarCache>>,
    seeding_ids: Arc<Mutex<HashSet<usize>>>,
) -> tokio::task::AbortHandle {
    tokio::spawn(async move {
        loop {
            refresh_cache(port, &cache, &seeding_ids).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
    .abort_handle()
}

async fn refresh_cache(
    port: u16,
    cache: &Arc<Mutex<SidecarCache>>,
    seeding_ids: &Arc<Mutex<HashSet<usize>>>,
) {
    let Ok(list_json) = http_get_json(port, "/torrents").await else {
        return;
    };
    let Some(items) = list_json.get("torrents").and_then(Value::as_array) else {
        return;
    };
    let seeding_set = seeding_ids
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let mut next_snaps = HashMap::new();
    let mut live_down_bps = 0u64;
    let mut live_up_bps = 0u64;
    let mut active_downloads = 0u32;
    let mut active_seeding = 0u32;

    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_u64).map(|v| v as usize) else {
            continue;
        };
        let Ok(st) = http_get_json(port, &format!("/torrents/{id}/stats/v1")).await else {
            continue;
        };
        let state_str = st.get("state").and_then(Value::as_str).unwrap_or("");
        let is_live = state_str.eq_ignore_ascii_case("live");
        let is_paused = state_str.eq_ignore_ascii_case("paused");
        let is_initializing = state_str.eq_ignore_ascii_case("initializing");
        let finished = st.get("finished").and_then(Value::as_bool).unwrap_or(false);
        let progress_bytes = st.get("progress_bytes").and_then(Value::as_u64).unwrap_or(0);
        let total_bytes = st.get("total_bytes").and_then(Value::as_u64).unwrap_or(0);
        let uploaded_bytes = st.get("uploaded_bytes").and_then(Value::as_u64).unwrap_or(0);
        let error = st
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from);

        let down_bps = speed_mbps_to_bps(st.pointer("/live/download_speed/mbps"));
        let up_bps = speed_mbps_to_bps(st.pointer("/live/upload_speed/mbps"));

        if is_live {
            live_down_bps = live_down_bps.saturating_add(down_bps);
            live_up_bps = live_up_bps.saturating_add(up_bps);
            if finished || seeding_set.contains(&id) {
                active_seeding = active_seeding.saturating_add(1);
            } else {
                active_downloads = active_downloads.saturating_add(1);
            }
        }

        next_snaps.insert(
            id,
            RqbitTorrentSnapshot {
                torrent_id: id,
                is_live,
                is_paused,
                is_initializing,
                finished,
                progress_bytes,
                total_bytes,
                uploaded_bytes,
                down_bps,
                up_bps,
                error,
            },
        );
    }

    if let Ok(mut g) = cache.lock() {
        g.snapshots = next_snaps;
        g.live_down_bps = live_down_bps;
        g.live_up_bps = live_up_bps;
        g.active_downloads = active_downloads;
        g.active_seeding = active_seeding;
    }
}

fn speed_mbps_to_bps(v: Option<&Value>) -> u64 {
    let mbps = v.and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
    (mbps * 125_000.0) as u64
}

pub(crate) async fn sidecar_add_torrent(
    port: u16,
    cfg: &RqbitConfig,
    req: &RqbitStartRequest,
    cache: &Arc<Mutex<SidecarCache>>,
) -> Result<RqbitStartedTask, String> {
    let _ = std::fs::create_dir_all(&req.output_dir);
    let out_enc = url_encode_component(&req.output_dir.to_string_lossy());
    let path = format!("/torrents?overwrite=true&output_folder={out_enc}");

    let (status, resp_body) = if let Some(bytes) =
        load_torrent_meta_bytes(&cfg.torrents_meta_dir, &req.hash)
    {
        http_post_bytes(port, &path, "application/x-bittorrent", &bytes).await?
    } else if !req.magnet.trim().is_empty() {
        http_post_bytes(port, &path, "text/plain", req.magnet.trim().as_bytes()).await?
    } else {
        return Err("Недостаточно метаданных (magnet / .torrent) для запуска в rqbit".to_string());
    };

    if !(200..300).contains(&status) {
        let text = String::from_utf8_lossy(&resp_body);
        return Err(format!("rqbit add_torrent HTTP {status}: {}", text.trim()));
    }

    let val: Value = serde_json::from_slice(&resp_body)
        .map_err(|e| format!("Некорректный JSON ответа rqbit add_torrent: {e}"))?;
    let torrent_id = val
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| "rqbit не вернул id торрента".to_string())? as usize;

    let files_meta = wait_for_files(port, torrent_id).await?;
    let files_indexed: Vec<(usize, PathBuf, u64)> = files_meta
        .iter()
        .enumerate()
        .map(|(i, (p, len))| (i, p.clone(), *len))
        .collect();

    let matched_idx = match_file_index(
        &files_meta,
        &req.target_file_name,
        req.target_file_id,
        req.target_file_size,
    );

    if let Some(idx) = matched_idx {
        let mut set = cache
            .lock()
            .ok()
            .and_then(|g| g.selected_files.get(&torrent_id).cloned())
            .unwrap_or_default();
        set.insert(idx);
        let indices: Vec<usize> = set.iter().copied().collect();
        let _ = sidecar_update_only_files(port, torrent_id, &indices).await;
        if let Ok(mut g) = cache.lock() {
            g.selected_files.insert(torrent_id, set);
        }
    }

    if let Ok(mut g) = cache.lock() {
        g.files.insert(torrent_id, files_indexed);
    }

    let (resolved_disk_path, selected_file_len) = if let Some(idx) = matched_idx {
        let (rel, len) = &files_meta[idx];
        (Some(req.output_dir.join(rel)), *len)
    } else {
        let total = files_meta.iter().map(|(_, l)| *l).sum();
        (None, total)
    };

    Ok(RqbitStartedTask {
        torrent_id,
        selected_file_index: matched_idx,
        resolved_disk_path,
        selected_file_len,
    })
}

async fn wait_for_files(port: u16, torrent_id: usize) -> Result<Vec<(PathBuf, u64)>, String> {
    let deadline = Instant::now() + Duration::from_secs(40);
    while Instant::now() < deadline {
        if let Ok(detail) = http_get_json(port, &format!("/torrents/{torrent_id}")).await {
            if let Some(arr) = detail.get("files").and_then(Value::as_array) {
                if !arr.is_empty() {
                    let parsed = arr
                        .iter()
                        .map(|f| {
                            let name = f.get("name").and_then(Value::as_str).unwrap_or("");
                            let len = f.get("length").and_then(Value::as_u64).unwrap_or(0);
                            (PathBuf::from(name), len)
                        })
                        .collect();
                    return Ok(parsed);
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    Err("Таймаут получения метаданных торрента в rqbit (40 с)".to_string())
}

pub(crate) async fn sidecar_pause(port: u16, id: usize) -> Result<(), String> {
    http_post_empty(port, &format!("/torrents/{id}/pause")).await
}

pub(crate) async fn sidecar_start(port: u16, id: usize) -> Result<(), String> {
    http_post_empty(port, &format!("/torrents/{id}/start")).await
}

pub(crate) async fn sidecar_forget(port: u16, id: usize) -> Result<(), String> {
    http_post_empty(port, &format!("/torrents/{id}/forget")).await
}

pub(crate) async fn sidecar_update_only_files(
    port: u16,
    id: usize,
    indices: &[usize],
) -> Result<(), String> {
    let payload = json!({ "only_files": indices });
    http_post_json(port, &format!("/torrents/{id}/update_only_files"), &payload).await
}

pub(crate) async fn sidecar_list_live_ids(port: u16) -> Vec<usize> {
    let Ok(val) = http_get_json(port, "/torrents").await else {
        return Vec::new();
    };
    val.get("torrents")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("id").and_then(Value::as_u64).map(|v| v as usize))
                .collect()
        })
        .unwrap_or_default()
}
