use std::sync::{Arc, Mutex};
use std::time::Duration;
use torrserver_core::PlaybackPosition;
use torrserver_infra::poll_vlc_http_position;
use torrserver_platform::PlayerIpcHandle;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::details_state::now_unix_secs;
use crate::episode_sync::recompute_card_play_label;
use crate::viewmodel::AppController;

/// Spawns a background poller (every 5s while MPV or VLC is open) that reads exact `(position_secs, duration_secs)`,
/// saves them to SQLite `playback_positions`, updates card resume badges (`▶ Продолжить S01E04 (24:15)`),
/// and pushes playback progress to Smart LAN Bridge `lampa_timeline` for cross-TV sync.
pub fn spawn_player_position_monitor(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    handle: PlayerIpcHandle,
    hash: String,
    file_id: i32,
    is_series_hint: bool,
) {
    let c = Arc::clone(ctrl);
    let h = hash.trim().to_ascii_lowercase();
    let fid = file_id.max(1);
    let handle_arc = Arc::new(Mutex::new(handle));

    ctrl.runtime.spawn(async move {
        let mut last_saved_pos: u64 = 0;

        // Allow player startup & stream buffering before first IPC query.
        tokio::time::sleep(Duration::from_secs(4)).await;

        for _ in 0..4320 {
            let h_check = Arc::clone(&handle_arc);
            let (alive, vlc_ep, direct_sample) = tokio::task::spawn_blocking(move || {
                let Ok(mut guard) = h_check.lock() else {
                    return (false, None, None);
                };
                if let Some((builtin_alive, sample)) = guard.poll_builtin_position() {
                    return (builtin_alive, None, sample);
                }
                if !guard.is_alive() {
                    return (false, None, None);
                }
                let vlc = guard.vlc_http_endpoint();
                let mpv = if vlc.is_none() {
                    guard.poll_mpv_position()
                } else {
                    None
                };
                (true, vlc, mpv)
            })
            .await
            .unwrap_or((false, None, None));

            let sample = if let Some(s) = direct_sample {
                Some(s)
            } else if alive {
                if let Some((port, password)) = vlc_ep {
                    poll_vlc_http_position(port, &password).await
                } else {
                    None
                }
            } else {
                None
            };

            if let Some((pos_secs, dur_secs)) = sample {
                if pos_secs >= 5 && (pos_secs.abs_diff(last_saved_pos) >= 4 || !alive) {
                    last_saved_pos = pos_secs;
                    let rec = PlaybackPosition {
                        hash: h.clone(),
                        file_id: fid,
                        position_secs: pos_secs,
                        duration_secs: dur_secs,
                        updated_at: now_unix_secs(),
                    };
                    c.details.set_playback_position(&h, fid, pos_secs, dur_secs);
                    c.downloads
                        .lan_bridge
                        .record_pc_playback_progress(&h, fid, pos_secs, dur_secs);
                    let label_changed = recompute_card_play_label(&c, &h, is_series_hint);

                    let db = c.db.clone();
                    let rec_db = rec.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = db.upsert_playback_position(&rec_db);
                    })
                    .await;

                    if label_changed {
                        let c_ui = Arc::clone(&c);
                        let w_ui = weak.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_ui.upgrade() {
                                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
                            }
                        });
                    }
                }
            }

            if !alive {
                break;
            }

            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}
