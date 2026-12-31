//! Unified search preset orchestration:
//! - `movies`: classic RuTor + JacRed + RuTracker cinema/series search
//! - `all_torrents`: unrestricted tracker search (games, software, archives, ebooks, media)
//! - `music`: parallel merge of 9 online music parsers + FLAC/MP3/Discography torrent trackers

use serde_json::{json, Value};

use crate::backend::search::{run_search_full_opts, SearchRunConfig};
use crate::backend::search_rutor::SearchQueryOptions;
use crate::backend::BackendState;
use crate::commands_music::search_all_music_sources;

fn infer_unrestricted_type(raw_low: &str) -> &'static str {
    if raw_low.contains("repack")
        || raw_low.contains("fitgirl")
        || raw_low.contains("dodi")
        || raw_low.contains("xatab")
        || raw_low.contains("steam-rip")
        || raw_low.contains("gog")
        || raw_low.contains("codex")
        || raw_low.contains("rune")
        || raw_low.contains("tenoke")
        || raw_low.contains("pc]")
        || raw_low.contains("[pc]")
        || raw_low.contains("nsw")
        || raw_low.contains("ps4")
        || raw_low.contains("ps5")
        || raw_low.contains("игра")
    {
        return "Игра";
    }
    if raw_low.contains("x64")
        || raw_low.contains("x86")
        || raw_low.contains("portable")
        || raw_low.contains("repack by")
        || raw_low.contains(".exe")
        || raw_low.contains(".msi")
        || raw_low.contains("windows")
        || raw_low.contains("macos")
        || raw_low.contains("adobe")
        || raw_low.contains("office")
        || raw_low.contains("linux")
        || raw_low.contains("android")
        || raw_low.contains(".apk")
    {
        return "Софт";
    }
    if is_audio_torrent(raw_low) {
        return "Альбом";
    }
    if raw_low.contains("s0")
        || raw_low.contains("сезон")
        || raw_low.contains("серии")
        || raw_low.contains("сериал")
    {
        return "Сериал";
    }
    if raw_low.contains("2160p")
        || raw_low.contains("1080p")
        || raw_low.contains("720p")
        || raw_low.contains("bdrip")
        || raw_low.contains("web-dl")
        || raw_low.contains("webdl")
        || raw_low.contains("remux")
        || raw_low.contains("hdrip")
    {
        return "Фильм";
    }
    "Файл"
}

fn is_audio_torrent(raw_low: &str) -> bool {
    const AUDIO_KWS: &[&str] = &[
        "flac",
        "mp3",
        "lossless",
        "alac",
        "ape",
        "wav",
        "ogg",
        "aac",
        "sacd",
        "vinyl",
        "дискография",
        "discography",
        "альбом",
        "album",
        "soundtrack",
        "ost",
        "kbps",
        "320",
        "24bit",
        "24-bit",
        "музыка",
        "сборник",
        "аудио",
        "dts-cd",
    ];
    AUDIO_KWS.iter().any(|k| raw_low.contains(k))
}

fn detect_audio_format(raw_low: &str) -> &'static str {
    if raw_low.contains("flac") || raw_low.contains("lossless") || raw_low.contains("alac") || raw_low.contains("ape") || raw_low.contains("sacd") {
        "FLAC"
    } else if raw_low.contains("mp3") || raw_low.contains("320") || raw_low.contains("kbps") {
        "MP3"
    } else if raw_low.contains("wav") {
        "WAV"
    } else if raw_low.contains("aac") || raw_low.contains("m4a") {
        "AAC"
    } else {
        "AUDIO"
    }
}

fn readable_raw_title(raw: &str) -> String {
    raw.replace('\n', " ")
        .replace('\r', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_all_torrents_rows(rows: Vec<Value>) -> Vec<Value> {
    rows.into_iter()
        .map(|mut row| {
            let raw_name = row
                .get("raw_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let raw_low = raw_name.to_lowercase();
            let inferred = infer_unrestricted_type(&raw_low);
            let cur_title_short = row
                .get("title")
                .and_then(Value::as_str)
                .map(|s| s.chars().count() < 3)
                .unwrap_or(true);
            let readable = readable_raw_title(&raw_name);
            if let Some(obj) = row.as_object_mut() {
                obj.insert("type".to_string(), json!(inferred));
                if !readable.is_empty()
                    && (!matches!(inferred, "Фильм" | "Сериал") || cur_title_short)
                {
                    obj.insert("title".to_string(), json!(readable));
                }
                if inferred == "Альбом" {
                    obj.insert("format".to_string(), json!(detect_audio_format(&raw_low)));
                }
            }
            row
        })
        .collect()
}

fn prepare_music_tracker_rows(rows: Vec<Value>) -> Vec<Value> {
    rows.into_iter()
        .filter_map(|mut row| {
            let raw_name = row
                .get("raw_name")
                .or_else(|| row.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let raw_low = raw_name.to_lowercase();
            if !is_audio_torrent(&raw_low) {
                return None;
            }
            let fmt = detect_audio_format(&raw_low);
            let readable = readable_raw_title(&raw_name);
            let artist_guess = readable
                .split(" - ")
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 64)
                .unwrap_or("Раздача (Трекер)")
                .to_string();
            if let Some(obj) = row.as_object_mut() {
                obj.insert("type".to_string(), json!("Альбом"));
                obj.insert("title".to_string(), json!(readable));
                obj.insert("artist".to_string(), json!(artist_guess));
                obj.insert("format".to_string(), json!(fmt));
                obj.insert("quality".to_string(), json!(fmt));
                obj.insert("source".to_string(), json!("tracker"));
            }
            Some(row)
        })
        .collect()
}

/// Runs search according to selected preset: `"movies"`, `"all_torrents"`, or `"music"`.
pub async fn run_search_with_preset(
    backend: &BackendState,
    query: &str,
    cfg: &SearchRunConfig,
    preset: &str,
) -> Result<(Vec<Value>, String), String> {
    run_search_with_preset_opts(backend, query, cfg, preset, &SearchQueryOptions::default()).await
}

pub async fn run_search_with_preset_opts(
    backend: &BackendState,
    query: &str,
    cfg: &SearchRunConfig,
    preset: &str,
    opts: &SearchQueryOptions,
) -> Result<(Vec<Value>, String), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok((Vec::new(), "empty".to_string()));
    }

    match preset.trim().to_ascii_lowercase().as_str() {
        "all_torrents" | "all" => {
            let (rows, src) = run_search_full_opts(&backend.http, trimmed, cfg, opts).await?;
            Ok((normalize_all_torrents_rows(rows), format!("Без ограничений · {src}")))
        }
        "music" => {
            let music_query_torrents = if is_audio_torrent(&trimmed.to_lowercase()) {
                trimmed.to_string()
            } else {
                format!("{trimmed} flac mp3")
            };
            let (parsers_res, direct_torrents_res, tagged_torrents_res) = tokio::join!(
                search_all_music_sources(backend, trimmed, 35),
                run_search_full_opts(&backend.http, trimmed, cfg, opts),
                run_search_full_opts(&backend.http, &music_query_torrents, cfg, opts)
            );

            let mut out: Vec<Value> = Vec::new();
            let mut sources: Vec<String> = Vec::new();
            let mut parsers_err: Option<String> = None;

            match parsers_res {
                Ok(mut tracks) => {
                    if !tracks.is_empty() {
                        for t in &mut tracks {
                            if let Some(obj) = t.as_object_mut() {
                                if obj.get("source").and_then(Value::as_str).unwrap_or("").is_empty() {
                                    obj.insert("source".to_string(), json!("parser"));
                                }
                                if obj.get("format").and_then(Value::as_str).unwrap_or("").is_empty() {
                                    obj.insert("format".to_string(), json!("MP3"));
                                }
                            }
                        }
                        sources.push(format!("Музыка онлайн ({})", tracks.len()));
                        out.append(&mut tracks);
                    }
                }
                Err(err) => {
                    parsers_err = Some(err);
                }
            }

            let mut tracker_combined: Vec<Value> = Vec::new();
            if let Ok((rows, _)) = direct_torrents_res {
                tracker_combined.extend(prepare_music_tracker_rows(rows));
            }
            if let Ok((rows, _)) = tagged_torrents_res {
                tracker_combined.extend(prepare_music_tracker_rows(rows));
            }
            let mut seen_hashes = std::collections::HashSet::new();
            let mut unique_trackers: Vec<Value> = Vec::new();
            for row in tracker_combined {
                let h = row
                    .get("infohash")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase();
                if h.is_empty() || seen_hashes.insert(h) {
                    unique_trackers.push(row);
                }
            }
            if !unique_trackers.is_empty() {
                sources.push(format!("Торрент-трекеры ({})", unique_trackers.len()));
                out.extend(unique_trackers);
            }

            if !out.is_empty() {
                return Ok((out, sources.join(" + ")));
            }
            if let Some(err) = parsers_err {
                return Err(err);
            }
            Ok((Vec::new(), "Музыка + Трекеры".to_string()))
        }
        "movies" | "cinema" | "" => {
            let (rows, src) = run_search_full_opts(&backend.http, trimmed, cfg, opts).await?;
            let filtered: Vec<Value> = rows
                .into_iter()
                .filter(|row| {
                    let raw_name = row
                        .get("raw_name")
                        .or_else(|| row.get("title"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    !torrserver_core::genres::is_likely_non_video_release(raw_name)
                })
                .collect();
            Ok((filtered, src))
        }
        _ => run_search_full_opts(&backend.http, trimmed, cfg, opts).await,
    }
}
