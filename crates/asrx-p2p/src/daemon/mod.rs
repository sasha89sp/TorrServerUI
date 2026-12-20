pub mod http;

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

use crate::network::{DevicePowerSnapshot, P2pRuntimePolicy};
use crate::storage::{
    clear_evictable_blobs_safe, dir_size_and_count, sqlite_family_size, ChatDb, IndexDb,
    StoragePaths, UntouchableSet,
};
use crate::ui_bridge::{
    spawn_p2p_worker_thread, FallbackSearchBridge, P2pBridgeHandle, P2pStatusView, P2pUiCommand,
    P2pUiEvent, P2pUiSink, P2pWorkerConfig,
};
use crate::crypto::QuorumKeySet;
use crate::updater::default_maintainer_keyset;
use crate::PROTOCOL_VERSION;

use self::http::{constant_time_eq, query_param, read_http_request, write_json_response};

const MAX_EVENT_RING: usize = 512;

#[derive(Debug, Clone)]
pub struct DaemonConfig {
    pub data_dir: PathBuf,
    pub bind_addr: SocketAddr,
    pub bearer_token: Option<String>,
    pub enabled: bool,
    pub relay_only: bool,
}

#[derive(Debug, Clone, Serialize)]
struct SequencedEvent {
    seq: u64,
    payload: P2pUiEvent,
}

struct EventRing {
    next_seq: u64,
    items: VecDeque<SequencedEvent>,
}

struct DaemonState {
    paths: StoragePaths,
    token: Option<String>,
    handle: P2pBridgeHandle,
    status: Mutex<P2pStatusView>,
    events: Mutex<EventRing>,
    index_db: Mutex<Option<Arc<IndexDb>>>,
    shutdown: Notify,
}

struct DaemonSink {
    state: Arc<DaemonState>,
}

impl P2pUiSink for DaemonSink {
    fn emit(&self, event: P2pUiEvent) {
        if let P2pUiEvent::StatusChanged(ref st) = event {
            if let Ok(mut g) = self.state.status.lock() {
                *g = st.clone();
            }
        }
        if let Ok(mut ring) = self.state.events.lock() {
            let seq = ring.next_seq;
            ring.next_seq = ring.next_seq.saturating_add(1);
            if ring.items.len() >= MAX_EVENT_RING {
                ring.items.pop_front();
            }
            ring.items.push_back(SequencedEvent {
                seq,
                payload: event,
            });
        }
    }
}

impl DaemonState {
    fn open_index_if_present(&self) -> Option<Arc<IndexDb>> {
        if let Ok(g) = self.index_db.lock() {
            if let Some(db) = g.as_ref() {
                return Some(Arc::clone(db));
            }
        }
        if !self.paths.torrents_index_db.is_file() {
            return None;
        }
        let db = Arc::new(IndexDb::open(&self.paths.torrents_index_db).ok()?);
        if let Ok(mut g) = self.index_db.lock() {
            *g = Some(Arc::clone(&db));
        }
        Some(db)
    }

    fn is_authorized(&self, auth_header: &str) -> bool {
        let Some(ref expected) = self.token else {
            return true;
        };
        let expected_full = format!("Bearer {expected}");
        constant_time_eq(auth_header.as_bytes(), expected_full.as_bytes())
    }
}

/// Starts the standalone `asrx-p2p` daemon HTTP/1.1 loopback server and P2P worker thread.
pub async fn run_daemon_server(cfg: DaemonConfig) -> Result<(), String> {
    if !cfg.bind_addr.ip().is_loopback() {
        return Err("asrx-p2p daemon refuses to bind non-loopback address".to_string());
    }
    let paths = StoragePaths::from_root(cfg.data_dir);
    paths.ensure_dirs().map_err(|e| format!("failed to prepare P2P dirs: {e}"))?;

    let listener = TcpListener::bind(cfg.bind_addr)
        .await
        .map_err(|e| format!("failed to bind {}: {e}", cfg.bind_addr))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr failed: {e}"))?;

    let mut worker_cfg = P2pWorkerConfig::portable_default(paths.clone());
    worker_cfg.quorum_keys = default_maintainer_keyset().unwrap_or(QuorumKeySet {
        epoch: 1,
        threshold_m: 1,
        guardians: Vec::new(),
    });
    worker_cfg.runtime_policy = P2pRuntimePolicy {
        enabled: cfg.enabled,
        relay_only: cfg.relay_only,
        ..P2pRuntimePolicy::default()
    };

    let state_slot: Arc<Mutex<Option<Arc<DaemonState>>>> = Arc::new(Mutex::new(None));
    let sink_bridge = Arc::new(DeferredSink {
        inner: Arc::clone(&state_slot),
    });

    let (handle, join) =
        spawn_p2p_worker_thread(worker_cfg, sink_bridge, DevicePowerSnapshot::default())
            .map_err(|e| format!("failed to spawn P2P worker: {e}"))?;

    let state = Arc::new(DaemonState {
        paths,
        token: cfg.bearer_token,
        handle: handle.clone(),
        status: Mutex::new(P2pStatusView {
            enabled: cfg.enabled,
            relay_only: cfg.relay_only,
            ..P2pStatusView::default()
        }),
        events: Mutex::new(EventRing {
            next_seq: 1,
            items: VecDeque::new(),
        }),
        index_db: Mutex::new(None),
        shutdown: Notify::new(),
    });
    if let Ok(mut g) = state_slot.lock() {
        *g = Some(Arc::clone(&state));
    }

    // Signal readiness to parent AsrX process on stdout.
    println!("ASRX_P2P_READY {{\"port\":{}}}", local_addr.port());
    let _ = std::io::Write::flush(&mut std::io::stdout());

    loop {
        tokio::select! {
            _ = state.shutdown.notified() => break,
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, _peer)) => {
                        let st = Arc::clone(&state);
                        tokio::spawn(async move {
                            handle_connection(st, stream).await;
                        });
                    }
                    Err(err) => {
                        eprintln!("asrx-p2p accept error: {err}");
                    }
                }
            }
        }
    }

    let _ = handle.try_send(P2pUiCommand::Shutdown);
    let _ = tokio::task::spawn_blocking(move || {
        let _ = join.join();
    })
    .await;
    Ok(())
}

struct DeferredSink {
    inner: Arc<Mutex<Option<Arc<DaemonState>>>>,
}

impl P2pUiSink for DeferredSink {
    fn emit(&self, event: P2pUiEvent) {
        let target = self.inner.lock().ok().and_then(|g| g.clone());
        if let Some(st) = target {
            DaemonSink { state: st }.emit(event);
        }
    }
}

async fn handle_connection(state: Arc<DaemonState>, mut stream: TcpStream) {
    let req = match read_http_request(&mut stream).await {
        Ok(r) => r,
        Err(err) => {
            let body = json!({ "error": err }).to_string();
            write_json_response(&mut stream, 400, "Bad Request", &body).await;
            return;
        }
    };

    if req.method == "GET" && req.path == "/api/health" {
        let body = json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL_VERSION,
        })
        .to_string();
        write_json_response(&mut stream, 200, "OK", &body).await;
        return;
    }

    if !state.is_authorized(&req.authorization) {
        let body = json!({ "error": "unauthorized" }).to_string();
        write_json_response(&mut stream, 401, "Unauthorized", &body).await;
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/status") => {
            let snap = state
                .status
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            let body = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
            write_json_response(&mut stream, 200, "OK", &body).await;
        }
        ("GET", "/api/events") => {
            let after = query_param(&req.query, "after")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let (next_seq, items) = state
                .events
                .lock()
                .map(|ring| {
                    let filtered: Vec<SequencedEvent> = ring
                        .items
                        .iter()
                        .filter(|e| e.seq > after)
                        .cloned()
                        .collect();
                    (ring.next_seq.saturating_sub(1), filtered)
                })
                .unwrap_or((after, Vec::new()));
            let body = json!({ "next_seq": next_seq, "events": items }).to_string();
            write_json_response(&mut stream, 200, "OK", &body).await;
        }
        ("POST", "/api/command") => {
            match serde_json::from_slice::<P2pUiCommand>(&req.body) {
                Ok(cmd) => {
                    let is_shutdown = matches!(cmd, P2pUiCommand::Shutdown);
                    let ok = state.handle.try_send(cmd);
                    if is_shutdown {
                        state.shutdown.notify_waiters();
                    }
                    let body = json!({ "ok": ok }).to_string();
                    write_json_response(&mut stream, 200, "OK", &body).await;
                }
                Err(err) => {
                    let body = json!({ "error": format!("invalid command JSON: {err}") }).to_string();
                    write_json_response(&mut stream, 400, "Bad Request", &body).await;
                }
            }
        }
        ("GET", "/api/search") => {
            let q = query_param(&req.query, "q").unwrap_or_default();
            let music = query_param(&req.query, "music")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let include_unverified = query_param(&req.query, "unverified")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let limit = query_param(&req.query, "limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(40)
                .clamp(1, 120);
            let st = Arc::clone(&state);
            let results = tokio::task::spawn_blocking(move || {
                let Some(db) = st.open_index_if_present() else {
                    return Vec::new();
                };
                let bridge = FallbackSearchBridge::new(db);
                if music {
                    bridge
                        .search_music_fallback(&q, include_unverified, limit)
                        .unwrap_or_default()
                } else {
                    bridge
                        .search_general_fallback(&q, include_unverified, limit)
                        .unwrap_or_default()
                }
            })
            .await
            .unwrap_or_default();
            let body = json!({ "items": results }).to_string();
            write_json_response(&mut stream, 200, "OK", &body).await;
        }
        ("GET", "/api/storage") => {
            let st = Arc::clone(&state);
            let stats = tokio::task::spawn_blocking(move || {
                let verified_count = st
                    .open_index_if_present()
                    .and_then(|db| FallbackSearchBridge::new(db).stats().ok())
                    .map(|s| s.verified_count)
                    .unwrap_or(0);
                let index_bytes = sqlite_family_size(&st.paths.torrents_index_db);
                let chat_bytes = sqlite_family_size(&st.paths.chat_db);
                let (blobs_bytes, blobs_count) = dir_size_and_count(&st.paths.blobs_dir);
                json!({
                    "verified_index_count": verified_count,
                    "index_db_bytes": index_bytes,
                    "chat_db_bytes": chat_bytes,
                    "blobs_bytes": blobs_bytes,
                    "blobs_count": blobs_count,
                })
            })
            .await
            .unwrap_or_else(|_| json!({}));
            write_json_response(&mut stream, 200, "OK", &stats.to_string()).await;
        }
        ("POST", "/api/storage/clear-blobs") => {
            let st = Arc::clone(&state);
            let freed = tokio::task::spawn_blocking(move || {
                let untouchable = UntouchableSet::with_defaults(&st.paths);
                let chat_db = if st.paths.chat_db.is_file() {
                    ChatDb::open(&st.paths.chat_db).ok()
                } else {
                    None
                };
                clear_evictable_blobs_safe(chat_db.as_ref(), &st.paths.blobs_dir, &untouchable)
                    .unwrap_or(0)
            })
            .await
            .unwrap_or(0);
            write_json_response(&mut stream, 200, "OK", &json!({ "freed_bytes": freed }).to_string()).await;
        }
        ("POST", "/api/shutdown") => {
            write_json_response(&mut stream, 200, "OK", r#"{"ok":true}"#).await;
            state.shutdown.notify_waiters();
        }
        _ => {
            write_json_response(&mut stream, 404, "Not Found", r#"{"error":"not_found"}"#).await;
        }
    }
}
