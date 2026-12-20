//! UI callback wiring and event-polling loop for the standalone `asrx-p2p` sidecar binary.
//! Active when `torrserver-app` is built without the opt-in `p2p-community` monolith feature.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use torrserver_core::extract_infohash_from_magnet;
use torrserver_platform::{
    get_clipboard_text, pick_any_file, pick_identity_backup_file, set_clipboard_text,
};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState, P2pState};

#[path = "p2p_sidecar_events.rs"]
mod events;

use self::events::apply_sidecar_event;
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

const POLL_INTERVAL: Duration = Duration::from_millis(800);

pub fn ensure_sidecar_and_poll(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    enabled: bool,
    relay_only: bool,
) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    std::thread::Builder::new()
        .name("asrx-p2p-poller".to_string())
        .spawn(move || {
            if let Err(err) = c.p2p.ensure_started(enabled, relay_only) {
                c.logger.warn(format!("asrx-p2p sidecar start failed: {err}"));
                show_toast(&c.runtime, &w, err);
                let w_ui = w.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_ui.upgrade() {
                        let p = win.global::<P2pState>();
                        p.set_running(false);
                        p.set_paused_reason(SharedString::from("Модуль asrx-p2p не найден"));
                    }
                });
                return;
            }
            let _ = c.p2p.send_set_enabled(enabled);
            if !c.p2p.claim_poll_loop() {
                return;
            }
            while c.p2p.is_running() {
                if let Ok(events) = c.p2p.poll_events() {
                    if !events.is_empty() {
                        let c_ev = Arc::clone(&c);
                        let w_ev = w.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w_ev.upgrade() {
                                for (_, ev) in events {
                                    apply_sidecar_event(&c_ev, &win, &ev);
                                }
                            }
                        });
                    }
                }
                std::thread::sleep(POLL_INTERVAL);
            }
            c.p2p.release_poll_loop();
            let w_stop = w.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w_stop.upgrade() {
                    let p = win.global::<P2pState>();
                    p.set_running(false);
                    p.set_connection_mode_label(SharedString::from("Eco"));
                    win.global::<MiniConsoleState>().set_p2p_enabled(false);
                }
            });
        })
        .ok();
}

pub fn dispatch_cmd_async(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    payload: Value,
) {
    let c = Arc::clone(ctrl);
    let w = weak.clone();
    std::thread::spawn(move || {
        let (enabled, relay_only) = c
            .settings
            .lock()
            .map(|s| (s.p2p.enabled, s.p2p.relay_only))
            .unwrap_or((false, false));
        if !c.p2p.is_running() {
            if let Err(err) = c.p2p.ensure_started(enabled, relay_only) {
                show_toast(&c.runtime, &w, err);
                return;
            }
            ensure_sidecar_and_poll(&c, w.clone(), enabled, relay_only);
        }
        if let Err(err) = c.p2p.send_command_json(&payload) {
            c.logger.warn(format!("asrx-p2p command error: {err}"));
            show_toast(&c.runtime, &w, err);
        }
    });
}

pub fn sync_and_wire_p2p_sidecar(ctrl: &Arc<AppController>, ui: &MainWindow) {
    sync_initial_p2p_state(ctrl, ui);
    wire_lifecycle_callbacks(ctrl, ui);
    wire_room_and_message_callbacks(ctrl, ui);
    wire_catalog_and_transfer_callbacks(ctrl, ui);
}

fn sync_initial_p2p_state(ctrl: &AppController, ui: &MainWindow) {
    let cfg = ctrl
        .settings
        .lock()
        .map(|s| s.p2p.clone())
        .unwrap_or_default();
    let p = ui.global::<P2pState>();
    p.set_enabled(cfg.enabled);
    p.set_running(ctrl.p2p.is_running());
    p.set_relay_only(cfg.relay_only);
    p.set_custom_relays_text(SharedString::from(cfg.custom_relays.join("\n")));
    p.set_bootstrap_repo_text(SharedString::from(cfg.bootstrap_repo));
    p.set_group_ttl_days(cfg.group_ttl_days as i32);
    p.set_blobs_limit_gb(cfg.blobs_limit_gb as i32);
    p.set_preserve_links(cfg.preserve_magnet_and_tickets);
    p.set_display_name(SharedString::from(cfg.display_name));
    p.set_first_run_banner_dismissed(cfg.first_run_banner_dismissed);
    p.set_typing_enabled(cfg.typing_enabled);
    p.set_voice_enabled(cfg.voice_enabled);
    p.set_os_notifications_enabled(cfg.os_notifications_enabled);
    p.set_paused_reason(SharedString::from(if cfg.enabled {
        "Ожидание запуска asrx-p2p…"
    } else if ctrl.p2p.has_binary() {
        "Eco-режим (P2P выключен)"
    } else {
        "Eco-режим (бинарник asrx-p2p не найден)"
    }));
    ui.global::<MiniConsoleState>().set_p2p_enabled(cfg.enabled);
}

fn wire_lifecycle_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_enabled(move || {
        let next = c.mutate_settings(|s| s.p2p.enabled = !s.p2p.enabled);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_enabled(next.p2p.enabled);
            win.global::<MiniConsoleState>().set_p2p_enabled(next.p2p.enabled);
        }
        if next.p2p.enabled {
            ensure_sidecar_and_poll(&c, w.clone(), true, next.p2p.relay_only);
        } else if c.p2p.is_running() {
            let c_bg = Arc::clone(&c);
            std::thread::spawn(move || {
                let _ = c_bg.p2p.send_set_enabled(false);
            });
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_relay_only(move || {
        let next = c.mutate_settings(|s| s.p2p.relay_only = !s.p2p.relay_only);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_relay_only(next.p2p.relay_only);
        }
        if c.p2p.is_running() {
            dispatch_cmd_async(&c, &w, json!({ "cmd": "set_relay_only", "data": next.p2p.relay_only }));
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_save_network_settings(move |relays_raw, repo_raw| {
        let relays: Vec<String> = relays_raw
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        let repo = repo_raw.trim().to_string();
        let next = c.mutate_settings(|s| {
            s.p2p.custom_relays = relays;
            if !repo.is_empty() {
                s.p2p.bootstrap_repo = repo;
            }
        });
        dispatch_cmd_async(&c, &w, json!({ "cmd": "update_relays", "data": next.p2p.custom_relays }));
        show_toast(&c.runtime, &w, "Сетевые настройки P2P сохранены.");
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_save_retention_settings(move |ttl_days, blobs_gb, preserve| {
        let next = c.mutate_settings(|s| {
            s.p2p.group_ttl_days = ttl_days.max(7) as u32;
            s.p2p.blobs_limit_gb = blobs_gb.max(1) as u32;
            s.p2p.preserve_magnet_and_tickets = preserve;
        });
        let limit_bytes = (next.p2p.blobs_limit_gb.max(1) as u64) * 1024 * 1024 * 1024;
        dispatch_cmd_async(&c, &w, json!({
            "cmd": "update_retention_policy",
            "data": {
                "group_default_ttl_days": next.p2p.group_ttl_days,
                "preserve_magnet_and_tickets": next.p2p.preserve_magnet_and_tickets,
                "attachment_cache_limit_bytes": limit_bytes,
                "vacuum_interval_secs": 86400,
                "last_vacuum_at": next.p2p.last_vacuum_at
            }
        }));
        show_toast(&c.runtime, &w, "Политика хранения P2P обновлена.");
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_run_maintenance_now(move || dispatch_cmd_async(&c, &w, json!({ "cmd": "run_maintenance_now" })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_run_important_backup(move || dispatch_cmd_async(&c, &w, json!({ "cmd": "run_important_backup" })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_export_identity_words(move |pass| {
        let p_opt = Some(pass.to_string()).filter(|s| !s.trim().is_empty());
        dispatch_cmd_async(&c, &w, json!({ "cmd": "export_identity", "data": { "mode": "bip39_words24", "out_path": null, "passphrase": p_opt } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_export_identity_file(move |pass| {
        if let Some(path) = pick_identity_backup_file() {
            let p_opt = Some(pass.to_string()).filter(|s| !s.trim().is_empty());
            dispatch_cmd_async(&c, &w, json!({ "cmd": "export_identity", "data": { "mode": "encrypted_file", "out_path": path, "passphrase": p_opt } }));
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_import_identity_words(move |phrase, pass| {
        let p_opt = Some(pass.to_string()).filter(|s| !s.trim().is_empty());
        dispatch_cmd_async(&c, &w, json!({ "cmd": "import_identity", "data": { "source": { "kind": "bip39_phrase", "value": phrase.to_string() }, "passphrase": p_opt } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_import_identity_file(move |pass| {
        if let Some(path) = pick_identity_backup_file() {
            let p_opt = Some(pass.to_string()).filter(|s| !s.trim().is_empty());
            dispatch_cmd_async(&c, &w, json!({ "cmd": "import_identity", "data": { "source": { "kind": "encrypted_file", "value": path }, "passphrase": p_opt } }));
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_resolve_device_conflict(move || dispatch_cmd_async(&c, &w, json!({ "cmd": "resolve_device_conflict_regenerate" })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_update_display_name(move |name| {
        let clean = name.trim().to_string();
        c.mutate_settings(|s| s.p2p.display_name = clean.clone());
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_display_name(SharedString::from(clean.as_str()));
        }
        dispatch_cmd_async(&c, &w, json!({ "cmd": "update_display_name", "data": { "display_name": clean } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_dismiss_first_run_banner(move || {
        c.mutate_settings(|s| s.p2p.first_run_banner_dismissed = true);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_first_run_banner_dismissed(true);
        }
    });
    let w = ui.as_weak();
    p.on_open_drawer(move |tab| {
        if let Some(win) = w.upgrade() {
            let ps = win.global::<P2pState>();
            ps.set_drawer_tab(tab);
            ps.set_drawer_open(true);
        }
    });
    let w = ui.as_weak();
    p.on_close_drawer(move || {
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_drawer_open(false);
        }
    });
}

fn wire_room_and_message_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_select_room(move |room_id| {
        let rid = room_id.to_string();
        c.p2p.set_current_room(&rid);
        if let Some(win) = w.upgrade() {
            let ps = win.global::<P2pState>();
            ps.set_active_room_id(SharedString::from(rid.as_str()));
            ps.set_mobile_show_content(true);
        }
        dispatch_cmd_async(&c, &w, json!({ "cmd": "select_chat", "data": { "chat_id": rid, "limit": 80, "before_hlc": null } }));
        dispatch_cmd_async(&c, &w, json!({ "cmd": "mark_room_read", "data": { "room_id": rid } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_send_message(move |chat_id, text| {
        let t = text.trim().to_string();
        if !t.is_empty() {
            dispatch_cmd_async(&c, &w, json!({ "cmd": "send_message", "data": { "chat_id": chat_id.to_string(), "text": t, "recipient_peer_id": null } }));
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_edit_message(move |chat_id, msg_id, new_text| {
        dispatch_cmd_async(&c, &w, json!({ "cmd": "edit_message", "data": { "msg_id": msg_id.to_string(), "chat_id": chat_id.to_string(), "new_content": new_text.to_string() } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_delete_message(move |chat_id, msg_id| {
        dispatch_cmd_async(&c, &w, json!({ "cmd": "delete_message", "data": { "msg_id": msg_id.to_string(), "chat_id": chat_id.to_string() } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_pin_message(move |room_id, msg_id, is_pinned| {
        dispatch_cmd_async(&c, &w, json!({ "cmd": "pin_message", "data": { "room_id": room_id.to_string(), "msg_id": msg_id.to_string(), "is_pinned": is_pinned } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_create_room(move |name, rt_idx| {
        let rt = match rt_idx { 1 => "public_channel", 2 => "catalog_room", _ => "private_group" };
        dispatch_cmd_async(&c, &w, json!({ "cmd": "create_room", "data": { "room_id": name.to_string(), "room_type": rt } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_join_room_ticket(move |t| dispatch_cmd_async(&c, &w, json!({ "cmd": "join_room", "data": { "invite_ticket": t.trim().to_string() } })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_join_geo_room(move |country, city| {
        let city_opt = Some(city.trim().to_string()).filter(|s| !s.is_empty());
        dispatch_cmd_async(&c, &w, json!({ "cmd": "join_geo_room", "data": { "country_code": country.trim().to_string(), "city_slug": city_opt } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_create_room_invite(move |rid| dispatch_cmd_async(&c, &w, json!({ "cmd": "create_room_invite", "data": { "room_id": rid.to_string() } })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_leave_room(move |rid| dispatch_cmd_async(&c, &w, json!({ "cmd": "leave_room", "data": { "room_id": rid.to_string() } })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_set_room_muted(move |rid, muted| dispatch_cmd_async(&c, &w, json!({ "cmd": "set_room_muted", "data": { "room_id": rid.to_string(), "muted": muted } })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_save_peer_pref(move |pid, pet, wot, ign| {
        dispatch_cmd_async(&c, &w, json!({ "cmd": "set_peer_pref", "data": { "peer_id": pid.to_string(), "petname": pet.to_string(), "wot_trusted": wot, "ignored": ign } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_create_contact_ticket(move || dispatch_cmd_async(&c, &w, json!({ "cmd": "create_contact_ticket" })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_add_contact_ticket(move |t| dispatch_cmd_async(&c, &w, json!({ "cmd": "add_contact_ticket", "data": { "ticket": t.trim().to_string() } })));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_global_search(move |q| dispatch_cmd_async(&c, &w, json!({ "cmd": "global_search", "data": { "request_id": 1, "query": q.to_string() } })));
}

fn wire_catalog_and_transfer_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_load_catalog(move |room_id, cat_idx, query| {
        let room_opt = Some(room_id.trim().to_string()).filter(|s| !s.is_empty());
        let cat = match cat_idx { 1 => Some("movie"), 2 => Some("music"), 3 => Some("software"), 4 => Some("game"), 5 => Some("book"), _ => None };
        dispatch_cmd_async(&c, &w, json!({ "cmd": "load_catalog", "data": { "room_id": room_opt, "category": cat, "query": query.to_string() } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_vote_catalog_item(move |room_id, item_id, vote_idx| {
        let kind = match vote_idx { 1 => "report_spam", 2 => "report_malware", _ => "approve" };
        dispatch_cmd_async(&c, &w, json!({ "cmd": "vote_catalog_item", "data": { "room_id": room_id.to_string(), "item_id": item_id.to_string(), "kind": kind } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_publish_catalog_item(move |room_id, cat_idx, title, year, tags, desc, magnet, blake3| {
        let cat = match cat_idx { 1 => "movie", 2 => "music", 3 => "software", 4 => "game", 5 => "book", _ => "other" };
        let tags_vec: Vec<String> = tags.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let magnet_opt = Some(magnet.trim().to_string()).filter(|s| !s.is_empty());
        dispatch_cmd_async(&c, &w, json!({
            "cmd": "publish_catalog_item",
            "data": {
                "room_id": room_id.to_string(), "category": cat, "title": title.to_string(),
                "version_or_year": year.to_string(), "tags": tags_vec, "description": desc.to_string(),
                "magnet_uri": magnet_opt, "file_ticket": null, "content_blake3": blake3.to_string()
            }
        }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_create_file_ticket(move || {
        if let Some(path) = pick_any_file() {
            dispatch_cmd_async(&c, &w, json!({ "cmd": "create_file_ticket", "data": { "path": path, "mandatory_kind": null } }));
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_download_by_ticket(move |ticket| {
        dispatch_cmd_async(&c, &w, json!({ "cmd": "download_by_ticket", "data": { "ticket": ticket.trim().to_string(), "dest_dir": null } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_search_bookmarks(move |q| {
        let q_opt = Some(q.trim().to_string()).filter(|s| !s.is_empty());
        dispatch_cmd_async(&c, &w, json!({ "cmd": "list_bookmarks", "data": { "query": q_opt } }));
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_copy_p2p_text(move |text, label| {
        let _ = set_clipboard_text(text.as_str());
        show_toast(&c.runtime, &w, format!("Скопировано: {label}"));
    });
    p.on_read_clipboard_text(|| SharedString::from(get_clipboard_text().unwrap_or_default()));
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_open_magnet_in_downloader(move |magnet| {
        let mag = magnet.trim().to_string();
        let Some(h) = extract_infohash_from_magnet(&mag) else {
            show_toast(&c.runtime, &w, "Некорректная magnet-ссылка.");
            return;
        };
        if let Ok(mut backup) = c.engine.backup.lock() {
            backup.record_added(&h, "P2P Сообщество", &mag, "P2P", None);
            let _ = backup.persist(&c.storage.paths.torrserver_dir, c.storage.read_only);
        }
        crate::downloads_series::handle_save_torrent_offline(&c, w.clone(), h);
        show_toast(&c.runtime, &w, "Передано в движок загрузок (librqbit/aria2c).");
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_watch_magnet_in_matrix(move |magnet| {
        let mag = magnet.trim().to_string();
        if !mag.is_empty() {
            crate::torrent_actions::add_magnet_action(&c, w.clone(), mag);
            if let Some(win) = w.upgrade() {
                win.set_active_tab(0);
            }
            show_toast(&c.runtime, &w, "Magnet отправлен в TorrServer MatriX.");
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_typing_enabled(move || {
        let next = c.mutate_settings(|s| s.p2p.typing_enabled = !s.p2p.typing_enabled);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_typing_enabled(next.p2p.typing_enabled);
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_voice_enabled(move || {
        let next = c.mutate_settings(|s| s.p2p.voice_enabled = !s.p2p.voice_enabled);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_voice_enabled(next.p2p.voice_enabled);
        }
    });
    let (c, w) = (Arc::clone(ctrl), ui.as_weak());
    p.on_toggle_os_notifications(move || {
        let next = c.mutate_settings(|s| s.p2p.os_notifications_enabled = !s.p2p.os_notifications_enabled);
        if let Some(win) = w.upgrade() {
            win.global::<P2pState>().set_os_notifications_enabled(next.p2p.os_notifications_enabled);
        }
    });
}
