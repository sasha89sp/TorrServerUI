//! Tauri IPC commands for real Music charts, multi-provider search (9 sources),
//! lazy stream resolution, wave builder, and offline track saving.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use serde_json::Value;
use tauri::{AppHandle, State};
use torrserver_core::music::MusicSettings;
use torrserver_core::track_dedup_key;

use crate::backend::activity::{emit_activity, emit_activity_detailed};
use crate::backend::music::{
    fetch_music_charts, save_music_track_offline, search_music_tracks,
};
use crate::backend::music_providers::{search_configured_providers_with_diag, ProviderDiag};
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

fn music_http_client(backend: &BackendState) -> reqwest::Client {
    let route = crate::backend::module_vpn::resolve_module_route(&backend.userdata_dir, "music");
    if let Some(proxy_url) = route.proxy_url {
        if let Ok(p) = reqwest::Proxy::all(&proxy_url) {
            if let Ok(c) = reqwest::Client::builder()
                .proxy(p)
                .timeout(std::time::Duration::from_secs(12))
                .build()
            {
                return c;
            }
        }
    }
    backend.http.clone()
}

pub(crate) async fn search_all_music_sources(
    backend: &BackendState,
    query: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    search_all_music_sources_diag(backend, query, limit).await.0
}

pub(crate) async fn search_all_music_sources_diag_opts(
    backend: &BackendState,
    query: &str,
    limit: usize,
    allow_ytdlp: bool,
    allow_dz_it_fallback: bool,
) -> (Result<Vec<Value>, String>, String) {
    let cfg: MusicSettings = load_section(&backend.userdata_dir, "music_settings.json", "music");
    let client = music_http_client(backend);
    let (primary, diags) = search_configured_providers_with_diag(
        &client,
        &backend.userdata_dir,
        query,
        limit,
        allow_ytdlp && cfg.ytdlp_enabled,
        &cfg.providers,
    )
    .await;
    let diag_str = diags
        .iter()
        .map(ProviderDiag::format_short)
        .collect::<Vec<_>>()
        .join(" · ");
    if !allow_dz_it_fallback || primary.len() >= limit.min(10) {
        return (Ok(primary), diag_str);
    }
    let fallback = search_music_tracks(&client, query, limit)
        .await
        .unwrap_or_default();
    let fb_note = if fallback.is_empty() { String::new() } else { format!(" · Dz/iT={}", fallback.len()) };
    (Ok(merge_unique_tracks(primary, fallback, limit)), format!("{diag_str}{fb_note}"))
}

pub(crate) async fn search_all_music_sources_diag(
    backend: &BackendState,
    query: &str,
    limit: usize,
) -> (Result<Vec<Value>, String>, String) {
    search_all_music_sources_diag_opts(backend, query, limit, true, true).await
}

async fn fetch_charts_with_fallback_diag(
    backend: &BackendState,
    limit: usize,
) -> (Result<Vec<Value>, String>, String) {
    let client = music_http_client(backend);
    let chart_t0 = Instant::now();
    let ((ru_res, ru_diag), (chart_res, chart_ms)) = tokio::join!(
        search_all_music_sources_diag_opts(backend, "русские хиты", limit, false, false),
        async {
            let r = fetch_music_charts(&client, limit).await;
            (r, chart_t0.elapsed().as_millis() as u64)
        }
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
    let chart_cnt = chart_rows.len();
    let full_diag = if ru_diag.is_empty() {
        format!("Charts={chart_cnt}({chart_ms}ms)")
    } else {
        format!("{ru_diag} · Charts={chart_cnt}({chart_ms}ms)")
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
        return (Ok(merged), full_diag);
    }
    let (fb_res, fb_diag) = search_all_music_sources_diag(backend, "хиты", limit).await;
    if let Ok(fallback) = fb_res {
        if !fallback.is_empty() {
            return (Ok(fallback), format!("{full_diag} | fb: {fb_diag}"));
        }
    }
    (Err("Музыкальные источники не вернули треков (проверьте интернет или включите AWG/Tor)".to_string()), full_diag)
}

#[tauri::command]
pub async fn music_fetch_charts(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    let t0 = Instant::now();
    let (res, diag) = fetch_charts_with_fallback_diag(&backend, limit.unwrap_or(35)).await;
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(rows) => emit_activity_detailed(&app, &backend.userdata_dir, "Музыка", "ok", "Загрузка чартов", &format!("Загружено {} треков", rows.len()), "Charts/Providers", dur, None, Some(diag), None),
        Err(err) => emit_activity_detailed(&app, &backend.userdata_dir, "Музыка", "error", "Ошибка загрузки чартов", err, "Charts/Providers", dur, None, Some(diag), None),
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
    let (res, diag) = if query.trim().is_empty() {
        fetch_charts_with_fallback_diag(&backend, lim).await
    } else {
        search_all_music_sources_diag(&backend, &query, lim).await
    };
    let dur = t0.elapsed().as_millis() as u64;
    match &res {
        Ok(rows) => emit_activity_detailed(&app, &backend.userdata_dir, "Музыка", "ok", "Поиск музыки", &format!("«{query}»: найдено {}", rows.len()), "Providers", dur, None, Some(diag), None),
        Err(err) => emit_activity_detailed(&app, &backend.userdata_dir, "Музыка", "error", "Ошибка поиска музыки", &format!("«{query}»: {err}"), "Providers", dur, None, Some(diag), None),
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
    exclude_keys: Option<Vec<String>>,
) -> Result<Vec<Value>, String> {
    let t0 = Instant::now();
    let sg = subgenre.unwrap_or_default();
    let fam = familiarity.unwrap_or_else(|| "Баланс".to_string());
    let excl = exclude_keys.unwrap_or_default();
    let client = music_http_client(&backend);
    let taste = backend.db.get_music_taste_snapshot();
    let (rows, diag) = crate::backend::music_wave::build_smart_wave(
        &client,
        &backend.userdata_dir,
        &genre,
        &language,
        &vibe,
        &sg,
        &fam,
        &taste,
        &excl,
        35,
    )
    .await;
    let dur = t0.elapsed().as_millis() as u64;
    emit_activity_detailed(
        &app,
        &backend.userdata_dir,
        "Музыка",
        if rows.is_empty() { "warn" } else { "ok" },
        "Пересобрана «Моя волна»",
        &format!("Найдено {} треков ({genre} / {sg} / {language} / {vibe} / {fam}, вкус: {} артист.)", rows.len(), taste.top_artists.len()),
        "WaveEngine",
        dur,
        None,
        Some(diag),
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
