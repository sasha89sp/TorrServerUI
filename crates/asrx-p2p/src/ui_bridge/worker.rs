use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use iroh::protocol::Router;
use tokio::sync::mpsc;

use crate::error::{P2pError, P2pResult};
use crate::network::{
    generate_session_nonce, AsrxEndpoint, DevicePowerSnapshot, DirectMessageHandler,
    DiscoveryManager, EndpointConfig, EndpointPresetMode, FileSeedRegistry, FileTransferHandler,
    GossipService, IncomingDirectPacket, PolicyDecision, SyncProtocolHandler, SyncStore,
    VersionedPacket, ALPN_DIRECT_MSG, ALPN_FILES, ALPN_GOSSIP, ALPN_SYNC,
};
use crate::ui_bridge::commands::{P2pBridgeHandle, P2pUiCommand, P2pUiEvent, P2pUiSink};
use crate::ui_bridge::worker_dispatch::dispatch_command;
use crate::ui_bridge::worker_ops::handle_message_and_catalog_ops;
use crate::ui_bridge::worker_ops_extra::{
    handle_incoming_packet, handle_maintenance_and_exports,
};
use crate::ui_bridge::worker_rooms::flush_outgoing_queue;
use crate::ui_bridge::worker_state::{parse_endpoint_id, ActiveNetwork, WorkerState};
use crate::ui_bridge::worker_sync::{
    flush_pending_group_messages, subscribe_all_db_rooms, sync_peer_and_topics,
};

pub use crate::ui_bridge::worker_state::P2pWorkerConfig;

/// Spawns the isolated `asrx-p2p` Tokio runtime on a dedicated OS thread (`p2p-worker`).
/// Never blocks the Slint UI thread; all UI updates go through `P2pUiSink::emit`.
pub fn spawn_p2p_worker_thread(
    config: P2pWorkerConfig,
    sink: Arc<dyn P2pUiSink>,
    initial_power: DevicePowerSnapshot,
) -> P2pResult<(P2pBridgeHandle, std::thread::JoinHandle<()>)> {
    let (handle, cmd_rx) = P2pBridgeHandle::new(128);
    let handle_clone = handle.clone();
    let join = std::thread::Builder::new()
        .name("p2p-worker".to_string())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .thread_name("p2p-tokio")
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    sink.emit(P2pUiEvent::Toast {
                        message: format!("Не удалось запустить Tokio runtime P2P: {err}"),
                        is_error: true,
                    });
                    return;
                }
            };
            rt.block_on(run_worker_loop(config, initial_power, sink, cmd_rx, handle_clone));
        })
        .map_err(|e| P2pError::NetworkUnavailable(format!("spawn p2p-worker failed: {e}")))?;

    Ok((handle, join))
}

async fn run_worker_loop(
    config: P2pWorkerConfig,
    initial_power: DevicePowerSnapshot,
    sink: Arc<dyn P2pUiSink>,
    mut cmd_rx: mpsc::Receiver<P2pUiCommand>,
    self_handle: P2pBridgeHandle,
) {
    let (pkt_tx, mut pkt_rx) = mpsc::channel::<(String, String, VersionedPacket)>(256);
    let (peer_evt_tx, mut peer_evt_rx) = mpsc::channel::<(bool, iroh::EndpointId)>(64);
    let mut st = WorkerState::new(config, initial_power, sink);
    st.peer_evt_tx = Some(peer_evt_tx);
    let _ = self_handle;

    // Seed rooms and load initial community-ru chat history immediately (even in Eco-mode).
    st.emit_rooms();
    st.emit_peer_prefs();
    st.emit_total_unread();
    let initial_room = st.active_chat_id.clone();
    let _ = handle_message_and_catalog_ops(&mut st, &initial_room, 80, None).await;

    if matches!(st.cfg.runtime_policy.evaluate(st.power), PolicyDecision::Allow) {
        if let Err(err) = start_network(&mut st, &pkt_tx).await {
            st.sink.emit(P2pUiEvent::Toast {
                message: format!("Ошибка старта P2P: {err}"),
                is_error: true,
            });
        }
    }
    st.emit_status();

    let mut tick = tokio::time::interval(Duration::from_secs(5));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                if matches!(cmd, P2pUiCommand::Shutdown) {
                    stop_network(&mut st).await;
                    st.flush_dbs();
                    st.emit_status();
                    break;
                }
                if let Err(err) = dispatch_command(&mut st, cmd, &pkt_tx).await {
                    st.sink.emit(P2pUiEvent::Toast {
                        message: err.to_string(),
                        is_error: true,
                    });
                }
            }
            Some((source_room, from, pkt)) = pkt_rx.recv() => {
                if let Err(err) = handle_incoming_packet(&mut st, source_room, from, pkt) {
                    st.sink.emit(P2pUiEvent::Toast {
                        message: format!("Пакет отклонён: {err}"),
                        is_error: true,
                    });
                }
            }
            Some((is_up, peer_eid)) = peer_evt_rx.recv() => {
                let peer_key = peer_eid.to_string();
                let changed = if is_up {
                    st.connected_peers.insert(peer_key)
                } else {
                    st.connected_peers.remove(&peer_key)
                };
                if is_up {
                    flush_pending_group_messages(&mut st).await;
                }
                if changed {
                    st.emit_rooms();
                    st.emit_status();
                }
            }
            _ = tick.tick() => {
                if st.net.is_some() {
                    let _ = flush_outgoing_queue(&mut st).await;
                    sync_peer_and_topics(&mut st).await;
                }
                let now_ts = Utc::now().timestamp();
                if st.chat_db.is_some() && now_ts.saturating_sub(st.last_maintenance_ts) >= 900 {
                    st.last_maintenance_ts = now_ts;
                    let _ = handle_maintenance_and_exports(&mut st, now_ts);
                }
            }
            else => {
                stop_network(&mut st).await;
                st.flush_dbs();
                break;
            }
        }
    }
}

pub(crate) async fn start_network(
    st: &mut WorkerState,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
) -> P2pResult<()> {
    if st.net.is_some() {
        return Ok(());
    }
    let identity = st.ensure_identity()?;
    let _ = st.ensure_chat_db()?;
    let session_nonce = generate_session_nonce()?;

    let ep_cfg = if st.cfg.use_local_minimal_preset {
        EndpointConfig::local_minimal()
    } else {
        EndpointConfig {
            preset: EndpointPresetMode::N0Default,
            custom_relay_urls: st.cfg.bootstrap.relays.clone(),
            relay_only: st.cfg.runtime_policy.relay_only,
            manual_peers: Vec::new(),
            connect_timeout_ms: 10_000,
        }
    };

    let endpoint = AsrxEndpoint::bind(identity.to_iroh_secret_key(), ep_cfg).await?;
    let gossip = GossipService::spawn(endpoint.endpoint());
    let discovery = DiscoveryManager::new(endpoint.clone());

    for peer in &st.cfg.bootstrap.peers {
        if let Some(eid) = parse_endpoint_id(&peer.endpoint_id) {
            discovery.add_known_contact(eid, Vec::new(), peer.relay_url.clone());
        }
    }

    let (direct_tx, mut direct_rx) = mpsc::channel::<IncomingDirectPacket>(128);
    st.direct_tx = Some(direct_tx.clone());
    let sync_store = SyncStore::new();
    let file_registry = FileSeedRegistry::new(
        identity.clone(),
        st.cfg.runtime_policy.clone(),
        st.power,
    );

    let router = Router::builder(endpoint.endpoint().clone())
        .accept(
            ALPN_DIRECT_MSG,
            DirectMessageHandler::new(identity.endpoint_id_hex(), session_nonce, direct_tx),
        )
        .accept(
            ALPN_SYNC,
            SyncProtocolHandler::new(sync_store.clone(), session_nonce),
        )
        .accept(ALPN_FILES, FileTransferHandler::new(file_registry.clone()))
        .accept(ALPN_GOSSIP, gossip.protocol_handler())
        .spawn();

    let lan_stop_tx = discovery
        .spawn_lan_multicast_task(identity, Duration::from_secs(15))
        .unwrap_or_else(|_| tokio::sync::watch::channel(true).0);

    let fwd_tx = pkt_tx.clone();
    tokio::spawn(async move {
        while let Some(incoming) = direct_rx.recv().await {
            let _ = fwd_tx
                .send((String::new(), incoming.remote_peer.to_string(), incoming.packet))
                .await;
        }
    });

    st.net = Some(ActiveNetwork {
        endpoint,
        gossip,
        discovery,
        router,
        file_registry,
        sync_store,
        lan_stop_tx,
        topic_senders: HashMap::new(),
        topic_tasks: HashMap::new(),
        session_nonce,
    });
    subscribe_all_db_rooms(st, pkt_tx).await;
    st.emit_rooms();
    st.emit_status();
    Ok(())
}

pub(crate) async fn stop_network(st: &mut WorkerState) {
    let Some(mut net) = st.net.take() else {
        return;
    };
    let _ = net.lan_stop_tx.send(true);
    for (_, task) in net.topic_tasks.drain() {
        task.abort();
    }
    net.topic_senders.clear();
    let _ = net.router.shutdown().await;
    net.endpoint.close().await;
    st.connected_peers.clear();
    st.direct_tx = None;
}

