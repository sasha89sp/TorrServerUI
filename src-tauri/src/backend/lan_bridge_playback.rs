//! Lampa & MSX bidirectional playback sync (`/api/playback-position` GET+POST),
//! plugin-free TorrServer `/viewed` proxy/storage, TV client registry, and Monitor diagnostics.

use std::path::Path;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

use crate::backend::db_episodes::{
    format_series_resume_text, get_episode_summary, list_viewed_indices_from_userdata,
    set_episode_viewed_from_userdata, touch_tv_client,
};
use crate::backend::db_media_pos::{
    emit_media_position_updated, save_position_and_history_from_userdata, SaveMediaPositionInput,
    SaveMediaPositionResult,
};
use crate::backend::lan_bridge_http::{query_param, ParsedHttpRequest};

pub use crate::backend::lampa_sync_js::build_lampa_sync_js;

pub async fn write_cors_json(
    stream: &mut TcpStream,
    status: &str,
    body: &[u8],
    head_only: bool,
) -> Result<(), String> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: POST, GET, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await.map_err(|e| e.to_string())?;
    if !head_only && !body.is_empty() {
        stream.write_all(body).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn short_hash(h: &str) -> String {
    h.trim().chars().take(8).collect::<String>()
}

fn header_ua(req: &ParsedHttpRequest) -> &str {
    req.headers.get("user-agent").map(String::as_str).unwrap_or("")
}

pub fn detect_client_label(peer_ip: &str, user_agent: &str) -> String {
    let ua = user_agent.to_ascii_lowercase();
    let kind = if ua.contains("tizen") || ua.contains("samsung") || ua.contains("maple") || ua.contains("smart-tv") {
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

fn read_prev_pos_snapshot(userdata_dir: &Path, hash: &str) -> (i64, i64, i64, String, String) {
    let Ok(conn) = rusqlite::Connection::open(userdata_dir.join("app_data.db")) else {
        return (0, 0, 0, String::new(), String::new());
    };
    let _ = conn.execute_batch("PRAGMA busy_timeout = 1500;");
    conn.query_row(
        "SELECT position_secs, duration_secs, episode_idx, episode_label, last_source
         FROM asrx_media_state WHERE infohash = ?1",
        rusqlite::params![hash.trim().to_ascii_lowercase()],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )
    .unwrap_or((0, 0, 0, String::new(), String::new()))
}

pub async fn handle_playback_position_route(
    stream: &mut TcpStream,
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Result<bool, String> {
    if req.path != "/api/playback-position" {
        return Ok(false);
    }
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    if req.method == "OPTIONS" {
        write_cors_json(stream, "204 No Content", b"", true).await?;
        return Ok(true);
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
        write_cors_json(stream, "403 Forbidden", br#"{"ok":false,"error":"tv_sync_disabled"}"#, head_only).await?;
        return Ok(true);
    }

    if req.method == "GET" {
        touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);
        let hash = query_param(&req.query, "infohash").unwrap_or_default().trim().to_ascii_lowercase();
        let file_idx = query_param(&req.query, "file_index")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        if hash.is_empty() {
            write_cors_json(stream, "400 Bad Request", br#"{"ok":false,"error":"missing_infohash"}"#, head_only).await?;
            return Ok(true);
        }
        let auto_resume = crate::backend::player_tracker::load_auto_resume_enabled(userdata_dir);
        let prev = read_prev_pos_snapshot(userdata_dir, &hash);
        let summary = rusqlite::Connection::open(userdata_dir.join("app_data.db"))
            .ok()
            .and_then(|c| get_episode_summary(&c, &hash, 0).ok())
            .unwrap_or_default();
        let matched = summary.episodes.iter().find(|e| e.file_index == file_idx).cloned();
        let payload = serde_json::json!({
            "ok": true,
            "infohash": hash,
            "auto_resume": auto_resume,
            "latest": {
                "position_secs": prev.0,
                "duration_secs": prev.1,
                "episode_idx": prev.2,
                "episode_label": prev.3,
                "last_source": prev.4,
            },
            "matched_episode": matched,
            "watched_count": summary.watched_count,
            "total_known": summary.total_known,
            "episodes": summary.episodes,
        })
        .to_string();
        if throttle_check(format!("pos_get|{hash}|{peer_ip}|{file_idx}"), 20) {
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "info",
                "Lampa: запрос позиции (двусторонний синк GET)",
                &format!(
                    "{client} · [{}] ep={file_idx} · отдано pos={}s (auto_resume={auto_resume}, viewed={})",
                    short_hash(&hash),
                    matched.as_ref().map(|m| m.position_secs).unwrap_or(prev.0),
                    summary.watched_count,
                ),
                None,
            );
        }
        write_cors_json(stream, "200 OK", payload.as_bytes(), head_only).await?;
        return Ok(true);
    }

    if req.method != "POST" {
        write_cors_json(stream, "405 Method Not Allowed", br#"{"ok":false}"#, head_only).await?;
        return Ok(true);
    }

    touch_tv_client(userdata_dir, peer_ip, &client, true, &ua_short);
    let raw_json: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or(serde_json::Value::Null);
    let parsed: Result<SaveMediaPositionInput, _> = serde_json::from_slice(&req.body);
    let Ok(mut input) = parsed else {
        if throttle_check(format!("pos_bad|{peer_ip}"), 30) {
            let preview: String = String::from_utf8_lossy(&req.body).chars().take(160).collect();
            crate::backend::hum_audio_proxy::log_module_event(
                "Smart TV",
                "warn",
                "Lampa: некорректный JSON позиции",
                &format!("{client} · body={preview}"),
                None,
            );
        }
        write_cors_json(stream, "400 Bad Request", br#"{"ok":false,"error":"invalid_json"}"#, head_only).await?;
        return Ok(true);
    };
    if input.device_label.trim().is_empty() {
        input.device_label = client.clone();
    }
    let diag_ev = raw_json.get("diag_event").and_then(|v| v.as_str()).unwrap_or("unknown");
    let diag_raw_ep = raw_json.get("diag_raw_ep").and_then(|v| v.as_i64()).unwrap_or(-1);
    let diag_pl_len = raw_json.get("diag_pl_len").and_then(|v| v.as_i64()).unwrap_or(-1);
    let prev = read_prev_pos_snapshot(userdata_dir, &input.infohash);
    match save_position_and_history_from_userdata(userdata_dir, &input, true) {
        Ok(res) => {
            let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
            emit_media_position_updated(app_opt.as_ref(), "lampa", &res);
            log_lampa_sync_detailed(&client, &input, &prev, &res, diag_ev, diag_raw_ep, diag_pl_len);
            let body = serde_json::json!({ "ok": true, "result": res }).to_string();
            write_cors_json(stream, "200 OK", body.as_bytes(), head_only).await?;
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
            write_cors_json(stream, "500 Internal Server Error", body.as_bytes(), head_only).await?;
        }
    }
    Ok(true)
}

/// Plugin-free TorrServer `/viewed` endpoint (`list` / `add` / `rem`) backed by `asrx_episode_progress`
/// and mirrored to upstream MatriX, enabling watched-episode sync between Samsung & Android TV without plugin.
pub async fn handle_viewed_route(
    stream: &mut TcpStream,
    http: &reqwest::Client,
    matrix_url: &str,
    userdata_dir: &Path,
    peer_ip: &str,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> Result<bool, String> {
    if req.path != "/viewed" {
        return Ok(false);
    }
    if req.method == "OPTIONS" {
        write_cors_json(stream, "204 No Content", b"", true).await?;
        return Ok(true);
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
            write_cors_json(stream, "403 Forbidden", br#"{"ok":false,"error":"tv_sync_disabled"}"#, head_only).await?;
            return Ok(true);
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
                let resume_text = format_series_resume_text(prev.0, file_idx, "", sum.watched_count, sum.total_known);
                let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
                emit_media_position_updated(
                    app_opt.as_ref(),
                    "lampa_viewed",
                    &SaveMediaPositionResult {
                        infohash: hash.clone(),
                        resume_text,
                        auto_watched: false,
                        position_secs: prev.0,
                        duration_secs: prev.1,
                        episode_idx: file_idx,
                        episode_label: String::new(),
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
        write_cors_json(stream, "200 OK", br#"{"ok":true}"#, head_only).await?;
        return Ok(true);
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
    write_cors_json(stream, "200 OK", &out, head_only).await?;
    Ok(true)
}

fn log_lampa_sync_detailed(
    client: &str,
    input: &SaveMediaPositionInput,
    prev: &(i64, i64, i64, String, String),
    res: &SaveMediaPositionResult,
    diag_ev: &str,
    diag_raw_ep: i64,
    diag_pl_len: i64,
) {
    let ep_changed = prev.2 != res.episode_idx;
    let is_key_ev = diag_ev == "start" || diag_ev == "pause" || diag_ev == "destroy";
    if !res.auto_watched && !ep_changed && !is_key_ev {
        if !throttle_check(format!("sync|{}|{client}", res.infohash), 30) {
            return;
        }
    }
    let label = if input.title.trim().is_empty() {
        short_hash(&res.infohash)
    } else {
        input.title.trim().to_string()
    };
    let ep_flag = if input.is_movie && prev.2 > 0 {
        " · СБРОС серии (is_movie=true!)"
    } else if ep_changed {
        " · смена серии"
    } else {
        ""
    };
    let msg = format!(
        "{client} · ev={diag_ev} · {label} [{}] · было: ep={} {}s src={} → стало: ep={} {}s '{}' (raw_ep={diag_raw_ep}, pl_len={diag_pl_len}, is_movie={}, file='{}'){ep_flag}",
        short_hash(&res.infohash),
        prev.2,
        prev.0,
        if prev.4.is_empty() { "—" } else { &prev.4 },
        res.episode_idx,
        res.position_secs,
        if res.resume_text.is_empty() { "—" } else { &res.resume_text },
        input.is_movie,
        input.file_name.trim().chars().take(48).collect::<String>(),
    );
    crate::backend::hum_audio_proxy::log_module_event(
        "Smart TV",
        if input.is_movie && prev.2 > 0 { "warn" } else { "ok" },
        if res.auto_watched { "Lampa: весь сериал/фильм просмотрен (≥90%)" } else { "Lampa: синхронизация позиции" },
        &msg,
        None,
    );
}

pub fn record_stream_hit_from_query(userdata_dir: &Path, peer_ip: &str, req: &ParsedHttpRequest) {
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
    if hash.is_empty() {
        return;
    }
    let ua = header_ua(req);
    let ua_short: String = ua.chars().take(120).collect();
    let client = detect_client_label(peer_ip, ua);
    touch_tv_client(userdata_dir, peer_ip, &client, false, &ua_short);
    let has_range = req.headers.contains_key("range");
    if throttle_check(format!("stream_log|{hash}|{peer_ip}|{ep_idx}"), 60) {
        crate::backend::hum_audio_proxy::log_module_event(
            "Smart TV",
            "info",
            "LAN stream hit (без плагина Lampa)",
            &format!("{client} · {path} [{}] · raw_index={ep_idx} · range={has_range}", short_hash(&hash)),
            None,
        );
    }
    if !throttle_check(format!("stream_db|{hash}"), 30) {
        return;
    }
    let file_hint = path.rsplit('/').next().unwrap_or("").to_string();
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
    };
    let ud = userdata_dir.to_path_buf();
    std::thread::spawn(move || {
        if let Ok(res) = save_position_and_history_from_userdata(&ud, &input, true) {
            let app_opt = crate::backend::hum_audio_proxy::get_relay_app_handle();
            emit_media_position_updated(app_opt.as_ref(), "lampa", &res);
        }
    });
}
