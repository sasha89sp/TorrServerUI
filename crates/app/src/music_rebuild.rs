use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use torrserver_core::SleepTimerPreset;
use torrserver_infra::download_ytdlp_binary;
use torrserver_ui::slint;
use torrserver_ui::MainWindow;

use crate::music_bridge::push_music_ui_async;
use crate::music_discovery::{discover_and_fill_wave_queue, sync_active_matrix_torrents};
use crate::music_wave::{start_playing_track_inner, stop_tv_playback_async};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_failover::resolve_active_vpn_socks5h;

/// Rebuilds «Моя волна» cleanly: blacklists the current wave's tracks/hashes for the session,
/// clears stale queue/prebuffer, drops temporary MatriX radio torrents, re-runs discovery with a fresh seed,
/// and switches playback immediately to the first track of the new wave.
pub fn rebuild_wave_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let gen = ctrl.music.bump_generation();
    ctrl.music.wave_rebuilding.store(true, Ordering::SeqCst);
    ctrl.music.mark_loading(true);
    ctrl.music.player.stop();
    if ctrl.music.tv_cast_enabled.load(Ordering::SeqCst) {
        stop_tv_playback_async(ctrl);
    }

    // Blacklist current wave hashes so rebuild guarantees genuinely fresh tracks.
    let mut old_hashes = Vec::new();
    if let Some(cur) = ctrl.music.current_track.lock().ok().and_then(|g| g.clone()) {
        if !cur.torrent_hash.trim().is_empty() {
            old_hashes.push(cur.torrent_hash);
        }
    }
    if let Ok(mut wt) = ctrl.music.wave_tracks.lock() {
        for t in wt.iter() {
            if !t.torrent_hash.trim().is_empty() {
                old_hashes.push(t.torrent_hash.clone());
            }
        }
        wt.clear();
    }
    if let Ok(mut q) = ctrl.music.queue.lock() {
        for t in q.iter() {
            if !t.torrent_hash.trim().is_empty() {
                old_hashes.push(t.torrent_hash.clone());
            }
        }
        q.clear();
    }
    if let Ok(mut pf) = ctrl.music.prefetched_file.lock() {
        *pf = None;
    }
    if let Ok(mut bl) = ctrl.music.session_blacklist_hashes.lock() {
        for h in old_hashes {
            bl.insert(h.to_ascii_lowercase());
        }
    }

    // Advance seed with fresh clock entropy
    let jitter = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.subsec_nanos() as u64 % 97).max(7))
        .unwrap_or(11);
    ctrl.music.wave_seed.fetch_add(jitter, Ordering::SeqCst);

    ctrl.music
        .set_status("Пересобираем «Мою волну» — подбираем свежие треки…");
    push_music_ui_async(ctrl, &weak);

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        sync_active_matrix_torrents(&c, &[]).await;

        let res = discover_and_fill_wave_queue(&c, weak.clone(), gen).await;
        if c.music.current_generation() != gen {
            c.music.wave_rebuilding.store(false, Ordering::SeqCst);
            return;
        }
        c.music.wave_rebuilding.store(false, Ordering::SeqCst);

        match res {
            Ok(()) => {
                let first_opt = c.music.queue.lock().ok().and_then(|mut q| q.pop_front());
                if let Some(track) = first_opt {
                    show_toast(
                        &c.runtime,
                        &weak,
                        "Моя волна пересобрана — подобраны новые треки",
                    );
                    start_playing_track_inner(&c, weak, track, gen, true).await;
                } else {
                    c.music.mark_loading(false);
                    c.music
                        .set_status("Не удалось подобрать треки. Попробуйте изменить фильтры.");
                    push_music_ui_async(&c, &weak);
                }
            }
            Err(err) => {
                if err != "cancelled" {
                    c.music.mark_loading(false);
                    c.music.set_status(err.clone());
                    push_music_ui_async(&c, &weak);
                    show_toast(&c.runtime, &weak, err);
                }
            }
        }
    });
}

/// Configures or disables the Music sleep timer (`0` = Off, `15`, `30`, `60` minutes).
pub fn set_sleep_timer_action(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    minutes: i32,
) {
    let preset = SleepTimerPreset::from_minutes(minutes);
    let mins = preset.minutes() as u8;
    ctrl.music.sleep_timer_minutes.store(mins, Ordering::SeqCst);
    if let Ok(mut g) = ctrl.music.sleep_timer_until.lock() {
        *g = if mins > 0 {
            Some(Instant::now() + Duration::from_secs((mins as u64) * 60))
        } else {
            None
        };
    }
    let msg = if mins > 0 {
        format!("Таймер сна установлен: {}", preset.label_ru())
    } else {
        "Таймер сна отключён".to_string()
    };
    show_toast(&ctrl.runtime, weak, msg);
    push_music_ui_async(ctrl, weak);
}

/// Checks whether the active sleep timer has elapsed and stops playback cleanly if so.
pub fn check_sleep_timer_expired(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) -> bool {
    let expired = ctrl
        .music
        .sleep_timer_until
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|deadline| Instant::now() >= deadline)
        .unwrap_or(false);
    if !expired {
        return false;
    }
    if let Ok(mut g) = ctrl.music.sleep_timer_until.lock() {
        *g = None;
    }
    ctrl.music.sleep_timer_minutes.store(0, Ordering::SeqCst);
    ctrl.music.bump_generation();
    ctrl.music.mark_loading(false);
    ctrl.music.player.stop();
    if ctrl.music.tv_cast_enabled.load(Ordering::SeqCst) {
        stop_tv_playback_async(ctrl);
    }
    ctrl.music.set_status("Таймер сна сработал — музыка остановлена");
    show_toast(&ctrl.runtime, weak, "Таймер сна сработал — музыка остановлена");
    push_music_ui_async(ctrl, weak);
    true
}

/// Downloads standalone `yt-dlp` binary in background for optional enhanced YouTube Music search.
pub fn install_ytdlp_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    if ctrl
        .music
        .ytdlp_installing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    push_music_ui_async(ctrl, &weak);
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let proxy = resolve_active_vpn_socks5h(&c);
        let dir = c.music.ytdlp_dir.clone();
        let res = download_ytdlp_binary(&dir, proxy.as_deref()).await;
        c.music.ytdlp_installing.store(false, Ordering::SeqCst);
        match res {
            Ok(_) => {
                c.music.ytdlp_installed.store(true, Ordering::SeqCst);
                c.mutate_settings(|s| s.music.ytdlp_enabled = true);
                show_toast(&c.runtime, &weak, "Модуль yt-dlp успешно установлен");
            }
            Err(err) => {
                show_toast(&c.runtime, &weak, format!("Ошибка установки yt-dlp: {err}"));
            }
        }
        push_music_ui_async(&c, &weak);
    });
}
