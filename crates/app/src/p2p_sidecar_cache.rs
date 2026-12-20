//! UI-side cache and JSON->Slint row mappers for `asrx-p2p` sidecar mode.
//! Mirrors `p2p_ui_prefs::P2pUiCache` and `p2p_ui_mappers` so room filters, catalog sorting,
//! peer cards, reactions, and `is_small_private` work identically without compiling `asrx-p2p`.

use std::collections::{HashMap, HashSet};

use chrono::{Local, TimeZone};
use serde_json::Value;
use torrserver_ui::slint::{Image, SharedString};
use torrserver_ui::{P2pCatalogRow, P2pMessageRow, P2pPeerRow, P2pRoomRow};

const SMALL_PRIVATE_MAX_PEERS: i32 = 12;

#[derive(Default)]
pub(crate) struct SidecarUiCache {
    pub rooms: Vec<Value>,
    pub room_filter_kind: i32,
    pub room_filter_text: String,
    pub peer_prefs: HashMap<String, Value>,
    pub catalog_items: Vec<Value>,
    pub catalog_sort_index: i32,
    pub revealed_malware: HashSet<String>,
    pub online_peers_count: i32,
    pub online_peers: HashSet<String>,
    /// `msg_id -> emoji -> set of sender_ids`
    pub reactions: HashMap<String, HashMap<String, HashSet<String>>>,
}

impl SidecarUiCache {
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

    pub fn peer_fields(&self, peer_id: &str, fallback_label: &str) -> (String, bool, bool, String) {
        if let Some(v) = self.peer_prefs.get(peer_id) {
            let pet = v.get("petname").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let disp = v.get("display_name").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let wot = v.get("wot_trusted").and_then(Value::as_bool).unwrap_or(false);
            let ign = v.get("ignored").and_then(Value::as_bool).unwrap_or(false);
            let eff = if !pet.is_empty() {
                pet.clone()
            } else if !disp.is_empty() {
                disp
            } else if !fallback_label.trim().is_empty() {
                fallback_label.to_string()
            } else {
                peer_id.chars().take(10).collect()
            };
            (pet, wot, ign, eff)
        } else {
            let eff = if !fallback_label.trim().is_empty() {
                fallback_label.to_string()
            } else {
                peer_id.chars().take(10).collect()
            };
            (String::new(), false, false, eff)
        }
    }

    pub fn author_label(&self, peer_id: &str) -> String {
        self.peer_fields(peer_id, "").3
    }

    pub fn wot_badge(&self, peer_id: &str) -> i32 {
        match self.peer_prefs.get(peer_id) {
            Some(v) if v.get("ignored").and_then(Value::as_bool).unwrap_or(false) => 2,
            Some(v) if v.get("wot_trusted").and_then(Value::as_bool).unwrap_or(false) => 1,
            _ => 0,
        }
    }

    pub fn is_room_small_private(&self, room_id: &str) -> bool {
        if room_id == "community-ru"
            || room_id.starts_with("catalog:")
            || room_id.starts_with("geo:")
            || room_id.starts_with("country:")
        {
            return false;
        }
        if room_id.starts_with("dm:") || room_id.starts_with("direct:") {
            return true;
        }
        let rt = self
            .rooms
            .iter()
            .find(|r| r.get("room_id").and_then(Value::as_str) == Some(room_id))
            .and_then(|r| r.get("room_type").and_then(Value::as_str))
            .unwrap_or("private_group");
        match rt {
            "direct_1to1" => true,
            "private_group" => self.online_peers_count.max(1) <= SMALL_PRIVATE_MAX_PEERS,
            _ => false,
        }
    }

    pub fn room_kind_for(&self, room_id: &str) -> (i32, bool, String) {
        if let Some(r) = self
            .rooms
            .iter()
            .find(|x| x.get("room_id").and_then(Value::as_str) == Some(room_id))
        {
            let gk = r.get("group_kind").and_then(Value::as_u64).unwrap_or(2) as i32;
            let rt = r.get("room_type").and_then(Value::as_str).unwrap_or("private_group");
            let ui_kind = if gk == 0 {
                0
            } else if gk == 1 {
                1
            } else if rt == "public_channel" {
                3
            } else {
                2
            };
            let muted = r.get("muted").and_then(Value::as_bool).unwrap_or(false);
            let title = r
                .get("display_name")
                .and_then(Value::as_str)
                .unwrap_or(room_id)
                .to_string();
            (ui_kind, muted, title)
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
                let gk = r.get("group_kind").and_then(Value::as_u64).unwrap_or(2) as i32;
                let rid = r.get("room_id").and_then(Value::as_str).unwrap_or("");
                let name = r.get("display_name").and_then(Value::as_str).unwrap_or(rid);
                let kind_ok = match self.room_filter_kind {
                    1 => gk == 2,
                    2 => gk == 1,
                    3 => gk == 0,
                    _ => true,
                };
                let text_ok = q.is_empty()
                    || name.to_ascii_lowercase().contains(&q)
                    || rid.to_ascii_lowercase().contains(&q);
                kind_ok && text_ok
            })
            .map(|r| map_json_room_row(r, active_id, online))
            .collect()
    }

    pub fn sorted_catalog_rows(&self) -> Vec<P2pCatalogRow> {
        let mut list = self.catalog_items.clone();
        match self.catalog_sort_index {
            2 => {
                list.retain(|c| {
                    c.get("is_hidden").and_then(Value::as_bool).unwrap_or(false)
                        || c.get("malware_score").and_then(Value::as_f64).unwrap_or(0.0) > 1.5
                });
            }
            1 => {}
            _ => {
                list.sort_by(|a, b| {
                    let score = |v: &Value| {
                        let app = v.get("approve_score").and_then(Value::as_f64).unwrap_or(0.0);
                        let spam = v.get("spam_score").and_then(Value::as_f64).unwrap_or(0.0);
                        let mal = v.get("malware_score").and_then(Value::as_f64).unwrap_or(0.0);
                        app - spam - mal
                    };
                    score(b).partial_cmp(&score(a)).unwrap_or(std::cmp::Ordering::Equal)
                });
            }
        }
        list.iter()
            .map(|c| {
                let id = c.get("id").and_then(Value::as_str).unwrap_or("");
                let rid = c.get("room_id").and_then(Value::as_str).unwrap_or("");
                let revealed = self.revealed_malware.contains(id);
                let author = self.author_label(rid);
                map_json_catalog_row(c, &author, revealed)
            })
            .collect()
    }

    pub fn peer_rows(&self) -> Vec<P2pPeerRow> {
        let mut list: Vec<&Value> = self.peer_prefs.values().collect();
        list.sort_by(|a, b| {
            let ua = a.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            let ub = b.get("updated_at").and_then(Value::as_i64).unwrap_or(0);
            ub.cmp(&ua)
        });
        list.into_iter()
            .map(|pr| {
                let pid = pr.get("peer_id").and_then(Value::as_str).unwrap_or("");
                let disp = pr.get("display_name").and_then(Value::as_str).unwrap_or("");
                let pet = pr.get("petname").and_then(Value::as_str).unwrap_or("");
                let (_, wot, ign, label) = self.peer_fields(pid, "");
                P2pPeerRow {
                    peer_id: SharedString::from(pid),
                    short_id: SharedString::from(pid.chars().take(10).collect::<String>()),
                    display_name: SharedString::from(disp),
                    petname: SharedString::from(pet),
                    label: SharedString::from(label),
                    wot_trusted: wot,
                    ignored: ign,
                    online: self.online_peers.contains(pid),
                }
            })
            .collect()
    }

    pub fn map_message_row(
        &self,
        m: &Value,
        self_short: &str,
        running: bool,
        peers: i32,
    ) -> P2pMessageRow {
        let msg_id = m.get("id").and_then(Value::as_str).unwrap_or("");
        let sender = m.get("sender_id").and_then(Value::as_str).unwrap_or("");
        let sender_short: String = sender.chars().take(10).collect();
        let author_label = self.author_label(sender);
        let wot_badge = self.wot_badge(sender);
        let reactions_text = self.format_reactions(msg_id);
        let raw_content = m.get("content").and_then(Value::as_str).unwrap_or("");
        let (reply_preview, body_text) = split_reply_prefix(raw_content);
        let magnet = find_first_token(&body_text, "magnet:?");
        let ticket = {
            let a = find_first_token(&body_text, "iroh://");
            if a.is_empty() {
                find_first_token(&body_text, "asrx-ticket:")
            } else {
                a
            }
        };
        let hlc = m.get("hlc").and_then(Value::as_str).unwrap_or("");
        let ts_ms = hlc
            .split('-')
            .next()
            .and_then(|s| i64::from_str_radix(s, 16).ok())
            .unwrap_or(0);
        let time_text = if ts_ms > 0 {
            Local
                .timestamp_opt(ts_ms / 1000, 0)
                .single()
                .map(|dt| dt.format("%H:%M").to_string())
                .unwrap_or_else(|| "--:--".to_string())
        } else {
            "--:--".to_string()
        };
        let status_raw = m.get("status").and_then(Value::as_str).unwrap_or("pending");
        let (is_voice, voice_secs, voice_path, display_raw) = parse_voice_note(&body_text);
        let (has_image, image_path, image_preview, content) = parse_image_display(&display_raw);
        P2pMessageRow {
            msg_id: SharedString::from(msg_id),
            chat_id: SharedString::from(m.get("chat_id").and_then(Value::as_str).unwrap_or("")),
            sender_id: SharedString::from(sender),
            can_edit: (!self_short.is_empty() && sender_short == self_short) || sender.starts_with("local"),
            sender_short: SharedString::from(sender_short),
            author_label: SharedString::from(author_label),
            wot_badge,
            reply_preview: SharedString::from(reply_preview),
            content: SharedString::from(content),
            time_text: SharedString::from(time_text),
            status_label: SharedString::from(status_label_str(status_raw, running, peers)),
            pinned: m.get("is_pinned").and_then(Value::as_bool).unwrap_or(false),
            edited: m.get("edited_at").is_some_and(|v| !v.is_null()),
            has_magnet: !magnet.is_empty(),
            magnet_uri: SharedString::from(magnet),
            has_ticket: !ticket.is_empty(),
            file_ticket: SharedString::from(ticket),
            is_voice,
            voice_path: SharedString::from(voice_path),
            voice_secs,
            has_image,
            image_preview,
            image_path: SharedString::from(image_path),
            reactions_text: SharedString::from(reactions_text),
        }
    }
}

pub(crate) fn status_label_str(raw: &str, running: bool, peers: i32) -> &'static str {
    match raw.trim() {
        "sent" => "Отпр.",
        "delivered" => "✓ Доставл.",
        "read" => "✓✓ Прочит.",
        "failed" => "Ошибка",
        _ => {
            if !running {
                "В очереди (Eco)"
            } else if peers == 0 {
                "Ожидает пиров"
            } else {
                "Ожидает"
            }
        }
    }
}

fn map_json_room_row(r: &Value, active_id: &str, online: bool) -> P2pRoomRow {
    let rid = r.get("room_id").and_then(Value::as_str).unwrap_or("");
    let rt = r.get("room_type").and_then(Value::as_str).unwrap_or("private_group");
    let rt_label = match rt {
        "direct_1to1" => "ЛС",
        "public_channel" => "Канал",
        "catalog_room" => "Каталог",
        _ => "Группа",
    };
    P2pRoomRow {
        room_id: SharedString::from(rid),
        display_name: SharedString::from(r.get("display_name").and_then(Value::as_str).unwrap_or(rid)),
        room_type_label: SharedString::from(rt_label),
        member_hint: SharedString::from(r.get("member_hint").and_then(Value::as_str).unwrap_or("")),
        active: rid == active_id,
        unread_count: r.get("unread_count").and_then(Value::as_u64).unwrap_or(0) as i32,
        muted: r.get("muted").and_then(Value::as_bool).unwrap_or(false),
        online,
        group_kind: r.get("group_kind").and_then(Value::as_u64).unwrap_or(2) as i32,
        read_only: rt == "public_channel" && rid != "community-ru",
    }
}

pub(crate) fn map_json_catalog_row(c: &Value, author_label: &str, malware_revealed: bool) -> P2pCatalogRow {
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
    let rid = c.get("room_id").and_then(Value::as_str).unwrap_or("");
    let cat_raw = c.get("category").and_then(Value::as_str).unwrap_or("");
    let cat_label = match cat_raw {
        "movie" => "Кино",
        "series" => "Сериал",
        "music" => "Музыка",
        "software" => "Софт",
        "game" => "Игра",
        "book" => "Книга",
        "other" => "Другое",
        _ => cat_raw,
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
        room_id: SharedString::from(rid),
        author_id: SharedString::from(if rid.starts_with("catalog:") { "" } else { rid }),
        author_label: SharedString::from(author_label),
        title: SharedString::from(c.get("title").and_then(Value::as_str).unwrap_or("")),
        category_label: SharedString::from(cat_label),
        version_or_year: SharedString::from(c.get("version_or_year").and_then(Value::as_str).unwrap_or("")),
        tags_text: SharedString::from(tags),
        description: SharedString::from(c.get("description").and_then(Value::as_str).unwrap_or("")),
        trust_label: SharedString::from(trust_label),
        trust_score: score,
        trust_pct: pct,
        blake3_ok: c.get("content_blake3").and_then(Value::as_str).is_some_and(|s| s.len() == 64),
        quarantined,
        malware_blocked,
        malware_revealed,
        has_magnet: !magnet.trim().is_empty(),
        magnet_uri: SharedString::from(magnet),
        has_ticket: !ticket.trim().is_empty(),
        file_ticket: SharedString::from(ticket),
    }
}

fn parse_voice_note(body: &str) -> (bool, i32, String, String) {
    const PREFIX: &str = "🎤 Голосовое сообщение";
    if let Some(rest) = body.strip_prefix(PREFIX) {
        let secs = rest
            .split_once('(')
            .and_then(|(_, r)| r.split_once('с'))
            .and_then(|(num, _)| num.trim().parse::<i32>().ok())
            .unwrap_or(0);
        let (label_part, path_part) = body
            .split_once(" | ")
            .map(|(a, b)| (a.trim(), b.trim()))
            .unwrap_or((body.trim(), ""));
        let clean_path = if path_part.starts_with("ticket:") { String::new() } else { path_part.to_string() };
        return (true, secs, clean_path, label_part.to_string());
    }
    (false, 0, String::new(), body.to_string())
}

fn parse_image_display(body: &str) -> (bool, String, Image, String) {
    const PREFIX: &str = "🖼 Фото: ";
    if let Some(rest) = body.trim().strip_prefix(PREFIX) {
        if let Some((name, path)) = rest.split_once(" | ") {
            let clean_name = name.trim();
            let clean_path = path.trim();
            if !clean_name.is_empty() && !clean_path.is_empty() {
                let loaded = Image::load_from_path(std::path::Path::new(clean_path));
                let ok = loaded.is_ok();
                return (ok, clean_path.to_string(), loaded.unwrap_or_default(), format!("🖼 {clean_name}"));
            }
        }
    }
    (false, String::new(), Image::default(), body.to_string())
}

fn split_reply_prefix(raw: &str) -> (String, String) {
    if let Some(rest) = raw.strip_prefix("> ") {
        if let Some((quote, body)) = rest.split_once('\n') {
            return (quote.trim().to_string(), body.to_string());
        }
    }
    (String::new(), raw.to_string())
}

fn find_first_token(content: &str, prefix: &str) -> String {
    content
        .split_whitespace()
        .map(|t| t.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';')))
        .find(|t| t.to_ascii_lowercase().starts_with(prefix))
        .unwrap_or("")
        .to_string()
}
