use chrono::Utc;
use tokio::sync::mpsc;

use crate::error::{P2pError, P2pResult};
use crate::network::{PolicyDecision, VersionedPacket};
use crate::storage::{clear_evictable_blobs_safe, ExportService, HistoryStore};
use crate::ui_bridge::commands::{P2pUiCommand, P2pUiEvent};
use crate::ui_bridge::worker::{start_network, stop_network};
use crate::ui_bridge::worker_family::{
    handle_add_contact_ticket, handle_create_contact_ticket, handle_send_typing,
    handle_send_voice_note, send_dm_read_ack,
};
use crate::ui_bridge::worker_ops::{
    handle_edit_or_delete, handle_message_and_catalog_ops, handle_pin_message,
    handle_publish_catalog, handle_send_message, handle_vote_catalog,
};
use crate::ui_bridge::worker_identity::{
    handle_identity_export, handle_identity_import, handle_search_and_bookmarks,
    handle_search_offline_index,
};
use crate::ui_bridge::worker_ops_extra::{
    handle_important_backup, handle_maintenance_and_exports,
};
use crate::ui_bridge::worker_prefs::{
    handle_global_search, handle_mark_room_read, handle_set_peer_pref, handle_set_room_muted,
    handle_update_display_name,
};
use crate::ui_bridge::worker_rooms::{
    create_room, create_room_invite, download_by_ticket, join_geo_room, join_invite_room,
    kick_peer, leave_room,
};
use crate::ui_bridge::worker_state::WorkerState;

pub(crate) async fn sync_network_policy(
    st: &mut WorkerState,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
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

pub(crate) async fn dispatch_command(
    st: &mut WorkerState,
    cmd: P2pUiCommand,
    pkt_tx: &mpsc::Sender<(String, String, VersionedPacket)>,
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
            let is_initial = before_hlc.is_none();
            if is_initial {
                if let Ok(db) = st.ensure_chat_db() {
                    let _ = db.mark_room_read(&chat_id);
                }
            }
            handle_message_and_catalog_ops(st, &chat_id, limit, before_hlc).await?;
            if is_initial {
                send_dm_read_ack(st, &chat_id).await;
            }
            st.emit_rooms();
            st.emit_total_unread();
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
            if let Some(rid) = room_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                st.active_chat_id = rid.to_string();
                if category.is_none() && query.trim().is_empty() {
                    crate::ui_bridge::worker_security::send_room_sync_request(st, rid);
                }
            }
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
        P2pUiCommand::CreateRoomInvite { room_id } => {
            create_room_invite(st, &room_id)?;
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
            let fresh =
                crate::network::IdentityVault::generate_unique_device(Utc::now().timestamp())?;
            fresh.save_to_disk(&st.cfg.paths.device_identity, None, Some(&mk))?;
            st.identity = Some(fresh);
            stop_network(st).await;
            sync_network_policy(st, pkt_tx).await?;
        }
        P2pUiCommand::UpdateDisplayName { display_name } => {
            handle_update_display_name(st, display_name).await?;
        }
        P2pUiCommand::SetPeerPref {
            peer_id,
            petname,
            wot_trusted,
            ignored,
        } => {
            handle_set_peer_pref(st, peer_id, petname, wot_trusted, ignored)?;
        }
        P2pUiCommand::ListPeerPrefs => {
            st.emit_peer_prefs();
        }
        P2pUiCommand::SetRoomMuted { room_id, muted } => {
            handle_set_room_muted(st, room_id, muted)?;
        }
        P2pUiCommand::MarkRoomRead { room_id } => {
            handle_mark_room_read(st, room_id)?;
        }
        P2pUiCommand::GlobalSearch { request_id, query } => {
            handle_global_search(st, request_id, query)?;
        }
        P2pUiCommand::CreateContactTicket => {
            handle_create_contact_ticket(st)?;
        }
        P2pUiCommand::AddContactTicket { ticket } => {
            handle_add_contact_ticket(st, &ticket)?;
        }
        P2pUiCommand::SendTyping { chat_id, is_typing } => {
            handle_send_typing(st, chat_id, is_typing).await?;
        }
        P2pUiCommand::SendVoiceNote {
            chat_id,
            file_path,
            duration_secs,
        } => {
            handle_send_voice_note(st, chat_id, file_path, duration_secs).await?;
        }
        P2pUiCommand::SetChatExtrasEnabled {
            typing_enabled,
            voice_enabled,
        } => {
            st.typing_enabled = typing_enabled;
            st.voice_enabled = voice_enabled;
        }
        P2pUiCommand::ApplyAppUpdate | P2pUiCommand::Shutdown => {}
    }
    Ok(())
}
