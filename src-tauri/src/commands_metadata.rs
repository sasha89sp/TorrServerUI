//! IPC commands for Module 1: Open/keyless metadata settings, cache maintenance, live probe, and rating diagnostics.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, State};

use crate::backend::activity::{emit_activity, emit_activity_detailed};
use crate::backend::metadata::{
    clear_cache, get_cache_stats, get_keys_status, load_metadata_settings,
    load_tauri_metadata_settings, probe_metadata_cascade, save_keys, save_tauri_metadata_settings,
    MetadataCacheStats, MetadataKeysStatus, MetadataProbeResult, TauriMetadataSettings,
};
use crate::backend::metadata_cache::{prune_cache_frames, sync_poster_to_matrix};
use crate::backend::metadata_cascade::{
    resolve_media_metadata as resolve_cascade, ResolvedMetadata,
};
use crate::backend::metadata_match::{
    fetch_rutor_topic_ratings, looks_like_series_title, sanitize_release_year,
};
use crate::backend::metadata_ratings::{
    build_proxy_client_list, enrich_metadata_with_ratings,
    enrich_metadata_with_ratings_with_prefetched,
};
use crate::backend::BackendState;

static META_MISS_LOG_BUDGET: AtomicUsize = AtomicUsize::new(0);
static META_HIT_LOG_BUDGET: AtomicUsize = AtomicUsize::new(0);
static META_LOGGED_KEYS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static META_INFLIGHT_LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    OnceLock::new();
static META_RECENT_CACHE: OnceLock<Mutex<HashMap<String, (Instant, Option<ResolvedMetadata>)>>> =
    OnceLock::new();

fn inflight_lock_for(key: &str) -> Arc<tokio::sync::Mutex<()>> {
    let map = META_INFLIGHT_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    match map.lock() {
        Ok(mut g) => {
            if g.len() > 256 {
                g.retain(|_, v| Arc::strong_count(v) > 1);
            }
            g.entry(key.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        }
        Err(_) => Arc::new(tokio::sync::Mutex::new(())),
    }
}

fn recent_meta_ttl(val: &Option<ResolvedMetadata>) -> Duration {
    if val.is_some() {
        Duration::from_secs(300)
    } else {
        Duration::from_secs(180)
    }
}

fn get_recent_meta(key: &str) -> Option<Option<ResolvedMetadata>> {
    let map = META_RECENT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let now = Instant::now();
    let g = map.lock().ok()?;
    let (at, val) = g.get(key)?;
    if now.duration_since(*at) < recent_meta_ttl(val) {
        Some(val.clone())
    } else {
        None
    }
}

fn put_recent_meta(key: &str, val: Option<ResolvedMetadata>) {
    let map = META_RECENT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        if g.len() > 250 {
            let now = Instant::now();
            g.retain(|_, (at, v)| now.duration_since(*at) < recent_meta_ttl(v));
        }
        g.insert(key.to_string(), (Instant::now(), val));
    }
}

fn should_log_meta_once(title: &str, has_rating: bool) -> bool {
    let key = format!("{}|{has_rating}", title.trim().to_lowercase());
    let set = META_LOGGED_KEYS.get_or_init(|| Mutex::new(HashSet::new()));
    match set.lock() {
        Ok(mut g) => {
            if g.len() > 2000 {
                g.clear();
            }
            g.insert(key)
        }
        Err(_) => true,
    }
}

#[tauri::command]
pub fn load_metadata_config(backend: State<'_, Arc<BackendState>>) -> TauriMetadataSettings {
    load_tauri_metadata_settings(&backend.userdata_dir)
}

#[tauri::command]
pub fn save_metadata_config(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    config: TauriMetadataSettings,
) -> Result<(), String> {
    save_tauri_metadata_settings(&backend.userdata_dir, &config)?;
    let pruned_note = if config.base.skip_frames {
        match prune_cache_frames(&backend.userdata_dir) {
            Ok((removed, freed)) if removed > 0 => {
                format!(" · очищено кадров: {removed} ({} КБ)", freed / 1024)
            }
            _ => " · экономия кадров: вкл".to_string(),
        }
    } else {
        " · экономия кадров: выкл".to_string()
    };
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Метаданные",
        "ok",
        "Сохранены настройки метаданных",
        &format!(
            "Открытые источники (клик: {}, TTL поиска: {} дн., пропуск оценок при п+о: {}, компакт. постеры: {}){pruned_note}",
            config.selected_fetch_policy,
            config.meta_cache_ttl_days,
            if config.queue_skip_ratings_if_poster_desc { "вкл" } else { "выкл" },
            if config.base.compact_posters_only { "вкл" } else { "выкл" },
        ),
        "metadata_settings.json",
        6,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn get_metadata_cache_stats(backend: State<'_, Arc<BackendState>>) -> MetadataCacheStats {
    get_cache_stats(&backend.userdata_dir)
}

#[tauri::command]
pub fn clear_metadata_cache(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<MetadataCacheStats, String> {
    let stats = clear_cache(&backend.userdata_dir)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Метаданные",
        "ok",
        "Очистка кеша постеров и оценок",
        "Локальные кеши постеров и рейтингов очищены",
        "UserData/cache/posters+ratings",
        12,
        None,
    );
    Ok(stats)
}

#[tauri::command]
pub fn get_metadata_keys_status(backend: State<'_, Arc<BackendState>>) -> MetadataKeysStatus {
    get_keys_status(&backend.userdata_dir)
}

#[tauri::command]
pub fn save_metadata_keys(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    kinopoisk_api_key: Option<String>,
    tmdb_api_key: Option<String>,
) -> Result<MetadataKeysStatus, String> {
    let status = save_keys(&backend.userdata_dir, kinopoisk_api_key, tmdb_api_key)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Метаданные",
        "ok",
        "Режим открытых источников",
        "API-ключи отключены — используются только открытые источники (RuTor, KP XML, IMDb, Wikidata, Cinemeta)",
        "OpenMetadata",
        1,
        None,
    );
    Ok(status)
}

#[tauri::command]
pub async fn test_metadata_lookup(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    query: String,
) -> Result<MetadataProbeResult, String> {
    let mut res = probe_metadata_cascade(&backend.http, &query).await;
    let mut diag: Option<String> = None;
    if let Some(enriched) = enrich_metadata_with_ratings(
        &backend.http,
        &backend.userdata_dir,
        Some(&backend.process_mgr),
        &query,
        res.year,
        false,
        true,
        None,
        None,
    )
    .await
    {
        diag = enriched.diag.clone();
        let mut parts = Vec::new();
        if let Some(kp) = enriched.kp_rating {
            parts.push(format!("КП {kp:.1}"));
        }
        if let Some(imdb) = enriched.imdb_rating {
            parts.push(format!("IMDb {imdb:.1}"));
        }
        if !parts.is_empty() {
            res.rating = parts.join(" · ");
            if res.error.is_some() {
                res.error = None;
                res.source = enriched.source;
            }
        }
    }
    emit_activity_detailed(
        &app,
        &backend.userdata_dir,
        "Метаданные",
        if res.error.is_some() { "warn" } else { "ok" },
        "Проверка открытого каскада метаданных",
        &if let Some(err) = &res.error {
            err.clone()
        } else {
            format!("{} ({}) · оценки: {} · {} мс", res.title, res.source, res.rating, res.latency_ms)
        },
        &res.source,
        res.latency_ms,
        None,
        diag,
        None,
    );
    Ok(res)
}

#[tauri::command]
pub async fn resolve_media_metadata(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
    title: String,
    year_hint: Option<u16>,
    is_series: Option<bool>,
    force_refresh: Option<bool>,
    infohash: Option<String>,
    topic_url: Option<String>,
) -> Result<Option<ResolvedMetadata>, String> {
    let series =
        is_series.unwrap_or(false) || looks_like_series_title(&title, topic_url.as_deref());
    let force = force_refresh.unwrap_or(false);
    let trimmed_title = title.trim();
    let low_title = trimmed_title.to_lowercase();
    let is_raw_infohash = low_title.starts_with("infohash:")
        || ((trimmed_title.len() == 32 || trimmed_title.len() == 40)
            && trimmed_title.bytes().all(|b| b.is_ascii_hexdigit()));
    if !force && is_raw_infohash {
        if META_MISS_LOG_BUDGET.fetch_add(1, Ordering::Relaxed) < 8 {
            let short_t: String = trimmed_title.chars().take(36).collect();
            emit_activity_detailed(
                &app,
                &backend.userdata_dir,
                "Рейтинги",
                "ok",
                "Пропуск сырого infohash",
                &format!("«{short_t}» пропущен без сетевого поиска рейтингов"),
                "OpenRatings",
                0,
                None,
                Some("skipped=raw_infohash".to_string()),
                None,
            );
        }
        return Ok(None);
    }
    let topic_low = topic_url.as_deref().unwrap_or("").to_ascii_lowercase();
    let topic_is_non_video = topic_low.ends_with("-mr3")
        || topic_low.contains("-mr3-")
        || topic_low.contains("-mp3")
        || topic_low.contains("audiobook")
        || topic_low.contains("flac")
        || topic_low.ends_with("-pdf")
        || topic_low.contains("-pdf-")
        || topic_low.ends_with("-djvu")
        || topic_low.ends_with("-epub")
        || topic_low.ends_with("-fb2");
    let is_audio_or_non_video = topic_is_non_video
        || crate::backend::lan_bridge_sort::is_likely_audio_or_non_video_title(&title);
    if !force && is_audio_or_non_video {
        if META_MISS_LOG_BUDGET.fetch_add(1, Ordering::Relaxed) < 40 {
            let short_t: String = title.chars().take(52).collect();
            emit_activity_detailed(
                &app,
                &backend.userdata_dir,
                "Рейтинги",
                "ok",
                "Пропуск не-видео релиза",
                &format!("«{short_t}» пропущен (музыка/софт/не-видео)"),
                "OpenRatings",
                0,
                None,
                Some("reason=non_video".to_string()),
                None,
            );
        }
        return Ok(None);
    }
    let dedup_key = infohash
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("ih:{}", s.to_ascii_lowercase()))
        .unwrap_or_else(|| format!("t:{}|{series}", low_title));
    let key_lock = inflight_lock_for(&dedup_key);
    let _guard = key_lock.lock().await;
    if !force {
        if let Some(cached) = get_recent_meta(&dedup_key) {
            let short_t: String = title.chars().take(42).collect();
            emit_activity_detailed(
                &app,
                &backend.userdata_dir,
                "Рейтинги",
                "ok",
                "Пропуск дубля запроса метаданных",
                &format!("«{short_t}» отдан из короткого кэша (без повторного сетевого поиска)"),
                "MetaDedup",
                0,
                None,
                Some(format!("reason=inflight_dedup key={dedup_key}")),
                None,
            );
            return Ok(cached);
        }
    }
    let parsed_title_year =
        sanitize_release_year(&title, torrserver_core::title_clean::extract_release_year(&title));
    // Avoid passing resolution numbers (e.g. `1920x1080` -> `1920`) or the synthetic `2025` fallback.
    let safe_year_hint = match sanitize_release_year(&title, year_hint) {
        Some(2025) if parsed_title_year.is_none() => None,
        other => other.or(parsed_title_year),
    };
    let meta_cfg = load_metadata_settings(&backend.userdata_dir);
    let t0 = std::time::Instant::now();
    let http_topic = topic_url
        .as_deref()
        .map(str::trim)
        .filter(|u| u.starts_with("http"));
    let (base, prefetched_rutor) = if meta_cfg.enable_tracker_html {
        if let Some(t_url) = http_topic {
            let clients = build_proxy_client_list(
                &backend.http,
                &backend.userdata_dir,
                Some(&backend.process_mgr),
            );
            let (b, rt) = tokio::join!(
                resolve_cascade(
                    &backend.http,
                    &backend.userdata_dir,
                    Some(&backend.process_mgr),
                    &title,
                    safe_year_hint,
                    series,
                    force,
                ),
                fetch_rutor_topic_ratings(&clients, t_url),
            );
            (b, Some(rt))
        } else {
            (
                resolve_cascade(
                    &backend.http,
                    &backend.userdata_dir,
                    Some(&backend.process_mgr),
                    &title,
                    safe_year_hint,
                    series,
                    force,
                )
                .await,
                None,
            )
        }
    } else {
        (
            resolve_cascade(
                &backend.http,
                &backend.userdata_dir,
                Some(&backend.process_mgr),
                &title,
                safe_year_hint,
                series,
                force,
            )
            .await,
            None,
        )
    };
    let mut res = enrich_metadata_with_ratings_with_prefetched(
        &backend.http,
        &backend.userdata_dir,
        Some(&backend.process_mgr),
        &title,
        safe_year_hint.or_else(|| base.as_ref().and_then(|m| m.year)),
        series,
        force,
        topic_url.as_deref(),
        infohash.as_deref(),
        base,
        prefetched_rutor,
    )
    .await;
    if meta_cfg.compact_posters_only {
        if let Some(ref mut m) = res {
            if let Some(ref p) = m.poster_url {
                m.poster_url = Some(crate::backend::metadata_cache::compact_poster_url(p));
            }
        }
    }
    let has_rating = res
        .as_ref()
        .map(|m| m.kp_rating.is_some() || m.imdb_rating.is_some())
        .unwrap_or(false);
    let should_log = force
        || (should_log_meta_once(&title, has_rating)
            && ((!has_rating && META_MISS_LOG_BUDGET.fetch_add(1, Ordering::Relaxed) < 80)
                || (has_rating && META_HIT_LOG_BUDGET.fetch_add(1, Ordering::Relaxed) < 30)));
    if should_log {
        let short_t: String = title.chars().take(52).collect();
        let topic_info = topic_url
            .as_deref()
            .filter(|u| !u.is_empty())
            .map(|u| format!("topic={u}"))
            .unwrap_or_else(|| "topic=нет".to_string());
        let (status, msg, src, details) = match &res {
            Some(m) if has_rating => {
                let d_len = m.description.trim().chars().count();
                (
                    "ok",
                    format!(
                        "«{short_t}» → КП {} / IMDb {}",
                        m.kp_rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()),
                        m.imdb_rating.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into())
                    ),
                    m.source.clone(),
                    Some(format!("par=1 | {topic_info} | desc={d_len} | {}", m.diag.as_deref().unwrap_or("ok"))),
                )
            }
            Some(m) => {
                let d_len = m.description.trim().chars().count();
                let diag = m.diag.as_deref().unwrap_or("no_diag");
                let reason = if diag.contains("cooldown_429") || diag.contains("HTTP 429") {
                    "cooldown_429"
                } else if diag.contains("error sending request") || diag.contains("timed out") {
                    "net_block_or_no_vpn"
                } else if diag.contains("waf_202") {
                    "waf_202"
                } else {
                    "no_rating"
                };
                (
                    "warn",
                    format!(
                        "«{short_t}» → без оценок (постер: {}, описание: {}, год: {:?})",
                        if m.poster_url.is_some() { "да" } else { "нет" },
                        if d_len > 0 { "да" } else { "нет" },
                        m.year
                    ),
                    m.source.clone(),
                    Some(format!("reason={reason} | par=1 | {topic_info} | desc={d_len} | {diag}")),
                )
            }
            None => (
                "warn",
                format!("«{short_t}» → не найдено ({})", if topic_url.is_some() { "topic=да" } else { "topic=нет" }),
                "OpenRatings".to_string(),
                Some(format!("reason=no_match | par=1 | {topic_info}")),
            ),
        };
        emit_activity_detailed(
            &app,
            &backend.userdata_dir,
            "Рейтинги",
            status,
            "Поиск КП / IMDb",
            &msg,
            &src,
            t0.elapsed().as_millis() as u64,
            None,
            details,
            None,
        );
    }
    if let (Some(meta), Some(hash)) = (&res, infohash.as_deref()) {
        let cfg = load_metadata_settings(&backend.userdata_dir);
        if cfg.sync_posters_to_matrix {
            if let Some(poster) = meta.poster_url.as_deref() {
                if crate::backend::metadata_cache::should_sync_poster_to_matrix(hash, poster) {
                    let mtx_url = backend.matrix_url.read().await.clone();
                    let http = backend.http.clone();
                    let hash_owned = hash.to_string();
                    let poster_owned = poster.to_string();
                    let title_owned = meta.title.clone();
                    tokio::spawn(async move {
                        sync_poster_to_matrix(&http, &mtx_url, &hash_owned, &poster_owned, &title_owned).await;
                    });
                }
            }
        }
    }
    put_recent_meta(&dedup_key, res.clone());
    Ok(res)
}

#[tauri::command]
pub fn prune_metadata_cache_frames(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<MetadataCacheStats, String> {
    let (removed, freed) = prune_cache_frames(&backend.userdata_dir)?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Метаданные",
        "ok",
        "Сжатие кеша постеров",
        &format!("Удалено устаревших файлов/кадров: {removed} ({} КБ)", freed / 1024),
        "UserData/cache/posters",
        8,
        None,
    );
    Ok(get_cache_stats(&backend.userdata_dir))
}

#[tauri::command]
pub fn get_search_meta_cache(
    backend: State<'_, Arc<BackendState>>,
) -> Result<HashMap<String, crate::backend::db_playlist_meta::PlaylistMetaRecord>, String> {
    let ttl = load_tauri_metadata_settings(&backend.userdata_dir).meta_cache_ttl_days;
    backend.db.get_search_meta_map(ttl)
}

#[tauri::command]
pub fn save_search_meta_entry(
    backend: State<'_, Arc<BackendState>>,
    record: crate::backend::db_playlist_meta::PlaylistMetaRecord,
) -> Result<usize, String> {
    let ttl = load_tauri_metadata_settings(&backend.userdata_dir).meta_cache_ttl_days;
    backend.db.upsert_search_meta_batch(&[record], ttl)
}

#[tauri::command]
pub fn clear_search_meta_cache(
    app: AppHandle,
    backend: State<'_, Arc<BackendState>>,
) -> Result<usize, String> {
    let removed = backend.db.clear_search_meta()?;
    emit_activity(
        &app,
        &backend.userdata_dir,
        "Метаданные",
        "ok",
        "Очистка кэша поиска",
        &format!("Удалено записей метаданных Поиска/Топов: {removed}"),
        "SQLite:asrx_search_meta",
        6,
        None,
    );
    Ok(removed)
}

#[tauri::command]
pub fn get_search_meta_count(backend: State<'_, Arc<BackendState>>) -> usize {
    let ttl = load_tauri_metadata_settings(&backend.userdata_dir).meta_cache_ttl_days;
    backend.db.get_search_meta_count(ttl)
}
