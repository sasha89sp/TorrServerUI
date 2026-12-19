use std::collections::HashSet;

use iroh::{EndpointAddr, EndpointId};
use rusqlite::params;
use tokio::sync::mpsc;

use crate::hlc::HlcTimestamp;
use crate::network::{
    run_group_anti_entropy_round, MessagePacket, NetRoomType, PacketBody, VersionedPacket,
};
use crate::storage::HistoryStore;
use crate::types::{MessageStatus, RoomType};
use crate::ui_bridge::commands::P2pUiEvent;
use crate::ui_bridge::worker_ops_extra::{handle_incoming_packet, update_message_status};
use crate::ui_bridge::worker_rooms::subscribe_topic_and_spawn;
use crate::ui_bridge::worker_state::{parse_endpoint_id, WorkerState};

/// Subscribes `iroh-gossip` to every room persisted in `chat.db` (including default `community-ru`
/// and `catalog:official`) and warms `SyncStore` with recent local messages for Anti-Entropy catch-up.
pub(crate) async fn subscribe_all_db_rooms(
    st: &mut WorkerState,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
) {
    let Ok(db) = st.ensure_chat_db() else {
        return;
    };
    let mut rooms: Vec<(String, RoomType)> = Vec::new();
    if let Ok(conn) = db.lock_conn() {
        if let Ok(mut stmt) = conn.prepare("SELECT room_id, room_type FROM rooms") {
            if let Ok(mut rows) = stmt.query([]) {
                while let Ok(Some(r)) = rows.next() {
                    let rid: String = r.get(0).unwrap_or_default();
                    let rt = RoomType::from_str_lossy(&r.get::<_, String>(1).unwrap_or_default());
                    if !rid.is_empty() {
                        rooms.push((rid, rt));
                    }
                }
            }
        }
    }

    let bootstrap_eids = collect_known_peer_ids(st);
    for (room_id, rtype) in &rooms {
        if *rtype == RoomType::Direct1to1
            || room_id.starts_with("dm:")
            || room_id.starts_with("direct:")
        {
            if let Some(peer_raw) = room_id
                .strip_prefix("dm:")
                .or_else(|| room_id.strip_prefix("direct:"))
                .map(str::trim)
            {
                if let (Some(net), Some(eid)) = (&st.net, parse_endpoint_id(peer_raw)) {
                    net.discovery.add_known_contact(eid, Vec::new(), None);
                }
            }
            continue;
        }
        let _ = subscribe_topic_and_spawn(
            st,
            room_id,
            NetRoomType::from(*rtype),
            bootstrap_eids.clone(),
            pkt_tx,
        )
        .await;
    }

    // Warm SyncStore with recent persisted messages so connecting peers receive missed history.
    let Some(net) = &st.net else {
        return;
    };
    let Some(id) = &st.identity else {
        return;
    };
    let sync_store = net.sync_store.clone();
    let nonce = net.session_nonce;
    for (room_id, _) in rooms {
        let Ok(msgs) = db.list_messages(&room_id, 80, None) else {
            continue;
        };
        for m in msgs {
            if m.is_deleted {
                continue;
            }
            let Ok(hlc) = HlcTimestamp::parse(&m.hlc) else {
                continue;
            };
            let sign_bytes =
                format!("msg:{}:{}:{}:{}", m.id, m.chat_id, m.sender_id, m.content).into_bytes();
            let pkt = VersionedPacket::new(
                nonce,
                PacketBody::Message(MessagePacket {
                    id: m.id.clone(),
                    chat_id: m.chat_id,
                    sender_id: m.sender_id,
                    hlc_timestamp: hlc.clone(),
                    key_epoch: 1,
                    content: m.content,
                    pow_nonce: None,
                    signature: id.sign_bytes(&sign_bytes),
                    attachments_meta: Vec::new(),
                }),
            );
            let _ = sync_store.record_packet(&room_id, &m.id, hlc, pkt);
        }
    }
}

/// Flushes local `Pending` group/channel messages over `iroh-gossip` once >= 1 peer is connected.
pub(crate) async fn flush_pending_group_messages(st: &mut WorkerState) {
    if st.connected_peers.is_empty() {
        return;
    }
    let Some(db) = st.chat_db.clone() else {
        return;
    };
    let Some(id) = st.identity.clone() else {
        return;
    };
    let Some(net) = &st.net else {
        return;
    };

    let mut pending: Vec<(String, String, String, String, String)> = Vec::new();
    if let Ok(conn) = db.lock_conn() {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, chat_id, sender_id, hlc, content
             FROM messages
             WHERE status = ?1 AND is_deleted = 0
               AND chat_id NOT LIKE 'dm:%' AND chat_id NOT LIKE 'direct:%'
             ORDER BY hlc ASC LIMIT 40",
        ) {
            if let Ok(mut rows) = stmt.query(params![MessageStatus::Pending.as_str()]) {
                while let Ok(Some(r)) = rows.next() {
                    pending.push((
                        r.get(0).unwrap_or_default(),
                        r.get(1).unwrap_or_default(),
                        r.get(2).unwrap_or_default(),
                        r.get(3).unwrap_or_default(),
                        r.get(4).unwrap_or_default(),
                    ));
                }
            }
        }
    }
    if pending.is_empty() {
        return;
    }

    for (msg_id, chat_id, sender_id, hlc_str, content) in pending {
        let Some(sender) = net.topic_senders.get(&chat_id) else {
            continue;
        };
        let Ok(hlc) = HlcTimestamp::parse(&hlc_str) else {
            continue;
        };
        let sign_bytes =
            format!("msg:{msg_id}:{chat_id}:{sender_id}:{content}").into_bytes();
        let pkt = VersionedPacket::new(
            net.session_nonce,
            PacketBody::Message(MessagePacket {
                id: msg_id.clone(),
                chat_id: chat_id.clone(),
                sender_id,
                hlc_timestamp: hlc.clone(),
                key_epoch: 1,
                content,
                pow_nonce: None,
                signature: id.sign_bytes(&sign_bytes),
                attachments_meta: Vec::new(),
            }),
        );
        let _ = net.sync_store.record_packet(&chat_id, &msg_id, hlc, pkt.clone());
        if net.gossip.broadcast_packet(sender, &pkt).await.is_ok() {
            update_message_status(&db, &msg_id, MessageStatus::Sent);
            st.sink.emit(P2pUiEvent::MessageStatusUpdated {
                chat_id,
                msg_id,
                status: MessageStatus::Sent,
            });
        }
    }
}

/// Grafts LAN-discovered peers into active topics and runs Anti-Entropy catch-up rounds.
pub(crate) async fn sync_peer_and_topics(st: &mut WorkerState) {
    let (lan_peers, gossip) = {
        let Some(net) = &st.net else {
            return;
        };
        (net.discovery.list_lan_peers(), net.gossip.clone())
    };
    let mut newly_added_eids: Vec<EndpointId> = Vec::new();
    let mut online_neighbors: Vec<EndpointAddr> = Vec::new();
    let mut seen_addr_ids: HashSet<EndpointId> = HashSet::new();

    for p in &lan_peers {
        if st.connected_peers.insert(p.endpoint_id.to_string()) {
            newly_added_eids.push(p.endpoint_id);
        }
        if seen_addr_ids.insert(p.endpoint_id) {
            online_neighbors.push(p.to_endpoint_addr());
        }
    }
    for peer_str in &st.connected_peers {
        if let Some(eid) = parse_endpoint_id(peer_str) {
            if seen_addr_ids.insert(eid) {
                online_neighbors.push(EndpointAddr::new(eid));
            }
        }
    }

    if !newly_added_eids.is_empty() {
        for topic_id in gossip.active_topics() {
            let _ = gossip.join_peers(topic_id, newly_added_eids.clone()).await;
        }
        st.emit_rooms();
        st.emit_status();
    }

    if online_neighbors.is_empty() {
        return;
    }

    flush_pending_group_messages(st).await;

    let (endpoint, sync_store, nonce, active_rooms) = {
        let Some(net) = &st.net else {
            return;
        };
        let mut rooms: Vec<String> = vec![
            "community-ru".to_string(),
            st.active_chat_id.clone(),
            "catalog:official".to_string(),
        ];
        for r in net.topic_senders.keys() {
            if !rooms.iter().any(|x| x == r) {
                rooms.push(r.clone());
            }
        }
        rooms.truncate(6);
        (
            net.endpoint.clone(),
            net.sync_store.clone(),
            net.session_nonce,
            rooms,
        )
    };

    for room_id in active_rooms {
        if let Ok(packets) = run_group_anti_entropy_round(
            &endpoint,
            &sync_store,
            &online_neighbors,
            nonce,
            &room_id,
            None,
            100,
        )
        .await
        {
            for pkt in packets {
                let _ = handle_incoming_packet(st, room_id.clone(), "sync".to_string(), pkt);
            }
        }
    }
}

fn collect_known_peer_ids(st: &WorkerState) -> Vec<EndpointId> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in &st.cfg.bootstrap.peers {
        if let Some(eid) = parse_endpoint_id(&p.endpoint_id) {
            if seen.insert(eid) {
                out.push(eid);
            }
        }
    }
    if let Some(net) = &st.net {
        for p in net.discovery.list_lan_peers() {
            if seen.insert(p.endpoint_id) {
                out.push(p.endpoint_id);
            }
        }
    }
    for raw in &st.connected_peers {
        if let Some(eid) = parse_endpoint_id(raw) {
            if seen.insert(eid) {
                out.push(eid);
            }
        }
    }
    out
}
