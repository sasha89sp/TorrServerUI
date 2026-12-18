//! Handlers for local peer preferences (`petname`, `WoT`, `ignored`), room mute/unread,
//! profile nickname broadcasts (`ProfileUpdatePacket`), and cross-section FTS5 global search.

use chrono::Utc;

use crate::error::{P2pError, P2pResult};
use crate::network::{PacketBody, ProfileUpdatePacket, VersionedPacket};
use crate::storage::{HistoryStore, PeerPrefRecord};
use crate::ui_bridge::commands::{GlobalSearchHit, GlobalSearchKind, P2pUiEvent};
use crate::ui_bridge::worker_state::WorkerState;

pub(crate) const PROFILE_DISPLAY_NAME_KEY: &str = "display_name";

pub(crate) async fn handle_update_display_name(
    st: &mut WorkerState,
    raw_name: String,
) -> P2pResult<()> {
    let clean: String = raw_name.trim().chars().take(40).collect();
    if clean.is_empty() {
        return Err(P2pError::InvalidInput("Ник не может быть пустым".into()));
    }
    let db = st.ensure_chat_db()?;
    db.set_local_profile_value(PROFILE_DISPLAY_NAME_KEY, &clean)?;
    st.local_display_name = clean.clone();
    st.sink.emit(P2pUiEvent::ProfileUpdated {
        display_name: clean.clone(),
    });
    st.emit_status();

    if let (Some(net), Some(id)) = (&st.net, &st.identity) {
        let sender_id = id.endpoint_id_hex();
        let hlc = st.clock.now();
        let sig = id.sign_bytes(format!("profile:{sender_id}:{clean}").as_bytes());
        let pkt = VersionedPacket::new(
            net.session_nonce,
            PacketBody::ProfileUpdate(ProfileUpdatePacket {
                sender_id,
                display_name: clean,
                hlc_timestamp: hlc,
                signature: sig,
            }),
        );
        for sender in net.topic_senders.values() {
            let _ = net.gossip.broadcast_packet(sender, &pkt).await;
        }
    }
    Ok(())
}

pub(crate) fn handle_set_peer_pref(
    st: &mut WorkerState,
    peer_id: String,
    petname: String,
    wot_trusted: bool,
    ignored: bool,
) -> P2pResult<()> {
    let pid = peer_id.trim();
    if pid.is_empty() {
        return Err(P2pError::InvalidInput("Пустой EndpointId пира".into()));
    }
    let db = st.ensure_chat_db()?;
    let existing = db.get_peer_pref(pid)?.unwrap_or_else(|| PeerPrefRecord {
        peer_id: pid.to_string(),
        ..PeerPrefRecord::default()
    });
    let updated = PeerPrefRecord {
        peer_id: pid.to_string(),
        display_name: existing.display_name,
        petname: petname.trim().chars().take(40).collect(),
        wot_trusted,
        ignored,
        updated_at: Utc::now().timestamp(),
    };
    db.upsert_peer_pref(&updated)?;
    let now_ts = Utc::now().timestamp();
    if wot_trusted && !ignored {
        st.trust_graph
            .add_direct_contact(pid, now_ts.saturating_sub(30 * 86_400));
    }
    st.emit_peer_prefs();
    Ok(())
}

pub(crate) fn handle_set_room_muted(
    st: &mut WorkerState,
    room_id: String,
    muted: bool,
) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    db.set_room_muted(room_id.trim(), muted)?;
    st.emit_rooms();
    st.emit_total_unread();
    Ok(())
}

pub(crate) fn handle_mark_room_read(st: &mut WorkerState, room_id: String) -> P2pResult<()> {
    let db = st.ensure_chat_db()?;
    db.mark_room_read(room_id.trim())?;
    st.emit_rooms();
    st.emit_total_unread();
    Ok(())
}

pub(crate) fn handle_global_search(
    st: &mut WorkerState,
    request_id: u64,
    query: String,
) -> P2pResult<()> {
    let q = query.trim();
    if q.is_empty() {
        st.sink.emit(P2pUiEvent::GlobalSearchResults {
            request_id,
            items: Vec::new(),
        });
        return Ok(());
    }
    let db = st.ensure_chat_db()?;
    let mut hits = Vec::new();

    if let Ok(cats) = db.search_catalog_fts(None, None, q, 20) {
        for c in cats {
            hits.push(GlobalSearchHit {
                kind: GlobalSearchKind::Catalog,
                room_id: c.room_id,
                item_id: c.id,
                title: c.title,
                subtitle: format!("Каталог • {}", c.version_or_year),
            });
        }
    }
    if let Ok(msgs) = db.search_messages_fts(None, q, 25) {
        for m in msgs {
            let preview: String = m.content.chars().take(90).collect();
            hits.push(GlobalSearchHit {
                kind: GlobalSearchKind::Message,
                room_id: m.chat_id.clone(),
                item_id: m.id,
                title: m.chat_id,
                subtitle: preview,
            });
        }
    }
    if let Ok(bms) = db.list_bookmarks(Some(q), 15) {
        for b in bms {
            hits.push(GlobalSearchHit {
                kind: GlobalSearchKind::Bookmark,
                room_id: b.source_chat_id,
                item_id: b.id,
                title: b.title,
                subtitle: "Закладка".to_string(),
            });
        }
    }

    st.sink.emit(P2pUiEvent::GlobalSearchResults {
        request_id,
        items: hits,
    });
    Ok(())
}
