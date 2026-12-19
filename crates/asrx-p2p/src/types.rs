use serde::{Deserialize, Serialize};

/// Category taxonomy shared by offline `torrents_index.db` and P2P catalog rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentCategory {
    Movie,
    Series,
    Music,
    Software,
    Game,
    Book,
    Other,
}

impl TorrentCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
            Self::Music => "music",
            Self::Software => "software",
            Self::Game => "game",
            Self::Book => "book",
            Self::Other => "other",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.contains("music")
            || lower.contains("музык")
            || lower.contains("аудио")
            || lower.contains("flac")
            || lower.contains("mp3")
            || lower.contains("lossless")
        {
            Self::Music
        } else if lower.contains("series")
            || lower.contains("сериал")
            || lower.contains("tv")
            || lower.contains("anime")
            || lower.contains("аниме")
        {
            Self::Series
        } else if lower.contains("movie")
            || lower.contains("фильм")
            || lower.contains("кино")
            || lower.contains("video")
            || lower.contains("мульт")
        {
            Self::Movie
        } else if lower.contains("soft") || lower.contains("софт") || lower.contains("app") {
            Self::Software
        } else if lower.contains("game") || lower.contains("игр") {
            Self::Game
        } else if lower.contains("book") || lower.contains("книг") {
            Self::Book
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomType {
    Direct1to1,
    PrivateGroup,
    PublicChannel,
    CatalogRoom,
}

impl RoomType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct1to1 => "direct_1to1",
            Self::PrivateGroup => "private_group",
            Self::PublicChannel => "public_channel",
            Self::CatalogRoom => "catalog_room",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim() {
            "direct_1to1" => Self::Direct1to1,
            "private_group" => Self::PrivateGroup,
            "public_channel" => Self::PublicChannel,
            "catalog_room" => Self::CatalogRoom,
            _ => Self::PrivateGroup,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Pending,
    Sent,
    Delivered,
    Read,
    Failed,
}

impl MessageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sent => "sent",
            Self::Delivered => "delivered",
            Self::Read => "read",
            Self::Failed => "failed",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim() {
            "sent" => Self::Sent,
            "delivered" => Self::Delivered,
            "read" => Self::Read,
            "failed" => Self::Failed,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(i32)]
pub enum TrustLevel {
    Blocked = -1,
    Unknown = 0,
    Known = 1,
    Verified = 2,
    Trusted = 3,
}

impl TrustLevel {
    pub fn from_i32(v: i32) -> Self {
        match v {
            i32::MIN..=-1 => Self::Blocked,
            0 => Self::Unknown,
            1 => Self::Known,
            2 => Self::Verified,
            _ => Self::Trusted,
        }
    }

    /// Web of Trust weight contributed toward promoting a quarantined `pending_torrents` entry.
    pub fn quarantine_weight(self) -> f64 {
        match self {
            Self::Blocked => 0.0,
            Self::Unknown => 1.0,
            Self::Known => 1.25,
            Self::Verified => 1.75,
            Self::Trusted => 2.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub chat_id: String,
    pub sender_id: String,
    pub hlc: String,
    pub content: String,
    pub status: MessageStatus,
    pub is_read: bool,
    pub is_pinned: bool,
    pub edited_at: Option<i64>,
    pub is_deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogItem {
    pub id: String,
    pub room_id: String,
    pub category: TorrentCategory,
    pub title: String,
    pub version_or_year: String,
    pub tags: Vec<String>,
    pub description: String,
    pub thumb: Option<Vec<u8>>,
    pub magnet_uri: Option<String>,
    pub file_ticket: Option<String>,
    pub content_blake3: String,
    pub approve_score: f32,
    pub spam_score: f32,
    pub malware_score: f32,
    pub is_hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkRecord {
    pub id: String,
    pub source_chat_id: String,
    pub title: String,
    pub magnet_uri: Option<String>,
    pub file_ticket: Option<String>,
    pub url: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeerRecord {
    pub endpoint_id: String,
    pub display_name: String,
    pub first_seen: i64,
    pub last_seen: i64,
    pub trust_level: TrustLevel,
    pub seeding_score: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomRecord {
    pub room_id: String,
    pub room_type: RoomType,
    pub ttl_days: u32,
    pub slow_mode_sec: u32,
    pub max_msg_chars: u32,
    pub current_epoch: u64,
    pub encrypted_room_key: Vec<u8>,
    pub admin_ids: Vec<String>,
    pub ban_list: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRecord {
    pub hash: String,
    pub size: u64,
    pub local_path: String,
    pub chunk_bitmap: Vec<u8>,
    pub is_pinned: bool,
    pub downloaded_at: i64,
    pub last_accessed: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedTorrent {
    pub infohash: String,
    pub title: String,
    pub year: Option<u16>,
    pub category: TorrentCategory,
    pub size: u64,
    pub tracker: String,
    pub magnet_uri: String,
    pub added_at: i64,
    pub is_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreshTorrentMeta {
    pub infohash: String,
    pub title: String,
    pub year: Option<u16>,
    pub category: TorrentCategory,
    pub size: u64,
    pub tracker: String,
    pub magnet_uri: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexDbStats {
    pub verified_count: u64,
    pub pending_count: u64,
    pub epoch: u64,
    pub db_size_bytes: u64,
}

/// Extracts useful links (`magnet:?`, `iroh://` / `blob:`, `http(s)://`) from message text
/// for automatic indexing into `bookmarks`.
pub fn extract_bookmarks_from_message(
    msg_id: &str,
    chat_id: &str,
    content: &str,
    created_at: i64,
) -> Vec<BookmarkRecord> {
    let mut out = Vec::new();
    let title_hint = content
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Ссылка из чата")
        .trim()
        .chars()
        .take(96)
        .collect::<String>();

    for (idx, raw_tok) in content.split_whitespace().enumerate() {
        let tok = raw_tok.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';'));
        let lower = tok.to_ascii_lowercase();
        let (magnet_uri, file_ticket, url) = if lower.starts_with("magnet:?") {
            (Some(tok.to_string()), None, None)
        } else if lower.starts_with("iroh://") || lower.starts_with("blob:") {
            (None, Some(tok.to_string()), None)
        } else if lower.starts_with("https://") || lower.starts_with("http://") {
            (None, None, Some(tok.to_string()))
        } else {
            continue;
        };
        let bm_id = crate::crypto::blake3_hex(format!("{msg_id}:{idx}:{tok}").as_bytes());
        out.push(BookmarkRecord {
            id: bm_id[..24].to_string(),
            source_chat_id: chat_id.to_string(),
            title: title_hint.clone(),
            magnet_uri,
            file_ticket,
            url,
            created_at,
        });
    }
    out
}

/// Extracts lowercase 40-char hex or 32-char base32 infohash from a magnet URI if present.
pub fn extract_infohash_lossy(magnet: &str) -> Option<String> {
    let lower = magnet.to_ascii_lowercase();
    let idx = lower.find("xt=urn:btih:")?;
    let rest = &lower[idx + "xt=urn:btih:".len()..];
    let end = rest.find('&').unwrap_or(rest.len());
    let hash = rest[..end].trim();
    if hash.len() == 40 || hash.len() == 32 {
        Some(hash.to_string())
    } else {
        None
    }
}
