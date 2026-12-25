//! Batch restoration of missing SQLite playlist infohashes into TorrServer MatriX.
//! Resolves `.torrent` bytes via iTorrents cache (direct + AWG/Tor fallback) or adds
//! tracker-enriched magnet links to MatriX so real titles, sizes, files, posters, and ratings appear.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::task::JoinSet;
use torrserver_core::percent_encode_basic;

use crate::backend::activity::emit_activity_detailed;
use crate::backend::hum_ytm::resolve_hum_clients;
use crate::backend::matrix::{
    add_torrent, get_torrent_info, list_torrents, probe_matrix, upload_torrent_bytes,
};
use crate::backend::BackendState;

const RESTORE_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://tracker.dler.org:6969/announce",
    "udp://exodus.desync.com:6969/announce",
    "http://tracker.opentrackr.org:1337/announce",
    "http://retracker.local/announce",
];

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

fn build_rich_magnet(hash: &str, title_hint: &str) -> String {
    let clean_hash = hash.trim().to_ascii_lowercase();
    let mut uri = format!("magnet:?xt=urn:btih:{clean_hash}");
    if is_real_title(title_hint, &clean_hash) {
        uri.push_str("&dn=");
        uri.push_str(&percent_encode_basic(title_hint.trim()));
    }
    for tr in RESTORE_TRACKERS {
        uri.push_str("&tr=");
        uri.push_str(&percent_encode_basic(tr));
    }
    uri
}

fn looks_like_torrent_bytes(bytes: &[u8]) -> bool {
    bytes.len() > 80
        && bytes.starts_with(b"d")
        && !bytes.starts_with(b"<")
        && (bytes.windows(6).any(|w| w == b"4:info") || bytes.windows(8).any(|w| w == b"announce"))
}

async fn fetch_itorrents_bytes(
    clients: &[(String, Client, Option<String>)],
    hash: &str,
) -> Option<(Vec<u8>, String)> {
    let url = format!("https://itorrents.org/torrent/{}.torrent", hash.to_ascii_uppercase());
    for (label, client, _) in clients {
        let Ok(resp) = client
            .get(&url)
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            )
            .timeout(Duration::from_secs(4))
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
            return Some((bytes.to_vec(), label.clone()));
        }
    }
    None
}

fn enrich_row_metadata(
    mut row: Value,
    playlist_name: &str,
    states_map: Option<&serde_json::Map<String, Value>>,
    seeds_cache: &HashMap<String, (u64, u64, i64)>,
) -> Value {
    if let Some(obj) = row.as_object_mut() {
        obj.insert("not_in_matrix".to_string(), Value::Bool(false));
        if !playlist_name.trim().is_empty() {
            obj.insert("playlist".to_string(), Value::String(playlist_name.trim().to_string()));
        }
        let hash = obj
            .get("infohash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if let Some(st) = states_map.and_then(|m| m.get(&hash)).and_then(|v| v.as_object()) {
            for k in ["in_lib", "watched", "liked", "opens", "note"] {
                if let Some(val) = st.get(k) {
                    obj.insert(k.to_string(), val.clone());
                }
            }
        }
        let live_seeds = obj.get("seeds").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Some(&(cs, cl, updated_at)) = seeds_cache.get(&hash) {
            obj.insert("seeds_updated_at".to_string(), json!(updated_at));
            if live_seeds == 0 && (cs > 0 || cl > 0) {
                obj.insert("seeds".to_string(), json!(cs));
                obj.insert("leechers".to_string(), json!(cl));
                obj.insert("peers".to_string(), json!(cs + cl));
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
    let matrix_url = backend.matrix_url.read().await.clone();
    let probe = probe_matrix(&backend.http, &matrix_url).await;
    if !probe.online {
        let msg = probe.error.unwrap_or_else(|| "MatriX offline".to_string());
        emit_activity_detailed(
            app,
            &backend.userdata_dir,
            "Плейлисты",
            "warn",
            "Восстановление infohash отложено",
            &format!("MatriX недоступен: {msg}"),
            &matrix_url,
            t0.elapsed().as_millis() as u64,
            None,
            None,
            None,
        );
        return Ok(RestorePlaylistBatchResult {
            rows: Vec::new(),
            resolved: 0,
            pending: 0,
            failed: items.len(),
            matrix_online: false,
        });
    }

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
        if clean_items.len() >= 8 {
            break;
        }
    }
    if clean_items.is_empty() {
        return Ok(RestorePlaylistBatchResult {
            rows: Vec::new(),
            resolved: 0,
            pending: 0,
            failed: 0,
            matrix_online: true,
        });
    }

    let existing_list = list_torrents(&backend.http, &matrix_url).await.unwrap_or_default();
    let mut existing_map: HashMap<String, Value> = HashMap::new();
    for row in existing_list {
        if let Some(h) = row.get("infohash").and_then(|v| v.as_str()) {
            existing_map.insert(h.trim().to_lowercase(), row);
        }
    }

    let hashes_only: Vec<String> = clean_items.iter().map(|(h, _)| h.clone()).collect();
    let history_hints = backend.db.lookup_history_hints(&hashes_only);
    let (proxy_clients, _) = resolve_hum_clients(&backend.userdata_dir, &backend.process_mgr, &backend.http);

    let mut rows_out: Vec<Value> = Vec::new();
    let mut resolved = 0usize;
    let mut pending = 0usize;
    let mut failed = 0usize;
    let mut trace_notes: Vec<String> = Vec::new();

    let mut to_fetch: Vec<(String, String)> = Vec::new();
    for (hash, pl_name) in clean_items {
        if let Some(mut ex) = existing_map.remove(&hash) {
            let t = ex.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if ex
                .get("playlist")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                if let Some(obj) = ex.as_object_mut() {
                    obj.insert("playlist".to_string(), Value::String(pl_name));
                }
            }
            if is_real_title(&t, &hash) {
                resolved += 1;
                trace_notes.push(format!("{} -> уже в MatriX ({t})", &hash[..10]));
            } else {
                pending += 1;
                trace_notes.push(format!("{} -> в MatriX (без названия)", &hash[..10]));
            }
            rows_out.push(ex);
        } else {
            to_fetch.push((hash, pl_name));
        }
    }

    for chunk in to_fetch.chunks(4) {
        let mut set = JoinSet::new();
        for (hash, pl_name) in chunk.iter().cloned() {
            let http = backend.http.clone();
            let mtx = matrix_url.clone();
            let clients = proxy_clients.clone();
            let (title_hint, poster_hint) = history_hints.get(&hash).cloned().unwrap_or_default();
            set.spawn(async move {
                let mut via = "dht";
                if let Some((torrent_bytes, client_label)) = fetch_itorrents_bytes(&clients, &hash).await {
                    if let Ok(uploaded) = upload_torrent_bytes(
                        &http,
                        &mtx,
                        &torrent_bytes,
                        &format!("{hash}.torrent"),
                        &title_hint,
                        &pl_name,
                    )
                    .await
                    {
                        via = if client_label == "Прямое" || client_label == "direct" {
                            "itorrents"
                        } else {
                            "itorrents+proxy"
                        };
                        return (hash, pl_name, via, Ok(uploaded));
                    }
                }

                let magnet = build_rich_magnet(&hash, &title_hint);
                let res = add_torrent(&http, &mtx, &magnet, &title_hint, &poster_hint, &pl_name).await;
                let final_res = match res {
                    Ok(row) => {
                        let cur_title = row.get("title").and_then(|v| v.as_str()).unwrap_or("");
                        if !is_real_title(cur_title, &hash) {
                            tokio::time::sleep(Duration::from_millis(1400)).await;
                            get_torrent_info(&http, &mtx, &hash).await.or(Ok(row))
                        } else {
                            Ok(row)
                        }
                    }
                    Err(err) => Err(err),
                };
                (hash, pl_name, via, final_res)
            });
        }

        while let Some(joined) = set.join_next().await {
            match joined {
                Ok((hash, pl_name, via, Ok(mut row))) => {
                    if let Some(obj) = row.as_object_mut() {
                        obj.insert("playlist".to_string(), Value::String(pl_name.clone()));
                    }
                    let title = row.get("title").and_then(|v| v.as_str()).unwrap_or("");
                    if is_real_title(title, &hash) {
                        resolved += 1;
                        trace_notes.push(format!("{} -> {via}: {title}", &hash[..10]));
                    } else {
                        pending += 1;
                        trace_notes.push(format!("{} -> {via}: ждёт DHT", &hash[..10]));
                    }
                    rows_out.push(row);
                }
                Ok((hash, _pl_name, via, Err(err))) => {
                    failed += 1;
                    trace_notes.push(format!("{} -> {via} err: {err}", &hash[..10]));
                }
                Err(err) => {
                    failed += 1;
                    trace_notes.push(format!("join err: {err}"));
                }
            }
        }
    }

    let states = backend.db.get_media_states_map().unwrap_or_else(|_| json!({}));
    let seeds_cache = backend.db.get_seeds_cache_map().unwrap_or_default();
    let states_map = states.as_object();
    let final_rows: Vec<Value> = rows_out
        .into_iter()
        .map(|row| {
            let pl = row
                .get("playlist")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            enrich_row_metadata(row, &pl, states_map, &seeds_cache)
        })
        .collect();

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
        "Восстановление infohash → MatriX",
        &format!("Пакет {total_batch}: готово {resolved}, в ожидании DHT {pending}, ошибок {failed}"),
        "iTorrents / MatriX",
        t0.elapsed().as_millis() as u64,
        None,
        if trace_notes.is_empty() {
            None
        } else {
            Some(trace_notes.join(" | "))
        },
        None,
    );

    Ok(RestorePlaylistBatchResult {
        rows: final_rows,
        resolved,
        pending,
        failed,
        matrix_online: true,
    })
}
