use std::path::PathBuf;

use chrono::Utc;
use iroh::EndpointId;
use tokio::sync::mpsc;

use crate::crypto::RoomKeyCipher;
use crate::error::{P2pError, P2pResult};
use crate::network::{
    download_file_with_resume, evaluate_geo_guidance, next_gossip_event,
    resolve_sharded_geo_room, send_direct_packet, ChunkBitmap, FileTicket, GossipFeedItem,
    GossipService, InviteTicketV2, NetRoomType, PacketBody, ShardPolicy, RoomSecurityState,
    VersionedPacket,
};
use crate::ui_bridge::worker_family::{load_room_key_if_stored, persist_room_key};
use crate::storage::{HistoryStore, OutgoingQueueStore};
use crate::types::{AttachmentRecord, MessageStatus, RoomRecord, RoomType};
use crate::ui_bridge::commands::P2pUiEvent;
use crate::ui_bridge::worker_ops::handle_message_and_catalog_ops;
use crate::ui_bridge::worker_ops_extra::{
    decode_queued_packet, update_message_status, upsert_room_record,
};
use crate::ui_bridge::worker_state::{parse_endpoint_id, WorkerState};

pub(crate) async fn subscribe_topic_and_spawn(
    st: &mut WorkerState,
    room_id: &str,
    net_type: NetRoomType,
    bootstrap_peers: Vec<EndpointId>,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
) -> P2pResult<()> {
    let peer_tx = st.peer_evt_tx.clone();
    let Some(net) = st.net.as_mut() else {
        return Ok(());
    };
    if net.topic_senders.contains_key(room_id) {
        return Ok(());
    }
    let topic_id = GossipService::derive_room_topic(net_type, room_id)?;
    let (sender, mut receiver) = net
        .gossip
        .subscribe(topic_id, room_id, net_type, bootstrap_peers)
        .await?;
    let tx_clone = pkt_tx.clone();
    let room_id_owned = room_id.to_string();
    let task = tokio::spawn(async move {
        while let Ok(Some(evt)) = next_gossip_event(&mut receiver).await {
            match evt {
                GossipFeedItem::Received(pkt) => {
                    let _ = tx_clone
                        .send((room_id_owned.clone(), pkt.delivered_from.to_string(), pkt.packet))
                        .await;
                }
                GossipFeedItem::NeighborUp(peer) => {
                    if let Some(ptx) = &peer_tx {
                        let _ = ptx.send((true, peer)).await;
                    }
                }
                GossipFeedItem::NeighborDown(peer) => {
                    if let Some(ptx) = &peer_tx {
                        let _ = ptx.send((false, peer)).await;
                    }
                }
            }
        }
    });
    net.topic_senders.insert(room_id.to_string(), sender);
    net.topic_tasks.insert(room_id.to_string(), task);
    Ok(())
}

pub(crate) async fn join_geo_room(
    st: &mut WorkerState,
    country_code: &str,
    city_slug: Option<&str>,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
) -> P2pResult<()> {
    let city_opt = city_slug.map(str::trim).filter(|s| !s.is_empty());
    let db = st.ensure_chat_db()?;
    let base_key = match city_opt {
        Some(city) => format!("geo:{}:{}", country_code.trim().to_ascii_lowercase(), city.to_ascii_lowercase()),
        None => format!("geo:{}:general", country_code.trim().to_ascii_lowercase()),
    };
    let slow_mode_enabled = db
        .lock_conn()
        .ok()
        .and_then(|conn| {
            conn.query_row(
                "SELECT slow_mode_sec FROM rooms WHERE room_id = ?1",
                rusqlite::params![base_key],
                |r| r.get::<_, i64>(0),
            )
            .ok()
        })
        .unwrap_or(0)
        > 0;
    let peer_estimate = st.connected_peers.len();
    let (desc, shard) = resolve_sharded_geo_room(
        country_code,
        city_opt,
        peer_estimate,
        slow_mode_enabled,
        ShardPolicy::default(),
    )?;
    let guidance = evaluate_geo_guidance(&desc, peer_estimate)?;
    upsert_room_record(&db, &desc.canonical_key, RoomType::PrivateGroup, st);
    subscribe_topic_and_spawn(
        st,
        &desc.canonical_key,
        NetRoomType::Group,
        Vec::new(),
        pkt_tx,
    )
    .await?;
    if shard.is_sharded {
        st.sink.emit(P2pUiEvent::Toast {
            message: format!(
                "Автошардинг: вход в {} (шард #{}, лимит {} пиров)",
                shard.display_tag,
                shard.shard_index + 1,
                shard.capacity
            ),
            is_error: false,
        });
    }
    st.sink.emit(P2pUiEvent::GeoGuidance {
        room_key: desc.canonical_key.clone(),
        display_name: desc.display_name,
        hint: guidance.low_peer_country_hint,
        privacy_warning: guidance.location_privacy_warning,
    });
    st.emit_rooms();
    handle_message_and_catalog_ops(st, &desc.canonical_key, 80, None).await?;
    Ok(())
}

pub(crate) async fn join_invite_room(
    st: &mut WorkerState,
    raw_ticket: &str,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
) -> P2pResult<()> {
    let ticket = InviteTicketV2::decode_any(raw_ticket)?;
    let rtype = RoomType::from(ticket.room_type);
    persist_room_key(
        st,
        &ticket.room_id,
        rtype,
        ticket.room_key,
        ticket.key_epoch.max(1),
        ticket.admin_ids.clone(),
    )?;
    let peers: Vec<EndpointId> = ticket
        .bootstrap_peers
        .iter()
        .filter_map(|p| parse_endpoint_id(p))
        .collect();
    if let Some(net) = &st.net {
        let relay = ticket.relay_urls.first().cloned();
        let addrs: Vec<std::net::SocketAddr> = ticket
            .direct_addrs
            .iter()
            .filter_map(|s| s.parse().ok())
            .collect();
        for eid in &peers {
            net.discovery
                .add_known_contact(*eid, addrs.clone(), relay.clone());
        }
    }
    subscribe_topic_and_spawn(st, &ticket.room_id, ticket.room_type, peers, pkt_tx).await?;
    st.emit_rooms();
    handle_message_and_catalog_ops(st, &ticket.room_id, 80, None).await?;
    Ok(())
}

pub(crate) async fn create_room(
    st: &mut WorkerState,
    room_id: &str,
    room_type: RoomType,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
) -> P2pResult<()> {
    let id = st.ensure_identity()?;
    let mk = st.ensure_master_key()?;
    let db = st.ensure_chat_db()?;
    let sec = RoomSecurityState::new(room_id, NetRoomType::from(room_type), vec![id.endpoint_id_hex()])?;
    let enc_key =
        RoomKeyCipher::encrypt_room_key(&mk, room_id, sec.current_epoch, &sec.current_room_key)?;
    st.room_security.insert(room_id.to_string(), sec);
    let rec = RoomRecord {
        room_id: room_id.to_string(),
        room_type,
        ttl_days: crate::storage::default_ttl_days_for_room(room_type, &st.cfg.retention_policy),
        slow_mode_sec: 0,
        max_msg_chars: 4000,
        current_epoch: 1,
        encrypted_room_key: enc_key,
        admin_ids: vec![id.endpoint_id_hex()],
        ban_list: Vec::new(),
    };
    db.upsert_room(&rec)?;
    if room_type == RoomType::Direct1to1 {
        if let Some(peer_raw) = room_id
            .strip_prefix("dm:")
            .or_else(|| room_id.strip_prefix("direct:"))
            .map(str::trim)
        {
            if let (Some(net), Some(eid)) = (&st.net, parse_endpoint_id(peer_raw)) {
                net.discovery.add_known_contact(eid, Vec::new(), None);
            }
        }
    } else {
        subscribe_topic_and_spawn(st, room_id, NetRoomType::from(room_type), Vec::new(), pkt_tx)
            .await?;
    }
    st.emit_rooms();
    handle_message_and_catalog_ops(st, room_id, 80, None).await?;
    Ok(())
}

pub(crate) fn leave_room(st: &mut WorkerState, room_id: &str) {
    if let Some(net) = st.net.as_mut() {
        net.topic_senders.remove(room_id);
        if let Some(task) = net.topic_tasks.remove(room_id) {
            task.abort();
        }
    }
}

pub(crate) fn create_room_invite(st: &mut WorkerState, room_id: &str) -> P2pResult<()> {
    let clean = room_id.trim();
    if clean.is_empty() {
        return Err(P2pError::InvalidInput("Пустой ID комнаты".into()));
    }
    let id = st.ensure_identity()?;
    let my_id = id.endpoint_id_hex();
    let (mut room_type, mut key_epoch, mut admin_ids) = (
        NetRoomType::Group,
        1u64,
        vec![my_id.clone()],
    );
    if let Some(sec) = st.room_security.get(clean) {
        room_type = sec.room_type;
        key_epoch = sec.current_epoch.max(1);
        if !sec.admin_ids.is_empty() {
            admin_ids = sec.admin_ids.clone();
        }
    } else if let Ok(db) = st.ensure_chat_db() {
        if let Ok(conn) = db.lock_conn() {
            let row = conn.query_row(
                "SELECT room_type, current_epoch, admin_ids FROM rooms WHERE room_id = ?1",
                rusqlite::params![clean],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2).unwrap_or_default(),
                    ))
                },
            );
            if let Ok((rt_s, epoch, admins_json)) = row {
                room_type = NetRoomType::from(RoomType::from_str_lossy(&rt_s));
                key_epoch = epoch.max(1) as u64;
                if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&admins_json) {
                    if !parsed.is_empty() {
                        admin_ids = parsed;
                    }
                }
            }
        }
    }
    let (key_epoch, room_key) = match load_room_key_if_stored(st, clean) {
        Some((ep, k)) => (ep, k),
        None => {
            let sec = RoomSecurityState::new(clean, room_type, admin_ids.clone())?;
            let k = sec.current_room_key;
            let ep = sec.current_epoch.max(1);
            let _ = persist_room_key(st, clean, RoomType::from(room_type), k, ep, admin_ids.clone());
            (ep, k)
        }
    };
    let mut bootstrap_peers = vec![my_id];
    for p in st.connected_peers.iter().take(4) {
        if !bootstrap_peers.contains(p) {
            bootstrap_peers.push(p.clone());
        }
    }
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
    let ticket = InviteTicketV2 {
        room_id: clean.to_string(),
        room_type,
        bootstrap_peers,
        relay_urls: st.cfg.bootstrap.relays.clone(),
        direct_addrs,
        room_key,
        key_epoch,
        admin_ids,
    };
    let encoded = ticket.encode_string()?;
    st.sink.emit(P2pUiEvent::RoomInviteCreated {
        room_id: clean.to_string(),
        ticket: encoded,
    });
    Ok(())
}

pub(crate) async fn kick_peer(
    st: &mut WorkerState,
    room_id: &str,
    target_peer_id: &str,
    reason: &str,
) -> P2pResult<()> {
    let id = st.ensure_identity()?;
    let Some(sec) = st.room_security.get_mut(room_id) else {
        return Err(P2pError::NotFound(format!("Комната {room_id} не найдена")));
    };
    let (ban, rot) = sec.ban_and_rotate_key(&id, target_peer_id, reason)?;
    let _ = crate::ui_bridge::worker_security::persist_room_security_state(st, room_id);
    if let Some(net) = &st.net {
        if let Some(sender) = net.topic_senders.get(room_id) {
            let p1 = VersionedPacket::new(net.session_nonce, PacketBody::BanEvent(ban));
            let p2 = VersionedPacket::new(net.session_nonce, PacketBody::KeyRotation(rot));
            let _ = net.gossip.broadcast_packet(sender, &p1).await;
            let _ = net.gossip.broadcast_packet(sender, &p2).await;
        }
    }
    Ok(())
}

pub(crate) async fn download_by_ticket(
    st: &mut WorkerState,
    raw_ticket: &str,
    dest_dir: Option<PathBuf>,
) -> P2pResult<()> {
    let ticket = FileTicket::decode_string(raw_ticket)?;
    let seeder_str = ticket
        .seeder_peers
        .first()
        .cloned()
        .ok_or_else(|| P2pError::InvalidInput("В билете нет адреса сидера".into()))?;
    let seeder_eid = parse_endpoint_id(&seeder_str)
        .ok_or_else(|| P2pError::InvalidInput("Некорректный EndpointId сидера".into()))?;
    let endpoint = st
        .net
        .as_ref()
        .map(|n| n.endpoint.clone())
        .ok_or_else(|| P2pError::PolicyBlocked("Включите P2P для скачивания файла".into()))?;

    let dir = dest_dir.unwrap_or_else(|| st.cfg.paths.blobs_dir.clone());
    let clean_name: String = ticket
        .file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let dest_path = dir.join(format!("{}_{}", &ticket.file_blake3[..8], clean_name));
    let mut bitmap = ChunkBitmap::new(ticket.total_chunks());
    download_file_with_resume(&endpoint, seeder_eid, &ticket, &dest_path, &mut bitmap).await?;

    let db = st.ensure_chat_db()?;
    let now = Utc::now().timestamp();
    db.upsert_attachment(&AttachmentRecord {
        hash: ticket.file_blake3.clone(),
        size: ticket.total_size,
        local_path: dest_path.display().to_string(),
        chunk_bitmap: bitmap.bytes,
        is_pinned: false,
        downloaded_at: now,
        last_accessed: now,
    })?;
    let total_chunks = ticket.total_chunks();
    st.sink.emit(P2pUiEvent::FileDownloadProgress {
        file_blake3: ticket.file_blake3,
        file_name: ticket.file_name,
        received_chunks: total_chunks,
        total_chunks,
        local_path: dest_path.display().to_string(),
        completed: true,
    });
    Ok(())
}

pub(crate) async fn flush_outgoing_queue(st: &mut WorkerState) -> P2pResult<()> {
    let Some(db) = st.chat_db.clone() else {
        return Ok(());
    };
    let Some(endpoint) = st.net.as_ref().map(|n| n.endpoint.clone()) else {
        return Ok(());
    };
    let now = Utc::now().timestamp();
    let due = db.fetch_due(now, 32)?;
    for item in due {
        let Some(eid) = parse_endpoint_id(&item.peer_id) else {
            let _ = db.schedule_retry(&item.id, now);
            continue;
        };
        let Ok(pkt) = decode_queued_packet(&item.payload) else {
            let _ = db.mark_sent(&item.id);
            continue;
        };
        match send_direct_packet(&endpoint, eid, &pkt).await {
            Ok(_) => {
                let _ = db.mark_delivered(&item.id);
                update_message_status(&db, &item.id, MessageStatus::Delivered);
                let chat_id = if let PacketBody::Message(ref m) = pkt.body {
                    m.chat_id.clone()
                } else {
                    format!("dm:{}", item.peer_id)
                };
                st.sink.emit(P2pUiEvent::MessageStatusUpdated {
                    chat_id,
                    msg_id: item.id,
                    status: MessageStatus::Delivered,
                });
            }
            Err(_) => {
                let _ = db.schedule_retry(&item.id, now);
            }
        }
    }
    Ok(())
}
