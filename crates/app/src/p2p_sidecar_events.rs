//! JSON event mappers converting `asrx-p2p` sidecar events into Slint `P2pState` updates.

use std::sync::Arc;

use serde_json::Value;
use torrserver_core::format_bytes;
use torrserver_ui::slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    MainWindow, MiniConsoleState, P2pBookmarkRow, P2pCatalogRow, P2pGlobalSearchRow,
    P2pMessageRow, P2pPeerRow, P2pRoomRow, P2pState,
};

use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub(crate) fn apply_sidecar_event(ctrl: &Arc<AppController>, ui: &MainWindow, ev: &Value) {
    let kind = ev.get("event").and_then(Value::as_str).unwrap_or("");
    let data = ev.get("data").unwrap_or(&Value::Null);
    let p = ui.global::<P2pState>();

    match kind {
        "status_changed" => {
            let running = data.get("running").and_then(Value::as_bool).unwrap_or(false);
            let enabled = data.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            let relay_only = data.get("relay_only").and_then(Value::as_bool).unwrap_or(false);
            p.set_running(running);
            p.set_enabled(enabled);
            p.set_connected_peers(
                data.get("connected_peers").and_then(Value::as_u64).unwrap_or(0) as i32,
            );
            p.set_endpoint_id_short(SharedString::from(
                data.get("endpoint_id_short").and_then(Value::as_str).unwrap_or("—"),
            ));
            p.set_endpoint_id_full(SharedString::from(
                data.get("endpoint_id_full").and_then(Value::as_str).unwrap_or(""),
            ));
            p.set_paused_reason(SharedString::from(
                data.get("paused_reason").and_then(Value::as_str).unwrap_or(""),
            ));
            p.set_connection_mode_label(SharedString::from(if !running {
                "Eco"
            } else if relay_only {
                "Relay"
            } else {
                "Direct"
            }));
            p.set_index_records(
                data.get("base_index_records").and_then(Value::as_u64).unwrap_or(0) as i32,
            );
            p.set_index_epoch(data.get("index_epoch").and_then(Value::as_u64).unwrap_or(0) as i32);
            p.set_chat_bytes_text(SharedString::from(format_bytes(
                data.get("chat_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_index_bytes_text(SharedString::from(format_bytes(
                data.get("index_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_blobs_bytes_text(SharedString::from(format_bytes(
                data.get("blobs_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            ui.global::<MiniConsoleState>().set_p2p_enabled(enabled);
        }
        "rooms_updated" => {
            let active = ctrl.p2p.current_room();
            let rows: Vec<P2pRoomRow> = data
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|r| {
                            let rid = r.get("room_id").and_then(Value::as_str).unwrap_or("");
                            let rt = r
                                .get("room_type")
                                .and_then(Value::as_str)
                                .unwrap_or("private_group");
                            let rt_label = match rt {
                                "direct_1to1" => "ЛС",
                                "public_channel" => "Канал",
                                "catalog_room" => "Каталог",
                                _ => "Группа",
                            };
                            P2pRoomRow {
                                room_id: SharedString::from(rid),
                                display_name: SharedString::from(
                                    r.get("display_name").and_then(Value::as_str).unwrap_or(rid),
                                ),
                                room_type_label: SharedString::from(rt_label),
                                member_hint: SharedString::from(
                                    r.get("member_hint").and_then(Value::as_str).unwrap_or(""),
                                ),
                                active: rid == active,
                                unread_count: r
                                    .get("unread_count")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as i32,
                                muted: r.get("muted").and_then(Value::as_bool).unwrap_or(false),
                                online: true,
                                group_kind: r
                                    .get("group_kind")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(2) as i32,
                                read_only: rt == "public_channel",
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            p.set_rooms(ModelRc::new(VecModel::from(rows)));
        }
        "messages_updated" => {
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let rows: Vec<P2pMessageRow> = arr.iter().map(json_to_message_row).collect();
                p.set_messages(ModelRc::new(VecModel::from(rows)));
            }
        }
        "catalog_updated" => {
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let rows: Vec<P2pCatalogRow> = arr.iter().map(json_to_catalog_row).collect();
                p.set_catalog_items(ModelRc::new(VecModel::from(rows)));
            }
        }
        "bookmarks_updated" => {
            if let Some(arr) = data.as_array() {
                let rows: Vec<P2pBookmarkRow> = arr
                    .iter()
                    .map(|b| {
                        let uri = b
                            .get("magnet_uri")
                            .and_then(Value::as_str)
                            .or_else(|| b.get("file_ticket").and_then(Value::as_str))
                            .or_else(|| b.get("url").and_then(Value::as_str))
                            .unwrap_or("");
                        P2pBookmarkRow {
                            id: SharedString::from(b.get("id").and_then(Value::as_str).unwrap_or("")),
                            title: SharedString::from(
                                b.get("title").and_then(Value::as_str).unwrap_or(""),
                            ),
                            uri_or_ticket: SharedString::from(uri),
                            notes: SharedString::from(
                                b.get("source_chat_id").and_then(Value::as_str).unwrap_or(""),
                            ),
                        }
                    })
                    .collect();
                p.set_bookmarks(ModelRc::new(VecModel::from(rows)));
            }
        }
        "peer_prefs_updated" => {
            if let Some(arr) = data.as_array() {
                let rows: Vec<P2pPeerRow> = arr
                    .iter()
                    .map(|pr| {
                        let pid = pr.get("peer_id").and_then(Value::as_str).unwrap_or("");
                        let disp = pr.get("display_name").and_then(Value::as_str).unwrap_or("");
                        let pet = pr.get("petname").and_then(Value::as_str).unwrap_or("");
                        let label = if !pet.trim().is_empty() {
                            pet
                        } else if !disp.trim().is_empty() {
                            disp
                        } else {
                            pid
                        };
                        P2pPeerRow {
                            peer_id: SharedString::from(pid),
                            short_id: SharedString::from(pid.chars().take(10).collect::<String>()),
                            display_name: SharedString::from(disp),
                            petname: SharedString::from(pet),
                            label: SharedString::from(label),
                            wot_trusted: pr
                                .get("wot_trusted")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            ignored: pr.get("ignored").and_then(Value::as_bool).unwrap_or(false),
                            online: false,
                        }
                    })
                    .collect();
                p.set_peers(ModelRc::new(VecModel::from(rows)));
            }
        }
        "global_search_results" => {
            if let Some(arr) = data.get("items").and_then(Value::as_array) {
                let rows: Vec<P2pGlobalSearchRow> = arr
                    .iter()
                    .map(|h| {
                        let k = match h.get("kind").and_then(Value::as_str).unwrap_or("message") {
                            "catalog" => 1,
                            "bookmark" => 2,
                            _ => 0,
                        };
                        P2pGlobalSearchRow {
                            kind: k,
                            room_id: SharedString::from(
                                h.get("room_id").and_then(Value::as_str).unwrap_or(""),
                            ),
                            item_id: SharedString::from(
                                h.get("item_id").and_then(Value::as_str).unwrap_or(""),
                            ),
                            title: SharedString::from(
                                h.get("title").and_then(Value::as_str).unwrap_or(""),
                            ),
                            subtitle: SharedString::from(
                                h.get("subtitle").and_then(Value::as_str).unwrap_or(""),
                            ),
                        }
                    })
                    .collect();
                p.set_global_search_results(ModelRc::new(VecModel::from(rows)));
            }
        }
        "total_unread_updated" => p.set_total_unread_count(data.as_u64().unwrap_or(0) as i32),
        "room_invite_created" => p.set_last_room_invite(SharedString::from(
            data.get("ticket").and_then(Value::as_str).unwrap_or(""),
        )),
        "contact_ticket_created" => p.set_my_contact_ticket(SharedString::from(
            data.get("ticket").and_then(Value::as_str).unwrap_or(""),
        )),
        "file_ticket_created" => p.set_last_created_ticket(SharedString::from(
            data.get("ticket").and_then(Value::as_str).unwrap_or(""),
        )),
        "identity_exported" => p.set_exported_seed_text(SharedString::from(
            data.get("summary").and_then(Value::as_str).unwrap_or(""),
        )),
        "profile_updated" => p.set_display_name(SharedString::from(
            data.get("display_name").and_then(Value::as_str).unwrap_or(""),
        )),
        "storage_stats_updated" => {
            p.set_chat_bytes_text(SharedString::from(format_bytes(
                data.get("chat_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_index_bytes_text(SharedString::from(format_bytes(
                data.get("index_db_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
            p.set_blobs_bytes_text(SharedString::from(format_bytes(
                data.get("blobs_bytes").and_then(Value::as_u64).unwrap_or(0),
            )));
        }
        "toast" => {
            let msg = data.get("message").and_then(Value::as_str).unwrap_or("");
            if !msg.is_empty() {
                p.set_status_note(SharedString::from(msg));
                let w = ui.as_weak();
                show_toast(&ctrl.runtime, &w, msg.to_string());
            }
        }
        _ => {}
    }
}

fn json_to_message_row(m: &Value) -> P2pMessageRow {
    let sender = m.get("sender_id").and_then(Value::as_str).unwrap_or("");
    let short: String = sender.chars().take(10).collect();
    let content = m.get("content").and_then(Value::as_str).unwrap_or("");
    let magnet = content
        .split_whitespace()
        .find(|t| t.to_ascii_lowercase().starts_with("magnet:?"))
        .unwrap_or("");
    let ticket = content
        .split_whitespace()
        .find(|t| t.to_ascii_lowercase().starts_with("iroh://"))
        .unwrap_or("");
    P2pMessageRow {
        msg_id: SharedString::from(m.get("id").and_then(Value::as_str).unwrap_or("")),
        chat_id: SharedString::from(m.get("chat_id").and_then(Value::as_str).unwrap_or("")),
        sender_id: SharedString::from(sender),
        sender_short: SharedString::from(short.clone()),
        author_label: SharedString::from(short),
        content: SharedString::from(content),
        status_label: SharedString::from(m.get("status").and_then(Value::as_str).unwrap_or("")),
        pinned: m.get("is_pinned").and_then(Value::as_bool).unwrap_or(false),
        edited: m.get("edited_at").is_some_and(|v| !v.is_null()),
        has_magnet: !magnet.is_empty(),
        magnet_uri: SharedString::from(magnet),
        has_ticket: !ticket.is_empty(),
        file_ticket: SharedString::from(ticket),
        ..Default::default()
    }
}

fn json_to_catalog_row(c: &Value) -> P2pCatalogRow {
    let app = c.get("approve_score").and_then(Value::as_f64).unwrap_or(0.0);
    let spam = c.get("spam_score").and_then(Value::as_f64).unwrap_or(0.0);
    let mal = c.get("malware_score").and_then(Value::as_f64).unwrap_or(0.0);
    let score = (app - spam - mal).round() as i32;
    let total = app + spam + mal;
    let pct = if total > 0.0 {
        ((app / total) * 100.0).round().clamp(0.0, 100.0) as i32
    } else {
        50
    };
    let magnet = c.get("magnet_uri").and_then(Value::as_str).unwrap_or("");
    let ticket = c.get("file_ticket").and_then(Value::as_str).unwrap_or("");
    let malware_blocked = mal > 1.5;
    let quarantined = c.get("is_hidden").and_then(Value::as_bool).unwrap_or(false) || malware_blocked;
    let trust_label = if malware_blocked {
        "Опасно"
    } else if quarantined {
        "Карантин"
    } else if score >= 3 {
        "Проверено"
    } else {
        "Новое"
    };
    let tags = c
        .get("tags")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    P2pCatalogRow {
        item_id: SharedString::from(c.get("id").and_then(Value::as_str).unwrap_or("")),
        room_id: SharedString::from(c.get("room_id").and_then(Value::as_str).unwrap_or("")),
        title: SharedString::from(c.get("title").and_then(Value::as_str).unwrap_or("")),
        category_label: SharedString::from(c.get("category").and_then(Value::as_str).unwrap_or("")),
        version_or_year: SharedString::from(
            c.get("version_or_year").and_then(Value::as_str).unwrap_or(""),
        ),
        tags_text: SharedString::from(tags),
        description: SharedString::from(c.get("description").and_then(Value::as_str).unwrap_or("")),
        trust_label: SharedString::from(trust_label),
        trust_score: score,
        trust_pct: pct,
        blake3_ok: c
            .get("content_blake3")
            .and_then(Value::as_str)
            .is_some_and(|s| s.len() == 64),
        quarantined,
        malware_blocked,
        has_magnet: !magnet.is_empty(),
        magnet_uri: SharedString::from(magnet),
        has_ticket: !ticket.is_empty(),
        file_ticket: SharedString::from(ticket),
        ..Default::default()
    }
}
