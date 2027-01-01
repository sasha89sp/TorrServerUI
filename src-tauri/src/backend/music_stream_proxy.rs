//! Verified local HTTP relay wrapper & cross-provider fallback resolver for Music ("Моя волна").
//! Routes external HTTP/HTTPS CDN links (Hitmotop, Sefon, Drivemusic, SoundCloud, Deezer, iTunes, Audius)
//! through `hum_audio_proxy` with matched Referer/User-Agent & AWG/Tor support, and falls back
//! to a playable YouTube Music / provider hit when a chart track has an empty or dead URL.

use std::path::Path;

use reqwest::Client;
use serde_json::Value;
use torrserver_core::music::MusicSettings;

use crate::backend::hum_audio_proxy::{
    log_module_event, probe_audio_stream_detailed, register_proxied_audio_with_module,
};
use crate::backend::hum_ytm::{hum_resolve_stream, hum_search, resolve_module_clients};
use crate::backend::music::search_music_tracks;
use crate::backend::music_providers::search_configured_providers;
use crate::backend::music_resolve::resolve_music_stream_url;
use crate::backend::process_mgr::ProcessManager;
use crate::backend::settings_modules::load_section;

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn referer_for_url(url: &str) -> Option<&'static str> {
    let low = url.to_ascii_lowercase();
    if low.contains("hitmo") {
        Some("https://rus.hitmotop.com/")
    } else if low.contains("sefon") {
        Some("https://sefon.pro/")
    } else if low.contains("drivemusic") {
        Some("https://drivemusic.club/")
    } else if low.contains("sndcdn") || low.contains("soundcloud") {
        Some("https://soundcloud.com/")
    } else {
        None
    }
}


/// Probes an external `http(s)://` audio stream with matched headers/proxies and registers it on
/// `127.0.0.1:<ephemeral>/hum/<token>` so WebView2 `<audio>` never fails on Referer, CORS, or proxy routing.
pub async fn proxy_verified_http_stream(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    target_url: &str,
) -> Result<String, String> {
    let trimmed = target_url.trim();
    if trimmed.starts_with("http://127.0.0.1:") || trimmed.starts_with("http://localhost:") {
        return Ok(trimmed.to_string());
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains(".m3u8") {
        return Err("Поток в формате HLS (.m3u8) не поддерживается HTML5-плеером".to_string());
    }

    let referer = referer_for_url(trimmed);
    let mod_mode = crate::backend::module_vpn::load_module_vpn_mode(userdata_dir, "music");
    let route = crate::backend::vpn_split::resolve_route_detailed(userdata_dir, trimmed);
    let (mut clients, _) = resolve_module_clients(userdata_dir, process_mgr, http, "music", trimmed);
    if mod_mode == "auto" && route.decision == crate::backend::vpn_split::SplitDecision::ForceDirect {
        if let Some(pos) = clients.iter().position(|(lbl, _, _)| lbl == "Прямое") {
            let direct_item = clients.remove(pos);
            clients.insert(0, direct_item);
        }
    }

    let mut err_notes: Vec<String> = Vec::new();
    let mut direct_block_err: Option<String> = None;
    for (label, client, _) in clients {
        match probe_audio_stream_detailed(&client, trimmed, BROWSER_UA, referer).await {
            Ok(ctype) => {
                if label != "Прямое" {
                    if let Some(d_err) = &direct_block_err {
                        crate::backend::vpn_route_rules::record_learned_route(
                            trimmed,
                            crate::backend::vpn_route_rules::LearnedRouteKind::NeedsVpn,
                            d_err,
                        );
                    }
                }
                return register_proxied_audio_with_module(
                    trimmed.to_string(),
                    BROWSER_UA.to_string(),
                    referer.map(ToOwned::to_owned),
                    ctype,
                    client,
                    "Музыка",
                )
                .await;
            }
            Err(err) => {
                if label == "Прямое" && crate::backend::vpn_route_rules::is_direct_block_error(&err) {
                    direct_block_err = Some(err.clone());
                }
                err_notes.push(format!("{label}: {err}"));
            }
        }
    }

    let summary = if err_notes.is_empty() {
        "таймаут".to_string()
    } else {
        err_notes.join(" | ")
    };
    log_module_event(
        "Музыка",
        "warn",
        "Проба URL трека отклонена",
        &format!("{} → поиск запасного источника", trimmed.split('/').nth(2).unwrap_or("CDN")),
        Some(summary.clone()),
    );
    Err(format!("Аудиопоток недоступен ({summary})"))
}

pub fn is_preview_stream_url(url: &str) -> bool {
    let low = url.to_lowercase();
    low.contains("cdnt-preview.dzcdn.net")
        || low.contains("audio-ssl.itunes.apple.com")
        || low.contains("/preview/")
        || low.contains("preview.dzcdn")
}

/// Resolves a Music track's `stream_url` through `hum_audio_proxy` and falls back to searching
/// a playable stream by `artist` + `title` if the original URL is missing, dead, or blocked.
pub async fn resolve_music_track_with_fallback(
    http: &Client,
    userdata_dir: &Path,
    process_mgr: &ProcessManager,
    raw_stream_url: &str,
    artist: Option<&str>,
    title: Option<&str>,
) -> Result<String, String> {
    let raw = raw_stream_url.trim();
    let is_preview = is_preview_stream_url(raw);
    let mut first_err: Option<String> = None;

    // For regular full streams (Hitmotop, Sefon, local loopback, direct CDN), verify and return directly.
    if !raw.is_empty() && !is_preview {
        match resolve_music_stream_url(http, userdata_dir, process_mgr, raw).await {
            Ok(verified) => return Ok(verified),
            Err(err) => first_err = Some(err),
        }
    }

    let query = format!("{} {}", artist.unwrap_or("").trim(), title.unwrap_or("").trim())
        .trim()
        .to_string();
    let cache_key = if !raw.is_empty() && !is_preview {
        format!("url|{raw}")
    } else if !query.is_empty() {
        format!("q|{}", query.to_lowercase())
    } else {
        format!("raw|{raw}")
    };
    if let Some(cached) = crate::backend::hum_stream_cache::get_cached_music_url(&cache_key) {
        return Ok(cached);
    }
    let _flight = crate::backend::hum_stream_cache::begin_music_inflight(&cache_key).await;
    if _flight.is_none() {
        if let Some(cached) = crate::backend::hum_stream_cache::get_cached_music_url(&cache_key) {
            return Ok(cached);
        }
    }

    if query.is_empty() {
        if is_preview {
            if let Ok(verified) = resolve_music_stream_url(http, userdata_dir, process_mgr, raw).await {
                return Ok(verified);
            }
        }
        return Err(first_err.unwrap_or_else(|| "У трека нет ссылки и названия для поиска".to_string()));
    }

    if is_preview {
        log_module_event(
            "Музыка",
            "ok",
            "Поиск полной версии трека",
            &format!("«{query}» имеет 30с превью → быстрые провайдеры, затем Hum"),
            Some(raw.to_string()),
        );
    }

    // 1. Fast HTTP providers first (Hitmotop / Sefon / Audius, ~1-2s) to avoid 30s+ YouTube lookup delays.
    let cfg: MusicSettings = load_section(userdata_dir, "music_settings.json", "music");
    let candidates = search_configured_providers(
        http,
        userdata_dir,
        &query,
        6,
        false,
        &cfg.providers,
    )
    .await;
    for row in candidates.into_iter().take(4) {
        let Some(cand_url) = row.get("stream_url").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if cand_url.is_empty()
            || cand_url == raw
            || is_preview_stream_url(cand_url)
            || cand_url.starts_with("ytm://")
        {
            continue;
        }
        if let Ok(verified) = resolve_music_stream_url(http, userdata_dir, process_mgr, cand_url).await {
            crate::backend::hum_stream_cache::put_cached_music_url(&cache_key, &verified);
            return Ok(verified);
        }
    }

    // 2. YouTube Music / Hum fast yt-dlp resolver as full-track fallback.
    let empty_likes = std::collections::HashSet::new();
    if let Ok(ytm_res) = hum_search(userdata_dir, process_mgr, http, &query, "songs", &empty_likes).await {
        for track in ytm_res.tracks.into_iter().take(2) {
            if let Ok(resolved) = hum_resolve_stream(userdata_dir, process_mgr, http, &track.video_id).await {
                crate::backend::hum_stream_cache::put_cached_music_url(&cache_key, &resolved.url);
                return Ok(resolved.url);
            }
        }
    }

    if let Ok(itunes_hits) = search_music_tracks(http, &query, 4).await {
        for row in itunes_hits.into_iter().take(3) {
            let Some(cand_url) = row.get("stream_url").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            if cand_url.is_empty() || cand_url == raw || is_preview_stream_url(cand_url) {
                continue;
            }
            if let Ok(verified) = resolve_music_stream_url(http, userdata_dir, process_mgr, cand_url).await {
                crate::backend::hum_stream_cache::put_cached_music_url(&cache_key, &verified);
                return Ok(verified);
            }
        }
    }

    // 3. Last resort: 30-second preview (not cached so next play can still find a full version).
    if is_preview {
        if let Ok(verified) = resolve_music_stream_url(http, userdata_dir, process_mgr, raw).await {
            log_module_event(
                "Музыка",
                "warn",
                "Fallback на 30с превью",
                &format!("«{query}»: полная версия не найдена, открыто 30с превью"),
                Some(raw.to_string()),
            );
            return Ok(verified);
        }
    }

    Err(first_err.unwrap_or_else(|| format!("Не найден рабочий аудиопоток для «{query}»")))
}
