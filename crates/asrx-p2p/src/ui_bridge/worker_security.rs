//! Incoming P2P security, membership, pin, and sync packet handlers.
//! Keeps `worker_ops_extra.rs` under the 500-line limit while persisting rotated keys,
//! bans, admin updates, and pins in SQLite `rooms`/`messages`.

use rusqlite::params;

use crate::crypto::{blake3_hex, RoomKeyCipher};
use crate::error::P2pResult;
use crate::hlc::HlcTimestamp;
use crate::network::identity::verify_peer_signature;
use crate::network::security::{
    ban_signing_payload, rotation_signing_payload, unwrap_key_with_secret,
};
use crate::network::{
    send_direct_packet, AdminUpdatePacket, BanEventPacket, KeyGrantPacket, KeyRequestPacket,
    KeyRotationPacket, MessagePacket, NetRoomType, PacketBody, RoomPinPacket, RoomSecurityState,
    SyncInventoryItem, SyncRequestPacket, SyncResponsePacket, VersionedPacket,
};
use crate::storage::{ChatDb, HistoryStore};
use crate::types::RoomType;
use crate::ui_bridge::commands::P2pUiEvent;
use crate::ui_bridge::worker_family::load_room_key_if_stored;
use crate::ui_bridge::worker_ops_extra::handle_incoming_packet;
use crate::ui_bridge::worker_state::{parse_endpoint_id, WorkerState};

/// Persists updated security state (`current_epoch`, `encrypted_room_key`, `admin_ids`, `ban_list`)
/// into the SQLite `rooms` table without overwriting unrelated room policy columns.
pub(crate) fn persist_room_security_state(
    st: &mut WorkerState,
    room_id: &str,
) -> P2pResult<()> {
    let Some(sec) = st.room_security.get(room_id).cloned() else {
        return Ok(());
    };
    let mk = st.ensure_master_key()?;
    let db = st.ensure_chat_db()?;
    let enc_key = RoomKeyCipher::encrypt_room_key(
        &mk,
        room_id,
        sec.current_epoch.max(1),
        &sec.current_room_key,
    )?;
    let admins_json = serde_json::to_string(&sec.admin_ids).unwrap_or_else(|_| "[]".into());
    let mut bans: Vec<String> = sec.ban_list.iter().cloned().collect();
    bans.sort();
    let bans_json = serde_json::to_string(&bans).unwrap_or_else(|_| "[]".into());
    if let Ok(conn) = db.lock_conn() {
        let _ = conn.execute(
            "UPDATE rooms
             SET current_epoch = ?1, encrypted_room_key = ?2, admin_ids = ?3, ban_list = ?4
             WHERE room_id = ?5",
            params![
                sec.current_epoch.max(1) as i64,
                enc_key,
                admins_json,
                bans_json,
                room_id
            ],
        );
    }
    Ok(())
}

/// Sends a lightweight `SyncRequest` for missed messages when opening or joining a room.
/// Uses the latest local message HLC and up to 50 recent message IDs as `known_hashes`.
pub(crate) fn send_room_sync_request(st: &WorkerState, room_id: &str) {
    if room_id.is_empty() {
        return;
    }
    let Some(net) = &st.net else {
        return;
    };
    let direct_peer = room_id
        .strip_prefix("dm:")
        .or_else(|| room_id.strip_prefix("direct:"))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let sender_opt = if direct_peer.is_none() {
        net.topic_senders.get(room_id).cloned()
    } else {
        None
    };
    if direct_peer.is_none() && (sender_opt.is_none() || st.connected_peers.is_empty()) {
        return;
    }
    let (since_hlc, known_hashes) = st
        .chat_db
        .as_ref()
        .and_then(|db| db.list_messages(room_id, 50, None).ok())
        .map(|msgs| {
            let latest = msgs
                .iter()
                .filter_map(|m| HlcTimestamp::parse(&m.hlc).ok())
                .max();
            let ids: Vec<String> = msgs.into_iter().map(|m| m.id).collect();
            (latest, ids)
        })
        .unwrap_or((None, Vec::new()));
    let pkt = VersionedPacket::new(
        net.session_nonce,
        PacketBody::SyncRequest(SyncRequestPacket {
            room_id: room_id.to_string(),
            since_hlc,
            known_hashes,
            max_items: 50,
        }),
    );
    if let Some(peer_raw) = direct_peer {
        if let Some(eid) = parse_endpoint_id(peer_raw) {
            let ep = net.endpoint.clone();
            let addr = net
                .discovery
                .resolve_peer_candidates(eid)
                .first()
                .map(|p| p.to_endpoint_addr())
                .unwrap_or_else(|| iroh::EndpointAddr::new(eid));
            tokio::spawn(async move {
                let _ = send_direct_packet(&ep, addr, &pkt).await;
            });
        }
    } else if let Some(sender) = sender_opt {
        let gossip = net.gossip.clone();
        tokio::spawn(async move {
            let _ = gossip.broadcast_packet(&sender, &pkt).await;
        });
    }
}

fn ensure_security_loaded(st: &mut WorkerState, room_id: &str) {
    if st.room_security.contains_key(room_id) {
        return;
    }
    let _ = load_room_key_if_stored(st, room_id);
    if st.room_security.contains_key(room_id) {
        return;
    }
    let Ok(db) = st.ensure_chat_db() else {
        return;
    };
    let row = db.lock_conn().ok().and_then(|conn| {
        conn.query_row(
            "SELECT room_type, current_epoch, admin_ids, ban_list FROM rooms WHERE room_id = ?1",
            params![room_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2).unwrap_or_default(),
                    r.get::<_, String>(3).unwrap_or_default(),
                ))
            },
        )
        .ok()
    });
    if let Some((rt_s, epoch, admins_s, bans_s)) = row {
        let admins: Vec<String> = serde_json::from_str(&admins_s).unwrap_or_default();
        let bans: std::collections::HashSet<String> =
            serde_json::from_str::<Vec<String>>(&bans_s)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.to_ascii_lowercase())
                .collect();
        if !admins.is_empty() {
            st.room_security.insert(
                room_id.to_string(),
                RoomSecurityState {
                    room_id: room_id.to_string(),
                    room_type: NetRoomType::from(RoomType::from_str_lossy(&rt_s)),
                    current_epoch: epoch.max(1) as u64,
                    current_room_key: [0u8; 32],
                    invite_secret: [0u8; 32],
                    admin_ids: admins,
                    ban_list: bans,
                },
            );
        }
    }
}

pub(crate) fn handle_ban_event(st: &mut WorkerState, ban: BanEventPacket) -> P2pResult<()> {
    ensure_security_loaded(st, &ban.room_id);
    let Some(sec) = st.room_security.get_mut(&ban.room_id) else {
        return Ok(());
    };
    if !sec.is_admin(&ban.admin_id) {
        return Ok(());
    }
    let payload = ban_signing_payload(&ban.room_id, &ban.target_peer_id.to_ascii_lowercase(), &ban.reason);
    if verify_peer_signature(&ban.admin_id, &payload, &ban.admin_signature).is_err() {
        return Ok(());
    }
    let target = ban.target_peer_id.trim().to_ascii_lowercase();
    sec.ban_list.insert(target.clone());
    sec.admin_ids.retain(|id| !id.eq_ignore_ascii_case(&target));
    let _ = persist_room_security_state(st, &ban.room_id);
    st.sink.emit(P2pUiEvent::Toast {
        message: format!(
            "В комнате {} заблокирован участник {}",
            ban.room_id,
            target.chars().take(10).collect::<String>()
        ),
        is_error: false,
    });
    Ok(())
}

pub(crate) fn handle_key_rotation(st: &mut WorkerState, rot: KeyRotationPacket) -> P2pResult<()> {
    ensure_security_loaded(st, &rot.room_id);
    let Some(sec) = st.room_security.get_mut(&rot.room_id) else {
        return Ok(());
    };
    if !sec.is_admin(&rot.admin_id) || rot.new_epoch <= sec.current_epoch || sec.invite_secret == [0u8; 32] {
        return Ok(());
    }
    let payload = rotation_signing_payload(&rot.room_id, rot.new_epoch, &rot.encrypted_key);
    if verify_peer_signature(&rot.admin_id, &payload, &rot.admin_signature).is_err() {
        return Ok(());
    }
    if let Ok(new_key) = unwrap_key_with_secret(
        &sec.invite_secret,
        &rot.room_id,
        rot.new_epoch,
        &rot.encrypted_key,
    ) {
        sec.current_epoch = rot.new_epoch;
        sec.current_room_key = new_key;
        let _ = persist_room_security_state(st, &rot.room_id);
        st.sink.emit(P2pUiEvent::Toast {
            message: format!(
                "Ключ комнаты {} обновлён (эпоха {})",
                rot.room_id, rot.new_epoch
            ),
            is_error: false,
        });
    }
    Ok(())
}

pub(crate) fn handle_key_request(st: &mut WorkerState, req: KeyRequestPacket) -> P2pResult<()> {
    ensure_security_loaded(st, &req.room_id);
    let Some(id) = st.identity.clone() else {
        return Ok(());
    };
    let grant = {
        let Some(sec) = st.room_security.get(&req.room_id) else {
            return Ok(());
        };
        match sec.process_key_request(&id, &req) {
            Ok(g) => g,
            Err(_) => return Ok(()),
        }
    };
    let Some(net) = &st.net else {
        return Ok(());
    };
    let pkt = VersionedPacket::new(net.session_nonce, PacketBody::KeyGrant(grant));
    if let Some(eid) = parse_endpoint_id(&req.requester_id) {
        let ep = net.endpoint.clone();
        let addr = net
            .discovery
            .resolve_peer_candidates(eid)
            .first()
            .map(|p| p.to_endpoint_addr())
            .unwrap_or_else(|| iroh::EndpointAddr::new(eid));
        tokio::spawn(async move {
            let _ = send_direct_packet(&ep, addr, &pkt).await;
        });
    } else if let Some(sender) = net.topic_senders.get(&req.room_id).cloned() {
        let gossip = net.gossip.clone();
        tokio::spawn(async move {
            let _ = gossip.broadcast_packet(&sender, &pkt).await;
        });
    }
    Ok(())
}

pub(crate) fn handle_key_grant(st: &mut WorkerState, grant: KeyGrantPacket) -> P2pResult<()> {
    ensure_security_loaded(st, &grant.room_id);
    let Some(my_id) = st.identity.as_ref().map(|i| i.endpoint_id_hex()) else {
        return Ok(());
    };
    let installed = {
        let Some(sec) = st.room_security.get_mut(&grant.room_id) else {
            return Ok(());
        };
        sec.apply_key_grant(&my_id, &grant).is_ok()
    };
    if installed {
        let _ = persist_room_security_state(st, &grant.room_id);
        st.sink.emit(P2pUiEvent::Toast {
            message: format!(
                "Получен ключ комнаты {} (эпоха {})",
                grant.room_id, grant.epoch
            ),
            is_error: false,
        });
    }
    Ok(())
}

pub(crate) fn handle_admin_update(st: &mut WorkerState, upd: AdminUpdatePacket) -> P2pResult<()> {
    ensure_security_loaded(st, &upd.room_id);
    let applied = {
        let Some(sec) = st.room_security.get_mut(&upd.room_id) else {
            return Ok(());
        };
        sec.apply_admin_update(&upd).is_ok()
    };
    if applied {
        let _ = persist_room_security_state(st, &upd.room_id);
    }
    Ok(())
}

pub(crate) fn handle_room_pin(
    st: &mut WorkerState,
    db: &ChatDb,
    pin: RoomPinPacket,
) -> P2pResult<()> {
    ensure_security_loaded(st, &pin.room_id);
    if let Some(sec) = st.room_security.get(&pin.room_id) {
        if !sec.admin_ids.is_empty() && !sec.is_admin(&pin.admin_id) {
            return Ok(());
        }
    }
    let sign_bytes = format!(
        "asrx-pin-v1:{}:{}:{}",
        pin.room_id, pin.target_message_id, pin.is_pinned
    )
    .into_bytes();
    if pin.admin_signature.is_empty()
        || verify_peer_signature(&pin.admin_id, &sign_bytes, &pin.admin_signature).is_err()
    {
        return Ok(());
    }
    if let Ok(conn) = db.lock_conn() {
        let _ = conn.execute(
            "UPDATE messages SET is_pinned = ?1 WHERE id = ?2 AND chat_id = ?3",
            params![if pin.is_pinned { 1 } else { 0 }, pin.target_message_id, pin.room_id],
        );
    }
    if st.active_chat_id == pin.room_id {
        if let Ok(items) = db.list_messages(&pin.room_id, 80, None) {
            st.sink.emit(P2pUiEvent::MessagesUpdated {
                chat_id: pin.room_id,
                items,
            });
        }
    }
    Ok(())
}

pub(crate) fn handle_sync_request(
    st: &mut WorkerState,
    db: &ChatDb,
    from_peer: &str,
    req: SyncRequestPacket,
) -> P2pResult<()> {
    let Some(id) = st.identity.clone() else {
        return Ok(());
    };
    let Some(net) = &st.net else {
        return Ok(());
    };
    let limit = usize::from(req.max_items.clamp(1, 50));
    let known: std::collections::HashSet<&str> =
        req.known_hashes.iter().map(String::as_str).collect();
    let msgs = db.list_messages(&req.room_id, 120, None).unwrap_or_default();
    let mut inventory = Vec::new();
    let mut missing_packets = Vec::new();
    for m in msgs.into_iter().rev() {
        if m.is_deleted {
            continue;
        }
        let Ok(hlc) = HlcTimestamp::parse(&m.hlc) else {
            continue;
        };
        if let Some(since) = &req.since_hlc {
            if &hlc <= since {
                continue;
            }
        }
        let hash = blake3_hex(format!("{}:{}", m.id, m.content).as_bytes());
        inventory.push(SyncInventoryItem {
            item_id: m.id.clone(),
            hlc_timestamp: hlc.clone(),
            payload_blake3: hash.clone(),
        });
        if known.contains(hash.as_str()) || known.contains(m.id.as_str()) {
            continue;
        }
        if missing_packets.len() >= limit {
            break;
        }
        let sign_bytes =
            format!("msg:{}:{}:{}:{}", m.id, m.chat_id, m.sender_id, m.content).into_bytes();
        missing_packets.push(VersionedPacket::new(
            net.session_nonce,
            PacketBody::Message(MessagePacket {
                id: m.id,
                chat_id: m.chat_id,
                sender_id: m.sender_id,
                hlc_timestamp: hlc,
                key_epoch: 1,
                content: m.content,
                pow_nonce: None,
                signature: id.sign_bytes(&sign_bytes),
                attachments_meta: Vec::new(),
            }),
        ));
    }
    let has_more = missing_packets.len() >= limit;
    let resp = VersionedPacket::new(
        net.session_nonce,
        PacketBody::SyncResponse(SyncResponsePacket {
            room_id: req.room_id,
            inventory,
            missing_packets,
            has_more,
        }),
    );
    if let Some(eid) = parse_endpoint_id(from_peer) {
        let ep = net.endpoint.clone();
        let addr = net
            .discovery
            .resolve_peer_candidates(eid)
            .first()
            .map(|p| p.to_endpoint_addr())
            .unwrap_or_else(|| iroh::EndpointAddr::new(eid));
        tokio::spawn(async move {
            let _ = send_direct_packet(&ep, addr, &resp).await;
        });
    }
    Ok(())
}

pub(crate) fn handle_sync_response(
    st: &mut WorkerState,
    from_peer: &str,
    resp: SyncResponsePacket,
) -> P2pResult<()> {
    let mut refreshed_catalog = false;
    for pkt in resp.missing_packets {
        match pkt.body {
            PacketBody::Message(_) => {
                let _ = handle_incoming_packet(st, resp.room_id.clone(), from_peer.to_string(), pkt);
            }
            PacketBody::CatalogItem(_) => {
                refreshed_catalog = true;
                let _ = handle_incoming_packet(st, resp.room_id.clone(), from_peer.to_string(), pkt);
            }
            _ => {}
        }
    }
    if st.active_chat_id == resp.room_id {
        if let Ok(db) = st.ensure_chat_db() {
            if refreshed_catalog {
                if let Ok(items) = db.search_catalog_fts(Some(&resp.room_id), None, "", 150) {
                    st.sink.emit(P2pUiEvent::CatalogUpdated { items });
                }
            } else if let Ok(items) = db.list_messages(&resp.room_id, 80, None) {
                st.sink.emit(P2pUiEvent::MessagesUpdated {
                    chat_id: resp.room_id,
                    items,
                });
            }
        }
    }
    Ok(())
}
