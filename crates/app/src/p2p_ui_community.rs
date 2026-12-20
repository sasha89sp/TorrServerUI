use std::sync::Arc;

use asrx_p2p::{
    extract_infohash_lossy, P2pUiCommand, RoomType, TorrentCategory, VoteKind,
};
use torrserver_core::extract_infohash_from_magnet;
use torrserver_platform::{get_clipboard_text, pick_any_file, set_clipboard_text};
use torrserver_ui::slint::{ComponentHandle, Model, SharedString};
use torrserver_ui::{MainWindow, P2pState};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn wire_p2p_community_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_select_subtab(move |tab| {
            let active_rid = w
                .upgrade()
                .map(|win| {
                    let ps = win.global::<P2pState>();
                    ps.set_active_subtab(tab);
                    ps.get_active_room_id().to_string()
                })
                .unwrap_or_else(|| "catalog:official".to_string());
            match tab {
                2 => {
                    let target = if active_rid.is_empty() {
                        "catalog:official".to_string()
                    } else {
                        active_rid
                    };
                    let _ = c.p2p.send_cmd(P2pUiCommand::LoadCatalog {
                        room_id: Some(target),
                        category: None,
                        query: String::new(),
                    });
                }
                3 => {
                    let _ = c.p2p.send_cmd(P2pUiCommand::ListBookmarks { query: None });
                }
                _ => {}
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_select_room(move |room_id| {
            let id = room_id.trim().to_string();
            if id.is_empty() {
                return;
            }
            c.p2p.set_current_room(&id);
            let (kind, muted, title) = c
                .p2p
                .ui_cache
                .lock()
                .map(|cache| cache.room_kind_for(&id))
                .unwrap_or_else(|_| (2, false, id.clone()));
            let room_rows = c
                .p2p
                .ui_cache
                .lock()
                .map(|cache| cache.filtered_room_rows(&id))
                .unwrap_or_default();
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_active_room_id(SharedString::from(id.as_str()));
                ps.set_active_room_title(SharedString::from(title));
                ps.set_active_room_kind(kind);
                ps.set_active_room_muted(muted);
                ps.set_typing_banner(SharedString::from(""));
                ps.set_active_room_is_small_private(
                    crate::p2p_ui_family::is_room_small_private(&c, &id),
                );
                ps.set_rooms(torrserver_ui::slint::ModelRc::new(
                    torrserver_ui::slint::VecModel::from(room_rows),
                ));
            }
            if kind == 0 {
                let _ = c.p2p.send_cmd(P2pUiCommand::LoadCatalog {
                    room_id: Some(id),
                    category: None,
                    query: String::new(),
                });
            } else {
                let _ = c.p2p.send_cmd(P2pUiCommand::SelectChat {
                    chat_id: id,
                    limit: 80,
                    before_hlc: None,
                });
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_load_more_messages(move |room_id| {
            let cur_len = w
                .upgrade()
                .map(|win| win.global::<P2pState>().get_messages().row_count())
                .unwrap_or(80);
            let _ = c.p2p.send_cmd(P2pUiCommand::SelectChat {
                chat_id: room_id.to_string(),
                limit: cur_len.saturating_add(80).min(1000),
                before_hlc: None,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_send_message(move |chat_id, text| {
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            let cid = chat_id.to_string();
            let recipient_peer_id = cid
                .strip_prefix("dm:")
                .or_else(|| cid.strip_prefix("direct:"))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let _ = c.p2p.send_cmd(P2pUiCommand::SendMessage {
                chat_id: cid,
                text: trimmed,
                recipient_peer_id,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_edit_message(move |chat_id, msg_id, new_text| {
            let _ = c.p2p.send_cmd(P2pUiCommand::EditMessage {
                msg_id: msg_id.to_string(),
                chat_id: chat_id.to_string(),
                new_content: new_text.to_string(),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_delete_message(move |chat_id, msg_id| {
            let _ = c.p2p.send_cmd(P2pUiCommand::DeleteMessage {
                msg_id: msg_id.to_string(),
                chat_id: chat_id.to_string(),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_pin_message(move |room_id, msg_id, is_pinned| {
            let _ = c.p2p.send_cmd(P2pUiCommand::PinMessage {
                room_id: room_id.to_string(),
                msg_id: msg_id.to_string(),
                is_pinned,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_search_messages(move |query| {
            let q = query.trim().to_string();
            let chat_id = w
                .upgrade()
                .map(|win| win.global::<P2pState>().get_active_room_id().to_string());
            if q.is_empty() {
                if let Some(cid) = chat_id {
                    let _ = c.p2p.send_cmd(P2pUiCommand::SelectChat {
                        chat_id: cid,
                        limit: 80,
                        before_hlc: None,
                    });
                }
            } else {
                let _ = c.p2p.send_cmd(P2pUiCommand::SearchMessages {
                    request_id: 1,
                    chat_id,
                    query: q,
                });
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_join_geo_room(move |country, city| {
            let cc = country.trim().to_string();
            if cc.is_empty() {
                return;
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::JoinGeoRoom {
                country_code: cc,
                city_slug: non_empty_opt(&city),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_join_room_ticket(move |ticket| {
            let t = ticket.trim().to_string();
            if !t.is_empty() {
                let _ = c.p2p.send_cmd(P2pUiCommand::JoinRoom { invite_ticket: t });
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_create_room(move |name, kind_idx| {
            let rid = name.trim().to_string();
            if rid.is_empty() {
                return;
            }
            if rid.starts_with("asrx-contact://") {
                let _ = c.p2p.send_cmd(P2pUiCommand::AddContactTicket { ticket: rid });
                return;
            }
            if rid.starts_with("asrx-invite://") {
                let _ = c.p2p.send_cmd(P2pUiCommand::JoinRoom { invite_ticket: rid });
                return;
            }
            if rid.starts_with("dm:") || rid.starts_with("direct:") {
                c.p2p.set_current_room(&rid);
                let _ = c.p2p.send_cmd(P2pUiCommand::CreateRoom {
                    room_id: rid.clone(),
                    room_type: RoomType::Direct1to1,
                });
                if let Some(win) = w.upgrade() {
                    let ps = win.global::<P2pState>();
                    ps.set_active_room_id(SharedString::from(rid.as_str()));
                    ps.set_active_room_kind(2);
                    ps.set_mobile_show_content(true);
                }
                return;
            }
            let looks_like_peer_id = rid.len() >= 52
                && rid.len() <= 68
                && rid.chars().all(|ch| ch.is_ascii_alphanumeric());
            if looks_like_peer_id {
                let dm_id = format!("dm:{rid}");
                c.p2p.set_current_room(&dm_id);
                let _ = c.p2p.send_cmd(P2pUiCommand::CreateRoom {
                    room_id: dm_id.clone(),
                    room_type: RoomType::Direct1to1,
                });
                if let Some(win) = w.upgrade() {
                    let ps = win.global::<P2pState>();
                    ps.set_active_room_id(SharedString::from(dm_id.as_str()));
                    ps.set_active_room_kind(2);
                    ps.set_mobile_show_content(true);
                }
                return;
            }
            let rt = match kind_idx {
                1 => RoomType::PublicChannel,
                2 => RoomType::CatalogRoom,
                _ => RoomType::PrivateGroup,
            };
            let ui_kind = match kind_idx {
                1 => 3,
                2 => 0,
                _ => 2,
            };
            c.p2p.set_current_room(&rid);
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_active_room_id(SharedString::from(rid.as_str()));
                ps.set_active_room_title(SharedString::from(rid.as_str()));
                ps.set_active_room_kind(ui_kind);
                ps.set_mobile_show_content(true);
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::CreateRoom {
                room_id: rid,
                room_type: rt,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_create_room_invite(move |room_id| {
            let rid = room_id.trim().to_string();
            if !rid.is_empty() {
                let _ = c.p2p.send_cmd(P2pUiCommand::CreateRoomInvite { room_id: rid });
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_leave_room(move |room_id| {
            let _ = c.p2p.send_cmd(P2pUiCommand::LeaveRoom {
                room_id: room_id.to_string(),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_load_catalog(move |room_id, cat_idx, query| {
            let rid = room_id.trim().to_string();
            let scope = if rid.is_empty() {
                Some("catalog:official".to_string())
            } else {
                Some(rid)
            };
            let _ = c.p2p.send_cmd(P2pUiCommand::LoadCatalog {
                room_id: scope,
                category: map_cat_idx(cat_idx),
                query: query.to_string(),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_publish_catalog_item(move |room_id, cat_idx, title, year, tags_raw, desc, magnet, blake3| {
            let tags: Vec<String> = tags_raw
                .split([',', ';'])
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();
            let _ = c.p2p.send_cmd(P2pUiCommand::PublishCatalogItem {
                room_id: if room_id.trim().is_empty() {
                    "catalog:official".to_string()
                } else {
                    room_id.to_string()
                },
                category: map_cat_idx(cat_idx).unwrap_or(TorrentCategory::Other),
                title: title.to_string(),
                version_or_year: year.to_string(),
                tags,
                description: desc.trim().to_string(),
                magnet_uri: non_empty_opt(&magnet),
                file_ticket: None,
                content_blake3: blake3.trim().to_string(),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_vote_catalog_item(move |room_id, item_id, vote_idx| {
            let kind = match vote_idx {
                1 => VoteKind::ReportSpam,
                2 => VoteKind::ReportMalware,
                _ => VoteKind::Approve,
            };
            let _ = c.p2p.send_cmd(P2pUiCommand::VoteCatalogItem {
                room_id: room_id.to_string(),
                item_id: item_id.to_string(),
                kind,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_create_file_ticket(move || {
            let c_bg = Arc::clone(&c);
            c.runtime.spawn_blocking(move || {
                if let Some(path) = pick_any_file() {
                    let _ = c_bg.p2p.send_cmd(P2pUiCommand::CreateFileTicket {
                        path,
                        mandatory_kind: None,
                    });
                }
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_download_by_ticket(move |ticket| {
            let t = ticket.trim().to_string();
            if !t.is_empty() {
                let _ = c.p2p.send_cmd(P2pUiCommand::DownloadByTicket {
                    ticket: t,
                    dest_dir: None,
                });
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_search_bookmarks(move |query| {
            let _ = c.p2p.send_cmd(P2pUiCommand::ListBookmarks {
                query: non_empty_opt(&query),
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_open_magnet_in_downloader(move |magnet| {
            let mag = magnet.trim().to_string();
            let hash = extract_infohash_from_magnet(&mag)
                .or_else(|| extract_infohash_lossy(&mag));
            let Some(h) = hash else {
                show_toast(&c.runtime, &w, "Некорректная magnet-ссылка.");
                return;
            };
            if let Ok(mut backup) = c.engine.backup.lock() {
                backup.record_added(&h, "P2P Сообщество", &mag, "P2P", None);
                let _ = backup.persist(&c.storage.paths.torrserver_dir, c.storage.read_only);
            }
            crate::downloads_series::handle_save_torrent_offline(&c, w.clone(), h);
            show_toast(&c.runtime, &w, "Передано в движок загрузок (librqbit/aria2c).");
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_watch_magnet_in_matrix(move |magnet| {
            let mag = magnet.trim().to_string();
            if mag.is_empty() {
                return;
            }
            crate::torrent_actions::add_magnet_action(&c, w.clone(), mag);
            if let Some(win) = w.upgrade() {
                win.set_active_tab(0);
            }
            show_toast(&c.runtime, &w, "Magnet отправлен в TorrServer MatriX.");
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_copy_p2p_text(move |txt, label| {
            let _ = set_clipboard_text(txt.as_str());
            show_toast(&c.runtime, &w, format!("Скопировано: {label}"));
        });
    }

    {
        p.on_read_clipboard_text(move || {
            SharedString::from(get_clipboard_text().unwrap_or_default())
        });
    }
}

pub(crate) fn non_empty_opt(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn map_cat_idx(idx: i32) -> Option<TorrentCategory> {
    match idx {
        1 => Some(TorrentCategory::Movie),
        2 => Some(TorrentCategory::Music),
        3 => Some(TorrentCategory::Software),
        4 => Some(TorrentCategory::Game),
        5 => Some(TorrentCategory::Book),
        _ => None,
    }
}
