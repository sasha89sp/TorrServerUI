use chrono::Utc;
use rusqlite::params;

use crate::crypto::blake3_hex;
use crate::error::{P2pError, P2pResult};
use crate::network::{
    attach_catalog_item_pow, attach_vote_pow, evaluate_catalog_votes, AckKind, CatalogCategory,
    CatalogItemPacket, CatalogModerationStatus, DeleteTombstonePacket, EditEventPacket,
    MessagePacket, PacketBody, RoomPinPacket, VersionedPacket, VoteEventPacket, VoteKind,
    DEFAULT_CATALOG_POW_BITS,
};
use crate::storage::{HistoryStore, OutgoingQueueStore};
use crate::types::{CatalogItem, ChatMessage, MessageStatus, TorrentCategory};
use crate::ui_bridge::commands::P2pUiEvent;
use crate::ui_bridge::worker_ops_extra::{resolve_direct_peer, update_message_status};
use crate::ui_bridge::worker_state::{parse_endpoint_id, WorkerState};

pub(crate) async fn handle_message_and_catalog_ops(
    st: &mut WorkerState,
    chat_id: &str,
    limit: usize,
    before_hlc: Option<String>,
) -> P2pResult<()> {
    st.active_chat_id = chat_id.to_string();
    let db = st.ensure_chat_db()?;
    let rtype = crate::ui_bridge::worker_family::room_type_for(st, chat_id);
    if rtype == crate::types::RoomType::CatalogRoom || chat_id.starts_with("catalog:") {
        let items = db.search_catalog_fts(Some(chat_id), None, "", 150)?;
        st.sink.emit(P2pUiEvent::CatalogUpdated { items });
        if before_hlc.is_none() {
            crate::ui_bridge::worker_security::send_room_sync_request(st, chat_id);
        }
        return Ok(());
    }
    let items = db.list_messages(chat_id, limit.max(20), before_hlc.as_deref())?;
    st.sink.emit(P2pUiEvent::MessagesUpdated {
        chat_id: chat_id.to_string(),
        items,
    });
    if before_hlc.is_none() {
        crate::ui_bridge::worker_security::send_room_sync_request(st, chat_id);
    }
    Ok(())
}

pub(crate) async fn handle_send_message(
    st: &mut WorkerState,
    chat_id: String,
    text: String,
    recipient_peer_id: Option<String>,
) -> P2pResult<()> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err(P2pError::InvalidInput("Сообщение не может быть пустым".into()));
    }
    let db = st.ensure_chat_db()?;
    let id = st.ensure_identity()?;
    let hlc = st.clock.now();
    let hlc_str = hlc.to_canonical();
    let sender_id = id.endpoint_id_hex();
    let msg_id = blake3_hex(format!("{chat_id}:{sender_id}:{hlc_str}:{trimmed}").as_bytes())[..24]
        .to_string();

    let is_reaction = crate::ui_bridge::worker_media::parse_p2p_reaction_marker(&trimmed).is_some();
    let local_display_content = if trimmed.starts_with(crate::ui_bridge::worker_media::IMG_MARKER_PREFIX) {
        crate::ui_bridge::worker_media::decode_and_save_p2p_image(
            &st.cfg.paths.blobs_dir,
            &msg_id,
            &trimmed,
        )
        .unwrap_or_else(|| "🖼 Фото".to_string())
    } else {
        trimmed.clone()
    };

    let mut msg = ChatMessage {
        id: msg_id.clone(),
        chat_id: chat_id.clone(),
        sender_id: sender_id.clone(),
        hlc: hlc_str,
        content: local_display_content,
        status: MessageStatus::Pending,
        is_read: true,
        is_pinned: false,
        edited_at: None,
        is_deleted: false,
    };
    if !is_reaction {
        db.upsert_message(&msg)?;
        st.sink.emit(P2pUiEvent::MessageReceived {
            chat_id: chat_id.clone(),
            message: msg.clone(),
        });
    }

    let nonce = st
        .net
        .as_ref()
        .map(|n| n.session_nonce)
        .unwrap_or(1);
    let is_public_plain = chat_id.starts_with("geo:")
        || chat_id.starts_with("catalog:")
        || chat_id.starts_with("pub:")
        || chat_id == "community-ru";
    let (wire_epoch, wire_content) = if !is_public_plain {
        if let Some((epoch, key)) = crate::ui_bridge::worker_family::load_room_key_if_stored(st, &chat_id) {
            match crate::network::encrypt_text_envelope(&key, &chat_id, epoch, &trimmed) {
                Ok(enc) => (epoch, enc),
                Err(_) => (1, trimmed.clone()),
            }
        } else {
            (1, trimmed.clone())
        }
    } else {
        (1, trimmed.clone())
    };
    let sign_bytes = format!("msg:{msg_id}:{chat_id}:{sender_id}:{wire_content}").into_bytes();
    let pkt = VersionedPacket::new(
        nonce,
        PacketBody::Message(MessagePacket {
            id: msg_id.clone(),
            chat_id: chat_id.clone(),
            sender_id,
            hlc_timestamp: hlc.clone(),
            key_epoch: wire_epoch,
            content: wire_content,
            pow_nonce: None,
            signature: id.sign_bytes(&sign_bytes),
            attachments_meta: Vec::new(),
        }),
    );

    if let Some(net) = &st.net {
        let _ = net
            .sync_store
            .record_packet(&chat_id, &msg_id, hlc, pkt.clone());

        let direct_peer = resolve_direct_peer(&chat_id, recipient_peer_id.as_deref());
        if direct_peer.is_none() {
            if let Some(sender) = net.topic_senders.get(&chat_id) {
                if net.gossip.broadcast_packet(sender, &pkt).await.is_ok() {
                    if !st.connected_peers.is_empty() {
                        update_message_status(&db, &msg_id, MessageStatus::Sent);
                        msg.status = MessageStatus::Sent;
                        st.sink.emit(P2pUiEvent::MessageStatusUpdated {
                            chat_id,
                            msg_id,
                            status: MessageStatus::Sent,
                        });
                    }
                    return Ok(());
                }
            }
        }

        if let Some(target_peer) = direct_peer {
            if let Some(eid) = parse_endpoint_id(&target_peer) {
                net.discovery.add_known_contact(eid, Vec::new(), None);
                match crate::network::send_direct_packet(&net.endpoint, eid, &pkt).await {
                    Ok(Some(reply))
                        if matches!(
                            reply.body,
                            PacketBody::Ack(ref a) if a.kind == AckKind::Delivered
                        ) =>
                    {
                        update_message_status(&db, &msg_id, MessageStatus::Delivered);
                        st.sink.emit(P2pUiEvent::MessageStatusUpdated {
                            chat_id,
                            msg_id,
                            status: MessageStatus::Delivered,
                        });
                        return Ok(());
                    }
                    Ok(_) => {
                        update_message_status(&db, &msg_id, MessageStatus::Sent);
                        st.sink.emit(P2pUiEvent::MessageStatusUpdated {
                            chat_id,
                            msg_id,
                            status: MessageStatus::Sent,
                        });
                        return Ok(());
                    }
                    Err(_) => {}
                }
            }
        }
    }

    if let Some(target_peer) = resolve_direct_peer(&chat_id, recipient_peer_id.as_deref()) {
        let bytes = crate::network::encode_packet(&pkt)?;
        db.enqueue(&msg_id, &target_peer, &bytes, Utc::now().timestamp())?;
    }
    Ok(())
}

pub(crate) async fn handle_edit_or_delete(
    st: &mut WorkerState,
    msg_id: String,
    chat_id: String,
    new_content: Option<String>,
) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let id = st.ensure_identity()?;
    let now = Utc::now().timestamp();
    let hlc = st.clock.now();
    let nonce = st.net.as_ref().map(|n| n.session_nonce).unwrap_or(1);

    let pkt = if let Some(ref content) = new_content {
        db.edit_message(&msg_id, content, now)?;
        st.sink.emit(P2pUiEvent::MessageEdited {
            chat_id: chat_id.clone(),
            msg_id: msg_id.clone(),
            new_content: content.clone(),
            edited_at: now,
        });
        let sig = id.sign_bytes(format!("edit:{msg_id}:{content}").as_bytes());
        VersionedPacket::new(
            nonce,
            PacketBody::EditEvent(EditEventPacket {
                target_message_id: msg_id,
                sender_id: id.endpoint_id_hex(),
                new_content: content.clone(),
                hlc_timestamp: hlc,
                signature: sig,
            }),
        )
    } else {
        db.delete_message_tombstone(&msg_id, now)?;
        st.sink.emit(P2pUiEvent::MessageDeleted {
            chat_id: chat_id.clone(),
            msg_id: msg_id.clone(),
        });
        let sig = id.sign_bytes(format!("del:{msg_id}").as_bytes());
        VersionedPacket::new(
            nonce,
            PacketBody::DeleteTombstone(DeleteTombstonePacket {
                target_message_id: msg_id,
                sender_id: id.endpoint_id_hex(),
                hlc_timestamp: hlc,
                signature: sig,
            }),
        )
    };

    if let Some(net) = &st.net {
        if let Some(direct_peer) = resolve_direct_peer(&chat_id, None) {
            if let Some(eid) = parse_endpoint_id(&direct_peer) {
                let _ = crate::network::send_direct_packet(&net.endpoint, eid, &pkt).await;
            }
        } else if let Some(sender) = net.topic_senders.get(&chat_id) {
            let _ = net.gossip.broadcast_packet(sender, &pkt).await;
        }
    }
    Ok(())
}

pub(crate) async fn handle_pin_message(
    st: &mut WorkerState,
    room_id: String,
    msg_id: String,
    is_pinned: bool,
) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let id = st.ensure_identity()?;
    if let Ok(conn) = db.lock_conn() {
        let _ = conn.execute(
            "UPDATE messages SET is_pinned = ?1 WHERE id = ?2",
            params![i32::from(is_pinned), msg_id],
        );
    }
    if is_pinned {
        st.untouchable.protect_pinned_message(&msg_id);
    }
    let items = db.list_messages(&room_id, 100, None)?;
    st.sink.emit(P2pUiEvent::MessagesUpdated {
        chat_id: room_id.clone(),
        items,
    });
    if let Some(net) = &st.net {
        if let Some(sender) = net.topic_senders.get(&room_id) {
            let sig = id.sign_bytes(format!("pin:{room_id}:{msg_id}:{is_pinned}").as_bytes());
            let pkt = VersionedPacket::new(
                net.session_nonce,
                PacketBody::RoomPin(RoomPinPacket {
                    room_id,
                    target_message_id: msg_id,
                    is_pinned,
                    admin_id: id.endpoint_id_hex(),
                    admin_signature: sig,
                }),
            );
            let _ = net.gossip.broadcast_packet(sender, &pkt).await;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn handle_publish_catalog(
    st: &mut WorkerState,
    room_id: String,
    category: TorrentCategory,
    title: String,
    version_or_year: String,
    tags: Vec<String>,
    description: String,
    magnet_uri: Option<String>,
    file_ticket: Option<String>,
    content_blake3: String,
) -> P2pResult<()> {
    let cat_pkt_kind = CatalogCategory::from(category);
    let clean_hash = if content_blake3.trim().len() == 64 {
        content_blake3.trim().to_ascii_lowercase()
    } else if cat_pkt_kind == CatalogCategory::Software {
        return Err(P2pError::PolicyBlocked(
            "Для категории «Софт» обязателен BLAKE3-хеш файла (64 hex-символа)".into(),
        ));
    } else {
        blake3_hex(format!("{title}:{version_or_year}").as_bytes())
    };
    let db = st.ensure_chat_db()?;
    let id = st.ensure_identity()?;
    let hlc = st.clock.now();
    let sender_id = id.endpoint_id_hex();
    let item_id = blake3_hex(format!("{room_id}:{title}:{clean_hash}").as_bytes())[..24].to_string();

    let mut pkt = CatalogItemPacket {
        id: item_id.clone(),
        category: cat_pkt_kind,
        title: title.clone(),
        version_or_year: version_or_year.clone(),
        tags: tags.clone(),
        description: description.clone(),
        thumb_bytes: None,
        magnet_uri: magnet_uri.clone(),
        file_ticket: file_ticket.clone(),
        content_blake3_hash: clean_hash.clone(),
        sender_id: sender_id.clone(),
        hlc_timestamp: hlc.clone(),
        pow_nonce: 0,
        signature: id.sign_bytes(format!("cat:{item_id}:{clean_hash}").as_bytes()),
    };
    let pow_bits = st.voting_cfg.pow_difficulty_bits.min(DEFAULT_CATALOG_POW_BITS);
    attach_catalog_item_pow(&mut pkt, pow_bits)?;

    let item = CatalogItem {
        id: item_id,
        room_id: room_id.clone(),
        category,
        title,
        version_or_year,
        tags,
        description,
        thumb: None,
        magnet_uri,
        file_ticket,
        content_blake3: clean_hash,
        approve_score: 0.0,
        spam_score: 0.0,
        malware_score: 0.0,
        is_hidden: false,
    };
    db.upsert_catalog_item(&item)?;
    st.sink.emit(P2pUiEvent::CatalogItemUpdated(item.clone()));

    if let Some(net) = &st.net {
        let wire = VersionedPacket::new(net.session_nonce, PacketBody::CatalogItem(pkt));
        let _ = net
            .sync_store
            .record_packet(&room_id, &item.id, hlc, wire.clone());
        if let Some(sender) = net.topic_senders.get(&room_id) {
            let _ = net.gossip.broadcast_packet(sender, &wire).await;
        }
    }
    let items = db.search_catalog_fts(Some(&room_id), None, "", 100)?;
    st.sink.emit(P2pUiEvent::CatalogUpdated { items });
    Ok(())
}

pub(crate) async fn handle_vote_catalog(
    st: &mut WorkerState,
    room_id: String,
    item_id: String,
    kind: VoteKind,
) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    let id = st.ensure_identity()?;
    let hlc = st.clock.now();
    let voter_id = id.endpoint_id_hex();
    st.trust_graph
        .add_direct_contact(&voter_id, Utc::now().timestamp().saturating_sub(30 * 86_400));

    let mut vote = VoteEventPacket {
        item_id: item_id.clone(),
        voter_id,
        kind,
        hlc_timestamp: hlc,
        pow_nonce: 0,
        signature: id.sign_bytes(format!("vote:{item_id}:{kind:?}").as_bytes()),
    };
    attach_vote_pow(
        &mut vote,
        st.voting_cfg.pow_difficulty_bits.min(DEFAULT_CATALOG_POW_BITS),
    )?;
    st.votes_by_item
        .entry(item_id.clone())
        .or_default()
        .push(vote.clone());

    let votes = st.votes_by_item.get(&item_id).cloned().unwrap_or_default();
    if let Ok(mut items) = db.search_catalog_fts(None, None, "", 200) {
        if let Some(item) = items.iter_mut().find(|c| c.id == item_id) {
            let summary = evaluate_catalog_votes(
                &item.id,
                CatalogCategory::from(item.category),
                &item.content_blake3,
                &votes,
                &st.trust_graph,
                Utc::now().timestamp(),
                &st.voting_cfg,
            )?;
            item.approve_score = summary.approve_score;
            item.spam_score = summary.spam_score;
            item.malware_score = summary.malware_score;
            item.is_hidden = matches!(
                summary.status,
                CatalogModerationStatus::HiddenSpam
                    | CatalogModerationStatus::EmergencyBlockedMalware
            );
            db.upsert_catalog_item(item)?;
            st.sink.emit(P2pUiEvent::CatalogItemUpdated(item.clone()));
        }
    }

    if let Some(net) = &st.net {
        if let Some(sender) = net.topic_senders.get(&room_id) {
            let wire = VersionedPacket::new(net.session_nonce, PacketBody::VoteEvent(vote));
            let _ = net.gossip.broadcast_packet(sender, &wire).await;
        }
    }
    Ok(())
}
