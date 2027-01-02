//! Batch metadata resolution for missing SQLite playlist infohashes WITHOUT adding them to MatriX.
//! Resolves `.torrent` bytes via iTorrents/Torrage (direct + AWG/Tor fallback), parses bencode
//! with `torrent_bencode`, caches results in SQLite `asrx_playlist_meta`, and preserves original
//! `playlist_torrents.added_at` timestamps so items never jump to the top or enter Offline Downloads.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::task::JoinSet;

use crate::backend::activity::emit_activity_detailed;
use crate::backend::db_playlist_meta::PlaylistMetaRecord;
use crate::backend::hum_ytm::resolve_module_clients;
use crate::backend::matrix::{list_torrents, probe_matrix};
use crate::backend::torrent_bencode::parse_torrent_bytes;
use crate::backend::BackendState;

#[derive(Debug, Clone, Deserialize)]
pub struct RestoreHashInput {
    pub infohash: String,
    #[serde(default)]
    pub playlist_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestorePlaylistBatchResult {
    pub rows: Vec<Value>,
    pub resolved: usize,
    pub pending: usize,
    pub failed: usize,
    pub matrix_online: bool,
}

fn is_valid_hash(hash: &str) -> bool {
    let len = hash.len();
    (len == 40 && hash.chars().all(|c| c.is_ascii_hexdigit()))
        || (len == 32 && hash.chars().all(|c| matches!(c.to_ascii_uppercase(), 'A'..='Z' | '2'..='7')))
}

fn is_real_title(title: &str, hash: &str) -> bool {
    let t = title.trim();
    if t.is_empty()
        || t.eq_ignore_ascii_case("Без названия")
        || t.eq_ignore_ascii_case(hash)
    {
        return false;
    }
    !(t.ends_with('…') && t.len() >= 11)
}

fn looks_like_torrent_bytes(bytes: &[u8]) -> bool {
    bytes.len() > 80
        && bytes.starts_with(b"d")
        && !bytes.starts_with(b"<")
        && (bytes.windows(6).any(|w| w == b"4:info") || bytes.windows(8).any(|w| w == b"announce"))
}

pub(crate) async fn fetch_torrent_cache_bytes(
    clients: &[(String, Client, Option<String>)],
    hash: &str,
) -> Option<(Vec<u8>, String, &'static str)> {
    let upper = hash.to_ascii_uppercase();
    let sources = [
        ("iTorrents", format!("https://itorrents.org/torrent/{upper}.torrent")),
        ("Torrage", format!("https://torrage.info/torrent.php?h={upper}")),
    ];
    for (src_name, url) in sources {
        for (label, client, _) in clients {
            let Ok(resp) = client
                .get(&url)
                .header(
                    "User-Agent",
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
                )
                .timeout(Duration::from_secs(3))
                .send()
                .await
            else {
                continue;
            };
            let status = resp.status();
            if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
                break;
            }
            if !status.is_success() {
                continue;
            }
            let Ok(bytes) = resp.bytes().await else {
                continue;
            };
            if looks_like_torrent_bytes(&bytes) {
                return Some((bytes.to_vec(), label.clone(), src_name));
            }
        }
    }
    None
}

pub(crate) fn extract_rutor_torrent_id(topic_url: &str) -> Option<String> {
    let raw = topic_url.trim();
    if raw.is_empty() {
        return None;
    }
    let low = raw.to_ascii_lowercase();
    if !low.contains("rutor") {
        return None;
    }
    let pos = low.find("/torrent/")?;
    let rest = &raw[pos + "/torrent/".len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 3 {
        Some(digits)
    } else {
        None
    }
}

pub(crate) async fn fetch_rutor_direct_torrent_bytes(
    clients: &[(String, Client, Option<String>)],
    topic_url: &str,
) -> Option<(Vec<u8>, String, &'static str)> {
    let id = extract_rutor_torrent_id(topic_url)?;
    let mut urls = vec![
        format!("https://d.rutor.info/download/{id}"),
        format!("http://d.rutor.info/download/{id}"),
    ];
    if let Ok(parsed) = url::Url::parse(topic_url.trim()) {
        if let Some(host) = parsed.host_str() {
            let clean = host.trim_start_matches("www.");
            if !clean.eq_ignore_ascii_case("rutor.info") && clean.to_ascii_lowercase().contains("rutor") {
                let d_host = if clean.starts_with("d.") {
                    clean.to_string()
                } else {
                    format!("d.{clean}")
                };
                urls.push(format!("https://{d_host}/download/{id}"));
            }
        }
    }
    for dl_url in urls {
        for (label, client, _) in clients {
            let Ok(resp) = client
                .get(&dl_url)
                .header(
                    "User-Agent",
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
                )
                .timeout(Duration::from_secs(5))
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(bytes) = resp.bytes().await else {
                continue;
            };
            if looks_like_torrent_bytes(&bytes) {
                return Some((bytes.to_vec(), label.clone(), "RuTor .torrent"));
            }
        }
    }
    None
}

fn meta_record_to_missing_row(
    rec: &PlaylistMetaRecord,
    playlist_name: &str,
    added_at_sec: i64,
    states_map: Option<&serde_json::Map<String, Value>>,
    seeds_cache: &HashMap<String, (u64, u64, i64)>,
) -> Value {
    let hash = rec.infohash.to_lowercase();
    let poster_code: String = rec
        .title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let (seeds, leechers, updated_at) = seeds_cache.get(&hash).copied().unwrap_or((0, 0, 0));
    let mut row = json!({
        "id": format!("pl-missing-{hash}"),
        "title": rec.title,
        "year": rec.year,
        "type": if rec.media_type.is_empty() { "Фильм" } else { rec.media_type.as_str() },
        "raw_name": rec.title,
        "studio": if rec.studio.is_empty() { "Плейлист" } else { rec.studio.as_str() },
        "tracker": if rec.tracker.is_empty() { "SQLite" } else { rec.tracker.as_str() },
        "playlist": playlist_name,
        "quality": if rec.quality.is_empty() { "—" } else { rec.quality.as_str() },
        "hdr": if rec.hdr.is_empty() { "—" } else { rec.hdr.as_str() },
        "kp": rec.kp,
        "imdb": rec.imdb,
        "seeds": seeds,
        "leechers": leechers,
        "peers": seeds + leechers,
        "seeds_updated_at": updated_at,
        "size_gb": rec.size_gb,
        "downloaded_gb": 0.0,
        "speed_dl_mb": 0.0,
        "speed_ul_mb": 0.0,
        "progress": 0.0,
        "ratio": 0.0,
        "eta": "—",
        "status": "Не в MatriX",
        "date_ts": added_at_sec.max(0).saturating_mul(1000),
        "in_lib": false,
        "watched": false,
        "resume": "—",
        "opens": 0,
        "poster_tint": "148, 163, 184",
        "poster_code": if poster_code.is_empty() { "PL" } else { poster_code.as_str() },
        "poster_url": rec.poster_url,
        "topic_url": rec.topic_url,
        "kp_id": rec.kp_id,
        "imdb_id": rec.imdb_id,
        "not_in_matrix": true,
        "infohash": hash,
        "magnet": format!("magnet:?xt=urn:btih:{hash}"),
        "note": "",
        "files": rec.files,
        "description": rec.description.clone().unwrap_or_else(|| {
            format!("Раздача из плейлиста «{playlist_name}» (инфо восстановлено из {}, без загрузки в MatriX).", rec.tracker)
        }),
    });
    if let Some(st) = states_map.and_then(|m| m.get(&hash)).and_then(|v| v.as_object()) {
        if let Some(obj) = row.as_object_mut() {
            for k in ["in_lib", "watched", "liked", "opens", "note"] {
                if let Some(val) = st.get(k) {
                    obj.insert(k.to_string(), val.clone());
                }
            }
        }
    }
    row
}

pub async fn restore_playlist_hashes_batch(
    app: &AppHandle,
    backend: &Arc<BackendState>,
    items: Vec<RestoreHashInput>,
) -> Result<RestorePlaylistBatchResult, String> {
    let t0 = Instant::now();
    let mut seen = HashSet::new();
    let mut clean_items = Vec::new();
    for item in items {
        let h = item.infohash.trim().to_lowercase();
        if !is_valid_hash(&h) || !seen.insert(h.clone()) {
            continue;
        }
        let pl = if item.playlist_name.trim().is_empty() {
            "Мой".to_string()
        } else {
            item.playlist_name.trim().to_string()
        };
        clean_items.push((h, pl));
        if clean_items.len() >= 12 {
            break;
        }
    }
    if clean_items.is_empty() {
        return Ok(RestorePlaylistBatchResult {
            rows: Vec::new(),
            resolved: 0,
            pending: 0,
            failed: 0,
            matrix_online: false,
        });
    }

    let saved_meta = backend.db.get_playlist_meta_map().unwrap_or_default();
    let link_dates = backend.db.list_playlist_link_dates();
    let hashes_only: Vec<String> = clean_items.iter().map(|(h, _)| h.clone()).collect();
    let history_hints = backend.db.lookup_history_hints(&hashes_only);
    let states = backend.db.get_media_states_map().unwrap_or_else(|_| json!({}));
    let seeds_cache = backend.db.get_seeds_cache_map().unwrap_or_default();
    let states_map = states.as_object();

    let miss_file = backend.userdata_dir.join("cache").join("restore_miss.json");
    let now_ts = chrono::Utc::now().timestamp();
    let mut miss_map: HashMap<String, i64> = std::fs::read_to_string(&miss_file)
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, i64>>(&s).ok())
        .unwrap_or_default();

    let mut rows_out: Vec<Value> = Vec::new();
    let mut resolved = 0usize;
    let mut pending = 0usize;
    let mut failed = 0usize;
    let mut trace_notes: Vec<String> = Vec::new();
    let mut to_save: Vec<PlaylistMetaRecord> = Vec::new();
    let mut to_fetch: Vec<(String, String)> = Vec::new();
    let mut miss_dirty = false;

    for (hash, pl_name) in clean_items {
        if let Some(rec) = saved_meta.get(&hash) {
            if is_real_title(&rec.title, &hash) {
                let added_at = link_dates.get(&hash).copied().unwrap_or(0);
                rows_out.push(meta_record_to_missing_row(rec, &pl_name, added_at, states_map, &seeds_cache));
                resolved += 1;
                trace_notes.push(format!("{} -> SQLite кеш ({})", &hash[..10], rec.title));
                continue;
            }
        }
        let prev_miss = miss_map.get(&hash).copied();
        let cached_miss = prev_miss.map(|ts| now_ts - ts < 86_400).unwrap_or(false);
        if cached_miss {
            failed += 1;
            trace_notes.push(format!("{} -> пропуск (кеш промаха 24ч)", &hash[..10]));
            continue;
        }
        if let Some(ts) = prev_miss {
            let age_h = (now_ts - ts).max(0) / 3600;
            trace_notes.push(format!("{} -> повтор (кеш промаха истёк {age_h}ч)", &hash[..10]));
        }
        to_fetch.push((hash, pl_name));
    }

    if to_fetch.is_empty() {
        let total_batch = resolved + pending + failed;
        let status = if failed > 0 && resolved == 0 && pending == 0 { "warn" } else { "ok" };
        emit_activity_detailed(
            app,
            &backend.userdata_dir,
            "Плейлисты",
            status,
            "Восстановление инфо SQLite",
            &format!("Пакет {total_batch}: найдено {resolved}, недоступно {failed} (из кеша)"),
            "SQLite / Cache",
            t0.elapsed().as_millis() as u64,
            None,
            if trace_notes.is_empty() { None } else { Some(trace_notes.join(" | ")) },
            None,
        );
        return Ok(RestorePlaylistBatchResult {
            rows: rows_out,
            resolved,
            pending,
            failed,
            matrix_online: false,
        });
    }

    let matrix_url = backend.matrix_url.read().await.clone();
    let probe = probe_matrix(&backend.http, &matrix_url).await;
    let mut existing_map: HashMap<String, Value> = HashMap::new();
    if probe.online {
        let existing_list = list_torrents(&backend.http, &matrix_url).await.unwrap_or_default();
        for row in existing_list {
            if let Some(h) = row.get("infohash").and_then(|v| v.as_str()) {
                existing_map.insert(h.trim().to_lowercase(), row);
            }
        }
    }

    let mut remaining_fetch: Vec<(String, String)> = Vec::new();
    for (hash, pl_name) in to_fetch {
        if let Some(mut ex) = existing_map.remove(&hash) {
            let t = ex.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(obj) = ex.as_object_mut() {
                if obj.get("playlist").and_then(|v| v.as_str()).map(|s| s.trim().is_empty()).unwrap_or(true) {
                    obj.insert("playlist".to_string(), Value::String(pl_name));
                }
                obj.insert("not_in_matrix".to_string(), Value::Bool(false));
            }
            if is_real_title(&t, &hash) {
                resolved += 1;
                trace_notes.push(format!("{} -> MatriX ({t})", &hash[..10]));
            } else {
                pending += 1;
            }
            rows_out.push(ex);
            continue;
        }
        remaining_fetch.push((hash, pl_name));
    }
    let to_fetch = remaining_fetch;
    let (proxy_clients, _) = resolve_module_clients(
        &backend.userdata_dir,
        &backend.process_mgr,
        &backend.http,
        "movies",
        "https://itorrents.org",
    );

    for chunk in to_fetch.chunks(6) {
        let mut set = JoinSet::new();
        for (hash, pl_name) in chunk.iter().cloned() {
            let clients = proxy_clients.clone();
            let hint = history_hints.get(&hash).cloned();
            set.spawn(async move {
                let fetched = tokio::time::timeout(
                    Duration::from_secs(6),
                    fetch_torrent_cache_bytes(&clients, &hash),
                )
                .await
                .unwrap_or(None);
                if let Some((torrent_bytes, client_label, src_name)) = fetched {
                    if let Some(parsed) = parse_torrent_bytes(&torrent_bytes) {
                        let via = if client_label == "Прямое" || client_label == "direct" {
                            src_name.to_string()
                        } else {
                            format!("{src_name}+{client_label}")
                        };
                        let rec = PlaylistMetaRecord {
                            infohash: hash.clone(),
                            title: parsed.title,
                            year: parsed.year,
                            media_type: parsed.media_type,
                            studio: "Плейлист".to_string(),
                            tracker: src_name.to_string(),
                            quality: parsed.quality,
                            hdr: parsed.hdr,
                            size_gb: parsed.size_gb,
                            files: parsed.files,
                            poster_url: hint.as_ref().and_then(|(_, p)| if p.is_empty() { None } else { Some(p.clone()) }),
                            kp: None,
                            imdb: None,
                            description: None,
                            source: via.clone(),
                            topic_url: None,
                            kp_id: None,
                            imdb_id: None,
                        };
                        return (hash, pl_name, via, Ok(rec));
                    }
                    return (hash, pl_name, src_name.to_string(), Err("Ошибка разбора .torrent bencode".to_string()));
                }
                if let Some((title_hint, poster_hint)) = hint {
                    if is_real_title(&title_hint, &hash) {
                        let rec = PlaylistMetaRecord {
                            infohash: hash.clone(),
                            title: title_hint,
                            year: 0,
                            media_type: "Фильм".to_string(),
                            studio: "История".to_string(),
                            tracker: "История".to_string(),
                            quality: "—".to_string(),
                            hdr: "—".to_string(),
                            size_gb: 0.0,
                            files: Vec::new(),
                            poster_url: if poster_hint.is_empty() { None } else { Some(poster_hint) },
                            kp: None,
                            imdb: None,
                            description: None,
                            source: "history".to_string(),
                            topic_url: None,
                            kp_id: None,
                            imdb_id: None,
                        };
                        return (hash, pl_name, "history".to_string(), Ok(rec));
                    }
                }
                (hash, pl_name, "torrents-cache".to_string(), Err("Не найден в iTorrents/Torrage".to_string()))
            });
        }

        while let Some(joined) = set.join_next().await {
            match joined {
                Ok((hash, pl_name, via, Ok(rec))) => {
                    let added_at = link_dates.get(&hash).copied().unwrap_or(0);
                    trace_notes.push(format!("{} -> {via}: {}", &hash[..10], rec.title));
                    rows_out.push(meta_record_to_missing_row(&rec, &pl_name, added_at, states_map, &seeds_cache));
                    to_save.push(rec);
                    resolved += 1;
                }
                Ok((hash, _pl_name, via, Err(err))) => {
                    failed += 1;
                    trace_notes.push(format!("{} -> {via}: {err}", &hash[..10]));
                    if via == "torrents-cache" {
                        miss_map.insert(hash, chrono::Utc::now().timestamp());
                        miss_dirty = true;
                    }
                }
                Err(err) => {
                    failed += 1;
                    trace_notes.push(format!("join err: {err}"));
                }
            }
        }
    }

    if miss_dirty {
        if let Some(p) = miss_file.parent() {
            if let Err(err) = std::fs::create_dir_all(p) {
                trace_notes.push(format!("miss_cache mkdir err: {err}"));
            }
        }
        if let Ok(bytes) = serde_json::to_vec(&miss_map) {
            let tmp = miss_file.with_extension("json.tmp");
            let write_res = std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(&tmp, &miss_file));
            if let Err(err) = write_res {
                trace_notes.push(format!("miss_cache write err: {err}"));
            }
        }
    }
    if !to_save.is_empty() {
        let _ = backend.db.upsert_playlist_meta_batch(&to_save);
    }

    let total_batch = resolved + pending + failed;
    let status = if failed > 0 && resolved == 0 && pending == 0 {
        "warn"
    } else {
        "ok"
    };
    emit_activity_detailed(
        app,
        &backend.userdata_dir,
        "Плейлисты",
        status,
        "Восстановление инфо SQLite",
        &format!("Пакет {total_batch}: найдено {resolved}, недоступно {failed} (без добавления в MatriX)"),
        "iTorrents / Torrage / SQLite",
        t0.elapsed().as_millis() as u64,
        None,
        if trace_notes.is_empty() { None } else { Some(trace_notes.join(" | ")) },
        None,
    );

    Ok(RestorePlaylistBatchResult {
        rows: rows_out,
        resolved,
        pending,
        failed,
        matrix_online: probe.online,
    })
}
