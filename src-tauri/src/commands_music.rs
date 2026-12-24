//! Tauri IPC commands for real Music charts, multi-provider search (9 sources),
//! lazy stream resolution, wave builder, and offline track saving.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};
use torrserver_core::music::MusicSettings;
use torrserver_core::track_dedup_key;

use crate::backend::activity::emit_activity;
use crate::backend::music::{
    fetch_music_charts, save_music_track_offline, search_music_tracks,
};
use crate::backend::music_providers::search_configured_providers;
use crate::backend::music_resolve::resolve_music_stream_url;
use crate::backend::settings_modules::load_section;
use crate::backend::BackendState;

fn merge_unique_tracks(mut primary: Vec<Value>, fallback: Vec<Value>, limit: usize) -> Vec<Value> {
    let mut seen: HashSet<String> = primary
        .iter()
        .map(|r| {
            let a = r.get("artist").and_then(Value::as_str).unwrap_or("");
            let t = r.get("title").and_then(Value::as_str).unwrap_or("");
            track_dedup_key(a, t)
        })
        .filter(|k| !k.is_empty())
        .collect();
    for r in fallback {
        if primary.len() >= limit {
            break;
        }
        let a = r.get("artist").and_then(Value::as_str).unwrap_or("");
        let t = r.get("title").and_then(Value::as_str).unwrap_or("");
        let k = track_dedup_key(a, t);
        if k.is_empty() || seen.insert(k) {
            primary.push(r);
        }
    }
    primary.truncate(limit);
    primary
}

async fn search_all_music_sources(
    backend: &BackendState,
    query: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let cfg: MusicSettings = load_section(&backend.userdata_dir, "music_settings.json", "music");
    let primary = search_configured_providers(
        &backend.http,
        &backend.userdata_dir,
        query,
        limit,
        cfg.ytdlp_enabled,
        &cfg.providers,
    )
    .await;
    if primary.len() >= limit.min(10) {
        return Ok(primary);
    }
    let fallback = search_music_tracks(&backend.http, query, limit)
        .await
        .unwrap_or_default();
    Ok(merge_unique_tracks(primary, fallback, limit))
}

#[tauri::command]
pub async fn music_fetch_charts(
    backend: State<'_, Arc<BackendState>>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    fetch_music_charts(&backend.http, limit.unwrap_or(35)).await
}

#[tauri::command]
pub async fn music_search_tracks(
    backend: State<'_, Arc<BackendState>>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    let lim = limit.unwrap_or(30);
    if query.trim().is_empty() {
        return fetch_music_charts(&backend.http, lim).await;
    }
    search_all_music_sources(&backend, &query, lim).await
}

#[tauri::command]
pub async fn music_build_wave(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    genre: String,
    language: String,
    vibe: String,
    subgenre: Option<String>,
) -> Result<Vec<Value>, String> {
    let sg = subgenre.unwrap_or_default();
    let mut parts: Vec<&str> = Vec::new();
    let g = genre.trim();
    if !g.is_empty() && g != "Все" {
        parts.push(g);
    }
    let s = sg.trim();
    if !s.is_empty() && s != "Любой" {
        parts.push(s);
    }
    let l = language.trim();
    if l.eq_ignore_ascii_case("Русский") {
        parts.push("русская музыка");
    } else if l.eq_ignore_ascii_case("Иностранный") {
        parts.push("hits");
    }
    let v = vibe.trim();
    if !v.is_empty() && v != "Любое" {
        parts.push(v);
    }
    let query = parts.join(" ");
    let rows = if query.is_empty() {
        fetch_music_charts(&backend.http, 35).await?
    } else {
        search_all_music_sources(&backend, &query, 35).await?
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Пересобрана «Моя волна»",
        &format!("Найдено {} треков ({genre} / {sg} / {language} / {vibe})", rows.len()),
        "Providers + Deezer/iTunes",
        180,
        None,
    );
    Ok(rows)
}

#[tauri::command]
pub async fn music_resolve_stream_url(
    backend: State<'_, Arc<BackendState>>,
    stream_url: String,
) -> Result<String, String> {
    resolve_music_stream_url(&backend.http, &backend.userdata_dir, &stream_url).await
}

#[tauri::command]
pub async fn music_save_track_offline(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    stream_url: String,
    artist: String,
    title: String,
) -> Result<String, String> {
    let direct_url = resolve_music_stream_url(&backend.http, &backend.userdata_dir, &stream_url).await?;
    let saved = save_music_track_offline(&backend.http, &backend.userdata_dir, &direct_url, &artist, &title).await?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Трек сохранён офлайн",
        &format!("{artist} — {title}"),
        "Downloads/Music",
        120,
        None,
    );
    Ok(saved)
}
