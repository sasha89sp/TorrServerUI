//! Lampa & MSX bidirectional playback sync (`/api/playback-position` GET+POST),
//! plugin-free TorrServer `/viewed` proxy/storage, TV client registry, and Monitor diagnostics.

use std::path::Path;

use axum::http::StatusCode;
use axum::response::Response;

use crate::backend::db_episodes::{
    format_series_resume_text, get_episode_summary, list_viewed_indices_from_userdata,
    set_episode_viewed_from_userdata, touch_tv_client,
};
use crate::backend::db_lampa_sync::{
    build_lampa_timelines_payload, ip_has_lampa_plugin, touch_tv_client_media,
};
use crate::backend::db_media_pos::{
    emit_media_position_updated, save_position_and_history_from_userdata, SaveMediaPositionInput,
    SaveMediaPositionResult,
};
use crate::backend::lan_axum_helpers::{cors_json_response, StreamProgressContext};
use crate::backend::lan_bridge_http::{query_param, ParsedHttpRequest};

pub use crate::backend::lampa_sync_js::build_lampa_sync_js;

fn short_hash(h: &str) -> String {
    h.trim().chars().take(8).collect::<String>()
}

fn coerce_json_i64(v: &serde_json::Value) -> i64 {
    if let Some(n) = v.as_i64() {
        n
    } else if let Some(u) = v.as_u64() {
        u.min(i64::MAX as u64) as i64
    } else if let Some(f) = v.as_f64() {
        if f.is_finite() { f.round() as i64 } else { 0 }
    } else if let Some(s) = v.as_str() {
        s.trim().parse::<f64>().ok().filter(|f| f.is_finite()).map(|f| f.round() as i64).unwrap_or(0)
    } else {
        0
    }
}

fn normalize_pos_json(raw: &mut serde_json::Value) {
    let Some(obj) = raw.as_object_mut() else { return };
    for k in [
        "position_secs",
        "duration_secs",
        "episode_idx",
        "total_episodes",
        "pos_updated_at",
        "progress_pct",
    ] {
        if let Some(v) = obj.get_mut(k) {
            if !v.is_i64() {
                *v = serde_json::Value::from(coerce_json_i64(v));
            }
        }
    }
    for k in ["title", "episode_label", "file_name", "source", "device_label", "canonical_key"] {
        if let Some(v) = obj.get_mut(k) {
            if v.is_null() {
                *v = serde_json::Value::String(String::new());
            }
        }
    }
    for k in ["is_movie", "reset_position"] {
        if let Some(v) = obj.get_mut(k) {
            if v.is_null() {
                *v = serde_json::Value::Bool(false);
            }
        }
    }
}

fn header_ua(req: &ParsedHttpRequest) -> &str {
    req.headers.get("user-agent").map(String::as_str).unwrap_or("")
}

pub fn detect_client_label(peer_ip: &str, user_agent: &str) -> String {
    let ua = user_agent.to_ascii_lowercase();
    let kind = if ua.contains("vlc") || ua.contains("libvlc") {
        if ua.contains("android") { "Android VLC" } else { "VLC" }
    } else if ua.contains("kodi") || ua.contains("xbmc") {
        "Kodi"
    } else if ua.contains("bubbleupnp") {
        "BubbleUPnP"
    } else if ua.contains("tizen") || ua.contains("samsung") || ua.contains("maple") || ua.contains("smart-tv") {
        "Samsung TV"
    } else if ua.contains("bravia")
        || ua.contains("mibox")
        || ua.contains("shield")
        || ua.contains("aft")
        || ua.contains("android tv")
        || (ua.contains("android") && ua.contains("tv"))
    {
        "Android TV"
    } else if ua.contains("web0s") || ua.contains("webos") {
        "LG webOS"
    } else if ua.contains("philips") || ua.contains("nettv") {
        "Philips TV"
    } else if ua.contains("android") {
        "Android"
    } else if ua.contains("windows") || ua.contains("macintosh") || ua.contains("x11") || ua.contains("linux") {
        "PC/Браузер"
    } else if ua.is_empty() {
        "Без UA"
    } else {
        "TV/Клиент"
    };
    format!("{kind} ({peer_ip})")
}

fn torrents_seen_ips() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static SET: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    SET.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn session_plugin_ips() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static SET: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    SET.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub fn mark_session_plugin_ip(peer_ip: &str) {
    let ip = peer_ip.trim();
    if ip.is_empty() || ip == "127.0.0.1" || ip == "::1" {
        return;
    }
    if let Ok(mut g) = session_plugin_ips().lock() {
        if g.len() > 128 {
            g.clear();
        }
        g.insert(ip.to_string());
    }
}

pub fn has_session_plugin_ip(peer_ip: &str) -> bool {
    let ip = peer_ip.trim();
    if ip.is_empty() || ip == "127.0.0.1" || ip == "::1" {
        return true;
    }
    session_plugin_ips()
        .lock()
        .map(|g| g.contains(ip))
        .unwrap_or(false)
}

pub fn note_lampa_torrents_client(userdata_dir: &Path, peer_ip: &str, user_agent: &str) {
    let ip = peer_ip.trim();
    if ip.is_empty() || ip == "127.0.0.1" || ip == "::1" {
        return;
    }
    if let Ok(mut g) = torrents_seen_ips().lock() {
        if g.len() > 128 {
            g.clear();
        }
        g.insert(ip.to_string());
    }
    if throttle_check(format!("tor_client|{ip}"), 60) {
        let client = detect_client_label(ip, user_agent);
        let ua_short: String = user_agent.chars().take(120).collect();
        touch_tv_client(userdata_dir, ip, &client, false, &ua_short);
    }
}

fn throttle_check(key: String, secs: u64) -> bool {
    static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>> =
        std::sync::OnceLock::new();
    let m = MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = m.lock() {
        if let Some(ts) = g.get(&key) {
            if ts.elapsed().as_secs() < secs {
                return false;
            }
        }
        if g.len() > 256 {
            g.retain(|_, ts| ts.elapsed().as_secs() < secs.max(120));
        }
        g.insert(key, std::time::Instant::now());
    }
    true
}

pub fn log_lampa_plugin_fetch(userdata_dir: &Path, peer_ip: &str, req: &ParsedHttpRequest, allowed: bool) {
    let ua = header_ua(req);
    let client = detect_client_label(peer_ip, ua);
    let ua_short: String = ua.chars().take(120).collect();
    if allowed {
        mark_session_plugin_ip(peer_ip);
        touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);
    }
    if !throttle_check(format!("plugin|{peer_ip}|{allowed}"), 60) {
        return;
    }
    crate::backend::hum_audio_proxy::log_module_event(
        "Smart TV",
        if allowed { "ok" } else { "warn" },
        if allowed {
            "Lampa: плагин lampa-sync.js загружен"
        } else {
            "Lampa: загрузка lampa-sync.js отклонена (publish_lampa выкл)"
        },
        &format!("{client} · UA: {ua_short}"),
        None,
    );
}

#[derive(Debug, Clone, Default)]
struct PrevPosSnap {
    pos: i64,
    dur: i64,
    ep_idx: i64,
    ep_label: String,
    src: String,
    pos_updated_at: i64,
    is_exact: bool,
    canonical_key: String,
    progress_pct: i64,
}

fn read_prev_pos_snapshot(userdata_dir: &Path, hash: &str) -> PrevPosSnap {
    let Ok(conn) = rusqlite::Connection::open(userdata_dir.join("app_data.db")) else {
        return PrevPosSnap { is_exact: true, ..PrevPosSnap::default() };
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 1500;");
    let _ = crate::backend::db_media_pos::ensure_media_pos_columns(&conn);
    conn.query_row(
        "SELECT position_secs, duration_secs, episode_idx, episode_label, last_source,
                pos_updated_at, pos_is_exact, canonical_key, progress_pct
         FROM asrx_media_state WHERE infohash = ?1",
        rusqlite::params![hash.trim().to_ascii_lowercase()],
        |r| {
            Ok(PrevPosSnap {
                pos: r.get(0)?,
                dur: r.get(1)?,
                ep_idx: r.get(2)?,
                ep_label: r.get(3)?,
                src: r.get(4)?,
                pos_updated_at: crate::backend::db_episodes::normalize_ts_ms(r.get(5)?),
                is_exact: r.get::<_, i64>(6)? != 0,
                canonical_key: r.get(7)?,
                progress_pct: r.get(8)?,
            })
        },
    )
    .unwrap_or(PrevPosSnap { is_exact: true, ..PrevPosSnap::default() })
}

fn lookup_canonical_fallback_json(
    userdata_dir: &Path,
    canonical_key: &str,
    exclude_hash: &str,
) -> serde_json::Value {
    let canon = canonical_key.trim().to_ascii_lowercase();
    if canon.is_empty() {
        return serde_json::Value::Null;
    }
    let Ok(conn) = rusqlite::Connection::open(userdata_dir.join("app_data.db")) else {
        return serde_json::Value::Null;
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 1500;");
    let _ = crate::backend::db_media_pos::ensure_media_pos_columns(&conn);
    if let Some(m) = crate::backend::db_episodes::find_canonical_position(&conn, &canon, exclude_hash) {
        return serde_json::json!({
            "source_infohash": m.source_infohash,
            "file_index": m.file_index,
            "position_secs": m.position_secs,
            "duration_secs": m.duration_secs,
            "episode_code": m.episode_code,
            "watched": m.watched,
            "pos_updated_at": m.pos_updated_at,
            "is_exact": m.pos_is_exact,
            "progress_pct": m.progress_pct,
            "last_device": m.last_device,
            "last_source": m.last_source,
            "canonical_key": canon,
        });
    }
    conn.query_row(
        "SELECT infohash, position_secs, duration_secs, episode_idx, episode_label, watched,
                pos_updated_at, pos_is_exact, progress_pct, last_source
         FROM asrx_media_state
         WHERE canonical_key = ?1 AND infohash != ?2 AND (position_secs >= 15 OR progress_pct >= 3)
         ORDER BY pos_is_exact DESC, pos_updated_at DESC, updated_at DESC
         LIMIT 1",
        rusqlite::params![canon, exclude_hash.trim().to_ascii_lowercase()],
        |r| {
            Ok(serde_json::json!({
                "source_infohash": r.get::<_, String>(0)?,
                "position_secs": r.get::<_, i64>(1)?,
                "duration_secs": r.get::<_, i64>(2)?,
                "episode_idx": r.get::<_, i64>(3)?,
                "episode_code": r.get::<_, String>(4)?,
                "watched": r.get::<_, i64>(5)? != 0,
                "pos_updated_at": crate::backend::db_episodes::normalize_ts_ms(r.get::<_, i64>(6)?),
                "is_exact": r.get::<_, i64>(7)? != 0,
                "progress_pct": r.get::<_, i64>(8)?,
                "last_device": "",
                "last_source": r.get::<_, String>(9)?,
                "canonical_key": canon,
            }))
        },
    )
    .unwrap_or(serde_json::Value::Null)
}

pub async fn handle_playback_position_route(
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Response {
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    if req.method == "OPTIONS" {
        return cors_json_response(StatusCode::NO_CONTENT, Vec::new(), true);
    }
    let smart = crate::backend::smart_prefs::load_smart_prefs(userdata_dir);
    if !smart.publish_tv_sync {
        if throttle_check(format!("pos_dis|{peer_ip}"), 30) {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Lampa: синхронизация отклонена (publish_tv_sync выкл)",
                &client,
                None,
            );
        }
        return cors_json_response(StatusCode::FORBIDDEN, br#"{"ok":false,"error":"tv_sync_disabled"}"#.to_vec(), head_only);
    }

    if req.method == "GET" {
        mark_session_plugin_ip(peer_ip);
        touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);
        let hash = query_param(&req.query, "infohash").unwrap_or_default().trim().to_ascii_lowercase();
        let file_idx = query_param(&req.query, "file_index")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let req_canon = query_param(&req.query, "canonical_key")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if hash.is_empty() && req_canon.is_empty() {
            return cors_json_response(StatusCode::BAD_REQUEST, br#"{"ok":false,"error":"missing_infohash"}"#.to_vec(), head_only);
        }
        let auto_resume = crate::backend::player_tracker::load_auto_resume_enabled(userdata_dir);
        let prev = if hash.is_empty() {
            PrevPosSnap { is_exact: true, ..PrevPosSnap::default() }
        } else {
            read_prev_pos_snapshot(userdata_dir, &hash)
        };
        let summary = if hash.is_empty() {
            crate::backend::db_episodes::EpisodeSummary::default()
        } else {
            rusqlite::Connection::open(userdata_dir.join("app_data.db"))
                .ok()
                .and_then(|c| get_episode_summary(&c, &hash, 0).ok())
                .unwrap_or_default()
        };
        let matched = summary.episodes.iter().find(|e| e.file_index == file_idx).cloned();
        let eff_canon = if !req_canon.is_empty() {
            req_canon
        } else if let Some(ref m) = matched {
            m.canonical_key.clone()
        } else {
            prev.canonical_key.clone()
        };
        let has_exact_local = matched.as_ref().map(|m| m.position_secs >= 15).unwrap_or(false)
            || prev.pos >= 15;
        let canonical_fallback = if !has_exact_local && !eff_canon.is_empty() {
            lookup_canonical_fallback_json(userdata_dir, &eff_canon, &hash)
        } else {
            serde_json::Value::Null
        };
        let payload = serde_json::json!({
            "ok": true,
            "infohash": hash,
            "auto_resume": auto_resume,
            "latest": {
                "position_secs": prev.pos,
                "duration_secs": prev.dur,
                "episode_idx": prev.ep_idx,
                "episode_label": prev.ep_label,
                "last_source": prev.src,
                "pos_updated_at": prev.pos_updated_at,
                "is_exact": prev.is_exact,
                "canonical_key": prev.canonical_key,
                "progress_pct": prev.progress_pct,
            },
            "matched_episode": matched,
            "canonical_fallback": canonical_fallback,
            "watched_count": summary.watched_count,
            "total_known": summary.total_known,
            "episodes": summary.episodes,
        })
        .to_string();
        if throttle_check(format!("pos_get|{hash}|{peer_ip}|{file_idx}"), 20) {
            let has_canon_fb = !canonical_fallback.is_null();
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "info",
                "Lampa: запрос позиции (двусторонний синк GET)",
                &format!(
                    "{client} · [{}] ep={file_idx} · отдано pos={}s (auto_resume={auto_resume}, viewed={}, canon_fb={has_canon_fb})",
                    short_hash(&hash),
                    matched.as_ref().map(|m| m.position_secs).unwrap_or(prev.pos),
                    summary.watched_count,
                ),
                None,
            );
        }
        return cors_json_response(StatusCode::OK, payload.into_bytes(), head_only);
    }

    if req.method != "POST" {
        return cors_json_response(StatusCode::METHOD_NOT_ALLOWED, br#"{"ok":false}"#.to_vec(), head_only);
    }

    mark_session_plugin_ip(peer_ip);
    touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);
    let mut raw_json: serde_json::Value =
        serde_json::from_slice(&req.body).unwrap_or(serde_json::Value::Null);
    let parsed: Result<SaveMediaPositionInput, serde_json::Error> =
        match serde_json::from_slice::<SaveMediaPositionInput>(&req.body) {
            Ok(v) => Ok(v),
            Err(first_err) => {
                if raw_json.is_object() {
                    normalize_pos_json(&mut raw_json);
                    serde_json::from_value::<SaveMediaPositionInput>(raw_json.clone())
                        .map_err(|_| first_err)
                } else {
                    Err(first_err)
                }
            }
        };
    let mut input = match parsed {
        Ok(v) => v,
        Err(err) => {
            if throttle_check(format!("pos_bad|{peer_ip}"), 30) {
                let preview: String = String::from_utf8_lossy(&req.body).chars().take(400).collect();
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "warn",
                    "Lampa: некорректный JSON позиции",
                    &format!("{client} · err={err} · body={preview}"),
                    None,
                );
            }
            return cors_json_response(
                StatusCode::BAD_REQUEST,
                br#"{"ok":false,"error":"invalid_json"}"#.to_vec(),
                head_only,
            );
        }
    };
    if input.device_label.trim().is_empty() {
        input.device_label = client.clone();
    }
    let diag_ev = raw_json.get("diag_event").and_then(|v| v.as_str()).unwrap_or("unknown");
    let diag_raw_ep = raw_json.get("diag_raw_ep").and_then(|v| v.as_i64()).unwrap_or(-1);
    let diag_pl_len = raw_json.get("diag_pl_len").and_then(|v| v.as_i64()).unwrap_or(-1);
    let from_queue = raw_json.get("from_queue").and_then(|v| v.as_bool()).unwrap_or(false);
    let pos_guarded = raw_json
        .get("diag_pos_guarded")
        .and_then(|v| v.as_i64())
        .map(|n| n != 0)
        .unwrap_or(false);
    let mut diag_notes = String::new();
    if from_queue {
        diag_notes.push_str(" · from_queue");
    } else if input.pos_updated_at > 0 {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let client_ts = crate::backend::db_episodes::normalize_ts_ms(input.pos_updated_at);
        let diff_ms = client_ts - now_ms;
        if diff_ms.abs() > 15_000 {
            let diff_s = diff_ms / 1000;
            input.pos_updated_at = now_ms;
            diag_notes.push_str(&format!(" · skew={diff_s:+}s→server_ts"));
        }
    }
    if pos_guarded {
        diag_notes.push_str(" · teardown_guard");
    }
    if let Some(seek_info) = raw_json.get("diag_seek_info").and_then(|v| v.as_str()) {
        let clean: String = seek_info.trim().chars().take(120).collect();
        if !clean.is_empty() {
            diag_notes.push_str(&format!(" · seek({clean})"));
        }
    }
    let prev = read_prev_pos_snapshot(userdata_dir, &input.infohash);
    match save_position_and_history_from_userdata(userdata_dir, &input, true) {
        Ok(res) => {
            let show_title = if !input.title.trim().is_empty() {
                input.title.trim().to_string()
            } else {
                input.file_name.trim().to_string()
            };
            touch_tv_client_media(
                userdata_dir,
                peer_ip,
                &client,
                true,
                &ua_short,
                &show_title,
                &res.resume_text,
                &res.infohash,
            );
            let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
            emit_media_position_updated(app_opt.as_ref(), "lampa", &res);
            log_lampa_sync_detailed(&client, &input, &prev, &res, diag_ev, diag_raw_ep, diag_pl_len, &diag_notes);
            let body = serde_json::json!({ "ok": true, "result": res }).to_string();
            cors_json_response(StatusCode::OK, body.into_bytes(), head_only)
        }
        Err(err) => {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Ошибка синхронизации позиции Lampa",
                &format!("{client} · {err}"),
                None,
            );
            let body = serde_json::json!({ "ok": false, "error": err }).to_string();
            cors_json_response(StatusCode::INTERNAL_SERVER_ERROR, body.into_bytes(), head_only)
        }
    }
}

/// Plugin-free TorrServer `/viewed` endpoint (`list` / `add` / `rem`) backed by `asrx_episode_progress`
/// and mirrored to upstream MatriX, enabling watched-episode sync between Samsung & Android TV without plugin.
pub async fn handle_viewed_route(
    http: &reqwest::Client,
    matrix_url: &str,
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Response {
    if req.method == "OPTIONS" {
        return cors_json_response(StatusCode::NO_CONTENT, Vec::new(), true);
    }
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    touch_tv_client(userdata_dir, peer_ip, &client, false, &ua_short);

    let body_json: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or(serde_json::json!({}));
    let action = body_json.get("action").and_then(|v| v.as_str()).unwrap_or("list").to_ascii_lowercase();
    if action == "add" || action == "rem" || action == "delete" {
        let smart = crate::backend::smart_prefs::load_smart_prefs(userdata_dir);
        if !smart.publish_tv_sync {
            return cors_json_response(StatusCode::FORBIDDEN, br#"{"ok":false,"error":"tv_sync_disabled"}"#.to_vec(), head_only);
        }
    }
    let hash = body_json.get("hash").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
    let file_idx = body_json.get("file_index").and_then(|v| v.as_i64()).unwrap_or(0);

    let up_url = format!("{}/viewed", matrix_url.trim_end_matches('/'));
    if action == "add" || action == "rem" {
        if !hash.is_empty() {
            let watched = action == "add";
            if let Ok(sum) = set_episode_viewed_from_userdata(userdata_dir, &hash, file_idx, watched, &client) {
                let prev = read_prev_pos_snapshot(userdata_dir, &hash);
                let resume_text = format_series_resume_text(prev.pos, file_idx, "", sum.watched_count, sum.total_known);
                let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
                emit_media_position_updated(
                    app_opt.as_ref(),
                    "lampa_viewed",
                    &SaveMediaPositionResult {
                        infohash: hash.clone(),
                        resume_text,
                        auto_watched: false,
                        position_secs: prev.pos,
                        duration_secs: prev.dur,
                        episode_idx: file_idx,
                        episode_label: String::new(),
                        pos_updated_at: prev.pos_updated_at,
                        is_exact: prev.is_exact,
                        canonical_key: prev.canonical_key,
                        progress_pct: prev.progress_pct,
                        stale_ignored: false,
                        approx_blocked: false,
                    },
                );
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "ok",
                    if watched { "Lampa /viewed: серия отмечена (без плагина)" } else { "Lampa /viewed: отметка снята" },
                    &format!("{client} · [{}] file_index={file_idx} · viewed={}", short_hash(&hash), sum.watched_count),
                    None,
                );
            }
        }
        let _ = http.post(&up_url).json(&body_json).send().await;
        return cors_json_response(StatusCode::OK, br#"{"ok":true}"#.to_vec(), head_only);
    }

    // `list`: merge local SQLite watched indices with MatriX `/viewed`.
    let mut indices = if !hash.is_empty() {
        list_viewed_indices_from_userdata(userdata_dir, &hash)
    } else {
        Vec::new()
    };
    if let Ok(resp) = http.post(&up_url).json(&body_json).send().await {
        if let Ok(items) = resp.json::<Vec<serde_json::Value>>().await {
            for it in items {
                if let Some(fi) = it.get("file_index").and_then(|v| v.as_i64()) {
                    if !indices.contains(&fi) {
                        indices.push(fi);
                    }
                }
            }
        }
    }
    indices.sort();
    indices.dedup();
    let arr: Vec<serde_json::Value> = indices
        .into_iter()
        .map(|fi| serde_json::json!({ "hash": hash, "file_index": fi }))
        .collect();
    let out = serde_json::to_vec(&arr).unwrap_or_else(|_| b"[]".to_vec());
    cors_json_response(StatusCode::OK, out, head_only)
}

/// Batch timeline & watched hydration endpoint (`GET`/`POST /api/lampa-timelines`)
/// so Lampa TVs receive progress bars & watched states into `Lampa.Timeline` UI.
pub async fn handle_lampa_timelines_route(
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Response {
    if req.method == "OPTIONS" {
        return cors_json_response(StatusCode::NO_CONTENT, Vec::new(), true);
    }
    let smart = crate::backend::smart_prefs::load_smart_prefs(userdata_dir);
    if !smart.publish_tv_sync {
        return cors_json_response(
            StatusCode::FORBIDDEN,
            br#"{"ok":false,"error":"tv_sync_disabled"}"#.to_vec(),
            head_only,
        );
    }
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    mark_session_plugin_ip(peer_ip);
    touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);

    let body_json: serde_json::Value = if req.method == "POST" && !req.body.is_empty() {
        serde_json::from_slice(&req.body).unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };

    let mut infohashes: Vec<String> = body_json
        .get("infohashes")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(q_hashes) = query_param(&req.query, "infohashes") {
        for h in q_hashes.split(',') {
            if !h.trim().is_empty() {
                infohashes.push(h.trim().to_string());
            }
        }
    }

    let mut canonical_keys: Vec<String> = body_json
        .get("canonical_keys")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(q_can) = query_param(&req.query, "canonical_keys") {
        for c in q_can.split(',') {
            if !c.trim().is_empty() {
                canonical_keys.push(c.trim().to_string());
            }
        }
    }

    let include_recent = body_json
        .get("recent")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| query_param(&req.query, "recent").as_deref() == Some("1"));

    let payload = build_lampa_timelines_payload(userdata_dir, &infohashes, &canonical_keys, include_recent);
    if throttle_check(format!("tl_batch|{peer_ip}"), 30) {
        let h_cnt = payload
            .get("by_hash")
            .and_then(|v| v.as_object())
            .map(|m| m.len())
            .unwrap_or(0);
        let c_cnt = payload
            .get("by_canonical")
            .and_then(|v| v.as_object())
            .map(|m| m.len())
            .unwrap_or(0);
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "info",
            "Lampa: гидратация таймлайнов UI (/api/lampa-timelines)",
            &format!(
                "{client} · запрошено hash={}, canon={} → отдано hash={h_cnt}, canon={c_cnt}",
                infohashes.len(),
                canonical_keys.len()
            ),
            None,
        );
    }
    let bytes = serde_json::to_vec(&payload).unwrap_or_else(|_| br#"{"ok":true}"#.to_vec());
    cors_json_response(StatusCode::OK, bytes, head_only)
}

fn log_lampa_sync_detailed(
    client: &str,
    input: &SaveMediaPositionInput,
    prev: &PrevPosSnap,
    res: &SaveMediaPositionResult,
    diag_ev: &str,
    diag_raw_ep: i64,
    diag_pl_len: i64,
    diag_notes: &str,
) {
    let ep_changed = prev.ep_idx != res.episode_idx;
    let is_key_ev = matches!(
        diag_ev,
        "start"
            | "play_hook"
            | "android_hook"
            | "torrent_file"
            | "external"
            | "pause"
            | "pv_pause"
            | "destroy"
            | "ended"
            | "pv_ended"
            | "seeked"
            | "pv_seeked"
            | "seek_ok"
            | "seek_fail"
            | "visibilitychange"
            | "pagehide"
    );
    if !res.auto_watched && !ep_changed && !is_key_ev && !res.stale_ignored && !res.approx_blocked {
        if !throttle_check(format!("sync|{}|{client}", res.infohash), 30) {
            return;
        }
    }
    let label = if input.title.trim().is_empty() {
        short_hash(&res.infohash)
    } else {
        input.title.trim().to_string()
    };
    let ep_flag = if res.approx_blocked {
        " · защищено от approx"
    } else if res.stale_ignored {
        " · устаревший ts отклонён (LWW)"
    } else if input.is_movie && prev.ep_idx > 0 {
        " · СБРОС серии (is_movie=true!)"
    } else if ep_changed {
        " · смена серии"
    } else {
        ""
    };
    let msg = format!(
        "{client} · ev={diag_ev} · {label} [{}] · было: ep={} {}s src={} → стало: ep={} {}s '{}' (exact={}, ts={}, key={}, raw_ep={diag_raw_ep}, pl_len={diag_pl_len}, is_movie={}, file='{}'){ep_flag}{diag_notes}",
        short_hash(&res.infohash),
        prev.ep_idx,
        prev.pos,
        if prev.src.is_empty() { "—" } else { &prev.src },
        res.episode_idx,
        res.position_secs,
        if res.resume_text.is_empty() { "—" } else { &res.resume_text },
        res.is_exact,
        res.pos_updated_at,
        if res.canonical_key.is_empty() { "—" } else { &res.canonical_key },
        input.is_movie,
        input.file_name.trim().chars().take(48).collect::<String>(),
    );
    crate::backend::hum_audio_proxy::log_module_event(
        "Smart TV",
        if diag_ev == "seek_fail" || (input.is_movie && prev.ep_idx > 0) {
            "warn"
        } else if res.stale_ignored || res.approx_blocked {
            "info"
        } else {
            "ok"
        },
        if res.auto_watched {
            "Lampa: весь сериал/фильм просмотрен (≥90%)"
        } else if diag_ev == "seek_ok" {
            "Lampa: автопродолжение подтверждено плеером"
        } else if diag_ev == "seek_fail" {
            "Lampa: не удалось перемотать плеер к сохранённой позиции"
        } else {
            "Lampa: синхронизация позиции"
        },
        &msg,
        None,
    );
}

fn extract_stream_hash_and_idx(req: &ParsedHttpRequest) -> (String, i64) {
    let path = req.path.as_str();
    let mut hash = String::new();
    let mut ep_idx: i64 = 0;
    for pair in req.query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "link" && v.len() >= 32 {
                hash = v.to_ascii_lowercase();
            } else if k == "index" {
                ep_idx = v.parse::<i64>().unwrap_or(0);
            }
        }
    }
    if hash.is_empty() {
        if let Some(rest) = path.strip_prefix("/play/") {
            let seg = rest.split('/').next().unwrap_or("");
            if seg.len() >= 32 && seg.chars().all(|c| c.is_ascii_hexdigit()) {
                hash = seg.to_ascii_lowercase();
            }
        }
    }
    (hash, ep_idx)
}

/// Parses `bytes <start>-<end>/<total>` into `(start, end, total)`.
pub fn parse_content_range_progress(cr: &str) -> Option<(u64, u64, u64)> {
    let rest = cr.trim().strip_prefix("bytes ")?;
    let (range_part, total_str) = rest.split_once('/')?;
    let total = total_str.trim().parse::<u64>().ok()?;
    if total == 0 {
        return None;
    }
    let (s_str, e_str) = range_part.trim().split_once('-')?;
    let start = s_str.trim().parse::<u64>().ok()?;
    let end = e_str.trim().parse::<u64>().ok()?;
    Some((start, end, total))
}

fn save_approx_progress_async(
    userdata_dir: &Path,
    client: String,
    hash: String,
    ep_idx: i64,
    file_hint: String,
    pct: i64,
    log_title: &'static str,
    detail_suffix: String,
) {
    let smart = crate::backend::smart_prefs::load_smart_prefs(userdata_dir);
    if !smart.publish_tv_sync {
        return;
    }
    let input = SaveMediaPositionInput {
        infohash: hash,
        title: String::new(),
        position_secs: 0,
        duration_secs: 0,
        episode_idx: if ep_idx > 1 { ep_idx } else { 0 },
        episode_label: String::new(),
        source: "dlna_direct".to_string(),
        is_movie: false,
        file_name: file_hint,
        total_episodes: 0,
        device_label: client.clone(),
        pos_updated_at: chrono::Utc::now().timestamp_millis(),
        is_exact: Some(false),
        reset_position: false,
        canonical_key: String::new(),
        progress_pct: pct,
    };
    let ud = userdata_dir.to_path_buf();
    std::thread::spawn(move || {
        if let Ok(res) = save_position_and_history_from_userdata(&ud, &input, true) {
            if !res.approx_blocked && !res.stale_ignored {
                let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
                emit_media_position_updated(app_opt.as_ref(), "dlna_direct", &res);
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "info",
                    log_title,
                    &format!(
                        "{client} · [{}] ~{pct}% (is_exact=false){detail_suffix}",
                        short_hash(&res.infohash)
                    ),
                    None,
                );
            } else if res.approx_blocked
                && throttle_check(format!("approx_blk|{}|{client}", res.infohash), 30)
            {
                crate::backend::hum_audio_proxy::log_module_event(
                    "Smart TV",
                    "info",
                    "VLC/поток: оценка ~% удержана (есть точный стоп)",
                    &format!(
                        "{client} · [{}] пришло ~{pct}%{detail_suffix}, сохранён точный стоп {} ({}s)",
                        short_hash(&res.infohash),
                        if res.resume_text.is_empty() { "—" } else { &res.resume_text },
                        res.position_secs
                    ),
                    None,
                );
            }
        }
    });
}

/// Lightweight diagnostic ping from `lampa-sync.js` v1.8.3+ so Real-Time Monitor
/// immediately shows exact plugin version, platform, and selected Android player.
pub async fn handle_lampa_ping_route(
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Response {
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    mark_session_plugin_ip(peer_ip);
    touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);
    let ver = query_param(&req.query, "v").unwrap_or_else(|| "?".to_string());
    let plat = query_param(&req.query, "plat").unwrap_or_default();
    let player = query_param(&req.query, "player").unwrap_or_default();
    let pa = query_param(&req.query, "pa").unwrap_or_default();
    let pi = query_param(&req.query, "pi").unwrap_or_default();
    let pin = query_param(&req.query, "pin").unwrap_or_default();
    let pnw = query_param(&req.query, "pnw").unwrap_or_default();
    let pt = query_param(&req.query, "pt").unwrap_or_default();
    let link_mode = query_param(&req.query, "link").unwrap_or_default();
    let hp = query_param(&req.query, "hp").unwrap_or_default();
    let wp = query_param(&req.query, "wp").unwrap_or_default();
    let wt = query_param(&req.query, "wt").unwrap_or_default();
    let ha = query_param(&req.query, "ha").unwrap_or_default();
    let wa = query_param(&req.query, "wa").unwrap_or_default();
    let ht = query_param(&req.query, "ht").unwrap_or_default();
    let extra_players = [
        ("iptv", pi.as_str()),
        ("inner", pin.as_str()),
        ("nw", pnw.as_str()),
        ("torrent", pt.as_str()),
    ]
    .iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| format!(" · {k}={v}"))
    .collect::<String>();
    let hooks_diag = if !hp.is_empty() || !ha.is_empty() || !wa.is_empty() {
        format!(
            " | hooks: play={hp}(w={wp}) tl(w={wt}) L.Android=[{}] w.Android=[{}] L.Torserver=[{}]",
            if ha.is_empty() { "-" } else { &ha },
            if wa.is_empty() { "-" } else { &wa },
            if ht.is_empty() { "-" } else { &ht },
        )
    } else {
        String::new()
    };
    if throttle_check(format!("lampa_ping|{peer_ip}|{ver}|{player}|{pa}|{pt}"), 60) {
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "ok",
            "Lampa: пинг плагина /s",
            &format!(
                "{client} · v{ver} · plat={} · player={} · player_android={} · link={}{extra_players}",
                if plat.is_empty() { "-" } else { &plat },
                if player.is_empty() { "-" } else { &player },
                if pa.is_empty() { "-" } else { &pa },
                if link_mode.is_empty() { "-" } else { &link_mode },
            ),
            Some(format!("UA: {ua_short}{hooks_diag}")),
        );
    }
    cors_json_response(StatusCode::OK, br#"{"ok":true}"#.to_vec(), head_only)
}

#[derive(Debug, Clone)]
struct StreamSessionAgg {
    last_seen_ms: i64,
    total_bytes: u64,
    total_elapsed_s: u64,
    max_end_byte: u64,
    saved_any: bool,
    last_saved_at_ms: i64,
    last_saved_pct: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct CoalescedClose {
    pub total_bytes: u64,
    pub total_elapsed_s: u64,
    pub max_end_byte: u64,
    pub was_coalesced: bool,
    pub saved_any: bool,
}

fn stream_session_map(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, StreamSessionAgg>> {
    static MAP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, StreamSessionAgg>>,
    > = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Coalesces repeated HTTP `/stream` connections from the same client/hash/episode within a 90 s gap
/// while ignoring tiny tail/index Range probes near the end of the file (e.g. Nova Video Player).
pub fn coalesce_stream_session(
    ctx: &StreamProgressContext,
    start_byte: u64,
    bytes_sent: u64,
    total_bytes: u64,
    elapsed_s: u64,
    saved_this_conn: bool,
) -> CoalescedClose {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let is_tail_probe = total_bytes > 0
        && start_byte >= total_bytes.saturating_mul(90) / 100
        && bytes_sent < 16 * 1024 * 1024;
    let end_byte = if is_tail_probe {
        0
    } else {
        start_byte.saturating_add(bytes_sent)
    };
    let key = format!("{}|{}|{}", ctx.hash, ctx.peer_ip, ctx.ep_idx);
    if let Ok(mut g) = stream_session_map().lock() {
        if g.len() > 128 {
            g.retain(|_, v| now_ms - v.last_seen_ms < 600_000);
        }
        if let Some(prev) = g.get_mut(&key) {
            if now_ms - prev.last_seen_ms <= 90_000 {
                prev.last_seen_ms = now_ms;
                prev.total_bytes = prev.total_bytes.saturating_add(bytes_sent);
                prev.total_elapsed_s = prev.total_elapsed_s.saturating_add(elapsed_s);
                if end_byte > prev.max_end_byte {
                    prev.max_end_byte = end_byte;
                }
                prev.saved_any |= saved_this_conn;
                return CoalescedClose {
                    total_bytes: prev.total_bytes,
                    total_elapsed_s: prev.total_elapsed_s,
                    max_end_byte: prev.max_end_byte,
                    was_coalesced: true,
                    saved_any: prev.saved_any,
                };
            }
        }
        g.insert(
            key,
            StreamSessionAgg {
                last_seen_ms: now_ms,
                total_bytes: bytes_sent,
                total_elapsed_s: elapsed_s,
                max_end_byte: end_byte,
                saved_any: saved_this_conn,
                last_saved_at_ms: 0,
                last_saved_pct: -1,
            },
        );
    }
    CoalescedClose {
        total_bytes: bytes_sent,
        total_elapsed_s: elapsed_s,
        max_end_byte: end_byte,
        was_coalesced: false,
        saved_any: saved_this_conn,
    }
}

/// Prevents close-event storms when players like Nova close 8–12 parallel HTTP sockets at once.
pub fn should_save_coalesced_close(ctx: &StreamProgressContext, pct: i64) -> bool {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let key = format!("{}|{}|{}", ctx.hash, ctx.peer_ip, ctx.ep_idx);
    if let Ok(mut g) = stream_session_map().lock() {
        if let Some(entry) = g.get_mut(&key) {
            let elapsed_ms = now_ms - entry.last_saved_at_ms;
            if entry.last_saved_at_ms > 0
                && (elapsed_ms < 20_000 || (pct == entry.last_saved_pct && elapsed_ms < 45_000))
            {
                return false;
            }
            entry.last_saved_at_ms = now_ms;
            entry.last_saved_pct = pct;
            entry.saved_any = true;
            return true;
        }
    }
    true
}

/// Records an approximate progress percentage for continuous 200 OK / 206 streams (e.g. Android VLC).
pub fn record_stream_byte_progress(
    ctx: &StreamProgressContext,
    pct: i64,
    bytes_sent: u64,
    elapsed_s: u64,
    on_close: bool,
) {
    let mb = bytes_sent / (1024 * 1024);
    let reason = if on_close { "close" } else { "tick" };
    save_approx_progress_async(
        &ctx.userdata_dir,
        ctx.client_label.clone(),
        ctx.hash.clone(),
        ctx.ep_idx,
        ctx.file_hint.clone(),
        pct,
        "VLC/поток: примерный прогресс",
        format!(" · {mb} МБ · {elapsed_s}с ({reason})"),
    );
}

/// Logs short stream sessions (>=3s and >=512KB) that closed before reaching the save threshold.
pub fn record_stream_short_close(
    ctx: &StreamProgressContext,
    bytes_sent: u64,
    elapsed_s: u64,
    total_bytes: u64,
) {
    if !throttle_check(format!("short_close|{}|{}", ctx.hash, ctx.peer_ip), 20) {
        return;
    }
    let mb = (bytes_sent as f64) / (1024.0 * 1024.0);
    let total_info = if total_bytes > 0 {
        let t_mb = (total_bytes as f64) / (1024.0 * 1024.0);
        format!("/{t_mb:.0} МБ")
    } else {
        " (без Content-Length)".to_string()
    };
    crate::backend::hum_audio_proxy::log_module_event(
        "Smart TV",
        "info",
        "VLC/поток: короткий просмотр (прогресс ~% не сохранён)",
        &format!(
            "{} · [{}] {mb:.1}{total_info} за {elapsed_s}с (порог записи: ≥15с и ≥6 МБ)",
            ctx.client_label,
            short_hash(&ctx.hash)
        ),
        None,
    );
}

/// Records an approximate progress percentage for direct DLNA MediaServer playback without Lampa.
/// Skips header probes (`<3%`) and MKV index/cue tail probes (`>93%`), and never overwrites exact positions.
pub fn record_range_progress_estimate(
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    content_range: &str,
) {
    let Some((start, _end, total)) = parse_content_range_progress(content_range) else {
        return;
    };
    if start < 512 * 1024 || total < 4 * 1024 * 1024 {
        return;
    }
    let pct = ((start.saturating_mul(100)) / total).clamp(0, 100) as i64;
    if !(3..=93).contains(&pct) {
        return;
    }
    let (hash, ep_idx) = extract_stream_hash_and_idx(req);
    if hash.is_empty() {
        return;
    }
    if !throttle_check(format!("range_db|{hash}|{peer_ip}|{ep_idx}"), 30) {
        return;
    }
    let ua = header_ua(req);
    let client = detect_client_label(peer_ip, ua);
    let file_hint = req.path.rsplit('/').next().unwrap_or("").to_string();
    save_approx_progress_async(
        userdata_dir,
        client,
        hash,
        ep_idx,
        file_hint,
        pct,
        "DLNA прямой Range: примерный прогресс",
        String::new(),
    );
}

pub fn record_stream_hit_from_query(
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
) -> Option<StreamProgressContext> {
    let path = req.path.as_str();
    let path_low = path.to_ascii_lowercase();
    let is_sub_ext = [
        ".srt", ".smi", ".sami", ".ssa", ".ass", ".srr", ".idx", ".sub", ".mpl", ".txt", ".vtt",
        ".sup",
    ]
    .iter()
    .any(|ext| path_low.ends_with(ext));
    if is_sub_ext {
        return None;
    }
    let (hash, ep_idx) = extract_stream_hash_and_idx(req);
    if hash.is_empty() {
        return None;
    }
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    let range_hdr = req.headers.get("range").map(|s| s.trim()).unwrap_or("");
    let is_self_preflight = range_hdr.eq_ignore_ascii_case("bytes=0-1")
        || peer_ip == "127.0.0.1"
        || peer_ip == "::1";
    if is_self_preflight {
        if throttle_check(format!("preflight_log|{hash}|{peer_ip}|{ep_idx}"), 30) {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "info",
                "LAN stream preflight (проверка перед отправкой на ТВ)",
                &format!("{client} · {path} [{}] · raw_index={ep_idx} · range={range_hdr}", short_hash(&hash)),
                None,
            );
        }
        return None;
    }
    let ua_low = ua.to_ascii_lowercase();
    let is_local_ffmpeg = (ua_low.starts_with("lavf/") || ua_low.contains("ffmpeg"))
        && (peer_ip == "127.0.0.1"
            || peer_ip == "::1"
            || peer_ip == crate::backend::net_lan::detect_lan_ip_fast());
    if is_local_ffmpeg {
        if throttle_check(format!("ffmpeg_log|{hash}|{ep_idx}"), 30) {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "info",
                "LAN stream (local ffmpeg)",
                &format!("ffmpeg ({peer_ip}) · {path} [{}] · raw_index={ep_idx}", short_hash(&hash)),
                None,
            );
        }
        return None;
    }
    touch_tv_client(userdata_dir, peer_ip, &client, false, &ua_short);
    let has_plugin_now = has_session_plugin_ip(peer_ip);
    let has_plugin_db = ip_has_lampa_plugin(userdata_dir, peer_ip);
    let has_range = !range_hdr.is_empty();
    if !has_plugin_now {
        let saw_torrents = torrents_seen_ips()
            .lock()
            .map(|g| g.contains(peer_ip))
            .unwrap_or(false);
        if (saw_torrents || has_plugin_db) && throttle_check(format!("missing_plug_warn|{peer_ip}"), 1800) {
            let reason = if has_plugin_db {
                "В БД есть старая загрузка /s, но в ЭТОЙ сессии плагин ещё не загружался (Android Lampa APK кэширует старый запуск)."
            } else {
                "IP запрашивает /torrents и поток, но /s не загружался."
            };
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Lampa: поток без плагина /s в этой сессии",
                &format!(
                    "{client} · {reason} Полностью закройте Lampa (смахнуть / «Остановить» в настройках Android, не сворачиванием) и откройте заново; если Lampa на https://, используйте http://lampa.mx"
                ),
                None,
            );
        }
    }
    if throttle_check(format!("stream_log|{hash}|{peer_ip}|{ep_idx}"), 60) {
        let plug_lbl = if has_plugin_now {
            "с плагином /s"
        } else if has_plugin_db {
            "без /s в этой сессии · кэш APK"
        } else {
            "без плагина /s"
        };
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "info",
            &format!("LAN stream hit ({plug_lbl})"),
            &format!("{client} · {path} [{}] · raw_index={ep_idx} · range={has_range} · plugin_now={has_plugin_now} · plugin_db={has_plugin_db}", short_hash(&hash)),
            None,
        );
    }
    let file_hint = path.rsplit('/').next().unwrap_or("").to_string();
    let ctx = StreamProgressContext {
        userdata_dir: userdata_dir.to_path_buf(),
        peer_ip: peer_ip.to_string(),
        client_label: client.clone(),
        hash: hash.clone(),
        ep_idx,
        file_hint: file_hint.clone(),
    };
    if throttle_check(format!("stream_db|{hash}"), 30) {
        let input = SaveMediaPositionInput {
            infohash: hash,
            title: String::new(),
            position_secs: 0,
            duration_secs: 0,
            episode_idx: if ep_idx > 1 { ep_idx } else { 0 },
            episode_label: String::new(),
            source: "lampa".to_string(),
            is_movie: false,
            file_name: file_hint,
            total_episodes: 0,
            device_label: client,
            pos_updated_at: 0,
            is_exact: Some(true),
            reset_position: false,
            canonical_key: String::new(),
            progress_pct: 0,
        };
        let ud = userdata_dir.to_path_buf();
        std::thread::spawn(move || {
            if let Ok(res) = save_position_and_history_from_userdata(&ud, &input, true) {
                let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
                emit_media_position_updated(app_opt.as_ref(), "lampa", &res);
            }
        });
    }
    Some(ctx)
}
