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
    DEFAULT_FILE_CHUNK_SIZE,
};
use crate::storage::{clear_evictable_blobs_safe, ExportService};
use crate::ui_bridge::commands::{P2pBridgeHandle, P2pUiCommand, P2pUiEvent, P2pUiSink};
use crate::ui_bridge::worker_ops::{
    handle_edit_or_delete, handle_message_and_catalog_ops, handle_pin_message,
    handle_publish_catalog, handle_send_message, handle_vote_catalog,
};
use crate::ui_bridge::worker_ops_extra::{
    handle_identity_export, handle_identity_import, handle_important_backup,
    handle_incoming_packet, handle_maintenance_and_exports, handle_search_and_bookmarks,
    handle_search_offline_index,
};
use crate::ui_bridge::worker_rooms::{
    create_room, download_by_ticket, flush_outgoing_queue, join_geo_room, join_invite_room,
    kick_peer, leave_room,
};
use crate::ui_bridge::worker_state::{parse_endpoint_id, ActiveNetwork, WorkerState};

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
    let (pkt_tx, mut pkt_rx) = mpsc::channel::<(String, VersionedPacket)>(256);
    let mut st = WorkerState::new(config, initial_power, sink);
    let _ = self_handle;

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
            Some((from, pkt)) = pkt_rx.recv() => {
                if let Err(err) = handle_incoming_packet(&mut st, from, pkt) {
                    st.sink.emit(P2pUiEvent::Toast {
                        message: format!("Пакет отклонён: {err}"),
                        is_error: true,
                    });
                }
            }
            _ = tick.tick() => {
                if st.net.is_some() {
                    let _ = flush_outgoing_queue(&mut st).await;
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

async fn start_network(
    st: &mut WorkerState,
    pkt_tx: &mpsc::Sender<(String, VersionedPacket)>,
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
                .send((incoming.remote_peer.to_string(), incoming.packet))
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
    st.emit_rooms();
    st.emit_status();
    Ok(())
}

async fn stop_network(st: &mut WorkerState) {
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

async fn sync_network_policy(
    st: &mut WorkerState,
    pkt_tx: &mpsc::Sender<(String, VersionedPacket)>,
) -> P2pResult<()> {
    let allow = matches!(st.cfg.runtime_policy.evaluate(st.power), PolicyDecision::Allow);
    if allow && st.net.is_none() {
        start_network(st, pkt_tx).await?;
    } else if !allow && st.net.is_some() {
        stop_network(st).await;
    } else if let Some(net) = &st.net {
        net.file_registry
            .update_policy(st.cfg.runtime_policy.clone());
        net.file_registry.update_power(st.power);
    }
    st.emit_status();
    Ok(())
}

async fn dispatch_command(
    st: &mut WorkerState,
    cmd: P2pUiCommand,
    pkt_tx: &mpsc::Sender<(String, VersionedPacket)>,
) -> P2pResult<()> {
    match cmd {
        P2pUiCommand::SetEnabled(enabled) => {
            st.cfg.runtime_policy.enabled = enabled;
            sync_network_policy(st, pkt_tx).await?;
        }
        P2pUiCommand::SetRelayOnly(relay_only) => {
            let changed = st.cfg.runtime_policy.relay_only != relay_only;
            st.cfg.runtime_policy.relay_only = relay_only;
            if changed && st.net.is_some() {
                stop_network(st).await;
                sync_network_policy(st, pkt_tx).await?;
            } else {
                st.emit_status();
            }
        }
        P2pUiCommand::UpdateRelays(relays) => {
            st.cfg.bootstrap.relays = relays;
            if st.net.is_some() {
                stop_network(st).await;
                sync_network_policy(st, pkt_tx).await?;
            } else {
                st.emit_status();
            }
        }
        P2pUiCommand::UpdateRetentionPolicy(pol) => {
            st.cfg.retention_policy = pol;
            handle_maintenance_and_exports(st, Utc::now().timestamp())?;
        }
        P2pUiCommand::UpdatePowerState(power) => {
            st.power = power;
            sync_network_policy(st, pkt_tx).await?;
        }
        P2pUiCommand::SelectChat {
            chat_id,
            limit,
            before_hlc,
        } => {
            handle_message_and_catalog_ops(st, &chat_id, limit, before_hlc).await?;
        }
        P2pUiCommand::SendMessage {
            chat_id,
            text,
            recipient_peer_id,
        } => {
            handle_send_message(st, chat_id, text, recipient_peer_id).await?;
        }
        P2pUiCommand::EditMessage {
            msg_id,
            chat_id,
            new_content,
        } => {
            handle_edit_or_delete(st, msg_id, chat_id, Some(new_content)).await?;
        }
        P2pUiCommand::DeleteMessage { msg_id, chat_id } => {
            handle_edit_or_delete(st, msg_id, chat_id, None).await?;
        }
        P2pUiCommand::PinMessage {
            room_id,
            msg_id,
            is_pinned,
        } => {
            handle_pin_message(st, room_id, msg_id, is_pinned).await?;
        }
        P2pUiCommand::PublishCatalogItem {
            room_id,
            category,
            title,
            version_or_year,
            tags,
            description,
            magnet_uri,
            file_ticket,
            content_blake3,
        } => {
            handle_publish_catalog(
                st,
                room_id,
                category,
                title,
                version_or_year,
                tags,
                description,
                magnet_uri,
                file_ticket,
                content_blake3,
            )
            .await?;
        }
        P2pUiCommand::VoteCatalogItem {
            room_id,
            item_id,
            kind,
        } => {
            handle_vote_catalog(st, room_id, item_id, kind).await?;
        }
        P2pUiCommand::LoadCatalog {
            room_id,
            category,
            query,
        } => {
            let db = st.ensure_chat_db()?;
            let items = db.search_catalog_fts(room_id.as_deref(), category, &query, 150)?;
            st.sink.emit(P2pUiEvent::CatalogUpdated { items });
        }
        P2pUiCommand::SearchMessages {
            request_id,
            chat_id,
            query,
        } => {
            handle_search_and_bookmarks(st, request_id, chat_id, query)?;
        }
        P2pUiCommand::SearchOfflineIndex { request_id, query } => {
            handle_search_offline_index(st, request_id, query)?;
        }
        P2pUiCommand::JoinGeoRoom {
            country_code,
            city_slug,
        } => {
            join_geo_room(st, &country_code, city_slug.as_deref(), pkt_tx).await?;
        }
        P2pUiCommand::JoinRoom { invite_ticket } => {
            join_invite_room(st, &invite_ticket, pkt_tx).await?;
        }
        P2pUiCommand::CreateRoom { room_id, room_type } => {
            create_room(st, &room_id, room_type, pkt_tx).await?;
        }
        P2pUiCommand::LeaveRoom { room_id } => {
            leave_room(st, &room_id);
        }
        P2pUiCommand::KickPeer {
            room_id,
            target_peer_id,
            reason,
        } => {
            kick_peer(st, &room_id, &target_peer_id, &reason).await?;
        }
        P2pUiCommand::CreateFileTicket {
            path,
            mandatory_kind,
        } => {
            let ticket_str = {
                let Some(net) = &st.net else {
                    return Err(P2pError::PolicyBlocked(
                        "Включите P2P-сообщество перед созданием FileTicket".into(),
                    ));
                };
                let t = net.file_registry.register_file(
                    &path,
                    crate::network::DEFAULT_FILE_CHUNK_SIZE,
                    mandatory_kind,
                    None,
                )?;
                (t.encode_string()?, t.file_blake3, t.file_name)
            };
            st.sink.emit(P2pUiEvent::FileTicketCreated {
                ticket: ticket_str.0,
                file_blake3: ticket_str.1,
                file_name: ticket_str.2,
            });
        }
        P2pUiCommand::DownloadByTicket { ticket, dest_dir } => {
            download_by_ticket(st, &ticket, dest_dir).await?;
        }
        P2pUiCommand::RequestFile {
            hash,
            seeder_peer: _,
            dest_path,
        } => {
            let p = dest_path.unwrap_or_else(|| st.cfg.paths.blobs_dir.join(format!("{hash}.bin")));
            st.sink.emit(P2pUiEvent::Toast {
                message: format!("Файл {hash} готов к докачке по билету в {}", p.display()),
                is_error: false,
            });
        }
        P2pUiCommand::ListBookmarks { query } => {
            let db = st.ensure_chat_db()?;
            let items = db.list_bookmarks(query.as_deref(), 200)?;
            st.sink.emit(P2pUiEvent::BookmarksUpdated(items));
        }
        P2pUiCommand::ExportIdentity {
            mode,
            out_path,
            passphrase,
        } => {
            handle_identity_export(st, mode, out_path, passphrase)?;
        }
        P2pUiCommand::ImportIdentity { source, passphrase } => {
            handle_identity_import(st, source, passphrase)?;
            if st.net.is_some() {
                stop_network(st).await;
                sync_network_policy(st, pkt_tx).await?;
            }
        }
        P2pUiCommand::RunMaintenanceNow => {
            handle_maintenance_and_exports(st, Utc::now().timestamp())?;
            let db = st.ensure_chat_db()?;
            let _ = clear_evictable_blobs_safe(
                Some(&db),
                &st.cfg.paths.blobs_dir,
                &st.untouchable,
            );
        }
        P2pUiCommand::ExportHistoryJsonl {
            chat_id,
            out_path,
            prune_after,
        } => {
            let db = st.ensure_chat_db()?;
            let n = db.export_history_jsonl(chat_id.as_deref(), &out_path, prune_after)?;
            st.sink.emit(P2pUiEvent::Toast {
                message: format!("Экспортировано {n} сообщений в {}", out_path.display()),
                is_error: false,
            });
        }
        P2pUiCommand::RunImportantBackup => {
            handle_important_backup(st)?;
        }
        P2pUiCommand::ResolveDeviceConflictRegenerate => {
            let mk = st.ensure_master_key()?;
            let fresh = crate::network::IdentityVault::generate_unique_device(Utc::now().timestamp())?;
            fresh.save_to_disk(&st.cfg.paths.device_identity, None, Some(&mk))?;
            st.identity = Some(fresh);
            stop_network(st).await;
            sync_network_policy(st, pkt_tx).await?;
        }
        P2pUiCommand::ApplyAppUpdate | P2pUiCommand::Shutdown => {}
    }
    Ok(())
}

