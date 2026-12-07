use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::Duration;
use tokio::net::TcpStream;
use torrserver_core::{format_bytes, percent_encode_basic, TorrentSort};

use super::lan_bridge::{LanBridgeState, LanOfflineEntry};
use super::lan_bridge_http::{
    guess_mime_type, percent_decode_basic, query_param, write_simple_response, ParsedHttpRequest,
};

#[derive(Debug, Clone)]
pub(super) struct TvFileEntry {
    pub file_id: i32,
    pub name: String,
    pub size_bytes: u64,
    pub url: String,
    pub mime: &'static str,
    pub is_offline: bool,
}

#[derive(Debug, Clone)]
pub(super) struct TvTorrentEntry {
    pub hash: String,
    pub title: String,
    pub poster_url: String,
    pub synopsis: String,
    pub total_size: u64,
    pub added_at: i64,
    pub files: Vec<TvFileEntry>,
}

pub(super) fn is_video_or_audio_name(name: &str) -> bool {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mkv" | "mp4" | "m4v" | "avi" | "ts" | "m2ts" | "mov" | "wmv" | "flv" | "webm" | "mpg"
            | "mpeg" | "vob" | "mp3" | "flac"
    )
}

pub(super) fn build_offline_file_url(base: &str, entry: &LanOfflineEntry) -> String {
    let enc_id = percent_encode_basic(&entry.id);
    let fname = Path::new(&entry.save_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("video.mkv");
    let enc_file = percent_encode_basic(fname);
    format!("{base}/offline/{enc_id}/{enc_file}")
}

fn build_stream_file_url(base: &str, hash: &str, file_id: i32, file_name: &str) -> String {
    let short = Path::new(file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("video.mkv");
    let enc_file = percent_encode_basic(short);
    format!("{base}/stream/{enc_file}?link={hash}&index={file_id}&play")
}

/// Fetches MatriX torrent library (`POST /torrents` `list`) and merges on-disk offline files.
pub(super) async fn fetch_tv_catalog(http: &Client, snap: &LanBridgeState) -> Vec<TvTorrentEntry> {
    let base = format!("http://{}:{}", snap.lan_ip, snap.port);
    let url = format!("{}/torrents", snap.upstream_url.trim_end_matches('/'));
    let mut req = http
        .post(&url)
        .timeout(Duration::from_secs(3))
        .json(&json!({ "action": "list" }));
    if let Some(ref auth) = snap.upstream_auth_header {
        req = req.header("authorization", auth);
    }

    let matrix_list: Vec<Value> = match req.send().await {
        Ok(resp) if resp.status().is_success() => resp
            .json::<Value>()
            .await
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    let mut offline_by_hash: BTreeMap<String, Vec<&LanOfflineEntry>> = BTreeMap::new();
    for e in &snap.offline_files {
        if !Path::new(&e.save_path).is_file() {
            continue;
        }
        let h = e.torrent_hash.trim().to_ascii_lowercase();
        if !h.is_empty() {
            offline_by_hash.entry(h).or_default().push(e);
        }
    }

    let mut out = Vec::new();
    let mut seen_hashes = HashSet::new();

    for item in matrix_list {
        let Some(raw_hash) = item.get("hash").and_then(Value::as_str) else {
            continue;
        };
        let hash = raw_hash.trim().to_ascii_lowercase();
        if hash.is_empty() || !seen_hashes.insert(hash.clone()) {
            continue;
        }
        let title = item.get("title").or_else(|| item.get("name")).and_then(Value::as_str).unwrap_or(&hash).trim().to_string();
        let poster_url = item.get("poster").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let total_size = item.get("torrent_size").and_then(Value::as_u64).unwrap_or(0);
        let matrix_ts = item.get("timestamp").and_then(Value::as_i64).unwrap_or(0);
        let added_at = snap
            .added_at_by_hash
            .get(&hash)
            .copied()
            .filter(|&v| v > 0)
            .unwrap_or(matrix_ts);
        let synopsis = extract_synopsis_from_data(item.get("data").and_then(Value::as_str));

        let mut parsed_files = parse_matrix_files(&item);
        if parsed_files.is_empty() {
            parsed_files.push((1, format!("{title}.mkv"), total_size));
        }
        let has_media = parsed_files.iter().any(|(_, p, _)| is_video_or_audio_name(p));
        let off_group = offline_by_hash.get(&hash);

        let mut tv_files = Vec::new();
        for (fid, path, sz) in parsed_files {
            if has_media && !is_video_or_audio_name(&path) {
                continue;
            }
            let short_name = Path::new(&path).file_name().and_then(|s| s.to_str()).unwrap_or(&path).to_string();
            let off_hit = off_group.and_then(|grp| grp.iter().find(|e| e.file_id == fid || (grp.len() == 1 && fid <= 1)).copied());
            let (url, mime, is_offline, size_bytes) = if let Some(off) = off_hit {
                (build_offline_file_url(&base, off), guess_mime_type(Path::new(&off.save_path)), true, sz.max(off.size_bytes))
            } else {
                (build_stream_file_url(&base, &hash, fid.max(1), &short_name), guess_mime_type(Path::new(&short_name)), false, sz)
            };
            tv_files.push(TvFileEntry { file_id: fid.max(1), name: short_name, size_bytes, url, mime, is_offline });
        }
        if !tv_files.is_empty() {
            out.push(TvTorrentEntry { hash, title, poster_url, synopsis, total_size, added_at, files: tv_files });
        }
    }

    // Append offline-only torrents removed from MatriX
    for (hash, grp) in offline_by_hash {
        if seen_hashes.contains(&hash) {
            continue;
        }
        let first = grp[0];
        let total_size: u64 = grp.iter().map(|e| e.size_bytes).sum();
        let files: Vec<TvFileEntry> = grp
            .iter()
            .map(|e| {
                let name = if e.file_name.trim().is_empty() {
                    Path::new(&e.save_path).file_name().and_then(|s| s.to_str()).unwrap_or("video.mkv").to_string()
                } else {
                    e.file_name.clone()
                };
                TvFileEntry {
                    file_id: e.file_id.max(1),
                    name,
                    size_bytes: e.size_bytes,
                    url: build_offline_file_url(&base, e),
                    mime: guess_mime_type(Path::new(&e.save_path)),
                    is_offline: true,
                }
            })
            .collect();
        let added_at = grp.iter().map(|e| e.updated_at).max().unwrap_or(first.updated_at);
        out.push(TvTorrentEntry { hash, title: first.torrent_title.clone(), poster_url: first.poster_url.clone(), synopsis: String::new(), total_size, added_at, files });
    }

    match snap.active_sort {
        TorrentSort::Newest | TorrentSort::Speed => out.sort_by(|a, b| b.added_at.cmp(&a.added_at).then_with(|| a.hash.cmp(&b.hash))),
        TorrentSort::Oldest => out.sort_by(|a, b| a.added_at.cmp(&b.added_at).then_with(|| a.hash.cmp(&b.hash))),
        TorrentSort::Name => out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.hash.cmp(&b.hash))),
        TorrentSort::Size => out.sort_by(|a, b| b.total_size.cmp(&a.total_size).then_with(|| a.hash.cmp(&b.hash))),
    }

    out
}

fn parse_matrix_files(item: &Value) -> Vec<(i32, String, u64)> {
    let mut out = Vec::new();
    let push_arr = |arr: &[Value], dst: &mut Vec<(i32, String, u64)>| {
        for (idx, f) in arr.iter().enumerate() {
            let id = f.get("id").and_then(Value::as_i64).unwrap_or((idx + 1) as i64) as i32;
            let path = f.get("path").and_then(Value::as_str).unwrap_or("").to_string();
            let len = f.get("length").and_then(Value::as_u64).unwrap_or(0);
            if !path.is_empty() {
                dst.push((id.max(1), path, len));
            }
        }
    };
    if let Some(arr) = item.get("file_stats").and_then(Value::as_array) {
        push_arr(arr, &mut out);
        if !out.is_empty() {
            return out;
        }
    }
    if let Some(dv) = item.get("data").and_then(Value::as_str).and_then(|s| serde_json::from_str::<Value>(s).ok()) {
        if let Some(arr) = dv.get("TorrServer").and_then(|t| t.get("Files")).and_then(Value::as_array) {
            push_arr(arr, &mut out);
        }
    }
    out
}

fn extract_synopsis_from_data(data_opt: Option<&str>) -> String {
    let Some(raw) = data_opt else { return String::new(); };
    let Ok(v) = serde_json::from_str::<Value>(raw) else { return String::new(); };
    let root = v.get("lampa").or_else(|| v.get("movie")).unwrap_or(&v);
    root.get("overview").or_else(|| root.get("description")).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

pub(super) fn build_all_m3u(
    base_url: &str,
    offline: &[LanOfflineEntry],
    catalog: &[TvTorrentEntry],
) -> String {
    let base = base_url.trim_end_matches('/');
    let mut out = String::from("#EXTM3U\n");
    for e in offline {
        if !Path::new(&e.save_path).is_file() {
            continue;
        }
        let title = if e.file_name.trim().is_empty() {
            e.torrent_title.replace(['\r', '\n'], " ")
        } else {
            format!(
                "{} — {}",
                e.torrent_title.replace(['\r', '\n'], " "),
                e.file_name.replace(['\r', '\n'], " ")
            )
        };
        let logo = if e.poster_url.starts_with("http://") || e.poster_url.starts_with("https://") {
            format!(" tvg-logo=\"{}\"", e.poster_url.replace('"', ""))
        } else {
            String::new()
        };
        out.push_str(&format!("#EXTINF:-1 group-title=\"На диске\"{logo},{title}\n"));
        out.push_str(&format!("{}\n", build_offline_file_url(base, e)));
    }
    for t in catalog {
        let logo = if t.poster_url.starts_with("http://") || t.poster_url.starts_with("https://") {
            format!(" tvg-logo=\"{}\"", t.poster_url.replace('"', ""))
        } else {
            String::new()
        };
        for f in &t.files {
            if f.is_offline {
                continue;
            }
            let name = if t.files.len() == 1 {
                t.title.replace(['\r', '\n'], " ")
            } else {
                format!(
                    "{} — {}",
                    t.title.replace(['\r', '\n'], " "),
                    f.name.replace(['\r', '\n'], " ")
                )
            };
            out.push_str(&format!("#EXTINF:-1 group-title=\"MatriX\"{logo},{name}\n"));
            out.push_str(&format!("{}\n", f.url));
        }
    }
    out
}

/// Handles `/all.m3u`, Media Station X (`/msx/*`), and the root LAN info page `/`.
pub(super) async fn handle_msx_or_root_request(
    stream: &mut TcpStream,
    http: &Client,
    snap: &LanBridgeState,
    req: &ParsedHttpRequest,
    head_only: bool,
) -> bool {
    if !matches!(req.method.as_str(), "GET" | "HEAD") {
        return false;
    }
    let base = format!("http://{}:{}", snap.lan_ip, snap.port);

    if req.path.eq_ignore_ascii_case("/all.m3u") {
        let catalog = fetch_tv_catalog(http, snap).await;
        let m3u = build_all_m3u(&base, &snap.offline_files, &catalog);
        write_simple_response(
            stream,
            "200 OK",
            "audio/x-mpegurl; charset=utf-8",
            m3u.as_bytes(),
            head_only,
        )
        .await;
        return true;
    }

    if req.path.eq_ignore_ascii_case("/msx/start.json") {
        let body = json!({
            "name": "TorrServerUI",
            "version": "1.1.0",
            "parameter": format!("menu:{base}/msx/menu.json"),
            "welcome": "none"
        });
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &bytes, head_only).await;
        return true;
    }

    if req.path.eq_ignore_ascii_case("/msx/menu.json") {
        let body = json!({
            "headline": "TorrServerUI Smart TV",
            "menu": [
                { "icon": "folder", "label": "На диске (Офлайн)", "data": format!("{base}/msx/offline.json") },
                { "icon": "movie", "label": "Библиотека MatriX", "data": format!("{base}/msx/library.json") }
            ]
        });
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &bytes, head_only).await;
        return true;
    }

    if req.path.eq_ignore_ascii_case("/msx/offline.json") {
        let items: Vec<Value> = snap
            .offline_files
            .iter()
            .filter(|e| Path::new(&e.save_path).is_file())
            .map(|e| {
                let title = if e.file_name.trim().is_empty() {
                    e.torrent_title.clone()
                } else {
                    format!("{} — {}", e.torrent_title, e.file_name)
                };
                json!({
                    "title": title,
                    "titleFooter": format!("На диске • {}", format_bytes(e.size_bytes)),
                    "image": e.poster_url,
                    "action": format!("video:{}", build_offline_file_url(&base, e))
                })
            })
            .collect();
        let body = build_msx_list_page("На диске (Офлайн)", items);
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &bytes, head_only).await;
        return true;
    }

    if req.path.eq_ignore_ascii_case("/msx/library.json") {
        let catalog = fetch_tv_catalog(http, snap).await;
        let items: Vec<Value> = catalog
            .into_iter()
            .map(|t| {
                let offline_cnt = t.files.iter().filter(|f| f.is_offline).count();
                let badge = if offline_cnt == t.files.len() {
                    "На диске".to_string()
                } else if t.files.len() > 1 {
                    format!("Файлов: {}", t.files.len())
                } else {
                    format_bytes(t.total_size)
                };
                let action = if t.files.len() == 1 {
                    format!("video:{}", t.files[0].url)
                } else {
                    format!("content:{base}/msx/torrent.json?hash={}", percent_encode_basic(&t.hash))
                };
                json!({
                    "title": t.title,
                    "titleFooter": badge,
                    "text": t.synopsis,
                    "image": t.poster_url,
                    "action": action
                })
            })
            .collect();
        let body = build_msx_list_page("Библиотека MatriX", items);
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &bytes, head_only).await;
        return true;
    }

    if req.path.eq_ignore_ascii_case("/msx/torrent.json") || req.path.starts_with("/msx/torrent/") {
        let hash = query_param(&req.query, "hash")
            .or_else(|| {
                req.path
                    .strip_prefix("/msx/torrent/")
                    .map(|s| percent_decode_basic(s.trim_end_matches(".json")))
            })
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let catalog = fetch_tv_catalog(http, snap).await;
        let found = catalog.into_iter().find(|t| t.hash.eq_ignore_ascii_case(&hash));
        let (headline, items) = match found {
            Some(t) => {
                let list = t
                    .files
                    .into_iter()
                    .map(|f| {
                        let tag = if f.is_offline { "На диске" } else { "Онлайн" };
                        json!({
                            "title": f.name,
                            "titleFooter": format!("{tag} • {}", format_bytes(f.size_bytes)),
                            "image": t.poster_url,
                            "action": format!("video:{}", f.url)
                        })
                    })
                    .collect();
                (t.title, list)
            }
            None => ("Раздача не найдена".to_string(), Vec::new()),
        };
        let body = build_msx_list_page(&headline, items);
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        write_simple_response(stream, "200 OK", "application/json; charset=utf-8", &bytes, head_only).await;
        return true;
    }

    if req.path == "/" {
        let html = format!(
            "<!doctype html><html><head><meta charset='utf-8'><title>TorrServerUI LAN</title>\
             <style>body{{font-family:sans-serif;background:#111;color:#eee;padding:24px}}code{{background:#222;padding:3px 7px;border-radius:4px}}a{{color:#60cdff}}</style>\
             </head><body><h2>TorrServerUI Smart LAN Bridge</h2>\
             <p><b>Lampa URL:</b> <code>{base}</code></p>\
             <p><b>Lampa Sync Plugin (Android TV / Tizen):</b> <a href='{base}/lampa-sync.js'><code>{base}/lampa-sync.js</code></a></p>\
             <p><b>All M3U (OTTPlayer / SS IPTV / ForkPlayer):</b> <a href='{base}/all.m3u'><code>{base}/all.m3u</code></a></p>\
             <p><b>Offline M3U:</b> <a href='{base}/offline.m3u'><code>{base}/offline.m3u</code></a></p>\
             <p><b>Media Station X (Samsung App Store):</b> <code>{}:{}</code> (<code>/msx/start.json</code>)</p>\
             <p><b>DLNA Device XML:</b> <a href='{base}/dlna/device.xml'><code>{base}/dlna/device.xml</code></a></p>\
             </body></html>",
            snap.lan_ip, snap.port
        );
        write_simple_response(
            stream,
            "200 OK",
            "text/html; charset=utf-8",
            html.as_bytes(),
            head_only,
        )
        .await;
        return true;
    }

    false
}

fn build_msx_list_page(headline: &str, items: Vec<Value>) -> Value {
    json!({
        "type": "list",
        "headline": headline,
        "template": {
            "type": "separate",
            "layout": "0,0,3,4",
            "icon": "movie",
            "imageFiller": "cover",
            "color": "msx-glass"
        },
        "items": items
    })
}
