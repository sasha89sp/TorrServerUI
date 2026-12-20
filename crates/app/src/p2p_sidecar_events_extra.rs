//! Extended JSON event handlers for `asrx-p2p` sidecar events (`message_received`,
//! `catalog_item_updated`, `message_status_updated`, `file_download_progress`, `geo_guidance`,
//! `identity_imported`, `device_identity_conflict`, `offline_index_updated`, `update_available`,
//! `dynamic_config_updated`, and peer online/offline tracking).

use std::sync::Arc;

use serde_json::Value;
use torrserver_core::format_bytes;
use torrserver_ui::slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, P2pState};

use crate::p2p_sidecar_cache::status_label_str;
use crate::viewmodel::AppController;

pub(crate) fn apply_sidecar_event_extra(
    ctrl: &Arc<AppController>,
    ui: &MainWindow,
    kind: &str,
    data: &Value,
) {
    let p = ui.global::<P2pState>();
    match kind {
        "message_received" => {
            let chat_id = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            let Some(msg) = data.get("message") else {
                return;
            };
            let msg_id = msg.get("id").and_then(Value::as_str).unwrap_or("");
            let sender_id = msg.get("sender_id").and_then(Value::as_str).unwrap_or("");
            let content = msg.get("content").and_then(Value::as_str).unwrap_or("");
            let self_short = p.get_endpoint_id_short().to_string();
            let is_self = !self_short.is_empty() && sender_id.starts_with(&self_short);
            let viewing_now =
                ui.get_active_tab() == 9 && chat_id == p.get_active_room_id().as_str();

            if !is_self && !viewing_now {
                let notify_on = ctrl
                    .settings
                    .lock()
                    .map(|g| g.p2p.os_notifications_enabled)
                    .unwrap_or(true);
                let (muted, room_title, author) = ctrl
                    .p2p
                    .ui_cache()
                    .lock()
                    .map(|cache| {
                        let (_, m, t) = cache.room_kind_for(chat_id);
                        (m, t, cache.author_label(sender_id))
                    })
                    .unwrap_or_else(|_| {
                        (
                            false,
                            chat_id.to_string(),
                            sender_id.chars().take(10).collect(),
                        )
                    });
                if notify_on && !muted {
                    let preview: String = content.chars().take(140).collect();
                    torrserver_platform::send_os_notification(
                        &format!("AsrX · {room_title}"),
                        &format!("{author}: {preview}"),
                    );
                }
            }

            if chat_id == p.get_active_room_id().as_str() && !msg_id.is_empty() {
                let (running, peers) = (p.get_running(), p.get_connected_peers());
                let m = p.get_messages();
                let mut list: Vec<_> = (0..m.row_count()).filter_map(|i| m.row_data(i)).collect();
                if !list.iter().any(|r| r.msg_id.as_str() == msg_id) {
                    if let Ok(cache) = ctrl.p2p.ui_cache().lock() {
                        list.push(cache.map_message_row(msg, &self_short, running, peers));
                        p.set_messages(ModelRc::new(VecModel::from(list)));
                    }
                }
            }
        }
        "message_status_updated" => {
            let cid = data.get("chat_id").and_then(Value::as_str).unwrap_or("");
            let mid = data.get("msg_id").and_then(Value::as_str).unwrap_or("");
            let st_raw = data.get("status").and_then(Value::as_str).unwrap_or("");
            if cid == p.get_active_room_id().as_str() && !mid.is_empty() {
                let (running, peers) = (p.get_running(), p.get_connected_peers());
                let lbl = status_label_str(st_raw, running, peers);
                let m = p.get_messages();
                let mut list: Vec<_> = (0..m.row_count()).filter_map(|i| m.row_data(i)).collect();
                for row in &mut list {
                    if row.msg_id.as_str() == mid {
                        row.status_label = SharedString::from(lbl);
                    }
                }
                p.set_messages(ModelRc::new(VecModel::from(list)));
            }
        }
        "catalog_item_updated" => {
            let rid = data.get("room_id").and_then(Value::as_str).unwrap_or("");
            let item_id = data.get("id").and_then(Value::as_str).unwrap_or("");
            if rid == p.get_active_room_id().as_str() && !item_id.is_empty() {
                let rows = if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                    if let Some(pos) = cache
                        .catalog_items
                        .iter()
                        .position(|x| x.get("id").and_then(Value::as_str) == Some(item_id))
                    {
                        cache.catalog_items[pos] = data.clone();
                    } else {
                        cache.catalog_items.insert(0, data.clone());
                    }
                    cache.sorted_catalog_rows()
                } else {
                    Vec::new()
                };
                p.set_catalog_items(ModelRc::new(VecModel::from(rows)));
            }
        }
        "offline_index_updated" => {
            let ver = data.get("verified_count").and_then(Value::as_u64).unwrap_or(0);
            let pend = data.get("pending_count").and_then(Value::as_u64).unwrap_or(0);
            let epoch = data.get("epoch").and_then(Value::as_u64).unwrap_or(0);
            let bytes = data.get("db_size_bytes").and_then(Value::as_u64).unwrap_or(0);
            p.set_index_records((ver + pend) as i32);
            p.set_index_epoch(epoch as i32);
            p.set_index_bytes_text(SharedString::from(format_bytes(bytes)));
        }
        "peer_online" => {
            if let Some(pid) = data.get("peer_id").and_then(Value::as_str) {
                if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                    cache.online_peers.insert(pid.to_string());
                }
            }
        }
        "peer_offline" => {
            if let Some(pid) = data.get("peer_id").and_then(Value::as_str) {
                if let Ok(mut cache) = ctrl.p2p.ui_cache().lock() {
                    cache.online_peers.remove(pid);
                }
            }
        }
        "file_download_progress" => {
            let fname = data.get("file_name").and_then(Value::as_str).unwrap_or("");
            let rec = data.get("received_chunks").and_then(Value::as_u64).unwrap_or(0);
            let tot = data.get("total_chunks").and_then(Value::as_u64).unwrap_or(0);
            let local_path = data.get("local_path").and_then(Value::as_str).unwrap_or("");
            let completed = data.get("completed").and_then(Value::as_bool).unwrap_or(false);
            let txt = if completed {
                format!("Готово ({rec}/{tot}): {local_path}")
            } else {
                format!("Скачивание {fname}: {rec}/{tot} чанков")
            };
            p.set_file_transfer_status(SharedString::from(txt));
        }
        "update_available" => {
            let ver = data.get("version").and_then(Value::as_str).unwrap_or("");
            let src = data.get("source").and_then(Value::as_str).unwrap_or("");
            p.set_p2p_update_badge(SharedString::from(format!(
                "Доступно обновление {ver} ({src})"
            )));
        }
        "dynamic_config_updated" => {
            let relays: Vec<&str> = data
                .get("relay_urls")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            p.set_custom_relays_text(SharedString::from(relays.join("\n")));
        }
        "geo_guidance" => {
            let room_key = data.get("room_key").and_then(Value::as_str).unwrap_or("");
            let disp = data.get("display_name").and_then(Value::as_str).unwrap_or("");
            let hint = data.get("hint").and_then(Value::as_str).unwrap_or("");
            let warn = data.get("privacy_warning").and_then(Value::as_str).unwrap_or("");
            p.set_active_room_id(SharedString::from(room_key));
            p.set_active_room_title(SharedString::from(disp));
            p.set_active_room_kind(1);
            p.set_geo_hint(SharedString::from(hint));
            p.set_geo_privacy_warning(SharedString::from(warn));
        }
        "identity_imported" => {
            let short = data.get("endpoint_id_short").and_then(Value::as_str).unwrap_or("");
            let warn = data.get("conflict_warning").and_then(Value::as_str).unwrap_or("");
            p.set_endpoint_id_short(SharedString::from(short));
            p.set_conflict_warning(SharedString::from(warn));
        }
        "device_identity_conflict" => {
            let short = data.get("endpoint_id_short").and_then(Value::as_str).unwrap_or("");
            p.set_conflict_warning(SharedString::from(format!(
                "Обнаружен дубликат ключа {short} в другой папке. Нажмите «Перегенерировать»."
            )));
        }
        _ => {}
    }
}
