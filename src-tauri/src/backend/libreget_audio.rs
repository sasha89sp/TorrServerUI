//! Deduplicated, TTL-cached LibreGet audio extractor backed by the local loopback audio relay.
//! Routes extracted streams through `hum_audio_proxy` using the exact same AWG/Tor/Direct
//! `reqwest::Client` that `yt-dlp` used, avoiding YouTube IP mismatch and double-spawn timeouts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::backend::activity::emit_activity;
use crate::backend::hum_audio_proxy::{probe_audio_stream_detailed, register_proxied_audio_with_module};
use crate::backend::hum_ytm::resolve_module_clients;
use crate::backend::libreget_types::load_libreget_config;
use crate::backend::BackendState;

const CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const YTDLP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

static AUDIO_CACHE: OnceLock<Mutex<HashMap<String, (String, Instant)>>> = OnceLock::new();
static INFLIGHT_LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();

fn cache_get(key: &str) -> Option<String> {
    let map = AUDIO_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    if let Some((url, ts)) = guard.get(key) {
        if ts.elapsed() < CACHE_TTL {
            return Some(url.clone());
        }
        guard.remove(key);
    }
    None
}

fn cache_set(key: String, local_url: String) {
    let map = AUDIO_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        if guard.len() > 80 {
            guard.retain(|_, (_, ts)| ts.elapsed() < CACHE_TTL);
        }
        guard.insert(key, (local_url, Instant::now()));
    }
}

fn inflight_lock_for(key: &str) -> Arc<tokio::sync::Mutex<()>> {
    let map = INFLIGHT_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() > 120 {
        guard.retain(|_, v| Arc::strong_count(v) > 1);
    }
    guard
        .entry(key.to_string())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

pub async fn resolve_audio_proxied(
    app: &AppHandle,
    backend: &BackendState,
    raw_url: String,
    title: Option<String>,
) -> Result<String, String> {
    let trimmed = raw_url.trim().to_string();
    if trimmed.is_empty() {
        return Err("Пустая ссылка для воспроизведения аудио".to_string());
    }
    let label = title.unwrap_or_else(|| trimmed.clone());
    let cache_key = trimmed.clone();

    if let Some(hit) = cache_get(&cache_key) {
        emit_activity(
            app,
            &backend.userdata_dir,
            "LibreGet",
            "ok",
            "Аудиопоток LibreGet (кэш)",
            &label,
            "AudioProxy",
            0,
            None,
        );
        return Ok(hit);
    }

    // Single-flight guard: concurrent clicks for the same URL wait instead of spawning duplicate yt-dlp.
    let key_lock = inflight_lock_for(&cache_key);
    let _guard = key_lock.lock().await;
    if let Some(hit) = cache_get(&cache_key) {
        emit_activity(
            app,
            &backend.userdata_dir,
            "LibreGet",
            "ok",
            "Аудиопоток LibreGet (объединённый запрос)",
            &label,
            "AudioProxy",
            0,
            None,
        );
        return Ok(hit);
    }

    let t0 = Instant::now();
    let ytdlp_bin = crate::backend::sidecars::find_binary_on_disk(&backend.userdata_dir, &["yt-dlp.exe", "yt-dlp"])
        .map(|(p, _)| p)
        .ok_or_else(|| "yt-dlp не найден — установите его в LibreGet".to_string())?;

    let cfg = load_libreget_config(&backend.userdata_dir);
    let (clients, _) = resolve_module_clients(&backend.userdata_dir, &backend.process_mgr, &backend.http, "libreget", &trimmed);
    let is_yt = crate::backend::youtube_route::is_youtube_url(&trimmed);
    let plan = if is_yt {
        crate::backend::youtube_route::order_youtube_clients_for(&backend.userdata_dir, "libreget", &clients)
    } else {
        let pick = if cfg.prefer_proxy {
            clients
        } else {
            vec![("Прямое".to_string(), backend.http.clone(), None)]
        };
        crate::backend::youtube_route::YoutubeRoutePlan {
            clients: pick,
            mode: "auto".to_string(),
            profile_id: "default_awg".to_string(),
            profile_name: "AWG".to_string(),
            cooldown_active: false,
        }
    };

    if plan.clients.is_empty() {
        let msg = if is_yt && plan.mode == "vpn_only" {
            "YouTube настроен на режим «Только через VPN», но VPN не запущен".to_string()
        } else {
            "Нет доступных маршрутов сети для извлечения аудио".to_string()
        };
        return Err(msg);
    }

    let mut chosen: Option<(String, reqwest::Client, String)> = None;
    let mut last_err = String::new();
    let mut saw_bot_on_proxy = false;

    for (route_label, http_client, proxy_opt) in &plan.clients {
        let mut args = vec![
            "--no-playlist".to_string(),
            "--no-warnings".to_string(),
            "--socket-timeout".to_string(),
            "10".to_string(),
            "--retries".to_string(),
            "1".to_string(),
            "-f".to_string(),
            "bestaudio[ext=m4a]/bestaudio[ext=webm]/bestaudio/best".to_string(),
            "-g".to_string(),
        ];
        if let Some(ref p) = proxy_opt {
            args.push("--proxy".to_string());
            args.push(p.clone());
        }
        args.push(trimmed.clone());

        let mut cmd = tokio::process::Command::new(&ytdlp_bin);
        cmd.args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let output = match tokio::time::timeout(Duration::from_secs(24), cmd.output()).await {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => {
                last_err = format!("ошибка запуска yt-dlp: {e}");
                continue;
            }
            Err(_) => {
                last_err = format!("таймаут yt-dlp ({route_label})");
                continue;
            }
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(found) = stdout
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("http://") || line.starts_with("https://"))
            .map(str::to_string)
        {
            chosen = Some((found, http_client.clone(), route_label.clone()));
            break;
        }

        let stderr = String::from_utf8_lossy(&output.stderr);
        let (err_tail, is_bot) = crate::backend::hum_stream_cache::summarize_ytdlp_error(&stderr);
        last_err = format!("{err_tail} ({route_label})");
        if is_yt && is_bot && proxy_opt.is_some() {
            saw_bot_on_proxy = true;
            crate::backend::youtube_route::record_youtube_bot_check(&plan.profile_id);
        }
    }

    let dur = t0.elapsed().as_millis() as u64;
    let Some((found, http_client, route_label)) = chosen else {
        if is_yt && saw_bot_on_proxy {
            crate::backend::youtube_route::maybe_emit_youtube_bot_notice(
                Some(app),
                &backend.userdata_dir,
                "LibreGet",
                &plan.profile_id,
                &plan.profile_name,
                &plan.mode,
                false,
            );
        }
        emit_activity(
            app,
            &backend.userdata_dir,
            "LibreGet",
            if saw_bot_on_proxy { "warn" } else { "error" },
            "Не удалось извлечь аудиопоток LibreGet",
            &format!("{label}: {last_err}"),
            "yt-dlp",
            dur,
            None,
        );
        return Err(format!("Не удалось извлечь аудио: {last_err}"));
    };

    if is_yt && saw_bot_on_proxy && route_label == "Прямое" {
        crate::backend::youtube_route::maybe_emit_youtube_bot_notice(
            Some(app),
            &backend.userdata_dir,
            "LibreGet",
            &plan.profile_id,
            &plan.profile_name,
            &plan.mode,
            true,
        );
    }

    let referer = if is_yt {
        Some("https://www.youtube.com/".to_string())
    } else {
        None
    };
    let mime = probe_audio_stream_detailed(&http_client, &found, YTDLP_UA, referer.as_deref())
        .await
        .unwrap_or_else(|_| "audio/mp4".to_string());

    let local_url = register_proxied_audio_with_module(
        found.clone(),
        YTDLP_UA.to_string(),
        referer,
        mime.clone(),
        http_client,
        "LibreGet",
    )
    .await
    .unwrap_or(found);

    let is_proxied = local_url.starts_with("http://127.0.0.1:");
    let cd_tag = if plan.cooldown_active { " · cooldown VPN" } else { "" };
    cache_set(cache_key, local_url.clone());
    emit_activity(
        app,
        &backend.userdata_dir,
        "LibreGet",
        "ok",
        "Аудиопоток LibreGet извлечён",
        &format!(
            "{label} · {mime} · маршрут: {route_label}{cd_tag}{}",
            if is_proxied { " (аудио-прокси)" } else { " (напрямую)" }
        ),
        "yt-dlp",
        dur,
        None,
    );
    Ok(local_url)
}
