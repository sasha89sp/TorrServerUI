use crate::manager::RqbitManager;
use crate::IDLE_SHUTDOWN_SECS;
#[cfg(feature = "engine")]
use crate::mbps_to_bps;
use std::time::{Duration, Instant};

#[cfg(feature = "engine")]
use librqbit::api::TorrentIdOrHash;
#[cfg(feature = "engine")]
use librqbit::TorrentStatsState;
#[cfg(not(feature = "engine"))]
use crate::sidecar::{
    sidecar_forget, sidecar_list_live_ids, sidecar_pause, sidecar_start,
    sidecar_update_only_files,
};

impl RqbitManager {
    #[cfg(not(feature = "engine"))]
    pub(crate) fn sidecar_port(&self) -> Option<u16> {
        let mut g = self.inner.lock().ok()?;
        g.sidecar
            .as_mut()
            .and_then(|sc| if sc.is_alive() { Some(sc.port) } else { None })
    }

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
            let Some(port) = self.sidecar_port() else {
                return Ok(());
            };
            sidecar_pause(port, torrent_id).await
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
            let Some(port) = self.sidecar_port() else {
                return Ok(());
            };
            sidecar_start(port, torrent_id).await?;
            if let Ok(mut g) = self.inner.lock() {
                g.last_activity_at = Some(Instant::now());
            }
            Ok(())
        }
    }

    /// Removes torrent from active session while strictly keeping downloaded files on disk.
    pub async fn remove_task_keep_files(&self, torrent_id: usize) -> Result<(), String> {
        if let Ok(mut g) = self.inner.lock() {
            g.active_file_selection.remove(&torrent_id);
            if let Ok(mut s) = g.seeding_ids.lock() {
                s.remove(&torrent_id);
            }
            g.paused_ids_by_stream.retain(|&id| id != torrent_id);
            #[cfg(not(feature = "engine"))]
            if let Some(ref sc) = g.sidecar {
                if let Ok(mut c) = sc.cache.lock() {
                    c.snapshots.remove(&torrent_id);
                    c.files.remove(&torrent_id);
                    c.selected_files.remove(&torrent_id);
                }
            }
        }
        #[cfg(feature = "engine")]
        {
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return Ok(());
            };
            let _ = session.delete(TorrentIdOrHash::Id(torrent_id), false).await;
            Ok(())
        }
        #[cfg(not(feature = "engine"))]
        {
            if let Some(port) = self.sidecar_port() {
                let _ = sidecar_forget(port, torrent_id).await;
            }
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
        #[cfg(not(feature = "engine"))]
        {
            let Some(port) = self.sidecar_port() else {
                return;
            };
            let ids = sidecar_list_live_ids(port).await;
            let mut paused_ids = Vec::new();
            for id in ids {
                if sidecar_pause(port, id).await.is_ok() {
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
        #[cfg(not(feature = "engine"))]
        {
            let (port_opt, ids) = match self.inner.lock() {
                Ok(mut g) => {
                    g.paused_for_stream = false;
                    let ids = std::mem::take(&mut g.paused_ids_by_stream);
                    let port = g
                        .sidecar
                        .as_mut()
                        .and_then(|sc| if sc.is_alive() { Some(sc.port) } else { None });
                    (port, ids)
                }
                Err(_) => return,
            };
            let Some(port) = port_opt else {
                return;
            };
            for id in ids {
                let _ = sidecar_start(port, id).await;
            }
            if let Ok(mut g) = self.inner.lock() {
                g.last_activity_at = Some(Instant::now());
            }
        }
    }

    pub fn mark_seeding(&self, torrent_id: usize, seeding: bool) {
        if let Ok(g) = self.inner.lock() {
            if let Ok(mut s) = g.seeding_ids.lock() {
                if seeding {
                    s.insert(torrent_id);
                } else {
                    s.remove(&torrent_id);
                }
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
            let Ok(g) = self.inner.lock() else {
                return Vec::new();
            };
            let Some(ref sc) = g.sidecar else {
                return Vec::new();
            };
            let Ok(c) = sc.cache.lock() else {
                return Vec::new();
            };
            let selected = c.selected_files.get(&torrent_id);
            c.files
                .get(&torrent_id)
                .map(|list| {
                    list.iter()
                        .map(|(idx, p, len)| {
                            let is_sel = selected.map(|s| s.contains(idx)).unwrap_or(true);
                            (*idx, p.clone(), *len, is_sel)
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
    }

    pub async fn update_only_files_for_task(
        &self,
        torrent_id: usize,
        indices: &[usize],
    ) -> Result<(), String> {
        let set: std::collections::HashSet<usize> = indices.iter().copied().collect();
        if set.is_empty() {
            return Err("Необходимо выбрать хотя бы один файл".to_string());
        }
        #[cfg(feature = "engine")]
        {
            let Some(session) = self.inner.lock().ok().and_then(|g| g.session.clone()) else {
                return Ok(());
            };
            let Some(handle) = session.get(TorrentIdOrHash::Id(torrent_id)) else {
                return Ok(());
            };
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
            let Some(port) = self.sidecar_port() else {
                return Ok(());
            };
            sidecar_update_only_files(port, torrent_id, indices).await?;
            if let Ok(mut g) = self.inner.lock() {
                g.active_file_selection.insert(torrent_id, set.clone());
                if let Some(ref sc) = g.sidecar {
                    if let Ok(mut c) = sc.cache.lock() {
                        c.selected_files.insert(torrent_id, set);
                    }
                }
            }
            Ok(())
        }
    }

    /// Shuts down the On-Demand session after `IDLE_SHUTDOWN_SECS` when nothing is downloading or seeding.
    pub async fn maybe_shutdown_if_idle(&self, has_active_or_seeding: bool) -> bool {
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
                #[cfg(feature = "engine")]
                let active = g.session.is_some();
                #[cfg(not(feature = "engine"))]
                let active = g.sidecar.is_some();
                if !active || g.paused_for_stream {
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

    pub async fn shutdown_now(&self) {
        #[cfg(feature = "engine")]
        {
            let session_opt = self.inner.lock().ok().and_then(|mut g| {
                g.paused_for_stream = false;
                g.paused_ids_by_stream.clear();
                g.active_file_selection.clear();
                if let Ok(mut s) = g.seeding_ids.lock() {
                    s.clear();
                }
                g.last_activity_at = None;
                g.session.take()
            });
            if let Some(session) = session_opt {
                session.stop().await;
            }
        }
        #[cfg(not(feature = "engine"))]
        {
            let sc_opt = self.inner.lock().ok().and_then(|mut g| {
                g.paused_for_stream = false;
                g.paused_ids_by_stream.clear();
                g.active_file_selection.clear();
                if let Ok(mut s) = g.seeding_ids.lock() {
                    s.clear();
                }
                g.last_activity_at = None;
                g.sidecar.take()
            });
            if let Some(mut sc) = sc_opt {
                sc.stop();
            }
        }
    }
}
