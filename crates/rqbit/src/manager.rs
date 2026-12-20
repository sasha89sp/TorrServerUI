use crate::{
    RqbitConfig, RqbitStartRequest, RqbitStartedTask, RqbitTorrentSnapshot,
};
#[cfg(feature = "engine")]
use crate::{load_torrent_meta_bytes, match_file_index, save_torrent_meta_bytes};
use std::collections::{HashMap, HashSet};
#[cfg(feature = "engine")]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
#[cfg(feature = "engine")]
use std::time::Duration;
use std::time::Instant;

#[cfg(feature = "engine")]
use librqbit::api::TorrentIdOrHash;
#[cfg(feature = "engine")]
use librqbit::limits::LimitsConfig;
#[cfg(feature = "engine")]
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig, ListenerMode,
    ListenerOptions, Session, SessionOptions, SessionPersistenceConfig, TorrentStatsState,
};

#[cfg(not(feature = "engine"))]
use crate::sidecar::{
    locate_rqbit_binary, sidecar_add_torrent, spawn_sidecar, SidecarSession,
};

pub(crate) struct RuntimeInner {
    #[cfg(feature = "engine")]
    pub(crate) session: Option<Arc<Session>>,
    #[cfg(not(feature = "engine"))]
    pub(crate) sidecar: Option<SidecarSession>,
    pub(crate) starting: bool,
    pub(crate) paused_for_stream: bool,
    pub(crate) paused_ids_by_stream: Vec<usize>,
    pub(crate) last_activity_at: Option<Instant>,
    pub(crate) last_error: String,
    pub(crate) active_file_selection: HashMap<usize, HashSet<usize>>,
    pub(crate) seeding_ids: Arc<Mutex<HashSet<usize>>>,
}

impl Default for RuntimeInner {
    fn default() -> Self {
        Self {
            #[cfg(feature = "engine")]
            session: None,
            #[cfg(not(feature = "engine"))]
            sidecar: None,
            starting: false,
            paused_for_stream: false,
            paused_ids_by_stream: Vec::new(),
            last_activity_at: None,
            last_error: String::new(),
            active_file_selection: HashMap::new(),
            seeding_ids: Arc::new(Mutex::new(HashSet::new())),
        }
    }
}

/// On-Demand wrapper around `rqbit` (external sidecar binary by default, or embedded `librqbit` with `feature = "engine"`).
pub struct RqbitManager {
    pub(crate) inner: Mutex<RuntimeInner>,
    init_lock: tokio::sync::Mutex<()>,
}

impl Default for RqbitManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RqbitManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(RuntimeInner::default()),
            init_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn is_available(&self) -> bool {
        #[cfg(feature = "engine")]
        {
            true
        }
        #[cfg(not(feature = "engine"))]
        {
            locate_rqbit_binary(std::path::Path::new("")).is_some()
        }
    }

    pub fn is_running(&self) -> bool {
        #[cfg(feature = "engine")]
        {
            self.inner
                .lock()
                .map(|g| g.session.is_some())
                .unwrap_or(false)
        }
        #[cfg(not(feature = "engine"))]
        {
            self.inner
                .lock()
                .ok()
                .and_then(|mut g| g.sidecar.as_mut().map(SidecarSession::is_alive))
                .unwrap_or(false)
        }
    }

    pub fn is_paused_for_stream(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.paused_for_stream)
            .unwrap_or(false)
    }

    #[cfg(feature = "engine")]
    async fn ensure_session(&self, cfg: &RqbitConfig) -> Result<Arc<Session>, String> {
        if let Some(existing) = self.inner.lock().ok().and_then(|g| g.session.clone()) {
            return Ok(existing);
        }

        let _guard = self.init_lock.lock().await;
        if let Some(existing) = self.inner.lock().ok().and_then(|g| g.session.clone()) {
            return Ok(existing);
        }

        if let Ok(mut g) = self.inner.lock() {
            g.starting = true;
            g.last_error.clear();
        }

        let _ = std::fs::create_dir_all(&cfg.default_output_dir);
        let _ = std::fs::create_dir_all(&cfg.state_dir);
        let _ = std::fs::create_dir_all(&cfg.torrents_meta_dir);

        let bt_port = if cfg.bt_port == 0 { 51513 } else { cfg.bt_port };
        let opts = SessionOptions {
            dht: if cfg.dht_pex_enabled {
                Some(DhtSessionConfig {
                    bootstrap_addrs: None,
                    port: Some(bt_port),
                    persistence: None,
                })
            } else {
                None
            },
            fastresume: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(cfg.state_dir.clone()),
            }),
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr: std::net::SocketAddr::from(([0, 0, 0, 0], bt_port)),
                enable_upnp_port_forwarding: cfg.upnp_enabled,
                ..Default::default()
            }),
            // Direct peer connections only (never route BitTorrent traffic through AmneziaWG/Tor).
            connect: None,
            ratelimits: LimitsConfig {
                download_bps: cfg.download_limit_bps(),
                upload_bps: cfg.upload_limit_bps(),
            },
            disable_local_service_discovery: !cfg.dht_pex_enabled,
            client_name_and_version: Some("AsrX/1.5.0".to_string()),
            ..Default::default()
        };

        let created = Session::new_with_opts(cfg.default_output_dir.clone(), opts)
            .await
            .map_err(|e| format!("Не удалось запустить librqbit: {e}"));

        match created {
            Ok(session) => {
                if let Ok(mut g) = self.inner.lock() {
                    g.session = Some(session.clone());
                    g.starting = false;
                    g.last_activity_at = Some(Instant::now());
                    g.last_error.clear();
                }
                Ok(session)
            }
            Err(err) => {
                if let Ok(mut g) = self.inner.lock() {
                    g.starting = false;
                    g.last_error = err.clone();
                }
                Err(err)
            }
        }
    }

    #[cfg(feature = "engine")]
    pub async fn start_or_attach(
        &self,
        cfg: &RqbitConfig,
        req: RqbitStartRequest,
    ) -> Result<RqbitStartedTask, String> {
        let session = self.ensure_session(cfg).await?;
        let _ = std::fs::create_dir_all(&req.output_dir);

        let cached_bytes = load_torrent_meta_bytes(&cfg.torrents_meta_dir, &req.hash);
        let add = if let Some(bytes) = cached_bytes {
            AddTorrent::from_bytes(bytes)
        } else if !req.magnet.trim().is_empty() {
            AddTorrent::from_url(req.magnet.clone())
        } else {
            return Err("Недостаточно метаданных (magnet / .torrent) для запуска в librqbit".to_string());
        };

        let trackers = if req.extra_trackers.is_empty() {
            None
        } else {
            Some(req.extra_trackers.clone())
        };

        let add_opts = AddTorrentOptions {
            paused: true,
            overwrite: true,
            output_folder: Some(req.output_dir.to_string_lossy().into_owned()),
            trackers,
            ..Default::default()
        };

        let response = session
            .add_torrent(add, Some(add_opts))
            .await
            .map_err(|e| format!("librqbit add_torrent error: {e}"))?;

        let (torrent_id, handle) = match response {
            AddTorrentResponse::Added(id, h) | AddTorrentResponse::AlreadyManaged(id, h) => (id, h),
            AddTorrentResponse::ListOnly(_) => {
                return Err("librqbit returned unexpected ListOnly response".to_string());
            }
        };

        let init_timeout = Duration::from_secs(40);
        tokio::time::timeout(init_timeout, handle.wait_until_initialized())
            .await
            .map_err(|_| "Таймаут получения метаданных торрента в librqbit (40 с)".to_string())?
            .map_err(|e| format!("Ошибка инициализации торрента в librqbit: {e}"))?;

        let (files_meta, raw_torrent_bytes) = handle
            .with_metadata(|meta| {
                let list: Vec<(PathBuf, u64)> = meta
                    .file_infos
                    .iter()
                    .map(|f| (f.relative_filename.clone(), f.len))
                    .collect();
                (list, meta.torrent_bytes.to_vec())
            })
            .map_err(|e| format!("Не удалось прочитать список файлов торрента: {e}"))?;

        let _ = save_torrent_meta_bytes(&cfg.torrents_meta_dir, &req.hash, &raw_torrent_bytes);

        let matched_idx = match_file_index(
            &files_meta,
            &req.target_file_name,
            req.target_file_id,
            req.target_file_size,
        );

        let (resolved_disk_path, selected_file_len) = if let Some(idx) = matched_idx {
            let (rel, len) = &files_meta[idx];
            (Some(req.output_dir.join(rel)), *len)
        } else {
            let total = files_meta.iter().map(|(_, l)| *l).sum();
            (None, total)
        };

        if let Some(idx) = matched_idx {
            let mut merged_set = self
                .inner
                .lock()
                .ok()
                .and_then(|g| g.active_file_selection.get(&torrent_id).cloned())
                .unwrap_or_default();
            merged_set.insert(idx);
            session
                .update_only_files(&handle, &merged_set)
                .await
                .map_err(|e| format!("librqbit update_only_files error: {e}"))?;
            if let Ok(mut g) = self.inner.lock() {
                g.active_file_selection.insert(torrent_id, merged_set);
            }
        }

        let paused_for_stream = self.is_paused_for_stream();
        if !paused_for_stream {
            session
                .unpause(&handle)
                .await
                .map_err(|e| format!("librqbit unpause error: {e}"))?;
        } else if let Ok(mut g) = self.inner.lock() {
            if !g.paused_ids_by_stream.contains(&torrent_id) {
                g.paused_ids_by_stream.push(torrent_id);
            }
        }

        if let Ok(mut g) = self.inner.lock() {
            g.last_activity_at = Some(Instant::now());
            if req.seeding_only {
                if let Ok(mut s) = g.seeding_ids.lock() {
                    s.insert(torrent_id);
                }
            }
        }

        Ok(RqbitStartedTask {
            torrent_id,
            selected_file_index: matched_idx,
            resolved_disk_path,
            selected_file_len,
        })
    }

    #[cfg(not(feature = "engine"))]
    async fn ensure_sidecar(&self, cfg: &RqbitConfig) -> Result<(u16, Arc<Mutex<crate::sidecar::SidecarCache>>), String> {
        {
            if let Ok(mut g) = self.inner.lock() {
                if let Some(ref mut sc) = g.sidecar {
                    if sc.is_alive() {
                        return Ok((sc.port, Arc::clone(&sc.cache)));
                    }
                    g.sidecar = None;
                }
            }
        }

        let _guard = self.init_lock.lock().await;
        let seeding_ids = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref mut sc) = g.sidecar {
                if sc.is_alive() {
                    return Ok((sc.port, Arc::clone(&sc.cache)));
                }
                g.sidecar = None;
            }
            g.starting = true;
            g.last_error.clear();
            Arc::clone(&g.seeding_ids)
        };

        match spawn_sidecar(cfg, seeding_ids).await {
            Ok(session) => {
                let port = session.port;
                let cache = Arc::clone(&session.cache);
                if let Ok(mut g) = self.inner.lock() {
                    g.sidecar = Some(session);
                    g.starting = false;
                    g.last_activity_at = Some(Instant::now());
                    g.last_error.clear();
                }
                Ok((port, cache))
            }
            Err(err) => {
                if let Ok(mut g) = self.inner.lock() {
                    g.starting = false;
                    g.last_error = err.clone();
                }
                Err(err)
            }
        }
    }

    #[cfg(not(feature = "engine"))]
    pub async fn warm_sidecar_if_idle(&self, cfg: &RqbitConfig) -> Result<(), String> {
        if locate_rqbit_binary(&cfg.state_dir).is_none() {
            return Ok(());
        }
        let _ = self.ensure_sidecar(cfg).await?;
        Ok(())
    }

    #[cfg(feature = "engine")]
    pub async fn warm_sidecar_if_idle(&self, _cfg: &RqbitConfig) -> Result<(), String> {
        Ok(())
    }

    pub fn active_api_port(&self) -> Option<u16> {
        #[cfg(not(feature = "engine"))]
        {
            let mut g = self.inner.lock().ok()?;
            g.sidecar
                .as_mut()
                .and_then(|sc| if sc.is_alive() { Some(sc.port) } else { None })
        }
        #[cfg(feature = "engine")]
        {
            None
        }
    }

    #[cfg(not(feature = "engine"))]
    pub async fn start_or_attach(
        &self,
        cfg: &RqbitConfig,
        req: RqbitStartRequest,
    ) -> Result<RqbitStartedTask, String> {
        let (port, cache) = self.ensure_sidecar(cfg).await?;
        let started = sidecar_add_torrent(port, cfg, &req, &cache).await?;

        let paused_for_stream = self.is_paused_for_stream();
        if paused_for_stream {
            let _ = crate::sidecar::sidecar_pause(port, started.torrent_id).await;
            if let Ok(mut g) = self.inner.lock() {
                if !g.paused_ids_by_stream.contains(&started.torrent_id) {
                    g.paused_ids_by_stream.push(started.torrent_id);
                }
            }
        }

        if let Ok(mut g) = self.inner.lock() {
            g.last_activity_at = Some(Instant::now());
            if req.seeding_only {
                if let Ok(mut s) = g.seeding_ids.lock() {
                    s.insert(started.torrent_id);
                }
            }
        }

        Ok(started)
    }

    pub fn poll_task(
        &self,
        torrent_id: usize,
        selected_file_index: Option<usize>,
    ) -> Option<RqbitTorrentSnapshot> {
        #[cfg(feature = "engine")]
        {
            let session = self.inner.lock().ok()?.session.clone()?;
            let handle = session.get(TorrentIdOrHash::Id(torrent_id))?;
            let stats = handle.stats();

            let (progress_bytes, total_bytes) = if let Some(idx) = selected_file_index {
                let fp = stats.file_progress.get(idx).copied().unwrap_or(0);
                let flen = handle
                    .with_metadata(|m| m.file_infos.get(idx).map(|f| f.len).unwrap_or(0))
                    .unwrap_or(stats.total_bytes);
                (fp, flen)
            } else {
                (stats.progress_bytes, stats.total_bytes)
            };

            let (down_bps, up_bps) = stats
                .live
                .as_ref()
                .map(|l| (l.download_speed.as_bytes(), l.upload_speed.as_bytes()))
                .unwrap_or((0, 0));

            let is_live = matches!(stats.state, TorrentStatsState::Live);
            let is_paused = matches!(stats.state, TorrentStatsState::Paused);
            let is_initializing = matches!(stats.state, TorrentStatsState::Initializing { .. });
            let file_done = total_bytes > 0 && progress_bytes >= total_bytes;

            Some(RqbitTorrentSnapshot {
                torrent_id,
                is_live,
                is_paused,
                is_initializing,
                finished: stats.finished || file_done,
                progress_bytes,
                total_bytes,
                uploaded_bytes: stats.uploaded_bytes,
                down_bps,
                up_bps,
                error: stats.error,
            })
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = selected_file_index;
            let g = self.inner.lock().ok()?;
            let sc = g.sidecar.as_ref()?;
            let c = sc.cache.lock().ok()?;
            c.snapshots.get(&torrent_id).cloned()
        }
    }
}
