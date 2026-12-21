use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use torrserver_core::{
    music_query_track_relevance, track_dedup_key, ActivityStatus, MusicProviderId,
    MusicProviderSettings, MusicSearchFormat, MusicTrack,
};

use crate::activity_trace::{trace_step, trace_step_timed};

use crate::music_search_extra::{
    resolve_archive_stream_url, search_archive_keyless, search_audius_keyless,
    search_custom_music_source, search_drivemusic_keyless,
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
        ("Audius", "Audius"),
        ("SoundCloud", "SoundCloud"),
        ("YouTube Music", "YouTube"),
        ("Drivemusic", "Drivemusic"),
        ("Archive", "Archive"),
        ("Custom", "Свой"),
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
    pub failed_providers: Vec<(&'static str, String)>,
}

/// Searches all default keyless direct music sources (kept backwards-compatible for existing callers).
pub async fn search_direct_music_tracks(
    query: &str,
    format: MusicSearchFormat,
    proxy_url: Option<&str>,
    ytdlp_path: Option<&Path>,
    limit: usize,
) -> DirectMusicSearchOutcome {
    let defaults = MusicProviderSettings::default();
    search_direct_music_tracks_with_settings(query, format, proxy_url, ytdlp_path, limit, &defaults)
        .await
}

async fn run_ru_direct_then_proxy<F, Fut>(proxy: Option<String>, f: F) -> Result<Vec<MusicTrack>, String>
where
    F: Fn(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<MusicTrack>, String>>,
{
    match f(None).await {
        Ok(list) if !list.is_empty() => Ok(list),
        direct_res => {
            if let Some(p) = proxy {
                if let Ok(list) = f(Some(p)).await {
                    if !list.is_empty() {
                        return Ok(list);
                    }
                }
            }
            direct_res
        }
    }
}

/// Searches enabled keyless direct music sources concurrently respecting user toggles,
/// priority order, smart RU-direct vs VPN routing, and custom URL template.
pub async fn search_direct_music_tracks_with_settings(
    query: &str,
    format: MusicSearchFormat,
    proxy_url: Option<&str>,
    ytdlp_path: Option<&Path>,
    limit: usize,
    providers: &MusicProviderSettings,
) -> DirectMusicSearchOutcome {
    let clean = query.trim().to_string();
    if clean.is_empty() || format == MusicSearchFormat::Flac {
        return DirectMusicSearchOutcome::default();
    }

    let enabled = providers.ordered_enabled();
    if enabled.is_empty() {
        return DirectMusicSearchOutcome {
            tracks: Vec::new(),
            provider_notes: vec!["Все прямые источники отключены".to_string()],
            failed_providers: Vec::new(),
        };
    }

    let enabled_len = enabled.len();
    trace_step("Музыка", ActivityStatus::Running, format!("Перебор источников для «{clean}» ({enabled_len})"), "DirectSearch", "");
    let t_search = Instant::now();
    let mut set: JoinSet<(&'static str, Result<Vec<MusicTrack>, String>)> = JoinSet::new();
    let p_owned = proxy_url.map(|s| s.to_string());
    let mut ytdlp_pending = false;

    for id in enabled {
        let q = clean.clone();
        let p = p_owned.clone();
        match id {
            MusicProviderId::Hitmotop => {
                record_provider_health("Hitmotop", false, 0);
                set.spawn(async move {
                    let res = run_ru_direct_then_proxy(p, |pr| {
                        let qq = q.clone();
                        async move { search_hitmotop_keyless(&qq, 10, pr.as_deref()).await }
                    })
                    .await;
                    ("Hitmotop", res)
                });
            }
            MusicProviderId::Sefon => {
                record_provider_health("Sefon", false, 0);
                set.spawn(async move {
                    let res = run_ru_direct_then_proxy(p, |pr| {
                        let qq = q.clone();
                        async move { search_sefon_keyless(&qq, 8, pr.as_deref()).await }
                    })
                    .await;
                    ("Sefon", res)
                });
            }
            MusicProviderId::SoundCloud => {
                record_provider_health("SoundCloud", false, 0);
                set.spawn(async move { ("SoundCloud", search_soundcloud_keyless(&q, 10, p.as_deref()).await) });
            }
            MusicProviderId::YouTubeMusic => {
                record_provider_health("YouTube Music", false, 0);
                set.spawn(async move { ("YouTube Music", search_youtube_music_keyless(&q, 10, p.as_deref()).await) });
            }
            MusicProviderId::Audius => {
                record_provider_health("Audius", false, 0);
                set.spawn(async move {
                    ("Audius", search_audius_keyless(&q, 10, p.as_deref()).await)
                });
            }
            MusicProviderId::Drivemusic => {
                record_provider_health("Drivemusic", false, 0);
                set.spawn(async move {
                    let res = run_ru_direct_then_proxy(p, |pr| {
                        let qq = q.clone();
                        async move { search_drivemusic_keyless(&qq, 8, pr.as_deref()).await }
                    })
                    .await;
                    ("Drivemusic", res)
                });
            }
            MusicProviderId::InternetArchive => {
                record_provider_health("Archive", false, 0);
                set.spawn(async move {
                    ("Archive", search_archive_keyless(&q, 6, p.as_deref()).await)
                });
            }
            MusicProviderId::Custom => {
                record_provider_health("Custom", false, 0);
                let cname = providers.custom_name.clone();
                let ctpl = providers.custom_url_template.clone();
                set.spawn(async move {
                    ("Custom", search_custom_music_source(&cname, &ctpl, &q, 10, p.as_deref()).await)
                });
            }
            MusicProviderId::YtDlp => {
                if let Some(bin) = ytdlp_path {
                    record_provider_health("yt-dlp", false, 0);
                    ytdlp_pending = true;
                    let bin_owned = bin.to_path_buf();
                    set.spawn(async move {
                        let list = ytdlp_search_tracks(&bin_owned, &q, 6, p.as_deref()).await;
                        ("yt-dlp", Ok(list))
                    });
                }
            }
        }
    }

    let mut collected: Vec<(i32, MusicTrack)> = Vec::new();
    let mut notes = Vec::new();
    let mut failed = Vec::new();
    let mut deadline = Box::pin(tokio::time::sleep(Duration::from_secs(9)));
    let mut extended_for_ytdlp = false;

    loop {
        tokio::select! {
            _ = &mut deadline => {
                if ytdlp_pending && collected.is_empty() && !extended_for_ytdlp {
                    extended_for_ytdlp = true;
                    deadline = Box::pin(tokio::time::sleep(Duration::from_secs(7)));
                    continue;
                }
                break;
            }
            joined = set.join_next() => {
                match joined {
                    Some(Ok((prov, Ok(list)))) => {
                        if prov == "yt-dlp" {
                            ytdlp_pending = false;
                        }
                        record_provider_health(prov, !list.is_empty(), list.len());
                        let step_ms = t_search.elapsed().as_millis() as u64;
                        if list.is_empty() {
                            trace_step_timed("Музыка", ActivityStatus::Skipped, "Совпадений не найдено", prov, step_ms, &clean);
                            failed.push((prov, "нет совпадений".to_string()));
                        } else {
                            trace_step_timed("Музыка", ActivityStatus::Success, format!("Найдено треков: {}", list.len()), prov, step_ms, &clean);
                            notes.push(format!("{prov}: {}", list.len()));
                            for t in list {
                                let rel = music_query_track_relevance(&t.title, &t.artist, &t.file_name, &clean);
                                let bonus = providers.priority_bonus(&t.source_provider);
                                collected.push((rel + bonus, t));
                            }
                        }
                    }
                    Some(Ok((prov, Err(err)))) => {
                        if prov == "yt-dlp" {
                            ytdlp_pending = false;
                        }
                        record_provider_health(prov, false, 0);
                        let step_ms = t_search.elapsed().as_millis() as u64;
                        trace_step_timed("Музыка", ActivityStatus::Retry, "Источник не ответил — перебор", prov, step_ms, &err);
                        failed.push((prov, err));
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
        failed_providers: failed,
    }
}

/// Resolves a direct/lazy `MusicTrack` (`ytm://`, `sc-resolve://`, `sc-resolve-hls://`, `archive-resolve://`, or `https://`)
/// into a fresh CDN URL + lowercase file extension ready to stream or save offline.
pub async fn resolve_direct_track_playback_url(
    track: &MusicTrack,
    ytdlp_path: Option<&Path>,
    proxy_url: Option<&str>,
) -> Result<(String, String), String> {
    let raw = track.stream_url.trim();
    let t0 = Instant::now();
    if let Some(vid) = raw.strip_prefix("ytm://").or_else(|| track.id.strip_prefix("ytm:")) {
        if !vid.is_empty() {
            trace_step("Музыка", ActivityStatus::Running, "Запрос потока YouTube / зеркал", "YouTube Music", vid);
            if let Some((url, fmt)) = resolve_youtube_audio_stream(vid, ytdlp_path, proxy_url).await {
                let ext = if fmt.eq_ignore_ascii_case("OGG") { "ogg" } else { "m4a" };
                trace_step_timed("Музыка", ActivityStatus::Success, format!("Поток получен ({fmt})"), "YouTube Music", t0.elapsed().as_millis() as u64, "");
                return Ok((url, ext.to_string()));
            }
            trace_step_timed("Музыка", ActivityStatus::Retry, "Поток YouTube недоступен", "YouTube Music", t0.elapsed().as_millis() as u64, vid);
            return Err("Не удалось получить аудиопоток с YouTube Music".to_string());
        }
    }
    if raw.starts_with("sc-resolve://") || raw.starts_with("sc-resolve-hls://") {
        trace_step("Музыка", ActivityStatus::Running, "Запрос потока SoundCloud", "SoundCloud", "");
        if let Some(url) = resolve_soundcloud_stream_url(raw, proxy_url).await {
            let ext = if raw.starts_with("sc-resolve-hls://") || url.contains(".m3u8") {
                "m3u8"
            } else {
                "mp3"
            };
            trace_step_timed("Музыка", ActivityStatus::Success, format!("Поток SoundCloud ({ext})"), "SoundCloud", t0.elapsed().as_millis() as u64, "");
            return Ok((url, ext.to_string()));
        }
        trace_step_timed("Музыка", ActivityStatus::Retry, "Поток SoundCloud недоступен", "SoundCloud", t0.elapsed().as_millis() as u64, "");
        return Err("Не удалось получить аудиопоток SoundCloud".to_string());
    }
    if raw.starts_with("archive-resolve://") {
        trace_step("Музыка", ActivityStatus::Running, "Запрос файла Archive.org", "Archive", "");
        return resolve_archive_stream_url(raw, proxy_url).await;
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        let ext = track.effective_format().to_ascii_lowercase();
        let clean_ext = if matches!(ext.as_str(), "mp3" | "m4a" | "ogg" | "flac" | "opus" | "wav" | "m3u8") {
            ext
        } else {
            "mp3".to_string()
        };
        return Ok((raw.to_string(), clean_ext));
    }
    Err("У трека отсутствует прямая ссылка на поток".to_string())
}
