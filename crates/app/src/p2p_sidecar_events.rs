//! JSON event mappers converting `asrx-p2p` sidecar events into Slint `P2pState` updates.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use torrserver_core::format_bytes;
use torrserver_platform::set_clipboard_text;
use torrserver_ui::slint::{self, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    MainWindow, MiniConsoleState, P2pBookmarkRow, P2pGlobalSearchRow, P2pMessageRow, P2pState,
};

#[path = "p2p_sidecar_events_extra.rs"]
mod extra;

use crate::p2p_sidecar_cache::status_label_str;
use crate::stage8_helpers::{show_toast, SendWeakMainWindow};
use crate::viewmodel::AppController;

pub(crate) fn apply_sidecar_event(ctrl: &Arc<AppController>, ui: &MainWindow, ev: &Value) {
    let kind = ev.get("event").and_then(Value::as_str).unwrap_or("");
    let data = ev.get("data").unwrap_or(&Value::Null);
    let p = ui.global::<P2pState>();

    match kind {
        "status_changed" => {
            let running = data.get("running").and_then(Value::as_bool).unwrap_or(false);
            let enabled = data.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            let relay_only = data.get("relay_only").and_then(Value::as_bool).unwrap_or(false);
            let peers = data.get("connected_peers").and_then(Value::as_u64).unwrap_or(0) as i32;
            let disp = data.get("display_name").and_then(Value::as_str).unwrap_or("");
            let base_idx = data.get("base_index_records").and_then(Value::as_u64).unwrap_or(0);
            let pend_idx = data.get("pending_index_records").and_then(Value::as_u64).unwrap_or(0);

            p.set_enabled(enabled);
            ui.global::<MiniConsoleState>().set_p2p_enabled(enabled);
            p.set_running(running);
            p.set_relay_only(relay_only);
            p.set_connected_peers(peers);
            p.set_endpoint_id_short(SharedString::from(
                data.get("endpoint_id_short").and_then(Value::as_str).unwrap_or("—"),
            ));
            p.set_endpoint_id_full(SharedString::from(
                data.get("endpoint_id_full").and_then(Value::as_str).unwrap_or(""),
            ));
            p.set_paused_reason(SharedString::from(
                data.get("paused_reason").and_then(Value::as_str).unwrap_or(""),
            ));
            p.set_connection_mode_label(SharedString::from(if running {
                if relay_only { "Relay-only" } else { "Direct" }
            } else if enabled {
                "Офлайн"
            } else {
                "Eco"
            }));
            if cfg!(target_os = "android") {
                update_android_fg_service(ctrl, enabled, running);
            }
            if !disp.is_empty() {
                p.set_display_name(SharedString::from(disp));
            }
            p.set_index_records((base_idx + pend_idx) as i32);
            p.set_index_epoch(data.get("index_epoch").and_then(Value::as_u64).unwrap_or(0) as i32);
            p.set_chat_bytes_text(SharedString::from(format_bytes(
                data.get("chat_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_index_bytes_text(SharedString::from(format_bytes(
                data.get("index_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_blobs_bytes_text(SharedString::from(format_bytes(
                data.get("blobs_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));

            if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                cache.online_peers_count = peers;
            }
            let pending_lbl = status_label_str("pending", running, peers);
            let mut list = collect_messages_vec(&p);
            let mut touched = false;
            for row in &mut list {
                let cur = row.status_label.as_str();
                if matches!(cur, "Ожидает" | "Ожидает пиров" | "В очереди (Eco)") && cur != pending_lbl {
                    row.status_label = SharedString::from(pending_lbl);
                    touched = true;
                }
            }
            if touched {
                p.set_messages(ModelRc::new(VecModel::from(list)));
            }
        }
        "rooms_updated" => {
            let active = ctrl.p2p.current_room();
            let (rows, kind_i, muted, title, small_priv) =
                if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                    cache.rooms = data.as_array().cloned().unwrap_or_default();
                    let rows = cache.filtered_room_rows(&active);
                    let (k, m, t) = cache.room_kind_for(&active);
                    let sp = cache.is_room_small_private(&active);
                    (rows, k, m, t, sp)
                } else {
                    (Vec::new(), 2, false, active, false)
                };
            p.set_rooms(ModelRc::new(VecModel::from(rows)));
            p.set_active_room_title(SharedString::from(title));
            p.set_active_room_kind(kind_i);
            p.set_active_room_muted(muted);
            p.set_active_room_is_small_private(small_priv);
        }
        "messages_updated" => {
            let chat_id = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            if !chat_id.is_empty() {
                ctrl.p2p.set_current_room(chat_id);
                p.set_active_room_id(SharedString::from(chat_id));
            }
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let self_short = p.get_endpoint_id_short().to_string();
                let (running, peers) = (p.get_running(), p.get_connected_peers());
                let pinned = arr
                    .iter()
                    .rev()
                    .find(|m| m.get("is_pinned").and_then(Value::as_bool).unwrap_or(false));
                if let Ok(cache) = ctrl.p2p.ui_cache().lock() {
                    let rows: Vec<P2pMessageRow> = arr
                        .iter()
                        .map(|m| cache.map_message_row(m, &self_short, running, peers))
                        .collect();
                    p.set_messages(ModelRc::new(VecModel::from(rows)));
                }
                if let Some(pm) = pinned {
                    p.set_pinned_message_id(SharedString::from(
                        pm.get("id").and_then(Value::as_str).unwrap_or(""),
                    ));
                    let prev: String = pm
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .chars()
                        .take(90)
                        .collect();
                    p.set_pinned_message_preview(SharedString::from(prev));
                } else {
                    p.set_pinned_message_id(SharedString::from(""));
                    p.set_pinned_message_preview(SharedString::from(""));
                }
            }
        }
        "catalog_updated" => {
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let rows = if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                    cache.catalog_items = arr.clone();
                    cache.sorted_catalog_rows()
                } else {
                    Vec::new()
                };
                p.set_catalog_items(ModelRc::new(VecModel::from(rows)));
            }
        }
        "bookmarks_updated" => {
            if let Some(arr) = data.as_array() {
                let rows: Vec<P2pBookmarkRow> = arr
                    .iter()
                    .map(|b| {
                        let uri = b
                            .get("magnet_uri")
                            .and_then(Value::as_str)
                            .or_else(|| b.get("file_ticket").and_then(Value::as_str))
                            .or_else(|| b.get("url").and_then(Value::as_str))
                            .unwrap_or("");
                        P2pBookmarkRow {
                            id: SharedString::from(b.get("id").and_then(Value::as_str).unwrap_or("")),
                            title: SharedString::from(b.get("title").and_then(Value::as_str).unwrap_or("")),
                            uri_or_ticket: SharedString::from(uri),
                            notes: SharedString::from(b.get("source_chat_id").and_then(Value::as_str).unwrap_or("")),
                        }
                    })
                    .collect();
                p.set_bookmarks(ModelRc::new(VecModel::from(rows)));
            }
        }
        "peer_prefs_updated" => {
            if let Some(arr) = data.as_array() {
                let rows = if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                    cache.peer_prefs.clear();
                    for pr in arr {
                        if let Some(pid) = pr.get("peer_id").and_then(Value::as_str) {
                            cache.peer_prefs.insert(pid.to_string(), pr.clone());
                        }
                    }
                    cache.peer_rows()
                } else {
                    Vec::new()
                };
                p.set_peers(ModelRc::new(VecModel::from(rows)));
            }
        }
        "global_search_results" => {
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let rows: Vec<P2pGlobalSearchRow> = arr
                    .iter()
                    .map(|h| P2pGlobalSearchRow {
                        kind: match h.get("kind").and_then(Value::as_str).unwrap_or("message") {
                            "catalog" => 1,
                            "bookmark" => 2,
                            _ => 0,
                        },
                        room_id: SharedString::from(h.get("room_id").and_then(Value::as_str).unwrap_or("")),
                        item_id: SharedString::from(h.get("item_id").and_then(Value::as_str).unwrap_or("")),
                        title: SharedString::from(h.get("title").and_then(Value::as_str).unwrap_or("")),
                        subtitle: SharedString::from(h.get("subtitle").and_then(Value::as_str).unwrap_or("")),
                    })
                    .collect();
                p.set_global_search_results(ModelRc::new(VecModel::from(rows)));
            }
        }
        "total_unread_updated" => p.set_total_unread_count(data.as_u64().unwrap_or(0) as i32),
        "room_invite_created" => {
            let rid = data.get("room_id").and_then(Value::as_str).unwrap_or("");
            let ticket = data.get("ticket").and_then(Value::as_str).unwrap_or("");
            let _ = set_clipboard_text(ticket);
            p.set_last_room_invite(SharedString::from(ticket));
            p.set_status_note(SharedString::from(format!("Приглашение для «{rid}» скопировано в буфер")));
            let w = ui.as_weak();
            show_toast(&ctrl.runtime, &w, format!("Ссылка-приглашение для «{rid}» скопирована"));
        }
        "contact_ticket_created" => {
            let ticket = data.get("ticket").and_then(Value::as_str).unwrap_or("");
            let _ = set_clipboard_text(ticket);
            p.set_my_contact_ticket(SharedString::from(ticket));
            let w = ui.as_weak();
            show_toast(&ctrl.runtime, &w, "Карточка контакта (E2EE) скопирована — отправьте её близкому.");
        }
        "file_ticket_created" => {
            let ticket = data.get("ticket").and_then(Value::as_str).unwrap_or("");
            let fname = data.get("file_name").and_then(Value::as_str).unwrap_or("");
            p.set_last_created_ticket(SharedString::from(ticket));
            p.set_file_transfer_status(SharedString::from(format!("Создан P2P FileTicket для {fname}")));
        }
        "identity_exported" => {
            p.set_exported_seed_text(SharedString::from(
                data.get("summary").and_then(Value::as_str).unwrap_or(""),
            ));
            if let Some(fp) = data.get("path").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                p.set_status_note(SharedString::from(format!("Бэкап ключа: {fp}")));
            }
        }
        "profile_updated" => p.set_display_name(SharedString::from(
            data.get("display_name").and_then(Value::as_str).unwrap_or(""),
        )),
        "storage_stats_updated" => {
            p.set_chat_bytes_text(SharedString::from(format_bytes(
                data.get("chat_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_index_bytes_text(SharedString::from(format_bytes(
                data.get("index_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_blobs_bytes_text(SharedString::from(format_bytes(
                data.get("blobs_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            crate::downloads_worker::refresh_storage_usage_async(ctrl, ui.as_weak().clone());
        }
        "search_results" => {
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let self_short = p.get_endpoint_id_short().to_string();
                let (running, peers) = (p.get_running(), p.get_connected_peers());
                if let Ok(cache) = ctrl.p2p.ui_cache().lock() {
                    let rows: Vec<P2pMessageRow> = arr
                        .iter()
                        .map(|m| cache.map_message_row(m, &self_short, running, peers))
                        .collect();
                    p.set_messages(ModelRc::new(VecModel::from(rows)));
                }
            }
        }
        "message_edited" => {
            let cid = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            let mid = data.get("msg_id").and_then(Value::as_str).unwrap_or("");
            let txt = data.get("new_content").and_then(Value::as_str).unwrap_or("");
            if cid == p.get_active_room_id().as_str() && !mid.is_empty() {
                let mut list = collect_messages_vec(&p);
                for row in &mut list {
                    if row.msg_id.as_str() == mid {
                        row.content = SharedString::from(txt);
                        row.edited = true;
                    }
                }
                p.set_messages(ModelRc::new(VecModel::from(list)));
            }
        }
        "message_deleted" => {
            let cid = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            let mid = data.get("msg_id").and_then(Value::as_str).unwrap_or("");
            if cid == p.get_active_room_id().as_str() && !mid.is_empty() {
                let list: Vec<_> = collect_messages_vec(&p)
                    .into_iter()
                    .filter(|r| r.msg_id.as_str() != mid)
                    .collect();
                p.set_messages(ModelRc::new(VecModel::from(list)));
            }
        }
        "typing_changed" => {
            let cid = data.get("chat_id").and_then(Value::as_str).unwrap_or("").to_string();
            let pid = data.get("peer_id").and_then(Value::as_str).unwrap_or("").to_string();
            let is_typing = data.get("is_typing").and_then(Value::as_bool).unwrap_or(false);
            if p.get_typing_enabled()
                && p.get_active_room_is_small_private()
                && cid == p.get_active_room_id().as_str()
            {
                if is_typing {
                    let author = ctrl
                        .p2p
                        .ui_cache()
                        .lock()
                        .map(|cache| cache.author_label(&pid))
                        .unwrap_or_else(|_| pid.chars().take(10).collect());
                    p.set_typing_banner(SharedString::from(format!("{author} печатает…")));
                    schedule_typing_clear(ctrl, ui.as_weak(), cid);
                } else {
                    p.set_typing_banner(SharedString::from(""));
                }
            }
        }
        "reaction_received" => {
            let cid = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            let mid = data.get("target_msg_id").and_then(Value::as_str).unwrap_or("");
            let sid = data.get("sender_id").and_then(Value::as_str).unwrap_or("");
            let em = data.get("emoji").and_then(Value::as_str).unwrap_or("");
            if !mid.is_empty() && !em.is_empty() {
                let reactions_text = ctrl
                    .p2p
                    .ui_cache()
                    .lock()
                    .map(|mut cache| {
                        cache.record_reaction(mid, sid, em);
                        cache.format_reactions(mid)
                    })
                    .unwrap_or_default();
                if cid == p.get_active_room_id().as_str() {
                    let mut list = collect_messages_vec(&p);
                    for row in &mut list {
                        if row.msg_id.as_str() == mid {
                            row.reactions_text = SharedString::from(reactions_text.as_str());
                        }
                    }
                    p.set_messages(ModelRc::new(VecModel::from(list)));
                }
            }
        }
        "voice_note_received" => {
            let cid = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            let mid = data.get("msg_id").and_then(Value::as_str).unwrap_or("");
            let path = data.get("local_path").and_then(Value::as_str).unwrap_or("");
            let secs = data.get("duration_secs").and_then(Value::as_u64).unwrap_or(0) as i32;
            p.set_status_note(SharedString::from(format!("Получено голосовое сообщение ({secs} с)")));
            if cid == p.get_active_room_id().as_str() && !mid.is_empty() {
                let mut list = collect_messages_vec(&p);
                for row in &mut list {
                    if row.msg_id.as_str() == mid {
                        row.is_voice = true;
                        row.voice_path = SharedString::from(path);
                        if secs > 0 {
                            row.voice_secs = secs;
                        }
                    }
                }
                p.set_messages(ModelRc::new(VecModel::from(list)));
            }
        }
        "toast" => {
            let msg = data.get("message").and_then(Value::as_str).unwrap_or("");
            let is_err = data.get("is_error").and_then(Value::as_bool).unwrap_or(false);
            if !msg.is_empty() {
                p.set_status_note(SharedString::from(msg));
                if is_err {
                    ctrl.logger.warn(format!("P2P: {msg}"));
                }
                let w = ui.as_weak();
                show_toast(&ctrl.runtime, &w, msg.to_string());
            }
        }
        _ => extra::apply_sidecar_event_extra(ctrl, ui, kind, data),
    }
}

fn collect_messages_vec(p: &P2pState<'_>) -> Vec<P2pMessageRow> {
    let m = p.get_messages();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}

fn schedule_typing_clear(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>, chat_id: String) {
    let weak_cb = SendWeakMainWindow(weak);
    ctrl.runtime.spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak_cb.upgrade() {
                let p = win.global::<P2pState>();
                if p.get_active_room_id().as_str() == chat_id {
                    p.set_typing_banner(SharedString::from(""));
                }
            }
        });
    });
}

fn update_android_fg_service(ctrl: &Arc<AppController>, enabled: bool, running: bool) {
    if enabled && running {
        torrserver_platform::set_android_foreground_service(true, "AsrX P2P — семейный чат");
    } else {
        let music_active = ctrl.music.is_loading.load(std::sync::atomic::Ordering::SeqCst)
            || ctrl.music.player.snapshot().state == torrserver_platform::AudioPlaybackState::Playing;
        let dl_active = ctrl
            .downloads
            .records
            .lock()
            .map(|l| l.iter().any(|r| r.status == torrserver_core::DownloadStatus::Downloading))
            .unwrap_or(false);
        if !music_active && !dl_active {
            torrserver_platform::set_android_foreground_service(false, "AsrX P2P (Eco)");
        }
    }
}
