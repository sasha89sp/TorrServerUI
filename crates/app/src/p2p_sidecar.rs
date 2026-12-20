//! Standalone process manager for the `asrx-p2p` sidecar binary.
//! Used when `torrserver-app` is built without the opt-in `p2p-community` monolith feature.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use torrserver_core::{SearchResult, StorageCategoryStats};
use torrserver_platform::{register_sidecar_child, unregister_sidecar_pid};

#[path = "p2p_sidecar_http.rs"]
mod http;

use self::http::{
    disk_storage_sizes, generate_ephemeral_token, http_request_loopback, parse_ready_port,
    percent_encode, value_to_search_result,
};

const READY_TIMEOUT: Duration = Duration::from_secs(12);
const SIDECAR_NAME: &str = "asrx-p2p";

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct SidecarProcess {
    child: Child,
    port: u16,
    token: String,
}

pub struct P2pSidecarClient {
    p2p_root: PathBuf,
    proc_state: Mutex<Option<SidecarProcess>>,
    starting: AtomicBool,
    poll_loop_active: AtomicBool,
    last_seq: AtomicU64,
    current_room: Mutex<String>,
    pub(crate) ui_cache: Mutex<crate::p2p_sidecar_cache::SidecarUiCache>,
}

impl P2pSidecarClient {
    pub fn new(p2p_root: PathBuf) -> Self {
        Self {
            p2p_root,
            proc_state: Mutex::new(None),
            starting: AtomicBool::new(false),
            poll_loop_active: AtomicBool::new(false),
            last_seq: AtomicU64::new(0),
            current_room: Mutex::new("community-ru".to_string()),
            ui_cache: Mutex::new(crate::p2p_sidecar_cache::SidecarUiCache::default()),
        }
    }

    pub fn p2p_root(&self) -> &Path {
        &self.p2p_root
    }

    pub fn current_room(&self) -> String {
        self.current_room
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "community-ru".to_string())
    }

    pub fn set_current_room(&self, room_id: &str) {
        if let Ok(mut g) = self.current_room.lock() {
            *g = room_id.trim().to_string();
        }
    }

    pub fn claim_poll_loop(&self) -> bool {
        !self.poll_loop_active.swap(true, Ordering::SeqCst)
    }

    pub fn release_poll_loop(&self) {
        self.poll_loop_active.store(false, Ordering::SeqCst);
    }

    pub fn is_running(&self) -> bool {
        let Ok(mut guard) = self.proc_state.lock() else {
            return false;
        };
        let Some(proc) = guard.as_mut() else {
            return false;
        };
        match proc.child.try_wait() {
            Ok(None) => true,
            _ => {
                unregister_sidecar_pid(SIDECAR_NAME);
                *guard = None;
                false
            }
        }
    }

    pub fn active_port(&self) -> Option<u16> {
        let mut guard = self.proc_state.lock().ok()?;
        let proc = guard.as_mut()?;
        match proc.child.try_wait() {
            Ok(None) => Some(proc.port),
            _ => {
                unregister_sidecar_pid(SIDECAR_NAME);
                *guard = None;
                None
            }
        }
    }

    pub fn find_binary(&self) -> Option<PathBuf> {
        let bin_name = sidecar_binary_name();
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(user_data) = self.p2p_root.parent() {
            candidates.push(user_data.join("modules").join(SIDECAR_NAME).join(bin_name));
            if bin_name != SIDECAR_NAME {
                candidates.push(
                    user_data
                        .join("modules")
                        .join(SIDECAR_NAME)
                        .join(SIDECAR_NAME),
                );
            }
        }
        #[cfg(target_os = "android")]
        if let Some(native_dir) = torrserver_platform::android_native_library_dir() {
            candidates.push(native_dir.join("libasrx_p2p.so"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join(bin_name));
                candidates.push(dir.join("sidecars").join(bin_name));
                if cfg!(target_os = "macos") {
                    candidates.push(dir.join("..").join("MacOS").join(SIDECAR_NAME));
                }
            }
        }
        candidates
            .into_iter()
            .find(|p| p.is_file())
            .or_else(|| find_in_path(bin_name))
    }

    pub fn has_binary(&self) -> bool {
        self.find_binary().is_some()
    }

    pub fn ensure_started(&self, enabled: bool, relay_only: bool) -> Result<(), String> {
        if self.is_running() {
            return Ok(());
        }
        if self.starting.swap(true, Ordering::SeqCst) {
            let deadline = Instant::now() + READY_TIMEOUT;
            while Instant::now() < deadline {
                if self.is_running() {
                    return Ok(());
                }
                if !self.starting.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            return if self.is_running() {
                Ok(())
            } else {
                Err("Не удалось дождаться запуска модуля asrx-p2p.".to_string())
            };
        }
        let res = self.spawn_inner(enabled, relay_only);
        self.starting.store(false, Ordering::SeqCst);
        res
    }

    fn spawn_inner(&self, enabled: bool, relay_only: bool) -> Result<(), String> {
        let bin = self.find_binary().ok_or_else(|| {
            "Отдельный модуль asrx-p2p не найден. Положите его рядом с AsrX или в UserData/modules/asrx-p2p/."
                .to_string()
        })?;
        let _ = std::fs::create_dir_all(&self.p2p_root);

        let token = generate_ephemeral_token();
        let mut cmd = Command::new(&bin);
        cmd.arg("--data-dir")
            .arg(&self.p2p_root)
            .arg("--bind")
            .arg("127.0.0.1:0")
            .arg("--enabled")
            .arg(if enabled { "true" } else { "false" })
            .arg("--relay-only")
            .arg(if relay_only { "true" } else { "false" })
            .env("ASRX_P2P_TOKEN", &token)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Ошибка запуска {}: {e}", bin.display()))?;
        register_sidecar_child(SIDECAR_NAME, &child, true);

        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            unregister_sidecar_pid(SIDECAR_NAME);
            return Err("Не удалось открыть stdout модуля asrx-p2p.".to_string());
        };

        let (tx, rx) = mpsc::channel::<Result<u16, String>>();
        std::thread::Builder::new()
            .name("asrx-p2p-stdout".to_string())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                let mut sent_ready = false;
                for line_res in reader.lines() {
                    let Ok(line) = line_res else { break };
                    if !sent_ready {
                        if let Some(port) = parse_ready_port(&line) {
                            let _ = tx.send(Ok(port));
                            sent_ready = true;
                        }
                    }
                }
                if !sent_ready {
                    let _ = tx.send(Err(
                        "Модуль asrx-p2p завершился до сигнала готовности.".to_string(),
                    ));
                }
            })
            .map_err(|e| format!("Не удалось создать поток чтения stdout: {e}"))?;

        let port = match rx.recv_timeout(READY_TIMEOUT) {
            Ok(Ok(p)) => p,
            Ok(Err(err)) => {
                let _ = child.kill();
                let _ = child.wait();
                unregister_sidecar_pid(SIDECAR_NAME);
                return Err(err);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                unregister_sidecar_pid(SIDECAR_NAME);
                return Err("Таймаут ожидания ответа ASRX_P2P_READY.".to_string());
            }
        };

        self.last_seq.store(0, Ordering::SeqCst);
        if let Ok(mut guard) = self.proc_state.lock() {
            *guard = Some(SidecarProcess { child, port, token });
        }
        Ok(())
    }

    fn endpoint(&self) -> Option<(u16, String)> {
        let mut guard = self.proc_state.lock().ok()?;
        let proc = guard.as_mut()?;
        match proc.child.try_wait() {
            Ok(None) => Some((proc.port, proc.token.clone())),
            _ => {
                unregister_sidecar_pid(SIDECAR_NAME);
                *guard = None;
                None
            }
        }
    }

    pub fn send_command_json(&self, payload: &Value) -> Result<bool, String> {
        let (port, token) = self
            .endpoint()
            .ok_or_else(|| "Модуль asrx-p2p не запущен.".to_string())?;
        let body = serde_json::to_string(payload).map_err(|e| e.to_string())?;
        let (status, resp_body) =
            http_request_loopback(port, &token, "POST", "/api/command", Some(&body))?;
        if status != 200 {
            return Err(format!("asrx-p2p /api/command HTTP {status}: {resp_body}"));
        }
        let parsed: Value = serde_json::from_str(&resp_body).unwrap_or(Value::Null);
        Ok(parsed.get("ok").and_then(Value::as_bool).unwrap_or(false))
    }

    pub fn send_set_enabled(&self, enabled: bool) -> Result<bool, String> {
        self.send_command_json(&json!({ "cmd": "set_enabled", "data": enabled }))
    }

    pub fn poll_events(&self) -> Result<Vec<(u64, Value)>, String> {
        let (port, token) = self
            .endpoint()
            .ok_or_else(|| "Модуль asrx-p2p не запущен.".to_string())?;
        let after = self.last_seq.load(Ordering::SeqCst);
        let path = format!("/api/events?after={after}");
        let (status, resp_body) = http_request_loopback(port, &token, "GET", &path, None)?;
        if status != 200 {
            return Err(format!("asrx-p2p /api/events HTTP {status}"));
        }
        let val: Value = serde_json::from_str(&resp_body).map_err(|e| e.to_string())?;
        if let Some(next_seq) = val.get("next_seq").and_then(Value::as_u64) {
            self.last_seq.fetch_max(next_seq, Ordering::SeqCst);
        }
        let mut out = Vec::new();
        if let Some(items) = val.get("events").and_then(Value::as_array) {
            for item in items {
                let seq = item.get("seq").and_then(Value::as_u64).unwrap_or(0);
                if let Some(payload) = item.get("payload") {
                    out.push((seq, payload.clone()));
                }
            }
        }
        Ok(out)
    }

    pub fn search_offline(
        &self,
        query: &str,
        music: bool,
        include_unverified: bool,
        limit: usize,
    ) -> Vec<SearchResult> {
        if let Some((port, token)) = self.endpoint() {
            let path = format!(
                "/api/search?q={}&music={}&unverified={}&limit={}",
                percent_encode(query.trim()),
                u8::from(music),
                u8::from(include_unverified),
                limit.clamp(1, 120)
            );
            if let Ok((200, body)) = http_request_loopback(port, &token, "GET", &path, None) {
                if let Some(arr) = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| v.get("items").and_then(Value::as_array).cloned())
                {
                    return arr.iter().filter_map(value_to_search_result).collect();
                }
            }
        }
        torrserver_infra::search_p2p_index_offline(
            &self.p2p_root.join("torrents_index.db"),
            query,
            music,
            include_unverified,
            limit,
        )
    }

    pub fn collect_storage_categories(&self) -> Vec<StorageCategoryStats> {
        let disk_fallback = || {
            let (_, idx, chat, blobs, count) = disk_storage_sizes(&self.p2p_root);
            let verified =
                torrserver_infra::read_p2p_index_verified_count(&self.p2p_root.join("torrents_index.db"));
            (verified, idx, chat, blobs, count)
        };
        let (idx_count, idx_bytes, chat_bytes, blobs_bytes, blobs_count) =
            if let Some((port, token)) = self.endpoint() {
                http_request_loopback(port, &token, "GET", "/api/storage", None)
                    .ok()
                    .and_then(|(code, body)| (code == 200).then_some(body))
                    .and_then(|body| serde_json::from_str::<Value>(&body).ok())
                    .map(|v| {
                        (
                            v.get("verified_index_count").and_then(Value::as_u64).unwrap_or(0),
                            v.get("index_db_bytes").and_then(Value::as_u64).unwrap_or(0),
                            v.get("chat_db_bytes").and_then(Value::as_u64).unwrap_or(0),
                            v.get("blobs_bytes").and_then(Value::as_u64).unwrap_or(0),
                            v.get("blobs_count").and_then(Value::as_u64).unwrap_or(0),
                        )
                    })
                    .unwrap_or_else(disk_fallback)
            } else {
                disk_fallback()
            };

        let mut out = Vec::new();
        if idx_bytes > 0 || idx_count > 0 {
            out.push(StorageCategoryStats {
                id: "p2p_torrent_index".to_string(),
                title: "Офлайн-индекс торрентов (torrents_index.db)".to_string(),
                description: if idx_count > 0 {
                    format!("Записей в офлайн-поиске: {idx_count}")
                } else {
                    "Локальный офлайн-индекс (RuTor + музыка)".to_string()
                },
                bytes: idx_bytes,
                item_count: idx_count,
                can_clear: false,
                clear_label: String::new(),
                tone: 1,
            });
        }
        if chat_bytes > 0 {
            out.push(StorageCategoryStats {
                id: "p2p_chat_db".to_string(),
                title: "P2P-чаты и закладки (chat.db)".to_string(),
                description: "Локальная история чатов, комнат и закладок".to_string(),
                bytes: chat_bytes,
                item_count: 1,
                can_clear: false,
                clear_label: String::new(),
                tone: 0,
            });
        }
        if blobs_bytes > 0 {
            out.push(StorageCategoryStats {
                id: "p2p_blobs".to_string(),
                title: "Кэш вложений P2P (blobs)".to_string(),
                description: format!(
                    "Файлов в кэше: {blobs_count} (закреплённое и каталог защищены)"
                ),
                bytes: blobs_bytes,
                item_count: blobs_count,
                can_clear: true,
                clear_label: "Очистить кэш P2P".to_string(),
                tone: 0,
            });
        }
        out
    }

    pub fn clear_p2p_blobs(&self) -> u64 {
        let Some((port, token)) = self.endpoint() else {
            return 0;
        };
        let Ok((200, body)) =
            http_request_loopback(port, &token, "POST", "/api/storage/clear-blobs", Some("{}"))
        else {
            return 0;
        };
        serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| v.get("freed_bytes").and_then(Value::as_u64))
            .unwrap_or(0)
    }

    pub fn shutdown(&self) {
        let Some(mut proc) = self.proc_state.lock().ok().and_then(|mut g| g.take()) else {
            return;
        };
        let _ = http_request_loopback(proc.port, &proc.token, "POST", "/api/shutdown", Some("{}"));
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if matches!(proc.child.try_wait(), Ok(Some(_))) {
                unregister_sidecar_pid(SIDECAR_NAME);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = proc.child.kill();
        let _ = proc.child.wait();
        unregister_sidecar_pid(SIDECAR_NAME);
    }
}

fn sidecar_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "asrx-p2p.exe"
    } else if cfg!(target_os = "android") {
        "libasrx_p2p.so"
    } else {
        "asrx-p2p"
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|d| d.join(name))
        .find(|c| c.is_file())
}
