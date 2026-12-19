//! UI-side cache and Slint callbacks for the unified 4-zone «Сообщество» workspace:
//! room filter chips, peer mini-card (`Petname`, `WoT`, `Игнор`), room mute, profile nick,
//! global FTS5 search, catalog sorting, and malware warning reveal.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use asrx_p2p::{
    CatalogItem, P2pUiCommand, PeerPrefRecord, RoomType, RoomViewItem,
};
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, P2pCatalogRow, P2pPeerRow, P2pRoomRow, P2pState};

use crate::p2p_ui_mappers::{map_catalog_row, map_room_row};
use crate::viewmodel::AppController;

#[derive(Default)]
pub(crate) struct P2pUiCache {
    pub rooms: Vec<RoomViewItem>,
    pub room_filter_kind: i32,
    pub room_filter_text: String,
    pub peer_prefs: HashMap<String, PeerPrefRecord>,
    pub catalog_items: Vec<CatalogItem>,
    pub catalog_sort_index: i32,
    pub revealed_malware: HashSet<String>,
    pub online_peers_count: i32,
    /// `msg_id -> emoji -> set of sender_ids`
    pub reactions: HashMap<String, HashMap<String, HashSet<String>>>,
}

impl P2pUiCache {
    pub fn record_reaction(&mut self, msg_id: &str, sender_id: &str, emoji: &str) {
        let by_emoji = self.reactions.entry(msg_id.to_string()).or_default();
        let senders = by_emoji.entry(emoji.to_string()).or_default();
        if !senders.insert(sender_id.to_string()) {
            senders.remove(sender_id);
        }
        if senders.is_empty() {
            by_emoji.remove(emoji);
        }
    }

    pub fn format_reactions(&self, msg_id: &str) -> String {
        let Some(by_emoji) = self.reactions.get(msg_id) else {
            return String::new();
        };
        let order = ["👍", "❤️", "😂", "🔥"];
        let mut parts = Vec::new();
        for em in order {
            if let Some(set) = by_emoji.get(em) {
                if !set.is_empty() {
                    parts.push(format!("{em} {}", set.len()));
                }
            }
        }
        for (em, set) in by_emoji {
            if !order.contains(&em.as_str()) && !set.is_empty() {
                parts.push(format!("{em} {}", set.len()));
            }
        }
        parts.join("  ")
    }

    pub fn author_label(&self, peer_id: &str) -> String {
        if let Some(pref) = self.peer_prefs.get(peer_id) {
            return pref.effective_label();
        }
        peer_id.chars().take(10).collect()
    }

    pub fn wot_badge(&self, peer_id: &str) -> i32 {
        match self.peer_prefs.get(peer_id) {
            Some(p) if p.ignored => 2,
            Some(p) if p.wot_trusted => 1,
            _ => 0,
        }
    }

    pub fn room_kind_for(&self, room_id: &str) -> (i32, bool, String) {
        if let Some(r) = self.rooms.iter().find(|x| x.room_id == room_id) {
            let ui_kind = if r.group_kind == 0 {
                0
            } else if r.group_kind == 1 {
                1
            } else if r.room_type == RoomType::PublicChannel {
                3
            } else {
                2
            };
            (ui_kind, r.muted, r.display_name.clone())
        } else if room_id.starts_with("catalog:") {
            (0, false, room_id.to_string())
        } else if room_id.starts_with("geo:") || room_id.starts_with("country:") {
            (1, false, room_id.to_string())
        } else {
            (2, false, room_id.to_string())
        }
    }

    pub fn filtered_room_rows(&self, active_id: &str) -> Vec<P2pRoomRow> {
        let q = self.room_filter_text.trim().to_ascii_lowercase();
        let online = self.online_peers_count > 0;
        self.rooms
            .iter()
            .filter(|r| {
                let kind_ok = match self.room_filter_kind {
                    1 => r.group_kind == 2,
                    2 => r.group_kind == 1,
                    3 => r.group_kind == 0,
                    _ => true,
                };
                let text_ok = q.is_empty()
                    || r.display_name.to_ascii_lowercase().contains(&q)
                    || r.room_id.to_ascii_lowercase().contains(&q);
                kind_ok && text_ok
            })
            .map(|r| map_room_row(r.clone(), active_id, online))
            .collect()
    }

    pub fn sorted_catalog_rows(&self) -> Vec<P2pCatalogRow> {
        let mut list = self.catalog_items.clone();
        match self.catalog_sort_index {
            2 => {
                list.retain(|c| c.is_hidden || c.malware_score > 1.5);
            }
            1 => {
                // Keep newest-first order returned by SQLite query.
            }
            _ => {
                list.sort_by(|a, b| {
                    let sa = a.approve_score - a.spam_score - a.malware_score;
                    let sb = b.approve_score - b.spam_score - b.malware_score;
                    sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
                });
            }
        }
        list.into_iter()
            .map(|c| {
                let revealed = self.revealed_malware.contains(&c.id);
                let author = self.author_label(&c.room_id);
                map_catalog_row(c, &author, revealed)
            })
            .collect()
    }

    pub fn peer_rows(&self) -> Vec<P2pPeerRow> {
        let mut list: Vec<PeerPrefRecord> = self.peer_prefs.values().cloned().collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        list.into_iter()
            .map(|rec| {
                let short: String = rec.peer_id.chars().take(10).collect();
                let label = rec.effective_label();
                P2pPeerRow {
                    peer_id: SharedString::from(rec.peer_id),
                    short_id: SharedString::from(short),
                    display_name: SharedString::from(rec.display_name),
                    petname: SharedString::from(rec.petname),
                    label: SharedString::from(label),
                    wot_trusted: rec.wot_trusted,
                    ignored: rec.ignored,
                    online: false,
                }
            })
            .collect()
    }
}

pub fn wire_p2p_prefs_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_update_display_name(move |name| {
            let clean = name.trim().to_string();
            if clean.is_empty() {
                return;
            }
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>()
                    .set_display_name(SharedString::from(clean.as_str()));
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::UpdateDisplayName {
                display_name: clean,
            });
        });
    }

    {
        let w = ui.as_weak();
        p.on_dismiss_first_run_banner(move || {
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_first_run_banner_dismissed(true);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_open_drawer(move |tab| {
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_drawer_tab(tab);
                ps.set_drawer_open(true);
            }
            if tab == 3 {
                let _ = c.p2p.send_cmd(P2pUiCommand::ListPeerPrefs);
            }
        });
    }

    {
        let w = ui.as_weak();
        p.on_close_drawer(move || {
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_drawer_open(false);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_set_room_filter(move |kind, query| {
            let rows = if let Ok(mut cache) = c.p2p.ui_cache.lock() {
                cache.room_filter_kind = kind;
                cache.room_filter_text = query.to_string();
                cache.filtered_room_rows(&c.p2p.current_room())
            } else {
                Vec::new()
            };
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_room_filter_kind(kind);
                ps.set_rooms(ModelRc::new(VecModel::from(rows)));
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_set_room_muted(move |room_id, muted| {
            let rid = room_id.trim().to_string();
            if rid.is_empty() {
                return;
            }
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                if ps.get_active_room_id().as_str() == rid {
                    ps.set_active_room_muted(muted);
                }
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::SetRoomMuted {
                room_id: rid,
                muted,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_open_peer_card(move |peer_id, label| {
            let pid = peer_id.trim().to_string();
            if pid.is_empty() {
                return;
            }
            let (petname, wot, ignored, effective) = c
                .p2p
                .ui_cache
                .lock()
                .ok()
                .and_then(|cache| cache.peer_prefs.get(&pid).cloned())
                .map(|r| {
                    let lbl = r.effective_label();
                    (r.petname, r.wot_trusted, r.ignored, lbl)
                })
                .unwrap_or_else(|| (String::new(), false, false, label.to_string()));
            let short: String = pid.chars().take(16).collect();
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_peer_card_id(SharedString::from(pid));
                ps.set_peer_card_short(SharedString::from(short));
                ps.set_peer_card_label(SharedString::from(effective));
                ps.set_peer_card_petname(SharedString::from(petname));
                ps.set_peer_card_wot(wot);
                ps.set_peer_card_ignored(ignored);
                ps.set_peer_card_open(true);
            }
        });
    }

    {
        let w = ui.as_weak();
        p.on_close_peer_card(move || {
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_peer_card_open(false);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        p.on_save_peer_pref(move |peer_id, petname, wot, ignored| {
            let _ = c.p2p.send_cmd(P2pUiCommand::SetPeerPref {
                peer_id: peer_id.to_string(),
                petname: petname.to_string(),
                wot_trusted: wot,
                ignored,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_start_direct_chat(move |peer_id| {
            let pid = peer_id.trim().to_string();
            if pid.is_empty() {
                return;
            }
            if pid.starts_with("asrx-contact://") {
                let _ = c.p2p.send_cmd(P2pUiCommand::AddContactTicket { ticket: pid });
                return;
            }
            let room_id = if pid.starts_with("dm:") || pid.starts_with("direct:") {
                pid
            } else {
                format!("dm:{pid}")
            };
            c.p2p.set_current_room(&room_id);
            let _ = c.p2p.send_cmd(P2pUiCommand::CreateRoom {
                room_id: room_id.clone(),
                room_type: RoomType::Direct1to1,
            });
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_active_room_id(SharedString::from(room_id));
                ps.set_active_room_kind(2);
                ps.set_mobile_show_content(true);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_global_search(move |query| {
            let q = query.trim().to_string();
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>().set_global_search_open(!q.is_empty());
            }
            let _ = c.p2p.send_cmd(P2pUiCommand::GlobalSearch {
                request_id: 1,
                query: q,
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_select_global_search_hit(move |kind, room_id, _item_id| {
            let rid = room_id.trim().to_string();
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_global_search_open(false);
                ps.set_mobile_show_content(true);
                if kind == 2 {
                    ps.set_drawer_tab(2);
                    ps.set_drawer_open(true);
                } else if kind == 1 {
                    let cat_room = if rid.is_empty() {
                        "catalog:official".to_string()
                    } else {
                        rid
                    };
                    c.p2p.set_current_room(&cat_room);
                    ps.set_active_room_id(SharedString::from(cat_room.as_str()));
                    ps.set_active_room_kind(0);
                    let _ = c.p2p.send_cmd(P2pUiCommand::LoadCatalog {
                        room_id: Some(cat_room),
                        category: None,
                        query: String::new(),
                    });
                } else if !rid.is_empty() {
                    c.p2p.set_current_room(&rid);
                    ps.set_active_room_id(SharedString::from(rid.as_str()));
                    let _ = c.p2p.send_cmd(P2pUiCommand::SelectChat {
                        chat_id: rid,
                        limit: 80,
                        before_hlc: None,
                    });
                }
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_set_catalog_sort(move |sort_idx| {
            let rows = if let Ok(mut cache) = c.p2p.ui_cache.lock() {
                cache.catalog_sort_index = sort_idx;
                cache.sorted_catalog_rows()
            } else {
                Vec::new()
            };
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_catalog_sort_index(sort_idx);
                ps.set_catalog_items(ModelRc::new(VecModel::from(rows)));
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        p.on_reveal_malware_item(move |item_id| {
            let rows = if let Ok(mut cache) = c.p2p.ui_cache.lock() {
                cache.revealed_malware.insert(item_id.to_string());
                cache.sorted_catalog_rows()
            } else {
                Vec::new()
            };
            if let Some(win) = w.upgrade() {
                win.global::<P2pState>()
                    .set_catalog_items(ModelRc::new(VecModel::from(rows)));
            }
        });
    }
}
