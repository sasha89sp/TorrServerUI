//! Pure Slint row mappers for `asrx-p2p` DTOs used by `p2p_ui_sink` and `p2p_ui_prefs`.

use std::sync::Arc;

use asrx_p2p::{
    parse_p2p_image_display, BookmarkRecord, CatalogItem, ChatMessage, HlcTimestamp,
    MessageStatus, RoomType, RoomViewItem, TorrentCategory,
};
use chrono::{Local, TimeZone};
use torrserver_ui::slint::{Image, SharedString};
use torrserver_ui::{P2pBookmarkRow, P2pCatalogRow, P2pMessageRow, P2pRoomRow};

use crate::viewmodel::AppController;

pub(crate) fn map_room_row(r: RoomViewItem, active_id: &str, online: bool) -> P2pRoomRow {
    let rt = match r.room_type {
        RoomType::Direct1to1 => "ЛС",
        RoomType::PrivateGroup => "Группа",
        RoomType::PublicChannel => "Канал",
        RoomType::CatalogRoom => "Каталог",
    };
    P2pRoomRow {
        active: r.room_id == active_id,
        read_only: r.room_type == RoomType::PublicChannel && r.room_id != "community-ru",
        unread_count: r.unread_count as i32,
        muted: r.muted,
        online,
        group_kind: r.group_kind as i32,
        room_id: SharedString::from(r.room_id),
        display_name: SharedString::from(r.display_name),
        room_type_label: SharedString::from(rt),
        member_hint: SharedString::from(r.member_hint),
    }
}

pub(crate) fn map_message_row(
    m: ChatMessage,
    self_short: &str,
    running: bool,
    peers: i32,
    ctrl: &Arc<AppController>,
) -> P2pMessageRow {
    let sender_short: String = m.sender_id.chars().take(10).collect();
    let (author_label, wot_badge, reactions_text) = ctrl
        .p2p
        .ui_cache
        .lock()
        .map(|cache| {
            (
                cache.author_label(&m.sender_id),
                cache.wot_badge(&m.sender_id),
                cache.format_reactions(&m.id),
            )
        })
        .unwrap_or_else(|_| (sender_short.clone(), 0, String::new()));
    let (reply_preview, body_text) = split_reply_prefix(&m.content);
    let magnet = find_first_token(&body_text, "magnet:?");
    let ticket = {
        let a = find_first_token(&body_text, "iroh://");
        if a.is_empty() {
            find_first_token(&body_text, "asrx-ticket:")
        } else {
            a
        }
    };
    let ts_unix = HlcTimestamp::parse(&m.hlc)
        .ok()
        .map(|h| h.wall_ms as i64)
        .or_else(|| {
            m.hlc
                .split('-')
                .next()
                .and_then(|s| i64::from_str_radix(s, 16).ok())
        })
        .unwrap_or(0);
    let time_text = if ts_unix > 0 {
        Local
            .timestamp_opt(ts_unix / 1000, 0)
            .single()
            .map(|dt| dt.format("%H:%M").to_string())
            .unwrap_or_else(|| "--:--".to_string())
    } else {
        "--:--".to_string()
    };
    let (is_voice, voice_secs, voice_path, display_body_raw) = parse_voice_note(&body_text);
    let (has_image, image_path, image_preview, display_body) =
        if let Some((img_name, img_path)) = parse_p2p_image_display(&display_body_raw) {
            let loaded = Image::load_from_path(std::path::Path::new(&img_path));
            let ok = loaded.is_ok();
            (
                ok,
                img_path,
                loaded.unwrap_or_default(),
                format!("🖼 {img_name}"),
            )
        } else {
            (false, String::new(), Image::default(), display_body_raw)
        };
    P2pMessageRow {
        msg_id: SharedString::from(m.id),
        chat_id: SharedString::from(m.chat_id),
        sender_id: SharedString::from(m.sender_id.clone()),
        can_edit: sender_short == self_short || m.sender_id.starts_with("local"),
        sender_short: SharedString::from(sender_short),
        author_label: SharedString::from(author_label),
        wot_badge,
        reply_preview: SharedString::from(reply_preview),
        content: SharedString::from(display_body),
        time_text: SharedString::from(time_text),
        status_label: SharedString::from(status_label(m.status, running, peers)),
        pinned: m.is_pinned,
        edited: m.edited_at.is_some(),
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

pub(crate) fn map_catalog_row(
    c: CatalogItem,
    author_label: &str,
    malware_revealed: bool,
) -> P2pCatalogRow {
    let cat_label = match c.category {
        TorrentCategory::Movie => "Кино",
        TorrentCategory::Series => "Сериал",
        TorrentCategory::Music => "Музыка",
        TorrentCategory::Software => "Софт",
        TorrentCategory::Game => "Игра",
        TorrentCategory::Book => "Книга",
        TorrentCategory::Other => "Другое",
    };
    let score = (c.approve_score - c.spam_score - c.malware_score).round() as i32;
    let total_votes = c.approve_score + c.spam_score + c.malware_score;
    let trust_pct = if total_votes > 0.0 {
        ((c.approve_score / total_votes) * 100.0)
            .round()
            .clamp(0.0, 100.0) as i32
    } else {
        50
    };
    let malware_blocked = c.malware_score > 1.5;
    let quarantined = c.is_hidden || malware_blocked;
    let trust_label = if malware_blocked {
        "Опасно"
    } else if quarantined {
        "Карантин"
    } else if score >= 3 {
        "Проверено"
    } else {
        "Новое"
    };
    let blake3_ok = c.content_blake3.len() == 64;
    let magnet = c.magnet_uri.unwrap_or_default();
    let ticket = c.file_ticket.unwrap_or_default();
    P2pCatalogRow {
        item_id: SharedString::from(c.id),
        room_id: SharedString::from(c.room_id.clone()),
        author_id: SharedString::from(if c.room_id.starts_with("catalog:") {
            ""
        } else {
            c.room_id.as_str()
        }),
        author_label: SharedString::from(author_label),
        title: SharedString::from(c.title),
        category_label: SharedString::from(cat_label),
        version_or_year: SharedString::from(c.version_or_year),
        tags_text: SharedString::from(c.tags.join(", ")),
        description: SharedString::from(c.description),
        trust_label: SharedString::from(trust_label),
        trust_score: score,
        trust_pct,
        blake3_ok,
        quarantined,
        malware_blocked,
        malware_revealed,
        has_magnet: !magnet.trim().is_empty(),
        magnet_uri: SharedString::from(magnet),
        has_ticket: !ticket.trim().is_empty(),
        file_ticket: SharedString::from(ticket),
    }
}

pub(crate) fn map_bookmark_row(b: BookmarkRecord) -> P2pBookmarkRow {
    let uri = b.magnet_uri.or(b.file_ticket).or(b.url).unwrap_or_default();
    P2pBookmarkRow {
        id: SharedString::from(b.id),
        title: SharedString::from(b.title),
        uri_or_ticket: SharedString::from(uri),
        notes: SharedString::from(b.source_chat_id),
    }
}

pub(crate) fn status_label(st: MessageStatus, running: bool, peers: i32) -> &'static str {
    match st {
        MessageStatus::Pending => {
            if !running {
                "В очереди (Eco)"
            } else if peers == 0 {
                "Ожидает пиров"
            } else {
                "Ожидает"
            }
        }
        MessageStatus::Sent => "Отпр.",
        MessageStatus::Delivered => "✓ Доставл.",
        MessageStatus::Read => "✓✓ Прочит.",
        MessageStatus::Failed => "Ошибка",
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
        let clean_path = if path_part.starts_with("ticket:") {
            String::new()
        } else {
            path_part.to_string()
        };
        return (true, secs, clean_path, label_part.to_string());
    }
    (false, 0, String::new(), body.to_string())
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
        .map(|t| {
            t.trim_matches(|c: char| {
                matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';')
            })
        })
        .find(|t| t.to_ascii_lowercase().starts_with(prefix))
        .unwrap_or("")
        .to_string()
}
