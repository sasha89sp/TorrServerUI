use crate::manager::RqbitManager;
use crate::{mbps_to_bps, RqbitRuntimeSnapshot, RqbitRuntimeState, IDLE_SHUTDOWN_SECS};
use std::time::{Duration, Instant};

#[cfg(feature = "engine")]
use librqbit::api::TorrentIdOrHash;
#[cfg(feature = "engine")]
use librqbit::TorrentStatsState;

impl RqbitManager {
    pub async fn pause_task(&self, torrent_id: usize) -> Result<(), String> {
        #[cfg(feature = "engine")]
        {
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return Ok(());
            };
            if let Some(handle) = session.get(TorrentIdOrHash::Id(torrent_id)) {
                session
                    .pause(&handle)
                    .await
                    .map_err(|e| format!("librqbit pause error: {e}"))?;
            }
            Ok(())
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = torrent_id;
            Ok(())
        }
    }

    pub async fn resume_task(&self, torrent_id: usize) -> Result<(), String> {
        #[cfg(feature = "engine")]
        {
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return Ok(());
            };
            if let Some(handle) = session.get(TorrentIdOrHash::Id(torrent_id)) {
                session
                    .unpause(&handle)
                    .await
                    .map_err(|e| format!("librqbit unpause error: {e}"))?;
            }
            if let Ok(mut g) = self.inner.lock() {
                g.last_activity_at = Some(Instant::now());
            }
            Ok(())
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = torrent_id;
            Ok(())
        }
    }

    /// Removes torrent from active session while strictly keeping downloaded files on disk.
    pub async fn remove_task_keep_files(&self, torrent_id: usize) -> Result<(), String> {
        #[cfg(feature = "engine")]
        {
            if let Ok(mut g) = self.inner.lock() {
                g.active_file_selection.remove(&torrent_id);
                g.seeding_ids.remove(&torrent_id);
                g.paused_ids_by_stream.retain(|&id| id != torrent_id);
            }
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return Ok(());
            };
            let _ = session.delete(TorrentIdOrHash::Id(torrent_id), false).await;
            Ok(())
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = torrent_id;
            Ok(())
        }
    }

    pub fn apply_live_limits(&self, download_mbps: u32, upload_mbps: u32) {
        #[cfg(feature = "engine")]
        {
            if let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) {
                session.ratelimits.set_download_bps(mbps_to_bps(download_mbps));
                session.ratelimits.set_upload_bps(mbps_to_bps(upload_mbps));
            }
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = (download_mbps, upload_mbps);
        }
    }

    /// Pauses all active downloads and seeding while video playback runs in TorrServer.
    pub async fn pause_all_for_playback(&self) {
        #[cfg(feature = "engine")]
        {
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return;
            };
            let live_handles: Vec<(usize, _)> = session.with_torrents(|iter| {
                iter.filter_map(|(id, h)| {
                    if matches!(h.stats().state, TorrentStatsState::Live) {
                        Some((id, h.clone()))
                    } else {
                        None
                    }
                })
                .collect()
            });
            let mut paused_ids = Vec::new();
            for (id, h) in live_handles {
                if session.pause(&h).await.is_ok() {
                    paused_ids.push(id);
                }
            }
            if let Ok(mut g) = self.inner.lock() {
                g.paused_for_stream = true;
                for id in paused_ids {
                    if !g.paused_ids_by_stream.contains(&id) {
                        g.paused_ids_by_stream.push(id);
                    }
                }
            }
        }
    }

    pub async fn resume_after_playback(&self) {
        #[cfg(feature = "engine")]
        {
            let (session_opt, ids) = match self.inner.lock() {
                Ok(mut g) => {
                    g.paused_for_stream = false;
                    let ids = std::mem::take(&mut g.paused_ids_by_stream);
                    (g.session.clone(), ids)
                }
                Err(_) => return,
            };
            let Some(session) = session_opt else {
                return;
            };
            for id in ids {
                if let Some(h) = session.get(TorrentIdOrHash::Id(id)) {
                    let _ = session.unpause(&h).await;
                }
            }
            if let Ok(mut g) = self.inner.lock() {
                g.last_activity_at = Some(Instant::now());
            }
        }
    }

    pub fn mark_seeding(&self, torrent_id: usize, seeding: bool) {
        if let Ok(mut g) = self.inner.lock() {
            if seeding {
                g.seeding_ids.insert(torrent_id);
            } else {
                g.seeding_ids.remove(&torrent_id);
            }
        }
    }

    pub fn get_torrent_files(&self, torrent_id: usize) -> Vec<(usize, std::path::PathBuf, u64, bool)> {
        #[cfg(feature = "engine")]
        {
            let Ok(g) = self.inner.lock() else {
                return Vec::new();
            };
            let Some(session) = g.session.as_ref().cloned() else {
                return Vec::new();
            };
            let selected = g.active_file_selection.get(&torrent_id).cloned();
            drop(g);
            let Some(handle) = session.get(TorrentIdOrHash::Id(torrent_id)) else {
                return Vec::new();
            };
            handle
                .with_metadata(|meta| {
                    meta.file_infos
                        .iter()
                        .enumerate()
                        .map(|(idx, f)| {
                            let is_sel = selected
                                .as_ref()
                                .map(|s| s.contains(&idx))
                                .unwrap_or(true);
                            (idx, f.relative_filename.clone(), f.len, is_sel)
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = torrent_id;
            Vec::new()
        }
    }

    pub async fn update_only_files_for_task(
        &self,
        torrent_id: usize,
        indices: &[usize],
    ) -> Result<(), String> {
        #[cfg(feature = "engine")]
        {
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return Ok(());
            };
            let Some(handle) = session.get(TorrentIdOrHash::Id(torrent_id)) else {
                return Ok(());
            };
            let set: std::collections::HashSet<usize> = indices.iter().copied().collect();
            if set.is_empty() {
                return Err("Необходимо выбрать хотя бы один файл".to_string());
            }
            session
                .update_only_files(&handle, &set)
                .await
                .map_err(|e| format!("librqbit update_only_files error: {e}"))?;
            if let Ok(mut g) = self.inner.lock() {
                g.active_file_selection.insert(torrent_id, set);
            }
            Ok(())
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = (torrent_id, indices);
            Ok(())
        }
    }

    /// Shuts down the On-Demand session after `IDLE_SHUTDOWN_SECS` when nothing is downloading or seeding.
    pub async fn maybe_shutdown_if_idle(&self, has_active_or_seeding: bool) -> bool {
        #[cfg(feature = "engine")]
        {
            if has_active_or_seeding {
                if let Ok(mut g) = self.inner.lock() {
                    g.last_activity_at = Some(Instant::now());
                }
                return false;
            }
            let should_stop = self
                .inner
                .lock()
                .ok()
                .map(|g| {
                    if g.session.is_none() || g.paused_for_stream {
                        return false;
                    }
                    g.last_activity_at
                        .map(|t| t.elapsed() >= Duration::from_secs(IDLE_SHUTDOWN_SECS))
                        .unwrap_or(true)
                })
                .unwrap_or(false);

            if !should_stop {
                return false;
            }
            self.shutdown_now().await;
            true
        }
        #[cfg(not(feature = "engine"))]
        {
            let _ = has_active_or_seeding;
            false
        }
    }

    pub async fn shutdown_now(&self) {
        #[cfg(feature = "engine")]
        {
            let session_opt = self.inner.lock().ok().and_then(|mut g| {
                g.paused_for_stream = false;
                g.paused_ids_by_stream.clear();
                g.active_file_selection.clear();
                g.seeding_ids.clear();
                g.last_activity_at = None;
                g.session.take()
            });
            if let Some(session) = session_opt {
                session.stop().await;
            }
        }
    }

    pub fn runtime_snapshot(&self) -> RqbitRuntimeSnapshot {
        #[cfg(feature = "engine")]
        {
            let Ok(g) = self.inner.lock() else {
                return RqbitRuntimeSnapshot::default();
            };
            if g.starting {
                return RqbitRuntimeSnapshot {
                    state: RqbitRuntimeState::Starting,
                    last_error: g.last_error.clone(),
                    ..Default::default()
                };
            }
            let Some(session) = g.session.as_ref() else {
                return RqbitRuntimeSnapshot {
                    state: RqbitRuntimeState::Sleeping,
                    last_error: g.last_error.clone(),
                    ..Default::default()
                };
            };
            let paused_for_stream = g.paused_for_stream;
            let seeding_set = g.seeding_ids.clone();
            let last_error = g.last_error.clone();
            let session_cloned = session.clone();
            drop(g);

            let active_downloads = std::sync::atomic::AtomicU32::new(0);
            let active_seeding = std::sync::atomic::AtomicU32::new(0);
            let live_down_bps = std::sync::atomic::AtomicU64::new(0);
            let live_up_bps = std::sync::atomic::AtomicU64::new(0);

            session_cloned.with_torrents(|iter| {
                for (id, handle) in iter {
                    let st = handle.stats();
                    if matches!(st.state, TorrentStatsState::Live) {
                        if let Some(live) = st.live.as_ref() {
                            live_down_bps.fetch_add(live.download_speed.as_bytes(), std::sync::atomic::Ordering::Relaxed);
                            live_up_bps.fetch_add(live.upload_speed.as_bytes(), std::sync::atomic::Ordering::Relaxed);
                        }
                        if st.finished || seeding_set.contains(&id) {
                            active_seeding.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        } else {
                            active_downloads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
            });

            let active_downloads = active_downloads.load(std::sync::atomic::Ordering::Relaxed);
            let active_seeding = active_seeding.load(std::sync::atomic::Ordering::Relaxed);
            let live_down_bps = live_down_bps.load(std::sync::atomic::Ordering::Relaxed);
            let live_up_bps = live_up_bps.load(std::sync::atomic::Ordering::Relaxed);

            let state = if paused_for_stream {
                RqbitRuntimeState::PausedForStream
            } else {
                RqbitRuntimeState::Active
            };

            RqbitRuntimeSnapshot {
                state,
                active_downloads,
                active_seeding,
                live_down_bps,
                live_up_bps,
                paused_for_stream,
                last_error,
            }
        }
        #[cfg(not(feature = "engine"))]
        {
            RqbitRuntimeSnapshot::default()
        }
    }
}
