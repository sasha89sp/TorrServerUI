use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    Desktop,
    Compact,
    Mobile,
}

pub fn compute_layout_mode(width_px: f32) -> LayoutMode {
    if width_px >= 1024.0 {
        LayoutMode::Desktop
    } else if width_px >= 640.0 {
        LayoutMode::Compact
    } else {
        LayoutMode::Mobile
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QualityTag {
    Uhd4K,
    Hdr,
    DolbyVision,
    FullHd1080p,
    Hevc,
    Av1,
    H264,
    Remux,
}

impl QualityTag {
    pub fn label(self) -> &'static str {
        match self {
            Self::Uhd4K => "4K",
            Self::Hdr => "HDR",
            Self::DolbyVision => "DV",
            Self::FullHd1080p => "1080p",
            Self::Hevc => "HEVC",
            Self::Av1 => "AV1",
            Self::H264 => "H.264",
            Self::Remux => "Remux",
        }
    }
}

pub fn parse_quality_tags(title: &str) -> Vec<QualityTag> {
    let upper = title.to_uppercase();
    let mut tags = Vec::new();
    let mut push_unique = |tag: QualityTag| {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    };

    if upper.contains("4K") || upper.contains("2160P") || upper.contains("UHD") {
        push_unique(QualityTag::Uhd4K);
    }
    if upper.contains("HDR") {
        push_unique(QualityTag::Hdr);
    }
    if upper.contains("DOLBY VISION")
        || upper.contains(" DV ")
        || upper.ends_with(" DV")
        || upper.contains(".DV.")
    {
        push_unique(QualityTag::DolbyVision);
    }
    if upper.contains("1080P") {
        push_unique(QualityTag::FullHd1080p);
    }
    if upper.contains("AV1") {
        push_unique(QualityTag::Av1);
    }
    if upper.contains("HEVC") || upper.contains("H.265") || upper.contains("X265") {
        push_unique(QualityTag::Hevc);
    }
    if upper.contains("H.264") || upper.contains("AVC") || upper.contains("X264") {
        push_unique(QualityTag::H264);
    }
    if upper.contains("REMUX") {
        push_unique(QualityTag::Remux);
    }
    tags
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentStatus {
    Active,
    Buffering,
    Done,
    Paused,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentFilter {
    All,
    Active,
    Uhd4kHdr,
    Series,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorrentSort {
    Newest,
    Oldest,
    Name,
    Size,
    Speed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TorrentFile {
    pub id: i32,
    pub path: String,
    pub size_bytes: u64,
    pub is_video: bool,
    pub watched: bool,
    pub codec: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerInfo {
    pub address: String,
    pub client: String,
    pub progress_pct: u8,
    pub speed_bps: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TorrentItem {
    pub hash: String,
    pub title: String,
    pub tracker: String,
    pub is_series: bool,
    pub size_bytes: u64,
    pub down_speed_bps: u64,
    pub up_speed_bps: u64,
    pub seeds: u32,
    pub peers: u32,
    pub cache_bytes: u64,
    pub preload_pct: u8,
    pub status: TorrentStatus,
    pub added_at: i64,
    pub tags: Vec<QualityTag>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineHealth {
    Offline,
    Connecting,
    Online,
    SiloIncompatible,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePreset {
    pub id: String,
    pub name: String,
    pub layout_json: String,
    pub revision: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TorrentNote {
    pub hash: String,
    pub note: String,
    pub watched_files_json: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticEvent {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

pub fn parse_watched_files_json(raw: &str) -> std::collections::HashSet<i32> {
    let mut out = std::collections::HashSet::new();
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    if trimmed.is_empty() {
        return out;
    }
    for part in trimmed.split(',') {
        if let Ok(id) = part.trim().parse::<i32>() {
            out.insert(id);
        }
    }
    out
}

pub fn format_watched_files_json(ids: &std::collections::HashSet<i32>) -> String {
    let mut sorted: Vec<i32> = ids.iter().copied().collect();
    sorted.sort_unstable();
    let body: Vec<String> = sorted.into_iter().map(|id| id.to_string()).collect();
    format!("[{}]", body.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_video_quality_and_codec_tags() {
        let tags = parse_quality_tags("Dune.Part.Two.2024.2160p.HDR10+.DV.HEVC.Remux.mkv");
        assert!(tags.contains(&QualityTag::Uhd4K));
        assert!(tags.contains(&QualityTag::Hdr));
        assert!(tags.contains(&QualityTag::DolbyVision));
        assert!(tags.contains(&QualityTag::Hevc));
        assert!(tags.contains(&QualityTag::Remux));
    }

    #[test]
    fn computes_responsive_layout_breakpoints() {
        assert_eq!(compute_layout_mode(1280.0), LayoutMode::Desktop);
        assert_eq!(compute_layout_mode(1024.0), LayoutMode::Desktop);
        assert_eq!(compute_layout_mode(800.0), LayoutMode::Compact);
        assert_eq!(compute_layout_mode(640.0), LayoutMode::Compact);
        assert_eq!(compute_layout_mode(390.0), LayoutMode::Mobile);
    }

    #[test]
    fn roundtrips_watched_file_ids_json() {
        let mut ids = std::collections::HashSet::new();
        ids.insert(5);
        ids.insert(1);
        ids.insert(12);
        let serialized = format_watched_files_json(&ids);
        assert_eq!(serialized, "[1,5,12]");
        let parsed = parse_watched_files_json(&serialized);
        assert_eq!(parsed, ids);
        assert!(parse_watched_files_json("[]").is_empty());
    }
}
