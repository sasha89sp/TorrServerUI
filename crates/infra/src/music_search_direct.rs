use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::task::JoinSet;
use torrserver_core::{
    music_query_track_relevance, track_dedup_key, MusicSearchFormat, MusicTrack,
};

use crate::music_search_soundcloud::{resolve_soundcloud_stream_url, search_soundcloud_keyless};
use crate::music_search_web::{search_hitmotop_keyless, search_sefon_keyless};
use crate::music_search_youtube::{resolve_youtube_audio_stream, search_youtube_music_keyless};
use crate::music_ytdlp::ytdlp_search_tracks;

fn provider_health_map() -> &'static Mutex<HashMap<&'static str, (bool, usize)>> {
    static MAP: OnceLock<Mutex<HashMap<&'static str, (bool, usize)>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_provider_health(provider: &'static str, ok: bool, count: usize) {
    if let Ok(mut g) = provider_health_map().lock() {
        g.insert(provider, (ok, count));
    }
}

/// Returns a compact single-line health summary of direct keyless music parsers.
pub fn music_provider_health_summary() -> String {
    let Ok(g) = provider_health_map().lock() else {
        return String::new();
    };
    if g.is_empty() {
        return String::new();
    }
    let order = [
        ("Hitmotop", "Hitmotop"),
        ("Sefon", "Sefon"),
        ("SoundCloud", "SoundCloud"),
        ("YouTube Music", "YouTube"),
        ("yt-dlp", "yt-dlp"),
    ];
    let parts: Vec<String> = order
        .iter()
        .filter_map(|(key, label)| {
            g.get(key).map(|(ok, cnt)| {
                if *ok {
                    format!("{label} ✓({cnt})")
                } else {
                    format!("{label} ✗")
                }
            })
        })
        .collect();
    parts.join(" • ")
}

#[derive(Debug, Clone, Default)]
pub struct DirectMusicSearchOutcome {
    pub tracks: Vec<MusicTrack>,
    pub provider_notes: Vec<String>,
}

/// Searches all keyless, login-free direct music sources concurrently (`Hitmotop`, `Sefon`,
/// `SoundCloud`, `YouTube Music`, plus optional local `yt-dlp`).
pub async fn search_direct_music_tracks(
    query: &str,
    format: MusicSearchFormat,
    proxy_url: Option<&str>,
    ytdlp_path: Option<&Path>,
    limit: usize,
) -> DirectMusicSearchOutcome {
    let clean = query.trim().to_string();
    if clean.is_empty() || format == MusicSearchFormat::Flac {
        // Direct HTTP sources provide MP3 / M4A; FLAC searches stay strictly on torrent trackers.
        return DirectMusicSearchOutcome::default();
    }

    let mut set: JoinSet<(&'static str, Vec<MusicTrack>)> = JoinSet::new();
    let p_owned = proxy_url.map(|s| s.to_string());

    {
        record_provider_health("Hitmotop", false, 0);
        let q = clean.clone();
        let p = p_owned.clone();
        set.spawn(async move { ("Hitmotop", search_hitmotop_keyless(&q, 10, p.as_deref()).await) });
    }
    {
        record_provider_health("Sefon", false, 0);
        let q = clean.clone();
        let p = p_owned.clone();
        set.spawn(async move { ("Sefon", search_sefon_keyless(&q, 8, p.as_deref()).await) });
    }
    {
        record_provider_health("SoundCloud", false, 0);
        let q = clean.clone();
        let p = p_owned.clone();
        set.spawn(async move {
            ("SoundCloud", search_soundcloud_keyless(&q, 10, p.as_deref()).await)
        });
    }
    {
        record_provider_health("YouTube Music", false, 0);
        let q = clean.clone();
        let p = p_owned.clone();
        set.spawn(async move {
            (
                "YouTube Music",
                search_youtube_music_keyless(&q, 10, p.as_deref()).await,
            )
        });
    }
    if let Some(bin) = ytdlp_path {
        record_provider_health("yt-dlp", false, 0);
        let q = clean.clone();
        let p = p_owned.clone();
        let bin_owned = bin.to_path_buf();
        set.spawn(async move {
            (
                "yt-dlp",
                ytdlp_search_tracks(&bin_owned, &q, 6, p.as_deref()).await,
            )
        });
    }

    let mut collected: Vec<(i32, MusicTrack)> = Vec::new();
    let mut notes = Vec::new();
    let deadline = tokio::time::sleep(Duration::from_secs(8));
    tokio::pin!(deadline);

    loop {
        tokio::select! {
            _ = &mut deadline => break,
            joined = set.join_next() => {
                match joined {
                    Some(Ok((prov, list))) => {
                        record_provider_health(prov, !list.is_empty(), list.len());
                        if !list.is_empty() {
                            notes.push(format!("{prov}: {}", list.len()));
                            for t in list {
                                let rel = music_query_track_relevance(
                                    &t.title,
                                    &t.artist,
                                    &t.file_name,
                                    &clean,
                                );
                                // Prefer Hitmotop/SoundCloud direct MP3 slightly when relevance ties
                                let prov_bonus = match t.source_provider.as_str() {
                                    "Hitmotop" | "Sefon" => 6,
                                    "SoundCloud" => 4,
                                    _ => 2,
                                };
                                collected.push((rel + prov_bonus, t));
                            }
                        }
                    }
                    Some(Err(_)) => {}
                    None => break,
                }
            }
        }
    }
    set.abort_all();

    collected.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = HashSet::new();
    let mut tracks = Vec::new();
    for (_score, track) in collected {
        let key = track_dedup_key(&track.artist, &track.title);
        if !key.is_empty() && !seen.insert(key) {
            continue;
        }
        tracks.push(track);
        if tracks.len() >= limit {
            break;
        }
    }

    DirectMusicSearchOutcome {
        tracks,
        provider_notes: notes,
    }
}

/// Resolves a direct/lazy `MusicTrack` (`ytm://...`, `sc-resolve://...`, or plain `https://...`)
/// into a fresh CDN URL + lowercase file extension ready to stream or save offline.
pub async fn resolve_direct_track_playback_url(
    track: &MusicTrack,
    ytdlp_path: Option<&Path>,
    proxy_url: Option<&str>,
) -> Result<(String, String), String> {
    let raw = track.stream_url.trim();
    if let Some(vid) = raw
        .strip_prefix("ytm://")
        .or_else(|| track.id.strip_prefix("ytm:"))
    {
        if !vid.is_empty() {
            if let Some((url, fmt)) = resolve_youtube_audio_stream(vid, ytdlp_path, proxy_url).await {
                let ext = if fmt.eq_ignore_ascii_case("OGG") {
                    "ogg"
                } else {
                    "m4a"
                };
                return Ok((url, ext.to_string()));
            }
            return Err("Не удалось получить аудиопоток с YouTube Music".to_string());
        }
    }

    if raw.starts_with("sc-resolve://") {
        if let Some(url) = resolve_soundcloud_stream_url(raw, proxy_url).await {
            return Ok((url, "mp3".to_string()));
        }
        return Err("Не удалось получить MP3-поток SoundCloud".to_string());
    }

    if raw.starts_with("http://") || raw.starts_with("https://") {
        let ext = track.effective_format().to_ascii_lowercase();
        let clean_ext = if matches!(ext.as_str(), "mp3" | "m4a" | "ogg" | "flac" | "opus" | "wav") {
            ext
        } else {
            "mp3".to_string()
        };
        return Ok((raw.to_string(), clean_ext));
    }

    Err("У трека отсутствует прямая ссылка на поток".to_string())
}
