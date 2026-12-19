use std::sync::Arc;

use asrx_p2p::{GlobalSearchKind, MessageStatus, P2pUiEvent, P2pUiSink};
use torrserver_core::format_bytes;
use torrserver_ui::slint::{self, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, MiniConsoleState, P2pBookmarkRow, P2pGlobalSearchRow, P2pMessageRow, P2pState};

use crate::p2p_ui_mappers::{map_bookmark_row, map_message_row, status_label};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub struct SlintP2pSink {
    pub weak: crate::stage8_helpers::SendWeakMainWindow,
    pub ctrl: Arc<AppController>,
}

impl P2pUiSink for SlintP2pSink {
    fn emit(&self, event: P2pUiEvent) {
        let weak = self.weak.clone();
        let ctrl = Arc::clone(&self.ctrl);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(win) = weak.upgrade() else {
                return;
            };
            let p = win.global::<P2pState>();
            match event {
                P2pUiEvent::StatusChanged(st) => {
                    p.set_enabled(st.enabled);
                    win.global::<MiniConsoleState>().set_p2p_enabled(st.enabled);
                    p.set_running(st.running);
                    p.set_paused_reason(SharedString::from(st.paused_reason));
                    p.set_endpoint_id_short(SharedString::from(st.endpoint_id_short));
                    p.set_endpoint_id_full(SharedString::from(st.endpoint_id_full));
                    p.set_connected_peers(st.connected_peers as i32);
                    p.set_relay_only(st.relay_only);
                    p.set_connection_mode_label(SharedString::from(if st.running {
                        if st.relay_only { "Relay-only" } else { "Direct" }
                    } else if st.enabled {
                        "Офлайн"
                    } else {
                        "Eco"
                    }));
                    if cfg!(target_os = "android") {
                        if st.enabled && st.running {
                            torrserver_platform::set_android_foreground_service(
                                true,
                                "AsrX P2P — семейный чат",
                            );
                        } else {
                            let music_active = ctrl.music.is_loading.load(std::sync::atomic::Ordering::SeqCst)
                                || ctrl.music.player.snapshot().state
                                    == torrserver_platform::AudioPlaybackState::Playing;
                            let dl_active = ctrl
                                .downloads
                                .records
                                .lock()
                                .map(|l| {
                                    l.iter().any(|r| {
                                        r.status == torrserver_core::DownloadStatus::Downloading
                                    })
                                })
                                .unwrap_or(false);
                            if !music_active && !dl_active {
                                torrserver_platform::set_android_foreground_service(
                                    false,
                                    "AsrX P2P (Eco)",
                                );
                            }
                        }
                    }
                    if !st.display_name.is_empty() {
                        p.set_display_name(SharedString::from(st.display_name));
                    }
                    p.set_index_records((st.base_index_records + st.pending_index_records) as i32);
                    p.set_index_epoch(st.index_epoch as i32);
                    p.set_chat_bytes_text(SharedString::from(format_bytes(st.chat_db_bytes)));
                    p.set_index_bytes_text(SharedString::from(format_bytes(st.index_db_bytes)));
                    p.set_blobs_bytes_text(SharedString::from(format_bytes(st.blobs_bytes)));
                    if let Ok(mut cache) = ctrl.p2p.ui_cache.lock() {
                        cache.online_peers_count = st.connected_peers as i32;
                    }
                    let pending_lbl = status_label(
                        MessageStatus::Pending,
                        st.running,
                        st.connected_peers as i32,
                    );
                    let mut list = collect_messages_vec(&p);
                    let mut touched = false;
                    for row in &mut list {
                        let cur = row.status_label.as_str();
                        if matches!(cur, "Ожидает" | "Ожидает пиров" | "В очереди (Eco)")
                            && cur != pending_lbl
                        {
                            row.status_label = SharedString::from(pending_lbl);
                            touched = true;
                        }
                    }
                    if touched {
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
                P2pUiEvent::RoomsUpdated(items) => {
                    let active = ctrl.p2p.current_room();
                    let (rows, kind, muted, title) = if let Ok(mut cache) = ctrl.p2p.ui_cache.lock() {
                        cache.rooms = items;
                        let rows = cache.filtered_room_rows(&active);
                        let (kind, muted, title) = cache.room_kind_for(&active);
                        (rows, kind, muted, title)
                    } else {
                        (Vec::new(), 2, false, active.clone())
                    };
                    p.set_rooms(ModelRc::new(VecModel::from(rows)));
                    p.set_active_room_title(SharedString::from(title));
                    p.set_active_room_kind(kind);
                    p.set_active_room_muted(muted);
                    p.set_active_room_is_small_private(
                        crate::p2p_ui_family::is_room_small_private(&ctrl, &active),
                    );
                }
                P2pUiEvent::MessagesUpdated { chat_id, items } => {
                    ctrl.p2p.set_current_room(&chat_id);
                    p.set_active_room_id(SharedString::from(chat_id));
                    let self_short = p.get_endpoint_id_short().to_string();
                    let (running, peers) = (p.get_running(), p.get_connected_peers());
                    let pinned = items.iter().rev().find(|m| m.is_pinned).cloned();
                    let rows: Vec<P2pMessageRow> = items
                        .into_iter()
                        .map(|m| map_message_row(m, &self_short, running, peers, &ctrl))
                        .collect();
                    p.set_messages(ModelRc::new(VecModel::from(rows)));
                    if let Some(pm) = pinned {
                        p.set_pinned_message_id(SharedString::from(pm.id));
                        let prev: String = pm.content.chars().take(90).collect();
                        p.set_pinned_message_preview(SharedString::from(prev));
                    } else {
                        p.set_pinned_message_id(SharedString::from(""));
                        p.set_pinned_message_preview(SharedString::from(""));
                    }
                }
                P2pUiEvent::MessageReceived { chat_id, message } => {
                    let self_short = p.get_endpoint_id_short().to_string();
                    let is_self = !self_short.is_empty() && message.sender_id.starts_with(&self_short);
                    let viewing_now = win.get_active_tab() == 9
                        && chat_id == p.get_active_room_id().as_str();
                    if !is_self && !viewing_now {
                        let notify_on = ctrl
                            .settings
                            .lock()
                            .map(|g| g.p2p.os_notifications_enabled)
                            .unwrap_or(true);
                        let (muted, room_title) = ctrl
                            .p2p
                            .ui_cache
                            .lock()
                            .map(|cache| {
                                let (_, m, t) = cache.room_kind_for(&chat_id);
                                (m, t)
                            })
                            .unwrap_or((false, chat_id.clone()));
                        if notify_on && !muted {
                            let author = ctrl
                                .p2p
                                .ui_cache
                                .lock()
                                .map(|cache| cache.author_label(&message.sender_id))
                                .unwrap_or_else(|_| message.sender_id.chars().take(10).collect());
                            let preview: String = message.content.chars().take(140).collect();
                            torrserver_platform::send_os_notification(
                                &format!("AsrX · {room_title}"),
                                &format!("{author}: {preview}"),
                            );
                        }
                    }
                    if chat_id == p.get_active_room_id().as_str() {
                        let (running, peers) = (p.get_running(), p.get_connected_peers());
                        let mut list = collect_messages_vec(&p);
                        if !list.iter().any(|r| r.msg_id.as_str() == message.id) {
                            list.push(map_message_row(message, &self_short, running, peers, &ctrl));
                            p.set_messages(ModelRc::new(VecModel::from(list)));
                        }
                    }
                }
                P2pUiEvent::MessageEdited { chat_id, msg_id, new_content, .. } => {
                    if chat_id == p.get_active_room_id().as_str() {
                        let mut list = collect_messages_vec(&p);
                        for row in &mut list {
                            if row.msg_id.as_str() == msg_id {
                                row.content = SharedString::from(new_content.as_str());
                                row.edited = true;
                            }
                        }
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
                P2pUiEvent::MessageDeleted { chat_id, msg_id } => {
                    if chat_id == p.get_active_room_id().as_str() {
                        let list: Vec<P2pMessageRow> = collect_messages_vec(&p)
                            .into_iter()
                            .filter(|r| r.msg_id.as_str() != msg_id)
                            .collect();
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
                P2pUiEvent::MessageStatusUpdated { chat_id, msg_id, status } => {
                    if chat_id == p.get_active_room_id().as_str() {
                        let (running, peers) = (p.get_running(), p.get_connected_peers());
                        let mut list = collect_messages_vec(&p);
                        for row in &mut list {
                            if row.msg_id.as_str() == msg_id {
                                row.status_label =
                                    SharedString::from(status_label(status, running, peers));
                            }
                        }
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
                P2pUiEvent::CatalogUpdated { items } => {
                    let rows = if let Ok(mut cache) = ctrl.p2p.ui_cache.lock() {
                        cache.catalog_items = items;
                        cache.sorted_catalog_rows()
                    } else {
                        Vec::new()
                    };
                    p.set_catalog_items(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::CatalogItemUpdated(item) => {
                    if item.room_id == p.get_active_room_id().as_str() {
                        let rows = if let Ok(mut cache) = ctrl.p2p.ui_cache.lock() {
                            if let Some(pos) = cache.catalog_items.iter().position(|x| x.id == item.id) {
                                cache.catalog_items[pos] = item;
                            } else {
                                cache.catalog_items.insert(0, item);
                            }
                            cache.sorted_catalog_rows()
                        } else {
                            Vec::new()
                        };
                        p.set_catalog_items(ModelRc::new(VecModel::from(rows)));
                    }
                }
                P2pUiEvent::BookmarksUpdated(items) => {
                    let rows: Vec<P2pBookmarkRow> =
                        items.into_iter().map(map_bookmark_row).collect();
                    p.set_bookmarks(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::SearchResults { items, .. } => {
                    let self_short = p.get_endpoint_id_short().to_string();
                    let (running, peers) = (p.get_running(), p.get_connected_peers());
                    let rows: Vec<P2pMessageRow> = items
                        .into_iter()
                        .map(|m| map_message_row(m, &self_short, running, peers, &ctrl))
                        .collect();
                    p.set_messages(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::OfflineSearchResults { .. } => {}
                P2pUiEvent::OfflineIndexUpdated(stats) => {
                    p.set_index_records((stats.verified_count + stats.pending_count) as i32);
                    p.set_index_epoch(stats.epoch as i32);
                    p.set_index_bytes_text(SharedString::from(format_bytes(stats.db_size_bytes)));
                }
                P2pUiEvent::PeerOnline { .. }
                | P2pUiEvent::PeerOffline { .. }
                | P2pUiEvent::SyncProgress { .. } => {}
                P2pUiEvent::FileDownloadProgress {
                    file_name, received_chunks, total_chunks, local_path, completed, ..
                } => {
                    let txt = if completed {
                        format!("Готово ({received_chunks}/{total_chunks}): {local_path}")
                    } else {
                        format!("Скачивание {file_name}: {received_chunks}/{total_chunks} чанков")
                    };
                    p.set_file_transfer_status(SharedString::from(txt));
                }
                P2pUiEvent::FileTicketCreated { ticket, file_name, .. } => {
                    p.set_last_created_ticket(SharedString::from(ticket));
                    p.set_file_transfer_status(SharedString::from(format!(
                        "Создан P2P FileTicket для {file_name}"
                    )));
                }
                P2pUiEvent::RoomInviteCreated { room_id, ticket } => {
                    let _ = torrserver_platform::set_clipboard_text(&ticket);
                    p.set_last_room_invite(SharedString::from(ticket));
                    p.set_status_note(SharedString::from(format!(
                        "Приглашение для «{room_id}» скопировано в буфер"
                    )));
                    show_toast(
                        &ctrl.runtime,
                        &weak,
                        format!("Ссылка-приглашение для «{room_id}» скопирована"),
                    );
                }
                P2pUiEvent::StorageStatsUpdated { chat_db_bytes, index_db_bytes, blobs_bytes } => {
                    p.set_chat_bytes_text(SharedString::from(format_bytes(chat_db_bytes)));
                    p.set_index_bytes_text(SharedString::from(format_bytes(index_db_bytes)));
                    p.set_blobs_bytes_text(SharedString::from(format_bytes(blobs_bytes)));
                    crate::downloads_worker::refresh_storage_usage_async(&ctrl, weak.clone_weak());
                }
                P2pUiEvent::UpdateAvailable { version, source, .. } => {
                    p.set_p2p_update_badge(SharedString::from(format!(
                        "Доступно обновление {version} ({source})"
                    )));
                }
                P2pUiEvent::DynamicConfigUpdated(cfg) => {
                    p.set_custom_relays_text(SharedString::from(cfg.relay_urls.join("\n")));
                }
                P2pUiEvent::GeoGuidance { room_key, display_name, hint, privacy_warning } => {
                    p.set_active_room_id(SharedString::from(room_key));
                    p.set_active_room_title(SharedString::from(display_name));
                    p.set_active_room_kind(1);
                    p.set_geo_hint(SharedString::from(hint.unwrap_or_default()));
                    p.set_geo_privacy_warning(SharedString::from(privacy_warning.unwrap_or_default()));
                }
                P2pUiEvent::IdentityExported { summary, path } => {
                    p.set_exported_seed_text(SharedString::from(summary));
                    if let Some(fp) = path {
                        p.set_status_note(SharedString::from(format!("Бэкап ключа: {fp}")));
                    }
                }
                P2pUiEvent::IdentityImported { endpoint_id_short, conflict_warning } => {
                    p.set_endpoint_id_short(SharedString::from(endpoint_id_short));
                    p.set_conflict_warning(SharedString::from(conflict_warning.unwrap_or_default()));
                }
                P2pUiEvent::DeviceIdentityConflict { endpoint_id_short } => {
                    p.set_conflict_warning(SharedString::from(format!(
                        "Обнаружен дубликат ключа {endpoint_id_short} в другой папке. Нажмите «Перегенерировать»."
                    )));
                }
                P2pUiEvent::PeerPrefsUpdated(prefs) => {
                    let rows = if let Ok(mut cache) = ctrl.p2p.ui_cache.lock() {
                        cache.peer_prefs.clear();
                        for r in prefs {
                            cache.peer_prefs.insert(r.peer_id.clone(), r);
                        }
                        cache.peer_rows()
                    } else {
                        Vec::new()
                    };
                    p.set_peers(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::ProfileUpdated { display_name } => {
                    p.set_display_name(SharedString::from(display_name));
                }
                P2pUiEvent::GlobalSearchResults { items, .. } => {
                    let rows: Vec<P2pGlobalSearchRow> = items
                        .into_iter()
                        .map(|h| P2pGlobalSearchRow {
                            kind: match h.kind {
                                GlobalSearchKind::Message => 0,
                                GlobalSearchKind::Catalog => 1,
                                GlobalSearchKind::Bookmark => 2,
                            },
                            room_id: SharedString::from(h.room_id),
                            item_id: SharedString::from(h.item_id),
                            title: SharedString::from(h.title),
                            subtitle: SharedString::from(h.subtitle),
                        })
                        .collect();
                    p.set_global_search_results(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::TotalUnreadUpdated(total) => {
                    p.set_total_unread_count(total as i32);
                }
                P2pUiEvent::ContactTicketCreated { ticket } => {
                    let _ = torrserver_platform::set_clipboard_text(&ticket);
                    p.set_my_contact_ticket(SharedString::from(ticket));
                    show_toast(
                        &ctrl.runtime,
                        &weak,
                        "Карточка контакта (E2EE) скопирована — отправьте её близкому.",
                    );
                }
                P2pUiEvent::TypingChanged { chat_id, peer_id, is_typing } => {
                    let allowed = p.get_typing_enabled()
                        && p.get_active_room_is_small_private()
                        && chat_id == p.get_active_room_id().as_str();
                    if allowed {
                        if is_typing {
                            let author = ctrl
                                .p2p
                                .ui_cache
                                .lock()
                                .map(|cache| cache.author_label(&peer_id))
                                .unwrap_or_else(|_| peer_id.chars().take(10).collect());
                            p.set_typing_banner(SharedString::from(format!("{author} печатает…")));
                            crate::p2p_ui_family::schedule_typing_clear(
                                &ctrl,
                                &weak,
                                chat_id,
                                peer_id,
                            );
                        } else {
                            p.set_typing_banner(SharedString::from(""));
                        }
                    }
                }
                P2pUiEvent::VoiceNoteReceived { duration_secs, .. } => {
                    p.set_status_note(SharedString::from(format!(
                        "Получено голосовое сообщение ({duration_secs} с)"
                    )));
                }
                P2pUiEvent::ReactionReceived {
                    chat_id,
                    target_msg_id,
                    sender_id,
                    emoji,
                } => {
                    let reactions_text = ctrl
                        .p2p
                        .ui_cache
                        .lock()
                        .map(|mut cache| {
                            cache.record_reaction(&target_msg_id, &sender_id, &emoji);
                            cache.format_reactions(&target_msg_id)
                        })
                        .unwrap_or_default();
                    if chat_id == p.get_active_room_id().as_str() {
                        let mut list = collect_messages_vec(&p);
                        for row in &mut list {
                            if row.msg_id.as_str() == target_msg_id {
                                row.reactions_text = SharedString::from(reactions_text.as_str());
                            }
                        }
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
                P2pUiEvent::Toast { message, is_error } => {
                    p.set_status_note(SharedString::from(message.as_str()));
                    if is_error {
                        ctrl.logger.warn(format!("P2P: {message}"));
                    }
                    show_toast(&ctrl.runtime, &weak, message);
                }
            }
        });
    }
}

pub fn sync_p2p_settings_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let s = ctrl.settings.lock().map(|g| g.p2p.clone()).unwrap_or_default();
    let p = ui.global::<P2pState>();
    p.set_enabled(s.enabled);
    ui.global::<MiniConsoleState>().set_p2p_enabled(s.enabled);
    p.set_relay_only(s.relay_only);
    p.set_custom_relays_text(SharedString::from(s.custom_relays.join("\n")));
    p.set_bootstrap_repo_text(SharedString::from(s.bootstrap_repo));
    p.set_group_ttl_days(s.group_ttl_days as i32);
    p.set_blobs_limit_gb(s.blobs_limit_gb as i32);
    p.set_preserve_links(s.preserve_magnet_and_tickets);
}

fn collect_messages_vec(p: &P2pState<'_>) -> Vec<P2pMessageRow> {
    let m = p.get_messages();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}
