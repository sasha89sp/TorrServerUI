use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use rusqlite::params;

use crate::crypto::MasterStorageKey;
use crate::error::P2pResult;
use crate::hlc::current_wall_ms;
use crate::network::{
    decode_packet, decrypt_text_envelope, validate_hlc_not_future, verify_catalog_item_admission,
    verify_vote_packet_pow, AckKind, IdentityVault, PacketBody, VersionedPacket,
    E2EE_ENVELOPE_PREFIX,
};
use crate::storage::{
    default_ttl_days_for_room, run_full_maintenance, ChatDb, ExportService, HistoryStore,
    IndexSearchQuery, TorrentIndexStorage,
};
use crate::types::{
    CatalogItem, ChatMessage, MessageStatus, RoomRecord, RoomType, TorrentCategory,
};
use crate::ui_bridge::commands::{IdentityExportMode, IdentityImportSource, P2pUiEvent};
use crate::ui_bridge::worker_state::WorkerState;

pub(crate) fn handle_search_and_bookmarks(
    st: &mut WorkerState,
    request_id: u64,
    chat_id: Option<String>,
    query: String,
) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let items = db.search_messages_fts(chat_id.as_deref(), &query, 100)?;
    st.sink
        .emit(P2pUiEvent::SearchResults { request_id, items });
    Ok(())
}

pub(crate) fn handle_search_offline_index(
    st: &mut WorkerState,
    request_id: u64,
    query: IndexSearchQuery,
) -> P2pResult<()> {
    let Some(idx) = st.ensure_index_db_if_present() else {
        st.sink.emit(P2pUiEvent::OfflineSearchResults {
            request_id,
            items: Vec::new(),
        });
        return Ok(());
    };
    let items = idx.search_fts(&query)?;
    st.sink.emit(P2pUiEvent::OfflineSearchResults {
        request_id,
        items,
    });
    Ok(())
}

pub(crate) fn handle_identity_export(
    st: &mut WorkerState,
    mode: IdentityExportMode,
    out_path: Option<PathBuf>,
    passphrase: Option<String>,
) -> P2pResult<()> {
    let id = st.ensure_identity()?;
    match mode {
        IdentityExportMode::Bip39Words24 => {
            let phrase = id.export_bip39_24_words()?;
            if let Some(p) = out_path {
                if let Some(parent) = p.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                fs::write(&p, &phrase)?;
                st.sink.emit(P2pUiEvent::IdentityExported {
                    summary: "Seed-фраза (24 слова BIP39) сохранена".into(),
                    path: Some(p.display().to_string()),
                });
            } else {
                st.sink.emit(P2pUiEvent::IdentityExported {
                    summary: phrase,
                    path: None,
                });
            }
        }
        IdentityExportMode::EncryptedFile => {
            let p = out_path.unwrap_or_else(|| {
                st.cfg
                    .paths
                    .exports_dir
                    .join("asrx_identity_backup.axid")
            });
            let pass = passphrase.unwrap_or_else(|| "asrx-portable-backup".into());
            id.export_encrypted_backup_file(&p, &pass)?;
            st.sink.emit(P2pUiEvent::IdentityExported {
                summary: "Зашифрованный бэкап ключа создан (Argon2id + XChaCha20Poly1305)".into(),
                path: Some(p.display().to_string()),
            });
        }
    }
    Ok(())
}

pub(crate) fn handle_identity_import(
    st: &mut WorkerState,
    source: IdentityImportSource,
    passphrase: Option<String>,
) -> P2pResult<()> {
    let now_ts = Utc::now().timestamp();
    let restored = match source {
        IdentityImportSource::Bip39Phrase(phrase) => {
            IdentityVault::restore_from_bip39(&phrase, now_ts)?
        }
        IdentityImportSource::EncryptedFile(path) => {
            let pass = passphrase.unwrap_or_default();
            IdentityVault::import_encrypted_backup_file(&path, &pass)?
        }
    };
    let mk = st.ensure_master_key()?;
    restored
        .vault
        .save_to_disk(&st.cfg.paths.device_identity, None, Some(&mk))?;
    let ep_short = restored
        .vault
        .endpoint_id()
        .to_string()
        .chars()
        .take(12)
        .collect();
    let warning = restored.warnings.first().map(|w| match w {
        crate::network::IdentityWarning::MultiDeviceEndpointConflict { message, .. } => {
            message.clone()
        }
    });
    st.identity = Some(restored.vault);
    st.sink.emit(P2pUiEvent::IdentityImported {
        endpoint_id_short: ep_short,
        conflict_warning: warning,
    });
    st.emit_status();
    Ok(())
}

pub(crate) fn handle_maintenance_and_exports(st: &mut WorkerState, now_ts: i64) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let idx = st.ensure_index_db_if_present();
    let report = run_full_maintenance(
        &db,
        idx.as_deref(),
        &st.cfg.paths.blobs_dir,
        &mut st.cfg.retention_policy,
        &st.untouchable,
        now_ts,
    )?;
    if report.chat.deleted_messages > 0 || report.cache.evicted_blobs > 0 {
        st.sink.emit(P2pUiEvent::Toast {
            message: format!(
                "Очистка P2P: удалено сообщений {}, сжато вложений {}",
                report.chat.deleted_messages, report.cache.evicted_blobs
            ),
            is_error: false,
        });
    }
    st.emit_status();
    Ok(())
}

pub(crate) fn handle_important_backup(st: &mut WorkerState) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let mk: MasterStorageKey = st.ensure_master_key()?;
    let out = st.cfg.paths.exports_dir.join("important_auto_backup.enc");
    db.export_important_encrypted(&out, &mk)?;
    st.sink.emit(P2pUiEvent::Toast {
        message: format!("Важный авто-бэкап сохранён: {}", out.display()),
        is_error: false,
    });
    Ok(())
}

pub(crate) fn handle_incoming_packet(
    st: &mut WorkerState,
    from_peer: String,
    pkt: VersionedPacket,
) -> P2pResult<()> {
    let now_ms = current_wall_ms();
    if let Some(hlc) = pkt.hlc_timestamp() {
        validate_hlc_not_future(hlc, now_ms)?;
    }
    if let (Some(id), Some(sender)) = (&st.identity, pkt.sender_id()) {
        if id.detect_session_conflict(
            st.net.as_ref().map(|n| n.session_nonce).unwrap_or(0),
            sender,
            pkt.session_nonce,
        ) {
            let short = sender.chars().take(12).collect();
            st.sink
                .emit(P2pUiEvent::DeviceIdentityConflict { endpoint_id_short: short });
            return Ok(());
        }
    }

    st.connected_peers.insert(from_peer.clone());
    let db = st.ensure_chat_db()?;

    match pkt.body {
        PacketBody::Message(m) => {
            let _ = st.clock.receive(&m.hlc_timestamp);
            let my_id = st
                .identity
                .as_ref()
                .map(|id| id.endpoint_id_hex())
                .unwrap_or_default();
            let is_dm = m.chat_id.starts_with("dm:") || m.chat_id.starts_with("direct:");
            let effective_chat_id = if is_dm && !m.sender_id.is_empty() && m.sender_id != my_id {
                let dm_room = format!("dm:{}", m.sender_id);
                let exists = db
                    .lock_conn()
                    .map(|conn| {
                        conn.query_row(
                            "SELECT 1 FROM rooms WHERE room_id = ?1",
                            params![dm_room],
                            |_| Ok(()),
                        )
                        .is_ok()
                    })
                    .unwrap_or(false);
                if !exists {
                    upsert_room_record(&db, &dm_room, RoomType::Direct1to1, st);
                    st.emit_rooms();
                }
                if let (Some(net), Some(eid)) = (
                    &st.net,
                    crate::ui_bridge::worker_state::parse_endpoint_id(&m.sender_id),
                ) {
                    net.discovery.add_known_contact(eid, Vec::new(), None);
                }
                dm_room
            } else {
                m.chat_id.clone()
            };
            if db
                .get_peer_pref(&m.sender_id)
                .ok()
                .flatten()
                .is_some_and(|p| p.ignored)
            {
                return Ok(());
            }
            let plain_content = if m.content.starts_with(E2EE_ENVELOPE_PREFIX) {
                match crate::ui_bridge::worker_family::load_room_key_if_stored(st, &effective_chat_id) {
                    Some((_, key)) => decrypt_text_envelope(&key, &effective_chat_id, &m.content)
                        .unwrap_or_else(|_| "🔒 Нет ключа комнаты — примите актуальный инвайт".into()),
                    None => "🔒 Зашифрованное сообщение (нет ключа комнаты — примите инвайт)".into(),
                }
            } else {
                m.content.clone()
            };
            if let Some((target_id, emoji)) =
                crate::ui_bridge::worker_media::parse_p2p_reaction_marker(&plain_content)
            {
                st.sink.emit(P2pUiEvent::ReactionReceived {
                    chat_id: effective_chat_id,
                    target_msg_id: target_id.to_string(),
                    sender_id: m.sender_id,
                    emoji: emoji.to_string(),
                });
                return Ok(());
            }
            let display_content = if plain_content
                .starts_with(crate::ui_bridge::worker_media::IMG_MARKER_PREFIX)
            {
                crate::ui_bridge::worker_media::decode_and_save_p2p_image(
                    &st.cfg.paths.blobs_dir,
                    &m.id,
                    &plain_content,
                )
                .unwrap_or_else(|| "🖼 Фото (ошибка декодирования)".to_string())
            } else {
                plain_content
            };
            let is_active_room = effective_chat_id == st.active_chat_id;
            let msg = ChatMessage {
                id: m.id.clone(),
                chat_id: effective_chat_id.clone(),
                sender_id: m.sender_id.clone(),
                hlc: m.hlc_timestamp.to_canonical(),
                content: display_content,
                status: MessageStatus::Delivered,
                is_read: is_active_room,
                is_pinned: false,
                edited_at: None,
                is_deleted: false,
            };
            if db.upsert_message(&msg)? {
                if !is_active_room {
                    let _ = db.increment_room_unread(&effective_chat_id);
                    st.emit_rooms();
                    st.emit_total_unread();
                }
                st.sink.emit(P2pUiEvent::MessageReceived {
                    chat_id: effective_chat_id,
                    message: msg,
                });
            }
        }
        PacketBody::EditEvent(e) => {
            let _ = db.edit_message(&e.target_message_id, &e.new_content, Utc::now().timestamp());
        }
        PacketBody::DeleteTombstone(d) => {
            let _ = db.delete_message_tombstone(&d.target_message_id, Utc::now().timestamp());
        }
        PacketBody::CatalogItem(cat) => {
            verify_catalog_item_admission(&cat, &st.voting_cfg)?;
            let item = CatalogItem {
                id: cat.id,
                room_id: "catalog:official".to_string(),
                category: TorrentCategory::from(cat.category),
                title: cat.title,
                version_or_year: cat.version_or_year,
                tags: cat.tags,
                description: cat.description,
                thumb: cat.thumb_bytes,
                magnet_uri: cat.magnet_uri,
                file_ticket: cat.file_ticket,
                content_blake3: cat.content_blake3_hash,
                approve_score: 0.0,
                spam_score: 0.0,
                malware_score: 0.0,
                is_hidden: false,
            };
            db.upsert_catalog_item(&item)?;
            st.sink.emit(P2pUiEvent::CatalogItemUpdated(item));
        }
        PacketBody::VoteEvent(v) => {
            verify_vote_packet_pow(&v, &st.voting_cfg)?;
            st.votes_by_item
                .entry(v.item_id.clone())
                .or_default()
                .push(v);
        }
        PacketBody::Ack(ack) => match ack.kind {
            AckKind::Delivered => {
                update_message_status(&db, &ack.message_id, MessageStatus::Delivered);
                st.sink.emit(P2pUiEvent::MessageStatusUpdated {
                    chat_id: format!("dm:{}", ack.sender_id),
                    msg_id: ack.message_id,
                    status: MessageStatus::Delivered,
                });
            }
            AckKind::Read => {
                let dm_room = format!("dm:{}", ack.sender_id);
                let my_id = st.identity.as_ref().map(|i| i.endpoint_id_hex()).unwrap_or_default();
                if let Ok(conn) = db.lock_conn() {
                    let _ = conn.execute(
                        "UPDATE messages SET status = ?1, is_read = 1 WHERE chat_id = ?2 AND sender_id = ?3 AND status IN ('pending', 'sent', 'delivered')",
                        params![MessageStatus::Read.as_str(), dm_room, my_id],
                    );
                }
                if st.active_chat_id == dm_room {
                    if let Ok(items) = db.list_messages(&dm_room, 80, None) {
                        st.sink.emit(P2pUiEvent::MessagesUpdated {
                            chat_id: dm_room,
                            items,
                        });
                    }
                }
            }
        },
        PacketBody::Typing(t) => {
            let my_id = st.identity.as_ref().map(|i| i.endpoint_id_hex()).unwrap_or_default();
            if t.sender_id != my_id && st.typing_enabled {
                let eff_room = if (t.chat_id.starts_with("dm:") || t.chat_id.starts_with("direct:"))
                    && t.sender_id != my_id
                {
                    format!("dm:{}", t.sender_id)
                } else {
                    t.chat_id.clone()
                };
                if crate::ui_bridge::worker_family::can_use_chat_extras(st, &eff_room) {
                    st.sink.emit(P2pUiEvent::TypingChanged {
                        chat_id: eff_room,
                        peer_id: t.sender_id,
                        is_typing: t.is_typing,
                    });
                }
            }
        }
        PacketBody::VoiceNote(v) => {
            let _ = crate::ui_bridge::worker_family::handle_incoming_voice_note(st, v);
        }
        PacketBody::ProfileUpdate(prof) => {
            let _ = db.set_peer_display_name(&prof.sender_id, &prof.display_name);
            st.emit_peer_prefs();
        }
        PacketBody::BanEvent(ban) => {
            let _ = crate::ui_bridge::worker_security::handle_ban_event(st, ban);
        }
        PacketBody::KeyRotation(rot) => {
            let _ = crate::ui_bridge::worker_security::handle_key_rotation(st, rot);
        }
        PacketBody::KeyRequest(req) => {
            let _ = crate::ui_bridge::worker_security::handle_key_request(st, req);
        }
        PacketBody::KeyGrant(grant) => {
            let _ = crate::ui_bridge::worker_security::handle_key_grant(st, grant);
        }
        PacketBody::AdminUpdate(upd) => {
            let _ = crate::ui_bridge::worker_security::handle_admin_update(st, upd);
        }
        PacketBody::RoomPin(pin) => {
            let _ = crate::ui_bridge::worker_security::handle_room_pin(st, &db, pin);
        }
        PacketBody::SyncRequest(req) => {
            let _ = crate::ui_bridge::worker_security::handle_sync_request(st, &db, &from_peer, req);
        }
        PacketBody::SyncResponse(resp) => {
            let _ = crate::ui_bridge::worker_security::handle_sync_response(st, &from_peer, resp);
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn decode_queued_packet(raw: &[u8]) -> P2pResult<VersionedPacket> {
    decode_packet(raw, 256 * 1024)
}

pub(crate) fn update_message_status(db: &ChatDb, msg_id: &str, status: MessageStatus) {
    if let Ok(conn) = db.lock_conn() {
        let _ = conn.execute(
            "UPDATE messages SET status = ?1 WHERE id = ?2",
            params![status.as_str(), msg_id],
        );
    }
}

pub(crate) fn upsert_room_record(db: &ChatDb, room_id: &str, rtype: RoomType, st: &WorkerState) {
    let room = RoomRecord {
        room_id: room_id.to_string(),
        room_type: rtype,
        ttl_days: default_ttl_days_for_room(rtype, &st.cfg.retention_policy),
        slow_mode_sec: if rtype == RoomType::PrivateGroup { 3 } else { 0 },
        max_msg_chars: 4000,
        current_epoch: 1,
        encrypted_room_key: Vec::new(),
        admin_ids: Vec::new(),
        ban_list: Vec::new(),
    };
    let _ = db.upsert_room(&room);
}

pub(crate) fn resolve_direct_peer(chat_id: &str, explicit: Option<&str>) -> Option<String> {
    if let Some(p) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(p.to_string());
    }
    chat_id
        .strip_prefix("dm:")
        .or_else(|| chat_id.strip_prefix("direct:"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
