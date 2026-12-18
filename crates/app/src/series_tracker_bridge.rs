use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    extract_episode_code, SeriesTrackerSettings, TorrentFile, TorrentNote,
};
use torrserver_infra::{
    check_series_for_update, clone_cached_metadata_to_hash, fetch_torrent_details,
    save_settings_atomic, SeriesCheckInput,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, SeriesTrackerState};

use crate::details_state::{format_watched_files_json, now_unix_secs, parse_watched_files_json};
use crate::playlists_bridge::sync_playlists_ui;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;
use crate::vpn_bridge::resolve_active_vpn_socks5h;

static CHECK_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static LAST_CHECK_UNIX: AtomicI64 = AtomicI64::new(0);

fn persist_tracker_cfg(ctrl: &AppController, f: impl FnOnce(&mut SeriesTrackerSettings)) {
    let mut g = ctrl.settings.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g.series_tracker);
    let _ = save_settings_atomic(&ctrl.storage.paths.settings_json, &g, ctrl.storage.read_only);
}

pub fn wire_series_tracker_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let st = ui.global::<SeriesTrackerState>();
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_toggle_enabled(move || {
            let mut enabled = false;
            persist_tracker_cfg(&c, |cfg| {
                cfg.enabled = !cfg.enabled;
                enabled = cfg.enabled;
            });
            if let Some(win) = w.upgrade() {
                sync_series_tracker_ui(&c, &win);
                let msg = if enabled { "Трекер новых серий включён" } else { "Трекер новых серий выключен" };
                win.global::<SeriesTrackerState>().set_status_note(SharedString::from(msg));
            }
            if enabled {
                check_series_updates_now(&c, w.clone(), false);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_set_interval_index(move |idx| {
            let hours = SeriesTrackerSettings::hours_from_index(idx);
            persist_tracker_cfg(&c, |cfg| cfg.interval_hours = hours);
            if let Some(win) = w.upgrade() {
                sync_series_tracker_ui(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_check_now(move || check_series_updates_now(&c, w.clone(), true));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_apply_update(move |h| apply_series_update_action(&c, w.clone(), h.to_string()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_toggle_exclude_hash(move |h| toggle_series_hash_excluded(&c, w.clone(), h.to_string()));
    }
}

pub fn sync_series_tracker_ui(ctrl: &AppController, ui: &MainWindow) {
    let cfg = ctrl.settings.lock().map(|s| s.series_tracker.clone()).unwrap_or_default();
    let st = ui.global::<SeriesTrackerState>();
    st.set_enabled(cfg.enabled);
    st.set_interval_index(cfg.interval_index());
    st.set_checking(CHECK_IN_PROGRESS.load(Ordering::Relaxed));
    st.set_updates_count(ctrl.details.series_updates_count() as i32);
}

/// Starts a low-overhead periodic checker loop that only runs when `settings.series_tracker.enabled` is true.
pub fn start_series_tracker_loop(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        tokio::time::sleep(Duration::from_secs(45)).await;
        loop {
            let (enabled, interval_secs) = c
                .settings
                .lock()
                .map(|s| (s.series_tracker.enabled, (s.series_tracker.interval_hours.max(1) as i64) * 3600))
                .unwrap_or((false, 6 * 3600));
            if enabled && !crate::downloads_eco::is_downloads_eco_active() {
                let last = LAST_CHECK_UNIX.load(Ordering::Relaxed);
                let now = now_unix_secs();
                if last == 0 || now.saturating_sub(last) >= interval_secs {
                    check_series_updates_now(&c, weak.clone(), false);
                }
            }
            tokio::time::sleep(Duration::from_secs(900)).await;
        }
    });
}

pub fn toggle_series_hash_excluded(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, hash: String) {
    let h = hash.trim().to_ascii_lowercase();
    if h.is_empty() {
        return;
    }
    let mut excluded = false;
    persist_tracker_cfg(ctrl, |cfg| excluded = cfg.toggle_excluded(&h));
    if excluded {
        ctrl.details.remove_series_update(&h);
    }
    let msg = if excluded {
        "Сериал исключён из проверки новых серий"
    } else {
        "Сериал снова отслеживается на новые серии"
    };
    show_toast(&ctrl.runtime, &weak, msg.to_string());
    if let Some(win) = weak.upgrade() {
        sync_series_tracker_ui(ctrl, &win);
        crate::engine_bridge::re_render_torrents_from_cache(ctrl, &win);
    }
}

pub fn check_series_updates_now(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, manual: bool) {
    if CHECK_IN_PROGRESS.compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed).is_err() {
        if manual {
            show_toast(&ctrl.runtime, &weak, "Проверка новых серий уже выполняется...".to_string());
        }
        return;
    }
    LAST_CHECK_UNIX.store(now_unix_secs(), Ordering::Relaxed);

    let w_start = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_start.upgrade() {
            let st = win.global::<SeriesTrackerState>();
            st.set_checking(true);
            st.set_status_note(SharedString::from("Проверяем новые серии..."));
        }
    });

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let (search_cfg, tracker_cfg) = c
            .settings
            .lock()
            .map(|s| (s.search.clone(), s.series_tracker.clone()))
            .unwrap_or_default();
        let cookie = c.search.current_cookie();
        let jr_key = c.search.current_jacred_api_key();
        let vpn_proxy = resolve_active_vpn_socks5h(&c);

        let candidates: Vec<SeriesCheckInput> = {
            let live = c.engine.live_torrents.lock().map(|g| g.clone()).unwrap_or_default();
            let backup_urls: HashMap<String, Option<String>> = c
                .engine
                .backup
                .lock()
                .map(|b| b.records.iter().map(|(k, r)| (k.to_ascii_lowercase(), r.topic_url.clone())).collect())
                .unwrap_or_default();
            live.into_iter()
                .filter(|t| t.is_series && !tracker_cfg.is_excluded(&t.hash))
                .take(25)
                .map(|t| {
                    let h = t.hash.trim().to_ascii_lowercase();
                    let known_eps = c
                        .details
                        .get_files_for_hash(&h)
                        .map(|f| f.iter().filter(|x| x.is_video).count() as u32)
                        .unwrap_or(0);
                    SeriesCheckInput {
                        hash: h.clone(),
                        title: t.title,
                        tracker_url: backup_urls.get(&h).cloned().flatten(),
                        known_episodes: known_eps,
                        size_bytes: t.size_bytes,
                    }
                })
                .collect()
        };

        let mut found_new = 0usize;
        for chunk in candidates.chunks(2) {
            let notices = match chunk {
                [a, b] => {
                    let (ra, rb) = tokio::join!(
                        check_series_for_update(a, &search_cfg, &cookie, &jr_key, vpn_proxy.as_deref()),
                        check_series_for_update(b, &search_cfg, &cookie, &jr_key, vpn_proxy.as_deref()),
                    );
                    vec![ra, rb]
                }
                [a] => vec![
                    check_series_for_update(a, &search_cfg, &cookie, &jr_key, vpn_proxy.as_deref())
                        .await,
                ],
                _ => Vec::new(),
            };
            for notice in notices.into_iter().flatten() {
                found_new += 1;
                c.details.set_series_update(notice);
            }
        }

        CHECK_IN_PROGRESS.store(false, Ordering::Relaxed);
        let total_updates = c.details.series_updates_count();
        let summary = if total_updates > 0 {
            format!("Найдены обновления сериалов: {total_updates}")
        } else if candidates.is_empty() {
            "В библиотеке нет отслеживаемых сериалов".to_string()
        } else {
            format!("Проверено сериалов: {} — новых серий пока нет", candidates.len())
        };
        c.logger.info(format!("Series tracker check: {summary}"));

        if found_new > 0 {
            crate::diagnostics_autofix::notify_os_if_enabled(&c, "AsrX • Новые серии", &summary);
        }
        if manual || found_new > 0 {
            show_toast(&c.runtime, &weak, summary.clone());
        }
        let (c_ui, w_done) = (Arc::clone(&c), weak.clone());
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_done.upgrade() {
                let st = win.global::<SeriesTrackerState>();
                st.set_checking(false);
                st.set_updates_count(total_updates as i32);
                st.set_status_note(SharedString::from(summary));
                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    });
}

/// 1-click **"Обновить раздачу"**: replaces the old series torrent in MatriX with the updated one
/// while migrating watched episodes (`SxxExx`-mapped), playback positions, notes, playlists, and poster.
pub fn apply_series_update_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, old_hash: String) {
    let old_h = old_hash.trim().to_ascii_lowercase();
    let Some(notice) = ctrl.details.get_series_update(&old_h) else {
        show_toast(&ctrl.runtime, &weak, "Обновление для этой раздачи не найдено".to_string());
        return;
    };
    show_toast(&ctrl.runtime, &weak, format!("Обновляем раздачу ({})...", notice.badge_text));

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let eng_cfg = c.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = c.engine.build_client(&eng_cfg);
        let new_h = notice.new_hash.trim().to_ascii_lowercase();

        let old_backup = c.engine.backup.lock().ok().and_then(|b| b.records.get(&old_h).cloned());
        let old_files = match c.details.get_files_for_hash(&old_h) {
            Some(f) if !f.is_empty() => f,
            _ => fetch_torrent_details(&client, &old_h).await.map(|d| d.files).unwrap_or_default(),
        };

        let (db_read, old_h_db) = (c.db.clone(), old_h.clone());
        let (old_note, old_watched, old_playlists) = tokio::task::spawn_blocking(move || {
            let (nt, wt) = match db_read.get_torrent_note(&old_h_db).ok().flatten() {
                Some(r) => (r.note, parse_watched_files_json(&r.watched_files_json)),
                None => (String::new(), HashSet::new()),
            };
            let pls: Vec<String> = db_read
                .list_all_playlist_links()
                .unwrap_or_default()
                .into_iter()
                .filter(|(_, h)| h.eq_ignore_ascii_case(&old_h_db))
                .map(|(pl_id, _)| pl_id)
                .collect();
            (nt, wt, pls)
        })
        .await
        .unwrap_or_default();

        let poster_url = old_backup
            .as_ref()
            .and_then(|r| r.poster.as_deref())
            .filter(|p| p.starts_with("http://") || p.starts_with("https://"));
        if let Err(err) = client.add_magnet(&notice.new_magnet, Some(&notice.new_title), poster_url).await {
            c.logger.warn(format!("Series update add_magnet failed ({new_h}): {err}"));
            show_toast(&c.runtime, &weak, format!("Не удалось добавить новую раздачу: {err}"));
            return;
        }

        let mut new_files = fetch_torrent_details(&client, &new_h).await.map(|d| d.files).unwrap_or_default();
        if new_files.is_empty() {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            new_files = fetch_torrent_details(&client, &new_h).await.map(|d| d.files).unwrap_or_default();
        }

        let file_id_map = build_episode_id_migration_map(&old_files, &new_files);
        let new_watched: HashSet<i32> = old_watched
            .iter()
            .map(|fid| file_id_map.get(fid).copied().unwrap_or(*fid))
            .collect();

        let (c_mig, old_h_m, new_h_m) = (Arc::clone(&c), old_h.clone(), new_h.clone());
        let (notice_m, old_backup_m) = (notice.clone(), old_backup.clone());
        let (new_watched_m, id_map_m) = (new_watched.clone(), file_id_map.clone());
        let _ = tokio::task::spawn_blocking(move || {
            let _ = clone_cached_metadata_to_hash(
                &c_mig.storage.paths.posters_dir,
                &old_h_m,
                &new_h_m,
                &notice_m.new_title,
            );
            if let Ok(mut b) = c_mig.engine.backup.lock() {
                let tracker = old_backup_m
                    .as_ref()
                    .map(|r| r.tracker.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&notice_m.source);
                let poster = old_backup_m.as_ref().and_then(|r| r.poster.clone());
                b.record_added_full(&new_h_m, &notice_m.new_title, &notice_m.new_magnet, tracker, None, poster, 0, 0, 0);
                let topic = if !notice_m.tracker_url.is_empty() {
                    Some(notice_m.tracker_url.as_str())
                } else {
                    old_backup_m.as_ref().and_then(|r| r.topic_url.as_deref())
                };
                if let Some(u) = topic {
                    b.update_topic_url(&new_h_m, u);
                }
                b.remove_local(&old_h_m, &c_mig.storage.paths.torrents_dir, c_mig.storage.read_only);
                let _ = b.persist(&c_mig.storage.paths.torrserver_dir, c_mig.storage.read_only);
            }

            if !old_note.is_empty() || !new_watched_m.is_empty() {
                let _ = c_mig.db.upsert_torrent_note(&TorrentNote {
                    hash: new_h_m.clone(),
                    note: old_note,
                    watched_files_json: format_watched_files_json(&new_watched_m),
                    updated_at: now_unix_secs(),
                });
            }
            let _ = c_mig.db.migrate_playback_positions(&old_h_m, &new_h_m, &id_map_m);
            if let Ok(pos_rows) = c_mig.db.list_playback_positions() {
                c_mig.details.seed_playback_positions(pos_rows);
            }
            for pl_id in &old_playlists {
                let _ = c_mig.db.assign_torrent_to_playlist(pl_id, &new_h_m);
            }
            let _ = c_mig.db.remove_torrent_from_all_playlists(&old_h_m);
            c_mig.playlists.reload_from_db(&c_mig.db);
        })
        .await;

        for &fid in &new_watched {
            let _ = client.mark_file_viewed(&new_h, fid).await;
        }
        let _ = client.remove_torrent(&old_h).await;

        c.details.remove_series_update(&old_h);
        c.details.set_watched_for_hash(&new_h, &new_watched);
        if !new_files.is_empty() {
            c.details.set_files_for_hash(&new_h, &new_files);
        }
        crate::episode_sync::recompute_card_play_label(&c, &new_h, true);

        if let Ok(live) = client.list_torrents().await {
            if let Ok(mut guard) = c.engine.live_torrents.lock() {
                *guard = live;
            }
        }
        let c_lan = Arc::clone(&c);
        let _ = tokio::task::spawn_blocking(move || crate::lan_bridge_app::sync_lan_bridge_state(&c_lan)).await;

        c.logger.info(format!(
            "Replaced series torrent {old_h} -> {new_h} ({}) with {} migrated viewed episodes",
            notice.badge_text, new_watched.len()
        ));
        show_toast(&c.runtime, &weak, format!("Раздача обновлена ({}) — прогресс перенесён", notice.badge_text));

        let (c_ui, w_ui) = (Arc::clone(&c), weak.clone());
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w_ui.upgrade() {
                sync_series_tracker_ui(&c_ui, &win);
                sync_playlists_ui(&c_ui, &win);
                crate::engine_bridge::re_render_torrents_from_cache(&c_ui, &win);
            }
        });
    });
}

fn build_episode_id_migration_map(old_files: &[TorrentFile], new_files: &[TorrentFile]) -> HashMap<i32, i32> {
    let mut new_by_code: HashMap<String, i32> = HashMap::new();
    for nf in new_files {
        if let Some(code) = extract_episode_code(&nf.path) {
            new_by_code.entry(code).or_insert(nf.id);
        }
    }
    let mut map = HashMap::new();
    for of in old_files {
        if let Some(code) = extract_episode_code(&of.path) {
            if let Some(&new_id) = new_by_code.get(&code) {
                map.insert(of.id, new_id);
                continue;
            }
        }
        map.insert(of.id, of.id);
    }
    map
}
