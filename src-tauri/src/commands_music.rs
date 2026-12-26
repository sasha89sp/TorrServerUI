//! Tauri IPC commands for real Music charts, multi-provider search (9 sources),
//! lazy stream resolution, wave builder, and offline track saving.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use tauri::{AppHandle, State};
use torrserver_core::music::MusicSettings;
use torrserver_core::track_dedup_key;

use crate::backend::activity::emit_activity;
use crate::backend::music::{
    fetch_music_charts, save_music_track_offline, search_music_tracks,
};
use crate::backend::music_providers::search_configured_providers;
use crate::backend::music_stream_proxy::resolve_music_track_with_fallback;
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

pub(crate) async fn search_all_music_sources(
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

async fn fetch_charts_with_fallback(
    backend: &BackendState,
    limit: usize,
) -> Result<Vec<Value>, String> {
    // Always fetch Russian tracks from configured providers (Hitmotop/Sefon/Drivemusic/etc.)
    // in parallel with global charts so "Моя волна" is never stuck on a single 128 kbps Deezer feed.
    let (ru_res, chart_res) = tokio::join!(
        search_all_music_sources(backend, "русские хиты", limit),
        fetch_music_charts(&backend.http, limit)
    );
    let ru_rows: Vec<Value> = ru_res.unwrap_or_default();
    let chart_rows: Vec<Value> = match chart_res {
        Ok(rows) => rows
            .into_iter()
            .filter(|r| {
                r.get("stream_url")
                    .and_then(Value::as_str)
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    let mut mixed = Vec::with_capacity(limit);
    let max_len = ru_rows.len().max(chart_rows.len());
    for i in 0..max_len {
        if i < ru_rows.len() {
            mixed.push(ru_rows[i].clone());
        }
        if i < chart_rows.len() {
            mixed.push(chart_rows[i].clone());
        }
    }
    let merged = merge_unique_tracks(Vec::new(), mixed, limit);
    if !merged.is_empty() {
        return Ok(merged);
    }
    if let Ok(fallback) = search_all_music_sources(backend, "хиты", limit).await {
        if !fallback.is_empty() {
            return Ok(fallback);
        }
    }
    Err("Музыкальные источники не вернули треков (проверьте интернет или включите AWG/Tor)".to_string())
}

#[tauri::command]
pub async fn music_fetch_charts(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    let t0 = Instant::now();
    let res = fetch_charts_with_fallback(&backend, limit.unwrap_or(35)).await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(rows) => emit_activity(&app, &backend.userdata_dir, "Музыка", "ok", "Загрузка чартов", &format!("Загружено {} треков", rows.len()), "Charts/Providers", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Музыка", "error", "Ошибка загрузки чартов", err, "Charts/Providers", dur, None),
    };
    res
}

#[tauri::command]
pub async fn music_search_tracks(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    let t0 = Instant::now();
    let lim = limit.unwrap_or(30);
    let res = if query.trim().is_empty() {
        fetch_charts_with_fallback(&backend, lim).await
    } else {
        search_all_music_sources(&backend, &query, lim).await
    };
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(rows) => emit_activity(&app, &backend.userdata_dir, "Музыка", "ok", "Поиск музыки", &format!("«{query}»: найдено {}", rows.len()), "Providers", dur, None),
        Err(err) => emit_activity(&app, &backend.userdata_dir, "Музыка", "error", "Ошибка поиска музыки", &format!("«{query}»: {err}"), "Providers", dur, None),
    };
    res
}

#[tauri::command]
pub async fn music_build_wave(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    genre: String,
    language: String,
    vibe: String,
    subgenre: Option<String>,
    familiarity: Option<String>,
) -> Result<Vec<Value>, String> {
    let sg = subgenre.unwrap_or_default();
    let fam = familiarity.unwrap_or_else(|| "Баланс".to_string());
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
    if fam.contains("Новые") {
        parts.push("новинки");
    }
    let query = parts.join(" ");
    let mut rows = if query.is_empty() {
        fetch_charts_with_fallback(&backend, 35).await?
    } else {
        search_all_music_sources(&backend, &query, 35).await?
    };
    if fam.contains("любимое") {
        rows.sort_by_key(|r| {
            let liked = r.get("liked").and_then(Value::as_bool).unwrap_or(false);
            let br = r.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
            (!liked, std::cmp::Reverse(br))
        });
    } else if fam.contains("Новые") {
        rows.reverse();
    }
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Музыка",
        "ok",
        "Пересобрана «Моя волна»",
        &format!("Найдено {} треков ({genre} / {sg} / {language} / {vibe} / {fam})", rows.len()),
        "Providers + Deezer/iTunes",
        180,
        None,
    );
    Ok(rows)
}

#[tauri::command]
pub async fn music_resolve_stream_url(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    stream_url: String,
    artist: Option<String>,
    title: Option<String>,
) -> Result<String, String> {
    let t0 = Instant::now();
    let label = format!(
        "{} — {}",
        artist.as_deref().unwrap_or("?"),
        title.as_deref().unwrap_or("?")
    );
    let res = crate::backend::music_stream_proxy::resolve_music_track_with_fallback(
        &backend.http,
        &backend.userdata_dir,
        &backend.process_mgr,
        &stream_url,
        artist.as_deref(),
        title.as_deref(),
    )
    .await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(resolved) => {
            let kind = if resolved.starts_with("http://127.0.0.1:") { "локальный прокси" } else { "прямой URL" };
            emit_activity(&app, &backend.userdata_dir, "Музыка", "ok", "Резолв потока трека", &format!("{label} → {kind}"), "MusicPlay", dur, None);
        }
        Err(err) => {
            emit_activity(&app, &backend.userdata_dir, "Музыка", "error", "Ошибка резолва трека", &format!("{label}: {err}"), "MusicPlay", dur, None);
        }
    };
    res
}

#[tauri::command]
pub async fn music_save_track_offline(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    stream_url: String,
    artist: String,
    title: String,
) -> Result<String, String> {
    let direct_url = resolve_music_track_with_fallback(
        &backend.http,
        &backend.userdata_dir,
        &backend.process_mgr,
        &stream_url,
        Some(&artist),
        Some(&title),
    )
    .await?;
    let client = if direct_url.starts_with("http://127.0.0.1:") || direct_url.starts_with("http://localhost:") {
        reqwest::Client::builder().no_proxy().build().unwrap_or_else(|_| backend.http.clone())
    } else {
        backend.http.clone()
    };
    let saved = save_music_track_offline(&client, &backend.userdata_dir, &direct_url, &artist, &title).await?;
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
