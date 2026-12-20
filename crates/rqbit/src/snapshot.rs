use crate::manager::RqbitManager;
use crate::{RqbitRuntimeSnapshot, RqbitRuntimeState};

#[cfg(feature = "engine")]
use librqbit::TorrentStatsState;
#[cfg(not(feature = "engine"))]
use crate::sidecar::{locate_rqbit_binary, SidecarSession};

impl RqbitManager {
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
            let seeding_set = g.seeding_ids.lock().map(|s| s.clone()).unwrap_or_default();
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

            RqbitRuntimeSnapshot {
                state: if paused_for_stream { RqbitRuntimeState::PausedForStream } else { RqbitRuntimeState::Active },
                active_downloads: active_downloads.load(std::sync::atomic::Ordering::Relaxed),
                active_seeding: active_seeding.load(std::sync::atomic::Ordering::Relaxed),
                live_down_bps: live_down_bps.load(std::sync::atomic::Ordering::Relaxed),
                live_up_bps: live_up_bps.load(std::sync::atomic::Ordering::Relaxed),
                paused_for_stream,
                last_error,
            }
        }
        #[cfg(not(feature = "engine"))]
        {
            let Ok(mut g) = self.inner.lock() else {
                return RqbitRuntimeSnapshot::default();
            };
            if g.starting {
                return RqbitRuntimeSnapshot {
                    state: RqbitRuntimeState::Starting,
                    last_error: g.last_error.clone(),
                    ..Default::default()
                };
            }
            let alive = g.sidecar.as_mut().map(SidecarSession::is_alive).unwrap_or(false);
            if !alive {
                let state = if locate_rqbit_binary(std::path::Path::new("")).is_some() {
                    RqbitRuntimeState::Sleeping
                } else {
                    RqbitRuntimeState::Disabled
                };
                return RqbitRuntimeSnapshot {
                    state,
                    last_error: g.last_error.clone(),
                    ..Default::default()
                };
            }
            let paused_for_stream = g.paused_for_stream;
            let last_error = g.last_error.clone();
            let (active_downloads, active_seeding, live_down_bps, live_up_bps) = g
                .sidecar
                .as_ref()
                .and_then(|sc| sc.cache.lock().ok())
                .map(|c| (c.active_downloads, c.active_seeding, c.live_down_bps, c.live_up_bps))
                .unwrap_or((0, 0, 0, 0));
            RqbitRuntimeSnapshot {
                state: if paused_for_stream { RqbitRuntimeState::PausedForStream } else { RqbitRuntimeState::Active },
                active_downloads,
                active_seeding,
                live_down_bps,
                live_up_bps,
                paused_for_stream,
                last_error,
            }
        }
    }
}
