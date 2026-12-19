//! Family chat helpers: 1-click contact tickets (`asrx-contact://v1/`), room key persistence,
//! E2EE small-private-room typing indicators, read receipts (`AckKind::Read`), and voice notes.

use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use rusqlite::params;

use crate::crypto::{blake3_hex, RoomKeyCipher};
use crate::error::{P2pError, P2pResult};
use crate::network::{
    is_small_private_room, send_direct_packet, AckKind, AckPacket, ContactTicket, NetRoomType,
    PacketBody, RoomSecurityState, TypingPacket, VersionedPacket, VoiceNotePacket,
    SMALL_PRIVATE_MAX_PEERS,
};
use crate::storage::HistoryStore;
use crate::types::{ChatMessage, MessageStatus, RoomRecord, RoomType};
use crate::ui_bridge::commands::P2pUiEvent;
use crate::ui_bridge::worker_rooms::subscribe_topic_and_spawn;
use crate::ui_bridge::worker_state::{parse_endpoint_id, WorkerState};

pub const VOICE_MARKER_PREFIX: &str = "🎤 Голосовое сообщение";
const MAX_VOICE_INLINE_BYTES: usize = 28 * 1024;
const MAX_VOICE_FILE_BYTES: u64 = 12 * 1024 * 1024;

pub(crate) fn room_type_for(st: &mut WorkerState, room_id: &str) -> RoomType {
    if room_id.starts_with("dm:") || room_id.starts_with("direct:") {
        return RoomType::Direct1to1;
    }
    if let Ok(db) = st.ensure_chat_db() {
        if let Ok(conn) = db.lock_conn() {
            if let Ok(rt) = conn.query_row(
                "SELECT room_type FROM rooms WHERE room_id = ?1",
                params![room_id],
                |r| r.get::<_, String>(0),
            ) {
                return RoomType::from_str_lossy(&rt);
            }
        }
    }
    RoomType::PrivateGroup
}

pub(crate) fn can_use_chat_extras(st: &mut WorkerState, room_id: &str) -> bool {
    let rtype = room_type_for(st, room_id);
    let peers_est = st.connected_peers.len().max(1);
    is_small_private_room(room_id, rtype, peers_est)
}

/// Loads persisted `RoomSecurityState` (decrypted with master key) if not cached in memory.
pub(crate) fn load_room_key_if_stored(
    st: &mut WorkerState,
    room_id: &str,
) -> Option<(u64, [u8; 32])> {
    if let Some(sec) = st.room_security.get(room_id) {
        return Some((sec.current_epoch.max(1), sec.current_room_key));
    }
    let mk = st.ensure_master_key().ok()?;
    let db = st.ensure_chat_db().ok()?;
    let (room_type_s, epoch, enc_key, admins_json) = {
        let conn = db.lock_conn().ok()?;
        conn.query_row(
            "SELECT room_type, current_epoch, encrypted_room_key, admin_ids FROM rooms WHERE room_id = ?1",
            params![room_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                    r.get::<_, String>(3).unwrap_or_default(),
                ))
            },
        )
        .ok()?
    };
    if enc_key.is_empty() {
        return None;
    }
    let epoch_u = epoch.max(1) as u64;
    let key = RoomKeyCipher::decrypt_room_key(&mk, room_id, epoch_u, &enc_key).ok()?;
    let admins: Vec<String> = serde_json::from_str(&admins_json).unwrap_or_default();
    let rtype = NetRoomType::from(RoomType::from_str_lossy(&room_type_s));
    let mut sec = RoomSecurityState {
        room_id: room_id.to_string(),
        room_type: rtype,
        current_epoch: epoch_u,
        current_room_key: key,
        invite_secret: key,
        admin_ids: admins,
        ban_list: std::collections::HashSet::new(),
    };
    sec.current_room_key = key;
    st.room_security.insert(room_id.to_string(), sec);
    Some((epoch_u, key))
}

pub(crate) fn persist_room_key(
    st: &mut WorkerState,
    room_id: &str,
    room_type: RoomType,
    key: [u8; 32],
    epoch: u64,
    admin_ids: Vec<String>,
) -> P2pResult<()> {
    let mk = st.ensure_master_key()?;
    let db = st.ensure_chat_db()?;
    let enc_key = RoomKeyCipher::encrypt_room_key(&mk, room_id, epoch.max(1), &key)?;
    let rec = RoomRecord {
        room_id: room_id.to_string(),
        room_type,
        ttl_days: crate::storage::default_ttl_days_for_room(room_type, &st.cfg.retention_policy),
        slow_mode_sec: 0,
        max_msg_chars: 4000,
        current_epoch: epoch.max(1),
        encrypted_room_key: enc_key,
        admin_ids: admin_ids.clone(),
        ban_list: Vec::new(),
    };
    db.upsert_room(&rec)?;
    st.room_security.insert(
        room_id.to_string(),
        RoomSecurityState {
            room_id: room_id.to_string(),
            room_type: NetRoomType::from(room_type),
            current_epoch: epoch.max(1),
            current_room_key: key,
            invite_secret: key,
            admin_ids,
            ban_list: std::collections::HashSet::new(),
        },
    );
    Ok(())
}

pub(crate) fn handle_create_contact_ticket(st: &mut WorkerState) -> P2pResult<()> {
    let id = st.ensure_identity()?;
    let my_id = id.endpoint_id_hex();
    let name = if st.local_display_name.trim().is_empty() {
        format!("AsrX #{}", &my_id.chars().take(4).collect::<String>())
    } else {
        st.local_display_name.trim().to_string()
    };
    let relay_url = st.cfg.bootstrap.relays.first().cloned();
    let direct_addrs: Vec<String> = st
        .net
        .as_ref()
        .map(|n| {
            n.endpoint
                .addr()
                .ip_addrs()
                .map(|a| a.to_string())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let ticket = ContactTicket::generate(my_id, name, relay_url, direct_addrs)?;
    let encoded = ticket.encode_string()?;
    st.sink.emit(P2pUiEvent::ContactTicketCreated { ticket: encoded });
    Ok(())
}

pub(crate) fn handle_add_contact_ticket(st: &mut WorkerState, raw: &str) -> P2pResult<()> {
    let ticket = ContactTicket::decode_string(raw)?;
    let peer_id = ticket.endpoint_id.trim().to_string();
    let dm_room = format!("dm:{peer_id}");
    let my_id = st.ensure_identity()?.endpoint_id_hex();
    persist_room_key(
        st,
        &dm_room,
        RoomType::Direct1to1,
        ticket.shared_dm_secret,
        1,
        vec![my_id, peer_id.clone()],
    )?;
    if let Ok(db) = st.ensure_chat_db() {
        let _ = db.set_peer_pref(&peer_id, &ticket.display_name, true, false);
    }
    if let (Some(net), Some(eid)) = (&st.net, parse_endpoint_id(&peer_id)) {
        let parsed_addrs: Vec<std::net::SocketAddr> = ticket
            .direct_addrs
            .iter()
            .filter_map(|s| s.parse().ok())
            .collect();
        net.discovery
            .add_known_contact(eid, parsed_addrs, ticket.relay_url.clone());
    }
    st.emit_peer_prefs();
    st.emit_rooms();
    st.sink.emit(P2pUiEvent::Toast {
        message: format!("Контакт «{}» добавлен (E2EE чат готов)", ticket.display_name),
        is_error: false,
    });
    Ok(())
}

pub(crate) async fn handle_send_typing(
    st: &mut WorkerState,
    chat_id: String,
    is_typing: bool,
) -> P2pResult<()> {
    if !st.typing_enabled || !can_use_chat_extras(st, &chat_id) {
        return Ok(());
    }
    let id = st.ensure_identity()?;
    let hlc = st.clock.now();
    let nonce = st.net.as_ref().map(|n| n.session_nonce).unwrap_or(1);
    let pkt = VersionedPacket::new(
        nonce,
        PacketBody::Typing(TypingPacket {
            chat_id: chat_id.clone(),
            sender_id: id.endpoint_id_hex(),
            is_typing,
            hlc_timestamp: hlc,
        }),
    );
    let Some(net) = &st.net else { return Ok(()); };
    if let Some(peer_raw) = chat_id
        .strip_prefix("dm:")
        .or_else(|| chat_id.strip_prefix("direct:"))
        .map(str::trim)
    {
        if let Some(eid) = parse_endpoint_id(peer_raw) {
            let _ = send_direct_packet(&net.endpoint, eid, &pkt).await;
        }
    } else if let Some(sender) = net.topic_senders.get(&chat_id) {
        let _ = net.gossip.broadcast_packet(sender, &pkt).await;
    }
    Ok(())
}

pub(crate) async fn handle_send_voice_note(
    st: &mut WorkerState,
    chat_id: String,
    file_path: PathBuf,
    duration_secs: u32,
) -> P2pResult<()> {
    if !st.voice_enabled {
        return Err(P2pError::PolicyBlocked("Голосовые сообщения отключены в настройках".into()));
    }
    if !can_use_chat_extras(st, &chat_id) {
        return Err(P2pError::PolicyBlocked(format!(
            "Голосовые доступны только в личных и небольших приватных чатах (≤ {SMALL_PRIVATE_MAX_PEERS} уч.)"
        )));
    }
    let meta = fs::metadata(&file_path)
        .map_err(|e| P2pError::InvalidInput(format!("Не удалось прочитать аудиофайл: {e}")))?;
    if meta.len() == 0 || meta.len() > MAX_VOICE_FILE_BYTES {
        return Err(P2pError::PolicyBlocked("Размер голосового сообщения должен быть от 1 байта до 12 МБ".into()));
    }
    let raw = fs::read(&file_path)?;
    let hash = blake3_hex(&raw);
    let ext = file_path.extension().and_then(|s| s.to_str()).unwrap_or("wav").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "ogg" | "opus" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "mp3" => "audio/mpeg",
        _ => "audio/wav",
    }
    .to_string();
    let _ = fs::create_dir_all(&st.cfg.paths.blobs_dir);
    let stored_path = st.cfg.paths.blobs_dir.join(format!("voice_{}.{ext}", &hash[..16]));
    if !stored_path.is_file() {
        let _ = fs::write(&stored_path, &raw);
    }

    let (file_ticket, inline_bytes) = if raw.len() <= MAX_VOICE_INLINE_BYTES {
        (None, Some(raw))
    } else if let Some(net) = &st.net {
        let t = net.file_registry.register_file(
            &stored_path,
            crate::network::DEFAULT_FILE_CHUNK_SIZE,
            None,
            None,
        )?;
        (Some(t.encode_string()?), None)
    } else {
        return Err(P2pError::PolicyBlocked(
            "Включите P2P-сообщество для отправки длинных голосовых сообщений".into(),
        ));
    };

    let id = st.ensure_identity()?;
    let sender_id = id.endpoint_id_hex();
    let hlc = st.clock.now();
    let hlc_str = hlc.to_canonical();
    let msg_id = blake3_hex(format!("voice:{chat_id}:{sender_id}:{hlc_str}").as_bytes())[..24].to_string();
    let dur = duration_secs.max(1).min(300);
    let sign = format!("voice:{msg_id}:{chat_id}:{hash}:{dur}").into_bytes();
    let nonce = st.net.as_ref().map(|n| n.session_nonce).unwrap_or(1);
    let pkt = VersionedPacket::new(
        nonce,
        PacketBody::VoiceNote(VoiceNotePacket {
            id: msg_id.clone(),
            chat_id: chat_id.clone(),
            sender_id: sender_id.clone(),
            duration_secs: dur,
            mime_type: mime,
            blake3_hash: hash,
            file_ticket,
            inline_bytes,
            hlc_timestamp: hlc,
            key_epoch: 1,
            signature: id.sign_bytes(&sign),
        }),
    );

    let db = st.ensure_chat_db()?;
    let content = format!("{VOICE_MARKER_PREFIX} ({dur}с) | {}", stored_path.display());
    let msg = ChatMessage {
        id: msg_id.clone(),
        chat_id: chat_id.clone(),
        sender_id,
        hlc: hlc_str,
        content,
        status: MessageStatus::Pending,
        is_read: true,
        is_pinned: false,
        edited_at: None,
        is_deleted: false,
    };
    db.upsert_message(&msg)?;
    st.sink.emit(P2pUiEvent::MessageReceived {
        chat_id: chat_id.clone(),
        message: msg,
    });
    if let Some(net) = &st.net {
        if let Some(peer_raw) = chat_id.strip_prefix("dm:").or_else(|| chat_id.strip_prefix("direct:")).map(str::trim) {
            if let Some(eid) = parse_endpoint_id(peer_raw) {
                let _ = send_direct_packet(&net.endpoint, eid, &pkt).await;
            }
        } else if let Some(sender) = net.topic_senders.get(&chat_id) {
            let _ = net.gossip.broadcast_packet(sender, &pkt).await;
        }
    }
    Ok(())
}

pub(crate) fn handle_incoming_voice_note(st: &mut WorkerState, v: VoiceNotePacket) -> P2pResult<()> {
    if !can_use_chat_extras(st, &v.chat_id) {
        return Ok(());
    }
    let db = st.ensure_chat_db()?;
    let my_id = st.identity.as_ref().map(|i| i.endpoint_id_hex()).unwrap_or_default();
    let eff_room = if (v.chat_id.starts_with("dm:") || v.chat_id.starts_with("direct:")) && v.sender_id != my_id {
        format!("dm:{}", v.sender_id)
    } else {
        v.chat_id.clone()
    };
    let ext = if v.mime_type.contains("ogg") { "ogg" } else if v.mime_type.contains("mp4") { "m4a" } else if v.mime_type.contains("mpeg") { "mp3" } else { "wav" };
    let mut local_path_str = String::new();
    if let Some(bytes) = v.inline_bytes {
        let _ = fs::create_dir_all(&st.cfg.paths.blobs_dir);
        let dst = st.cfg.paths.blobs_dir.join(format!("voice_{}.{ext}", &v.blake3_hash.chars().take(16).collect::<String>()));
        if fs::write(&dst, bytes).is_ok() {
            local_path_str = dst.display().to_string();
        }
    }
    let content = if !local_path_str.is_empty() {
        format!("{VOICE_MARKER_PREFIX} ({}с) | {local_path_str}", v.duration_secs)
    } else {
        format!("{VOICE_MARKER_PREFIX} ({}с) | ticket:{}", v.duration_secs, v.file_ticket.unwrap_or_default())
    };
    let is_active = eff_room == st.active_chat_id;
    let msg = ChatMessage {
        id: v.id.clone(),
        chat_id: eff_room.clone(),
        sender_id: v.sender_id,
        hlc: v.hlc_timestamp.to_canonical(),
        content,
        status: MessageStatus::Delivered,
        is_read: is_active,
        is_pinned: false,
        edited_at: None,
        is_deleted: false,
    };
    if db.upsert_message(&msg)? {
        if !is_active {
            let _ = db.increment_room_unread(&eff_room);
            st.emit_rooms();
            st.emit_total_unread();
        }
        st.sink.emit(P2pUiEvent::MessageReceived {
            chat_id: eff_room.clone(),
            message: msg,
        });
        st.sink.emit(P2pUiEvent::VoiceNoteReceived {
            chat_id: eff_room,
            msg_id: v.id,
            local_path: local_path_str,
            duration_secs: v.duration_secs,
        });
    }
    Ok(())
}

pub(crate) async fn send_dm_read_ack(st: &mut WorkerState, room_id: &str) {
    let Some(peer_raw) = room_id.strip_prefix("dm:").or_else(|| room_id.strip_prefix("direct:")).map(str::trim) else {
        return;
    };
    let (Some(net), Some(id), Some(eid)) = (&st.net, &st.identity, parse_endpoint_id(peer_raw)) else {
        return;
    };
    let pkt = VersionedPacket::new(
        net.session_nonce,
        PacketBody::Ack(AckPacket {
            message_id: format!("read:{}", Utc::now().timestamp()),
            sender_id: id.endpoint_id_hex(),
            kind: AckKind::Read,
        }),
    );
    let _ = send_direct_packet(&net.endpoint, eid, &pkt).await;
}

#[allow(dead_code)]
pub(crate) async fn subscribe_invite_room_with_peers(
    st: &mut WorkerState,
    room_id: &str,
    net_type: NetRoomType,
    bootstrap_peers: Vec<iroh::EndpointId>,
    pkt_tx: &tokio::sync::mpsc::Sender<(String, String, VersionedPacket)>,
) -> P2pResult<()> {
    subscribe_topic_and_spawn(st, room_id, net_type, bootstrap_peers, pkt_tx).await
}
