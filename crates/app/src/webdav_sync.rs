use chrono::Utc;
use std::fs;
use std::sync::Arc;
use std::time::Duration;
use torrserver_core::{
    build_magnet_with_trackers, merge_settings, parse_secret_vpn_configs, AmneziaConfigEntry,
    AppSettings, BackupSchedule, DbConflictResolution, SecretStoreMode, SettingsMergeResult,
};
use torrserver_infra::{
    load_secrets_master, save_settings_atomic, sha256_hex, RemoteDbMeta, WebDavClient,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState, SyncSecurityState};

use crate::engine_bridge::re_render_torrents_from_cache;
use crate::playlists_bridge::sync_playlists_ui;
use crate::stage8_helpers::show_toast;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::sync_security_state::PendingDbConflict;
use crate::ui_sync::push_logs_to_ui;
use crate::viewmodel::AppController;
use crate::vpn_bridge::sync_vpn_ui;
use crate::workspace_bridge::reload_presets_and_push;

pub fn run_webdav_sync_action(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    update_webdav_ui(
        ctrl,
        &weak,
        Some("WebDAV: Syncing...".to_string()),
        None,
        true,
    );
    let c = Arc::clone(ctrl);
    crate::activity_traces::spawn_traced(ctrl, "WebDAV", "Синхронизация настроек и БД", "WebDAV", move |scope| async move {
        let local_settings = c.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let pw = c.sync_sec.snapshot_secrets().webdav_password;
        let client = match WebDavClient::from_settings(&local_settings.webdav, &pw) {
            Ok(cl) => cl,
            Err(err) => {
                scope.finish(torrserver_core::ActivityStatus::Error, "Ошибка конфигурации WebDAV", "WebDAV", &err);
                update_webdav_ui(&c, &weak, Some("WebDAV: Error".into()), Some(err), false);
                return;
            }
        };

        if let Err(err) = client.acquire_lock(&local_settings.device_id).await {
            c.logger.warn(err.clone());
            scope.finish(torrserver_core::ActivityStatus::Retry, "Блокировка WebDAV занята", "WebDAV", &err);
            update_webdav_ui(&c, &weak, Some("WebDAV: Locked".into()), Some(err), false);
            return;
        }
        let _ = &scope;

        // 1. Settings merge strictly by monotonic revision + device_id.
        let mut merged_note = String::new();
        match client.get_bytes("settings.json").await {
            Ok(Some(remote_bytes)) => {
                if let Ok(raw_val) = serde_json::from_slice::<serde_json::Value>(&remote_bytes) {
                    if let Ok(remote_settings) = torrserver_core::settings_from_json_compat(raw_val) {
                    match merge_settings(&local_settings, &remote_settings) {
                        SettingsMergeResult::UseRemote(winning) => {
                            if let Ok(mut g) = c.settings.lock() {
                                *g = winning.clone();
                            }
                            let _ = save_settings_atomic(
                                &c.storage.paths.settings_json,
                                &winning,
                                c.storage.read_only || c.settings_write_locked,
                            );
                            merged_note.push_str("settings<-cloud; ");
                        }
                        SettingsMergeResult::KeepLocal(winning)
                        | SettingsMergeResult::Conflict { local: winning, .. } => {
                            if let Ok(bytes) = serde_json::to_vec_pretty(&winning) {
                                let _ = client.put_bytes("settings.json", bytes).await;
                            }
                            merged_note.push_str("settings->cloud; ");
                        }
                    }
                    }
                }
            }
            Ok(None) => {
                if let Ok(bytes) = serde_json::to_vec_pretty(&local_settings) {
                    let _ = client.put_bytes("settings.json", bytes).await;
                }
                merged_note.push_str("settings uploaded; ");
            }
            Err(err) => {
                client.release_lock().await;
                update_webdav_ui(&c, &weak, Some("WebDAV: Error".into()), Some(err), false);
                return;
            }
        }

        // 2. Consistent SQLite snapshot (`VACUUM INTO`) & conflict detection.
        let tmp_local = c.storage.paths.backups_dir.join(".webdav_local_snap.db");
        let tmp_cloud = c.storage.paths.backups_dir.join(".webdav_cloud_snap.db");
        let local_snap_res = {
            let db = c.db.clone();
            let dst = tmp_local.clone();
            tokio::task::spawn_blocking(move || db.export_snapshot_to(&dst)).await
        };
        let local_bytes = match local_snap_res {
            Ok(Ok(())) => fs::read(&tmp_local).unwrap_or_default(),
            _ => Vec::new(),
        };
        let _ = fs::remove_file(&tmp_local);
        let local_hash = sha256_hex(&local_bytes);

        let remote_meta = client
            .get_bytes("db_meta.json")
            .await
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<RemoteDbMeta>(&b).ok());

        let last_synced = local_settings.webdav.last_synced_db_hash.clone();
        if let Some(meta) = remote_meta {
            if meta.sha256 != local_hash && !local_bytes.is_empty() {
                if !last_synced.is_empty() && local_hash == last_synced {
                    if let Ok(Some(cloud_bytes)) = client.get_bytes("app_data.db").await {
                        if fs::write(&tmp_cloud, &cloud_bytes).is_ok() {
                            let db = c.db.clone();
                            let src = tmp_cloud.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                db.replace_from_snapshot(&src)
                            })
                            .await;
                            let _ = fs::remove_file(&tmp_cloud);
                            c.mutate_settings(|s| {
                                s.webdav.last_synced_db_hash = meta.sha256.clone();
                                s.webdav.last_sync_at = Utc::now().timestamp();
                            });
                            reload_presets_and_push(&c, weak.clone());
                            reconcile_cloud_playlists_and_torrents(&c, weak.clone()).await;
                            merged_note.push_str("DB<-cloud; ");
                        }
                    }
                } else if let Ok(Some(cloud_bytes)) = client.get_bytes("app_data.db").await {
                    if fs::write(&tmp_cloud, &cloud_bytes).is_ok() {
                        if let Ok(mut guard) = c.sync_sec.pending_conflict.lock() {
                            *guard = Some(PendingDbConflict {
                                cloud_snapshot_path: tmp_cloud,
                                cloud_sha256: meta.sha256.clone(),
                                local_sha256: local_hash.clone(),
                                cloud_device_id: meta.device_id.clone(),
                            });
                        }
                        client.release_lock().await;
                        let w_modal = weak.clone();
                        let local_info =
                            format!("sha256={}...", &local_hash[..12.min(local_hash.len())]);
                        let cloud_info = format!(
                            "device={}, sha256={}...",
                            meta.device_id,
                            &meta.sha256[..12.min(meta.sha256.len())]
                        );
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_modal.upgrade() {
                                let s = win.global::<SyncSecurityState>();
                                s.set_conflict_summary(SharedString::from(
                                    "Local and cloud app_data.db diverged. Choose which version to keep.",
                                ));
                                s.set_conflict_local_info(SharedString::from(local_info));
                                s.set_conflict_cloud_info(SharedString::from(cloud_info));
                                s.set_conflict_open(true);
                            }
                        });
                        update_webdav_ui(
                            &c,
                            &weak,
                            Some("WebDAV: Conflict".into()),
                            Some("Database conflict requires user resolution.".into()),
                            false,
                        );
                        return;
                    }
                }
            }
        } else if !local_bytes.is_empty() {
            let _ = client.put_bytes("app_data.db", local_bytes).await;
            let meta = RemoteDbMeta {
                sha256: local_hash.clone(),
                device_id: local_settings.device_id.clone(),
                updated_at: Utc::now().timestamp(),
            };
            if let Ok(mb) = serde_json::to_vec(&meta) {
                let _ = client.put_bytes("db_meta.json", mb).await;
            }
            c.mutate_settings(|s| {
                s.webdav.last_synced_db_hash = local_hash;
                s.webdav.last_sync_at = Utc::now().timestamp();
            });
            merged_note.push_str("DB->cloud; ");
        }

        // 3. Encrypted AmneziaWG configs sync (`vpn_secrets.enc` ONLY in Master Password mode).
        if c.sync_sec.current_mode() == SecretStoreMode::MasterPassword {
            let has_local_vpn = !c.vpn.snapshot_configs().is_empty();
            if has_local_vpn {
                if let Ok(local_enc) = fs::read(&c.storage.paths.secrets_enc) {
                    if !local_enc.is_empty() {
                        let _ = client.put_bytes("vpn_secrets.enc", local_enc).await;
                        merged_note.push_str("vpn_secrets.enc->cloud");
                    }
                }
            } else if let Ok(Some(remote_enc)) = client.get_bytes("vpn_secrets.enc").await {
                if !c.storage.read_only {
                    let tmp_vpn = c.storage.paths.backups_dir.join("cloud_vpn_secrets.enc");
                    if fs::write(&tmp_vpn, remote_enc).is_ok() {
                        let master_pw = c.sync_sec.master_password.lock().ok().and_then(|g| g.clone());
                        if let Some(mpw) = master_pw {
                            if let Ok(remote_bundle) = load_secrets_master(&tmp_vpn, &mpw) {
                                let vpn_json = remote_bundle.amnezia_configs_json;
                                let parsed = parse_secret_vpn_configs(&vpn_json);
                                if !parsed.is_empty() {
                                    let metas = parsed.iter().map(AmneziaConfigEntry::to_meta).collect();
                                    c.vpn.reload_from_secret_json(&vpn_json);
                                    persist_secret_mutation(&c, |b| b.amnezia_configs_json = vpn_json);
                                    c.mutate_settings(|s| s.amnezia.configs_meta = metas);
                                    let c_vpn = Arc::clone(&c);
                                    let w_vpn = weak.clone();
                                    let _ = slint::invoke_from_event_loop(move || {
                                        if let Some(win) = w_vpn.upgrade() {
                                            sync_vpn_ui(&c_vpn, &win);
                                        }
                                    });
                                    merged_note.push_str("vpn_secrets.enc<-cloud");
                                }
                            }
                        }
                        let _ = fs::remove_file(&tmp_vpn);
                    }
                }
            }
        } else if !local_settings.amnezia.configs_meta.is_empty() {
            merged_note.push_str("VPN пропущен (нужен Мастер-пароль)");
        }

        // 4. Path-safe music tastes/likes/«Мои треки» merge (`music_sync.json` never touches local `saved_path`).
        if let Some(tag) = crate::music_media::sync_music_bundle_over_webdav(&c, &client).await {
            if !merged_note.is_empty() && !merged_note.ends_with("; ") {
                merged_note.push_str("; ");
            }
            merged_note.push_str(tag);
            crate::music_bridge::push_music_ui_async(&c, &weak);
        }

        // 5. Non-fatal P2P `chat.db` cloud backup/bootstrap (`p2p_chat.db`).
        let p2p_chat_path = c.storage.paths.p2p_dir.join("chat.db");
        let local_chat_len = fs::metadata(&p2p_chat_path).map(|m| m.len()).unwrap_or(0);
        if local_chat_len > 0 {
            if let Ok(bytes) = fs::read(&p2p_chat_path) {
                if client.put_bytes("p2p_chat.db", bytes).await.is_ok() {
                    if !merged_note.is_empty() && !merged_note.ends_with("; ") {
                        merged_note.push_str("; ");
                    }
                    merged_note.push_str("chat->cloud");
                }
            }
        } else if let Ok(Some(remote_chat)) = client.get_bytes("p2p_chat.db").await {
            if !remote_chat.is_empty() && !c.storage.read_only {
                let _ = fs::create_dir_all(&c.storage.paths.p2p_dir);
                if fs::write(&p2p_chat_path, remote_chat).is_ok() {
                    if !merged_note.is_empty() && !merged_note.ends_with("; ") {
                        merged_note.push_str("; ");
                    }
                    merged_note.push_str("chat<-cloud");
                }
            }
        }

        client.release_lock().await;
        c.logger.info(format!("WebDAV sync completed: {merged_note}"));
        show_toast(&c.runtime, &weak, format!("WebDAV синхронизирован ({merged_note})"));
        update_webdav_ui(
            &c,
            &weak,
            Some("WebDAV: OK".into()),
            Some(format!("Sync OK ({merged_note})")),
            false,
        );
    });
}

async fn reconcile_cloud_playlists_and_torrents(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
) {
    let db = ctrl.db.clone();
    let c_db = Arc::clone(ctrl);
    let _ = tokio::task::spawn_blocking(move || {
        c_db.playlists.reload_from_db(&db);
    })
    .await;

    let linked_hashes = ctrl.playlists.all_linked_hashes();
    let live_hashes: std::collections::HashSet<String> = ctrl
        .engine
        .live_torrents
        .lock()
        .map(|g| g.iter().map(|t| t.hash.to_ascii_lowercase()).collect())
        .unwrap_or_default();

    let missing: Vec<String> = linked_hashes
        .into_iter()
        .filter(|h| !h.is_empty() && !live_hashes.contains(h))
        .collect();

    if !missing.is_empty() {
        let eng = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
        let client = ctrl.engine.build_client(&eng);
        let mut added = 0usize;
        for hash in missing {
            let magnet = build_magnet_with_trackers(&hash, &hash);
            if client.add_magnet(&magnet, None, None).await.is_ok() {
                added += 1;
            }
        }
        if added > 0 {
            ctrl.logger.info(format!(
                "WebDAV cloud playlists: auto-added {added} new torrent(s) to local TorrServer"
            ));
            show_toast(
                &ctrl.runtime,
                &weak,
                format!("WebDAV: добавлено {added} новых раздач из облака"),
            );
        }
    }

    let c_ui = Arc::clone(ctrl);
    let w_ui = weak;
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w_ui.upgrade() {
            sync_playlists_ui(&c_ui, &win);
            re_render_torrents_from_cache(&c_ui, &win);
        }
    });
}

pub fn resolve_db_conflict_action(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    resolution: Option<DbConflictResolution>,
) {
    let pending = ctrl
        .sync_sec
        .pending_conflict
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    if let Some(win) = weak.upgrade() {
        win.global::<SyncSecurityState>().set_conflict_open(false);
    }
    let Some(conflict) = pending else { return };
    let Some(res) = resolution else {
        let _ = fs::remove_file(&conflict.cloud_snapshot_path);
        update_webdav_ui(
            ctrl,
            &weak,
            Some("WebDAV: Ready".into()),
            Some("Conflict cancelled.".into()),
            false,
        );
        return;
    };

    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let msg = match res {
            DbConflictResolution::KeepLocal => {
                let _ = fs::remove_file(&conflict.cloud_snapshot_path);
                let cfg = c.settings.lock().map(|s| s.clone()).unwrap_or_default();
                let pw = c.sync_sec.snapshot_secrets().webdav_password;
                let tmp = c.storage.paths.backups_dir.join(".webdav_push_snap.db");
                let db = c.db.clone();
                let t2 = tmp.clone();
                let _ = tokio::task::spawn_blocking(move || db.export_snapshot_to(&t2)).await;
                if let (Ok(client), Ok(bytes)) = (
                    WebDavClient::from_settings(&cfg.webdav, &pw),
                    fs::read(&tmp),
                ) {
                    let hash = sha256_hex(&bytes);
                    let _ = client.put_bytes("app_data.db", bytes).await;
                    let meta = RemoteDbMeta {
                        sha256: hash.clone(),
                        device_id: cfg.device_id,
                        updated_at: Utc::now().timestamp(),
                    };
                    if let Ok(mb) = serde_json::to_vec(&meta) {
                        let _ = client.put_bytes("db_meta.json", mb).await;
                    }
                    c.mutate_settings(|s| {
                        s.webdav.last_synced_db_hash = hash;
                        s.webdav.last_sync_at = Utc::now().timestamp();
                    });
                }
                let _ = fs::remove_file(&tmp);
                "Conflict resolved: kept local DB and pushed to cloud.".to_string()
            }
            DbConflictResolution::UseCloud | DbConflictResolution::BackupAndUseCloud => {
                let db = c.db.clone();
                let backups_dir = c.storage.paths.backups_dir.clone();
                let snap = conflict.cloud_snapshot_path.clone();
                let make_backup = res == DbConflictResolution::BackupAndUseCloud;
                let outcome = tokio::task::spawn_blocking(move || {
                    if make_backup {
                        let _ = db.backup_vacuum_into(&backups_dir);
                    }
                    db.replace_from_snapshot(&snap)
                })
                .await;
                let _ = fs::remove_file(&conflict.cloud_snapshot_path);
                match outcome {
                    Ok(Ok(())) => {
                        c.mutate_settings(|s| {
                            s.webdav.last_synced_db_hash = conflict.cloud_sha256.clone();
                            s.webdav.last_sync_at = Utc::now().timestamp();
                        });
                        "Conflict resolved: applied cloud DB snapshot.".to_string()
                    }
                    _ => "Failed to apply cloud DB snapshot.".to_string(),
                }
            }
        };
        c.logger.info(msg.clone());
        reload_presets_and_push(&c, weak.clone());
        reconcile_cloud_playlists_and_torrents(&c, weak.clone()).await;
        update_webdav_ui(&c, &weak, Some("WebDAV: OK".into()), Some(msg), false);
    });
}

/// Runs periodic scheduled full local backups (`app_data.db` + `settings.json` + playlists/history + optional `secrets.enc`, rotating 5 copies).
pub fn start_backup_scheduler(ctrl: &Arc<AppController>) {
    let c = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(300));
        tick.tick().await;
        loop {
            tick.tick().await;
            if c.storage.read_only {
                continue;
            }
            let (sched, last) = c
                .settings
                .lock()
                .map(|s| (s.webdav.backup_schedule, s.webdav.last_backup_at))
                .unwrap_or((BackupSchedule::Off, 0));
            let Some(interval) = sched.interval_secs() else {
                continue;
            };
            let now = Utc::now().timestamp();
            if now.saturating_sub(last) < interval {
                continue;
            }
            crate::local_backup_bridge::execute_full_backup_pipeline(&c, None, true).await;
        }
    });
}

pub fn update_webdav_ui(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    status_label: Option<String>,
    note: Option<String>,
    busy: bool,
) {
    if let Some(ref st) = status_label {
        if let Ok(mut g) = ctrl.sync_sec.webdav_status_label.lock() {
            *g = st.clone();
        }
    }
    let st_final = ctrl.sync_sec.webdav_status();
    let rev = ctrl.settings.lock().map(|s| s.revision).unwrap_or(1);
    let logs = ctrl.logger.recent_events();
    let w = weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let ss = win.global::<SyncSecurityState>();
            ss.set_sync_busy(busy);
            if let Some(n) = note {
                ss.set_webdav_note(SharedString::from(n));
            }
            let mc = win.global::<MiniConsoleState>();
            mc.set_webdav_syncing(busy);
            mc.set_webdav_rev_label(SharedString::from(format!("rev. {rev}")));
            win.set_webdav_status(SharedString::from(st_final));
            push_logs_to_ui(&win, &logs);
        }
    });
}
