use serde::{Deserialize, Serialize};

/// User-created music playlist stored in SQLite (`music_custom_playlists`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomMusicPlaylist {
    pub id: String,
    pub name: String,
    pub source_url: String,
    pub track_count: usize,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Parsed track entry extracted from an `.m3u` / `.m3u8` file or URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct M3uParsedEntry {
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub location: String,
}

/// Splits `"Artist - Title"` or `"Artist — Title"` cleanly, falling back to `("Unknown", raw)`.
pub fn split_playlist_artist_title(raw: &str) -> (String, String) {
    let cleaned = raw.trim();
    for sep in [" — ", " – ", " - "] {
        if let Some((a, t)) = cleaned.split_once(sep) {
            let artist = a.trim();
            let title = t.trim();
            if !artist.is_empty() && !title.is_empty() {
                return (artist.to_string(), title.to_string());
            }
        }
    }
    ("Плейлист".to_string(), cleaned.to_string())
}

/// Parses `.m3u`/`.m3u8` content (supporting `#PLAYLIST:`, `#EXTINF:`, HTTP(S) streams,
/// local audio files, `magnet:` links, and plain `"Artist - Title"` lines).
pub fn parse_m3u_playlist(content: &str, fallback_name: &str) -> (String, Vec<M3uParsedEntry>) {
    let mut name = fallback_name.trim().to_string();
    if name.is_empty() {
        name = "Импортированный плейлист".to_string();
    }
    let mut entries = Vec::new();
    let mut pending_dur_ms: u64 = 0;
    let mut pending_label: Option<String> = None;

    for raw_line in content.trim_start_matches('\u{feff}').lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#PLAYLIST:") {
            let candidate = rest.trim();
            if !candidate.is_empty() {
                name = candidate.to_string();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            if let Some((dur_part, label_part)) = rest.split_once(',') {
                if let Ok(secs) = dur_part.trim().parse::<i64>() {
                    pending_dur_ms = secs.max(0) as u64 * 1000;
                }
                let lbl = label_part.trim();
                pending_label = if lbl.is_empty() {
                    None
                } else {
                    Some(lbl.to_string())
                };
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let is_url = line.starts_with("http://")
            || line.starts_with("https://")
            || line.starts_with("magnet:")
            || line.starts_with("file://");
        let looks_like_path = line.contains('\\')
            || line.starts_with('/')
            || line.to_ascii_lowercase().ends_with(".mp3")
            || line.to_ascii_lowercase().ends_with(".flac")
            || line.to_ascii_lowercase().ends_with(".m4a")
            || line.to_ascii_lowercase().ends_with(".ogg")
            || line.to_ascii_lowercase().ends_with(".opus")
            || line.to_ascii_lowercase().ends_with(".wav");

        let label = pending_label.take().unwrap_or_else(|| {
            if is_url || looks_like_path {
                line.rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(line)
                    .split('?')
                    .next()
                    .unwrap_or(line)
                    .trim_end_matches(".mp3")
                    .trim_end_matches(".flac")
                    .trim_end_matches(".m4a")
                    .replace('_', " ")
            } else {
                line.to_string()
            }
        });
        let (artist, title) = split_playlist_artist_title(&label);
        let location = if is_url || looks_like_path {
            line.to_string()
        } else {
            String::new()
        };

        if !title.is_empty() {
            entries.push(M3uParsedEntry {
                title,
                artist,
                duration_ms: pending_dur_ms,
                location,
            });
        }
        pending_dur_ms = 0;
        if entries.len() >= 500 {
            break;
        }
    }

    (name, entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_extm3u_with_playlist_name_and_streams() {
        let raw = "\u{feff}#EXTM3U\n#PLAYLIST:В дорогу\n#EXTINF:215,Кино - Группа крови\nhttps://example.com/kino.mp3\n#EXTINF:180,Земфира — Искала\n";
        let (name, items) = parse_m3u_playlist(raw, "Fallback");
        assert_eq!(name, "В дорогу");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].artist, "Кино");
        assert_eq!(items[0].title, "Группа крови");
        assert_eq!(items[0].duration_ms, 215_000);
        assert_eq!(items[0].location, "https://example.com/kino.mp3");
    }

    #[test]
    fn parses_plain_artist_title_lines() {
        let raw = "Daft Punk - One More Time\nRadiohead - Creep\n";
        let (name, items) = parse_m3u_playlist(raw, "Мой микс");
        assert_eq!(name, "Мой микс");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].artist, "Daft Punk");
        assert_eq!(items[0].location, "");
    }
}
