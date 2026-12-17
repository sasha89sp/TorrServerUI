use std::sync::Arc;

use asrx_p2p::{
    BookmarkRecord, CatalogItem, ChatMessage, HlcTimestamp, MessageStatus, P2pUiEvent, P2pUiSink,
    RoomType, RoomViewItem, TorrentCategory,
};
use chrono::{Local, TimeZone};
use torrserver_core::format_bytes;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    MainWindow, MiniConsoleState, P2pBookmarkRow, P2pCatalogRow, P2pMessageRow, P2pRoomRow,
    P2pState,
};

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
                    p.set_index_records((st.base_index_records + st.pending_index_records) as i32);
                    p.set_index_epoch(st.index_epoch as i32);
                    p.set_chat_bytes_text(SharedString::from(format_bytes(st.chat_db_bytes)));
                    p.set_index_bytes_text(SharedString::from(format_bytes(st.index_db_bytes)));
                    p.set_blobs_bytes_text(SharedString::from(format_bytes(st.blobs_bytes)));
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
                    let active_title = items
                        .iter()
                        .find(|r| r.room_id == active)
                        .map(|r| r.display_name.clone());
                    let rows: Vec<P2pRoomRow> = items
                        .into_iter()
                        .map(|r| map_room_row(r, &active))
                        .collect();
                    p.set_rooms(ModelRc::new(VecModel::from(rows)));
                    if let Some(t) = active_title {
                        p.set_active_room_title(SharedString::from(t));
                    }
                }
                P2pUiEvent::MessagesUpdated { chat_id, items } => {
                    ctrl.p2p.set_current_room(&chat_id);
                    p.set_active_room_id(SharedString::from(chat_id));
                    let self_short = p.get_endpoint_id_short().to_string();
                    let (running, peers) = (p.get_running(), p.get_connected_peers());
                    let rows: Vec<P2pMessageRow> = items
                        .into_iter()
                        .map(|m| map_message_row(m, &self_short, running, peers))
                        .collect();
                    p.set_messages(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::MessageReceived { chat_id, message } => {
                    if chat_id == p.get_active_room_id().as_str() {
                        let self_short = p.get_endpoint_id_short().to_string();
                        let (running, peers) = (p.get_running(), p.get_connected_peers());
                        let mut list = collect_messages_vec(&p);
                        if !list.iter().any(|r| r.msg_id.as_str() == message.id) {
                            list.push(map_message_row(message, &self_short, running, peers));
                            p.set_messages(ModelRc::new(VecModel::from(list)));
                        }
                    }
                }
                P2pUiEvent::MessageEdited {
                    chat_id,
                    msg_id,
                    new_content,
                    ..
                } => {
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
                P2pUiEvent::MessageStatusUpdated {
                    chat_id,
                    msg_id,
                    status,
                } => {
                    if chat_id == p.get_active_room_id().as_str() {
                        let (running, peers) = (p.get_running(), p.get_connected_peers());
                        let mut list = collect_messages_vec(&p);
                        for row in &mut list {
                            if row.msg_id.as_str() == msg_id {
                                row.status_label = SharedString::from(status_label(status, running, peers));
                            }
                        }
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
                P2pUiEvent::CatalogUpdated { items } => {
                    let rows: Vec<P2pCatalogRow> = items.into_iter().map(map_catalog_row).collect();
                    p.set_catalog_items(ModelRc::new(VecModel::from(rows)));
                }
                P2pUiEvent::CatalogItemUpdated(item) => {
                    let updated = map_catalog_row(item);
                    let mut list = collect_catalog_vec(&p);
                    if let Some(pos) = list.iter().position(|x| x.item_id == updated.item_id) {
                        list[pos] = updated;
                    } else {
                        list.insert(0, updated);
                    }
                    p.set_catalog_items(ModelRc::new(VecModel::from(list)));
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
                        .map(|m| map_message_row(m, &self_short, running, peers))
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
                    file_name,
                    received_chunks,
                    total_chunks,
                    local_path,
                    completed,
                    ..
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
                P2pUiEvent::StorageStatsUpdated {
                    chat_db_bytes,
                    index_db_bytes,
                    blobs_bytes,
                } => {
                    p.set_chat_bytes_text(SharedString::from(format_bytes(chat_db_bytes)));
                    p.set_index_bytes_text(SharedString::from(format_bytes(index_db_bytes)));
                    p.set_blobs_bytes_text(SharedString::from(format_bytes(blobs_bytes)));
                    crate::downloads_worker::refresh_storage_usage_async(&ctrl, weak.clone_weak());
                }
                P2pUiEvent::UpdateAvailable {
                    version, source, ..
                } => {
                    p.set_p2p_update_badge(SharedString::from(format!(
                        "Доступно обновление {version} ({source})"
                    )));
                }
                P2pUiEvent::DynamicConfigUpdated(cfg) => {
                    p.set_custom_relays_text(SharedString::from(cfg.relay_urls.join("\n")));
                }
                P2pUiEvent::GeoGuidance {
                    room_key,
                    display_name,
                    hint,
                    privacy_warning,
                } => {
                    p.set_active_room_id(SharedString::from(room_key));
                    p.set_active_room_title(SharedString::from(display_name));
                    p.set_geo_hint(SharedString::from(hint.unwrap_or_default()));
                    p.set_geo_privacy_warning(SharedString::from(
                        privacy_warning.unwrap_or_default(),
                    ));
                }
                P2pUiEvent::IdentityExported { summary, path } => {
                    p.set_exported_seed_text(SharedString::from(summary));
                    if let Some(fp) = path {
                        p.set_status_note(SharedString::from(format!("Бэкап ключа: {fp}")));
                    }
                }
                P2pUiEvent::IdentityImported {
                    endpoint_id_short,
                    conflict_warning,
                } => {
                    p.set_endpoint_id_short(SharedString::from(endpoint_id_short));
                    p.set_conflict_warning(SharedString::from(
                        conflict_warning.unwrap_or_default(),
                    ));
                }
                P2pUiEvent::DeviceIdentityConflict { endpoint_id_short } => {
                    p.set_conflict_warning(SharedString::from(format!(
                        "Обнаружен дубликат ключа {endpoint_id_short} в другой папке. Нажмите «Перегенерировать»."
                    )));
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
    let s = ctrl
        .settings
        .lock()
        .map(|g| g.p2p.clone())
        .unwrap_or_default();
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

fn map_room_row(r: RoomViewItem, active_id: &str) -> P2pRoomRow {
    let rt = match r.room_type {
        RoomType::Direct1to1 => "ЛС",
        RoomType::PrivateGroup => "Группа",
        RoomType::PublicChannel => "Канал",
        RoomType::CatalogRoom => "Каталог",
    };
    P2pRoomRow {
        active: r.room_id == active_id,
        room_id: SharedString::from(r.room_id),
        display_name: SharedString::from(r.display_name),
        room_type_label: SharedString::from(rt),
        member_hint: SharedString::from(r.member_hint),
    }
}

fn map_message_row(m: ChatMessage, self_short: &str, running: bool, peers: i32) -> P2pMessageRow {
    let sender_short: String = m.sender_id.chars().take(10).collect();
    let magnet = find_first_token(&m.content, "magnet:?");
    let ticket = find_first_token(&m.content, "iroh://");
    let ts_unix = HlcTimestamp::parse(&m.hlc)
        .ok()
        .map(|h| h.wall_ms as i64)
        .or_else(|| {
            m.hlc
                .split('-')
                .next()
                .and_then(|s| i64::from_str_radix(s, 16).ok())
        })
        .unwrap_or(0);
    let time_text = if ts_unix > 0 {
        let secs = ts_unix / 1000;
        Local
            .timestamp_opt(secs, 0)
            .single()
            .map(|dt| dt.format("%H:%M").to_string())
            .unwrap_or_else(|| "--:--".to_string())
    } else {
        "--:--".to_string()
    };
    P2pMessageRow {
        msg_id: SharedString::from(m.id),
        chat_id: SharedString::from(m.chat_id),
        can_edit: sender_short == self_short || m.sender_id.starts_with("local"),
        sender_short: SharedString::from(sender_short),
        content: SharedString::from(m.content),
        time_text: SharedString::from(time_text),
        status_label: SharedString::from(status_label(m.status, running, peers)),
        pinned: m.is_pinned,
        edited: m.edited_at.is_some(),
        has_magnet: !magnet.is_empty(),
        magnet_uri: SharedString::from(magnet),
        has_ticket: !ticket.is_empty(),
        file_ticket: SharedString::from(ticket),
    }
}

fn map_catalog_row(c: CatalogItem) -> P2pCatalogRow {
    let cat_label = match c.category {
        TorrentCategory::Movie => "Кино",
        TorrentCategory::Series => "Сериал",
        TorrentCategory::Music => "Музыка",
        TorrentCategory::Software => "Софт",
        TorrentCategory::Game => "Игра",
        TorrentCategory::Book => "Книга",
        TorrentCategory::Other => "Другое",
    };
    let score = (c.approve_score - c.spam_score - c.malware_score).round() as i32;
    let quarantined = c.is_hidden || c.malware_score > 1.5;
    let trust_label = if quarantined {
        "Карантин"
    } else if score >= 3 {
        "Проверено"
    } else {
        "Новое"
    };
    let magnet = c.magnet_uri.unwrap_or_default();
    let ticket = c.file_ticket.unwrap_or_default();
    P2pCatalogRow {
        item_id: SharedString::from(c.id),
        room_id: SharedString::from(c.room_id),
        title: SharedString::from(c.title),
        category_label: SharedString::from(cat_label),
        version_or_year: SharedString::from(c.version_or_year),
        tags_text: SharedString::from(c.tags.join(", ")),
        description: SharedString::from(c.description),
        trust_label: SharedString::from(trust_label),
        trust_score: score,
        quarantined,
        has_magnet: !magnet.trim().is_empty(),
        magnet_uri: SharedString::from(magnet),
        has_ticket: !ticket.trim().is_empty(),
        file_ticket: SharedString::from(ticket),
    }
}

fn map_bookmark_row(b: BookmarkRecord) -> P2pBookmarkRow {
    let uri = b
        .magnet_uri
        .or(b.file_ticket)
        .or(b.url)
        .unwrap_or_default();
    P2pBookmarkRow {
        id: SharedString::from(b.id),
        title: SharedString::from(b.title),
        uri_or_ticket: SharedString::from(uri),
        notes: SharedString::from(b.source_chat_id),
    }
}

fn find_first_token(content: &str, prefix: &str) -> String {
    content
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';')))
        .find(|t| t.to_ascii_lowercase().starts_with(prefix))
        .unwrap_or("")
        .to_string()
}

fn status_label(st: MessageStatus, running: bool, peers: i32) -> &'static str {
    match st {
        MessageStatus::Pending => {
            if !running {
                "В очереди (Eco)"
            } else if peers == 0 {
                "Ожидает пиров"
            } else {
                "Ожидает"
            }
        }
        MessageStatus::Sent => "Отпр.",
        MessageStatus::Delivered => "Доставл.",
        MessageStatus::Failed => "Ошибка",
    }
}

fn collect_messages_vec(p: &P2pState<'_>) -> Vec<P2pMessageRow> {
    use torrserver_ui::slint::Model;
    let m = p.get_messages();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}

fn collect_catalog_vec(p: &P2pState<'_>) -> Vec<P2pCatalogRow> {
    use torrserver_ui::slint::Model;
    let m = p.get_catalog_items();
    (0..m.row_count()).filter_map(|i| m.row_data(i)).collect()
}
