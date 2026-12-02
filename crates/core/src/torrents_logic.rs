use crate::models::{QualityTag, TorrentFilter, TorrentItem, TorrentSort, TorrentStatus};

pub const DEFAULT_PUBLIC_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "http://retracker.local/announce",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilterCounts {
    pub all: usize,
    pub active: usize,
    pub uhd_4k_hdr: usize,
    pub series: usize,
    pub done: usize,
}

/// Normalizes a magnet URI or raw 40-char hex / 32-char base32 infohash into a valid magnet link.
pub fn normalize_magnet_or_hash(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("magnet:?xt=urn:btih:") {
        return Some(trimmed.to_string());
    }
    let is_hex40 = trimmed.len() == 40 && trimmed.chars().all(|c| c.is_ascii_hexdigit());
    let is_b32 = trimmed.len() == 32
        && trimmed
            .chars()
            .all(|c| matches!(c.to_ascii_uppercase(), 'A'..='Z' | '2'..='7'));
    if is_hex40 || is_b32 {
        return Some(build_magnet_with_trackers(trimmed, ""));
    }
    None
}

/// Extracts a magnet link if clipboard text contains one (`magnet:?xt=urn:btih:...`).
pub fn extract_magnet_from_clipboard(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if let Some(pos) = trimmed.to_ascii_lowercase().find("magnet:?xt=urn:btih:") {
        let rest = &trimmed[pos..];
        let end = rest
            .find(|c: char| c.is_whitespace())
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        if candidate.len() >= 52 {
            return Some(candidate.to_string());
        }
    }
    None
}

/// Builds a magnet URI with restored public trackers so copied magnets connect quickly.
pub fn build_magnet_with_trackers(hash: &str, title: &str) -> String {
    let clean_hash = hash.trim().to_ascii_lowercase();
    let mut uri = format!("magnet:?xt=urn:btih:{clean_hash}");
    if !title.trim().is_empty() {
        uri.push_str("&dn=");
        uri.push_str(&percent_encode_basic(title.trim()));
    }
    for tr in DEFAULT_PUBLIC_TRACKERS {
        uri.push_str("&tr=");
        uri.push_str(&percent_encode_basic(tr));
    }
    uri
}

pub fn percent_encode_basic(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for byte in input.bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

pub fn count_filters(torrents: &[TorrentItem]) -> FilterCounts {
    let mut counts = FilterCounts {
        all: torrents.len(),
        ..Default::default()
    };
    for t in torrents {
        if matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
            || t.down_speed_bps > 0
        {
            counts.active += 1;
        }
        if t.tags.contains(&QualityTag::Uhd4K) || t.tags.contains(&QualityTag::Hdr) {
            counts.uhd_4k_hdr += 1;
        }
        if t.is_series {
            counts.series += 1;
        }
        if t.status == TorrentStatus::Done {
            counts.done += 1;
        }
    }
    counts
}

pub fn filter_and_sort_torrents(
    torrents: &[TorrentItem],
    filter: TorrentFilter,
    sort: TorrentSort,
) -> Vec<TorrentItem> {
    let mut result: Vec<TorrentItem> = torrents
        .iter()
        .filter(|t| match filter {
            TorrentFilter::All => true,
            TorrentFilter::Active => {
                matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
                    || t.down_speed_bps > 0
            }
            TorrentFilter::Uhd4kHdr => {
                t.tags.contains(&QualityTag::Uhd4K) || t.tags.contains(&QualityTag::Hdr)
            }
            TorrentFilter::Series => t.is_series,
            TorrentFilter::Done => t.status == TorrentStatus::Done,
        })
        .cloned()
        .collect();

    match sort {
        TorrentSort::Newest => result.sort_by(|a, b| {
            b.added_at
                .cmp(&a.added_at)
                .then_with(|| a.hash.cmp(&b.hash))
        }),
        TorrentSort::Oldest => result.sort_by(|a, b| {
            a.added_at
                .cmp(&b.added_at)
                .then_with(|| a.hash.cmp(&b.hash))
        }),
        TorrentSort::Name => result.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
                .then_with(|| a.hash.cmp(&b.hash))
        }),
        TorrentSort::Size => result.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.hash.cmp(&b.hash))
        }),
        TorrentSort::Speed => result.sort_by(|a, b| {
            b.down_speed_bps
                .cmp(&a.down_speed_bps)
                .then_with(|| b.added_at.cmp(&a.added_at))
                .then_with(|| a.hash.cmp(&b.hash))
        }),
    }
    result
}

pub fn detect_is_series(title: &str, video_file_count: usize) -> bool {
    if video_file_count >= 3 {
        return true;
    }
    let upper = title.to_uppercase();
    if upper.contains("SEASON")
        || upper.contains("СЕЗОН")
        || upper.contains("СЕРИИ")
        || upper.contains("СЕРИАЛ")
    {
        return true;
    }
    let bytes = upper.as_bytes();
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i] == b'S'
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2].is_ascii_digit()
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            return true;
        }
    }
    false
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed(bps: u64) -> String {
    format!("{}/s", format_bytes(bps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_raw_infohash_with_trackers() {
        let hash = "a94a8fe5ccb19ba61c4c0873d391e987982fbbd3";
        let magnet = normalize_magnet_or_hash(hash).expect("magnet");
        assert!(magnet.starts_with("magnet:?xt=urn:btih:a94a8fe5"));
        assert!(magnet.contains("&tr="));
    }

    #[test]
    fn extracts_magnet_from_clipboard_text() {
        let clip = "Check this: magnet:?xt=urn:btih:a94a8fe5ccb19ba61c4c0873d391e987982fbbd3&dn=Test now";
        let m = extract_magnet_from_clipboard(clip).expect("extracted");
        assert!(m.starts_with("magnet:?xt=urn:btih:a94a8fe5"));
        assert!(!m.contains("now"));
    }
}
