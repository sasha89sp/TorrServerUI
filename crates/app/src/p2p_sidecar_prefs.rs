//! Workspace filter, peer mini-card, subtab, catalog sort, malware reveal,
//! bootstrap check, and room selection helpers for `asrx-p2p` sidecar UI parity.

use std::sync::Arc;

use serde_json::json;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, P2pState};

use super::dispatch_cmd_async;
use crate::p2p_updater_host::check_cold_start_bootstrap_async;
use crate::viewmodel::AppController;

pub(crate) fn handle_select_room_sidecar(
    ctrl: &Arc<AppController>,
    weak: &slint::Weak<MainWindow>,
    room_id: &str,
) {
    let id = room_id.trim().to_string();
    if id.is_empty() {
        return;
    }
    ctrl.p2p.set_current_room(&id);
    let (kind, muted, title, room_rows, small_private) = ctrl
        .p2p
        .ui_cache()
        .lock()
        .map(|cache| {
            let (k, m, t) = cache.room_kind_for(&id);
            let rows = cache.filtered_room_rows(&id);
            let sp = cache.is_room_small_private(&id);
            (k, m, t, rows, sp)
        })
        .unwrap_or_else(|_| (2, false, id.clone(), Vec::new(), false));

    if let Some(win) = weak.upgrade() {
        let ps = win.global::<P2pState>();
        ps.set_active_room_id(SharedString::from(id.as_str()));
        ps.set_active_room_title(SharedString::from(title));
        ps.set_active_room_kind(kind);
        ps.set_active_room_muted(muted);
        ps.set_typing_banner(SharedString::from(""));
        ps.set_active_room_is_small_private(small_private);
        ps.set_mobile_show_content(true);
        if !room_rows.is_empty() {
            ps.set_rooms(ModelRc::new(VecModel::from(room_rows)));
        }
    }

    if kind == 0 {
        dispatch_cmd_async(
            ctrl,
            weak,
            json!({ "cmd": "load_catalog", "data": { "room_id": Some(id), "category": null, "query": "" } }),
        );
    } else {
        dispatch_cmd_async(
            ctrl,
            weak,
            json!({ "cmd": "select_chat", "data": { "chat_id": id, "limit": 80, "before_hlc": null } }),
        );
        dispatch_cmd_async(
            ctrl,
            weak,
            json!({ "cmd": "mark_room_read", "data": { "room_id": id } }),
        );
    }
}

pub(crate) fn wire_sidecar_prefs_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let p = ui.global::<P2pState>();

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_check_bootstrap_now(move || {
            check_cold_start_bootstrap_async(&c, w.clone());
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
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
                    dispatch_cmd_async(
                        &c,
                        &w,
                        json!({ "cmd": "load_catalog", "data": { "room_id": Some(target), "category": null, "query": "" } }),
                    );
                }
                3 => {
                    dispatch_cmd_async(
                        &c,
                        &w,
                        json!({ "cmd": "list_bookmarks", "data": { "query": null } }),
                    );
                }
                _ => {}
            }
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_set_room_filter(move |kind, query| {
            let rows = if let Ok(mut cache) = c.p2p.ui_cache().lock() {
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
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_open_peer_card(move |peer_id, label| {
            let pid = peer_id.trim().to_string();
            if pid.is_empty() {
                return;
            }
            let (petname, wot, ignored, effective) = c
                .p2p
                .ui_cache()
                .lock()
                .map(|cache| cache.peer_fields(&pid, label.as_str()))
                .unwrap_or_else(|_| (String::new(), false, false, label.to_string()));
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
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_start_direct_chat(move |peer_id| {
            let pid = peer_id.trim().to_string();
            if pid.is_empty() {
                return;
            }
            if pid.starts_with("asrx-contact://") {
                dispatch_cmd_async(
                    &c,
                    &w,
                    json!({ "cmd": "add_contact_ticket", "data": { "ticket": pid } }),
                );
                return;
            }
            let room_id = if pid.starts_with("dm:") || pid.starts_with("direct:") {
                pid
            } else {
                format!("dm:{pid}")
            };
            c.p2p.set_current_room(&room_id);
            dispatch_cmd_async(
                &c,
                &w,
                json!({ "cmd": "create_room", "data": { "room_id": room_id, "room_type": "direct_1to1" } }),
            );
            if let Some(win) = w.upgrade() {
                let ps = win.global::<P2pState>();
                ps.set_active_room_id(SharedString::from(room_id));
                ps.set_active_room_kind(2);
                ps.set_active_room_is_small_private(true);
                ps.set_mobile_show_content(true);
            }
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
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
                    dispatch_cmd_async(
                        &c,
                        &w,
                        json!({ "cmd": "load_catalog", "data": { "room_id": Some(cat_room), "category": null, "query": "" } }),
                    );
                } else if !rid.is_empty() {
                    handle_select_room_sidecar(&c, &w, &rid);
                }
            }
        });
    }

    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_set_catalog_sort(move |sort_idx| {
            let rows = if let Ok(mut cache) = c.p2p.ui_cache().lock() {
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
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        p.on_reveal_malware_item(move |item_id| {
            let rows = if let Ok(mut cache) = c.p2p.ui_cache().lock() {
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
