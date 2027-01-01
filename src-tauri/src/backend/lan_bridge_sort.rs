//! One-way sort & playlist filter engine for Smart LAN Bridge (`:8091`).
//! Reads `UserData/lampa_tv_prefs.json` + read-only `UserData/app_data.db`
//! (`playlists`, `playlist_torrents`, `asrx_seeds_cache`) and sorts MatriX
//! responses server-side before returning them to Lampa TV.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

#[derive(Debug, Clone, Default)]
pub struct LampaSortPrefs {
    pub playlist_id: String,
    pub fallback_col: String,
    pub fallback_desc: bool,
    pub playlist_sort_dirs: HashMap<String, bool>,
}

#[derive(Debug, Clone)]
pub struct LampaSortContext {
    pub playlist_id: String,
    pub sort_mode: String,
    pub sort_desc: bool,
    pub allowed_hashes: Option<HashSet<String>>,
    pub pos_map: HashMap<String, i64>,
    pub added_map: HashMap<String, i64>,
    pub seeds_map: HashMap<String, u64>,
    pub kp_map: HashMap<String, f64>,
}

#[derive(Debug, Clone, Default)]
pub struct LampaSortStats {
    pub raw_count: usize,
    pub after_playlist_count: usize,
    pub audio_filtered: usize,
    pub final_count: usize,
}

pub fn normalize_sort_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "manual" | "custom" => "manual".to_string(),
        "name" | "title" => "name".to_string(),
        "seeds" | "seed" | "peers" => "seeds".to_string(),
        "size" => "size".to_string(),
        "kp" => "kp".to_string(),
        "date" | "new" | "added_at" | "published_at" | "updated_at" => "new".to_string(),
        _ => "new".to_string(),
    }
}

pub fn default_desc_for_mode(mode: &str) -> bool {
    mode != "name" && mode != "manual"
}

pub fn read_lampa_sort_prefs(userdata_dir: &Path) -> LampaSortPrefs {
    let path = userdata_dir.join("lampa_tv_prefs.json");
    if !path.exists() {
        return LampaSortPrefs {
            playlist_id: crate::backend::db_playlists::PLAYLIST_FAVORITES_ID.to_string(),
            fallback_desc: true,
            ..Default::default()
        };
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return LampaSortPrefs {
            fallback_desc: true,
            ..Default::default()
        };
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return LampaSortPrefs {
            fallback_desc: true,
            ..Default::default()
        };
    };
    let playlist_id = val
        .get("lampa_playlist_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let fallback_col = val
        .get("lampa_sort_col")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let fallback_desc = val
        .get("lampa_sort_desc")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| default_desc_for_mode(&normalize_sort_mode(&fallback_col)));

    let mut playlist_sort_dirs = HashMap::new();
    if let Some(obj) = val.get("playlist_sort_dirs").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(b) = v.as_bool() {
                playlist_sort_dirs.insert(k.clone(), b);
            }
        }
    }

    LampaSortPrefs {
        playlist_id,
        fallback_col,
        fallback_desc,
        playlist_sort_dirs,
    }
}

pub fn load_lampa_sort_context(userdata_dir: &Path) -> LampaSortContext {
    let prefs = read_lampa_sort_prefs(userdata_dir);
    let mut ctx = LampaSortContext {
        playlist_id: prefs.playlist_id.clone(),
        sort_mode: if prefs.fallback_col.is_empty() {
            "new".to_string()
        } else {
            normalize_sort_mode(&prefs.fallback_col)
        },
        sort_desc: prefs.fallback_desc,
        allowed_hashes: None,
        pos_map: HashMap::new(),
        added_map: HashMap::new(),
        seeds_map: HashMap::new(),
        kp_map: HashMap::new(),
    };

    let db_path = userdata_dir.join("app_data.db");
    if !db_path.is_file() {
        return ctx;
    }
    let Ok(conn) = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return ctx;
    };

    if let Ok(mut stmt) = conn.prepare("SELECT infohash, seeds FROM asrx_seeds_cache") {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
            for (h, s) in rows.flatten() {
                ctx.seeds_map.insert(h.trim().to_lowercase(), s.max(0) as u64);
            }
        }
    }

    if let Ok(mut stmt) =
        conn.prepare("SELECT infohash, kp FROM asrx_playlist_meta WHERE kp IS NOT NULL AND kp > 0")
    {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))) {
            for (h, kp) in rows.flatten() {
                if kp.is_finite() && kp > 0.0 {
                    ctx.kp_map.insert(h.trim().to_lowercase(), kp);
                }
            }
        }
    }

    if !prefs.playlist_id.is_empty() {
        if let Ok(raw_mode) = conn.query_row(
            "SELECT sort_mode FROM playlists WHERE id = ?1 LIMIT 1",
            rusqlite::params![&prefs.playlist_id],
            |r| r.get::<_, String>(0),
        ) {
            let mode = normalize_sort_mode(&raw_mode);
            ctx.sort_desc = prefs
                .playlist_sort_dirs
                .get(&prefs.playlist_id)
                .copied()
                .unwrap_or_else(|| default_desc_for_mode(&mode));
            ctx.sort_mode = mode;
        }

        if let Ok(mut stmt) = conn.prepare(
            "SELECT torrent_hash, position, added_at
             FROM playlist_torrents
             WHERE playlist_id = ?1
             ORDER BY position ASC, added_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map(rusqlite::params![&prefs.playlist_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            }) {
                let mut set = HashSet::new();
                for (idx, (h, pos, added)) in rows.flatten().enumerate() {
                    let key = h.trim().to_lowercase();
                    set.insert(key.clone());
                    let effective_pos = if pos > 0 || idx == 0 { pos } else { idx as i64 };
                    ctx.pos_map.insert(key.clone(), effective_pos);
                    ctx.added_map.insert(key, added);
                }
                ctx.allowed_hashes = Some(set);
            }
        }
    }

    ctx
}

fn item_hash(item: &Value) -> String {
    item.get("hash")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase()
}

fn item_raw_title(item: &Value) -> &str {
    item.get("title")
        .or_else(|| item.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
}

fn item_title_lower(item: &Value) -> String {
    let raw = item_raw_title(item);
    let (clean, _) = torrserver_core::clean_media_title(raw);
    let target = if clean.trim().is_empty() { raw } else { clean.as_str() };
    target.trim().to_lowercase()
}

fn item_size(item: &Value) -> u64 {
    item.get("torrent_size")
        .or_else(|| item.get("size"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

fn normalize_ts_ms(ts: i64) -> i64 {
    if ts <= 0 {
        0
    } else if ts > 10_000_000_000 {
        ts
    } else {
        ts.saturating_mul(1000)
    }
}

fn item_timestamp(item: &Value, added_map: &HashMap<String, i64>, hash: &str) -> i64 {
    if let Some(ts) = added_map.get(hash) {
        if *ts > 0 {
            return normalize_ts_ms(*ts);
        }
    }
    let raw = item.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
    normalize_ts_ms(raw)
}

fn cmp_opt_ts(ta: i64, tb: i64, desc: bool) -> Ordering {
    match (ta > 0, tb > 0) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => Ordering::Equal,
        (true, true) => {
            let c = ta.cmp(&tb);
            if desc { c.reverse() } else { c }
        }
    }
}

fn item_seeds(item: &Value, seeds_map: &HashMap<String, u64>, hash: &str) -> u64 {
    if let Some(s) = seeds_map.get(hash) {
        if *s > 0 {
            return *s;
        }
    }
    item.get("connected_seeders")
        .or_else(|| item.get("seeders"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

fn extract_file_paths(item: &Value) -> Vec<String> {
    let mut paths: Vec<String> = item
        .get("file_stats")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    f.get("path")
                        .or_else(|| f.get("Path"))
                        .and_then(|p| p.as_str())
                        .map(String::from)
                })
                .collect()
        })
        .unwrap_or_default();

    if paths.is_empty() {
        let data_val = item.get("data").and_then(|v| match v {
            Value::String(s) => serde_json::from_str::<Value>(s).ok(),
            Value::Object(_) => Some(v.clone()),
            _ => None,
        });
        if let Some(dv) = data_val {
            if let Some(arr) = dv
                .get("TorrServer")
                .and_then(|ts| ts.get("Files"))
                .and_then(|f| f.as_array())
            {
                for f in arr {
                    if let Some(p) = f
                        .get("path")
                        .or_else(|| f.get("Path"))
                        .and_then(|x| x.as_str())
                    {
                        paths.push(p.to_string());
                    }
                }
            }
        }
    }
    paths
}

pub fn is_likely_audio_or_non_video_title(raw_title: &str) -> bool {
    let lower = raw_title.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with("infohash:") {
        return true;
    }
    if torrserver_core::genres::is_likely_non_video_release(raw_title) {
        return true;
    }
    [
        "[flac]", "flac", "[mp3]", "mp3", "мр3", "мр 3", "-mr3", " mr3", "[mr3]",
        "[чит.", "аудиокниг", "audiobook", "lossless", "discography", "дискография", "va -",
        "va-", "100 hits", "hits (", "хитов ", "classic rock", "russian rock",
        "the best", "best of", "best of the best", "greatest hits", "pt.", "vol.", "авторадио",
        "avtoradio", "autoradio", "disco90", "radio90", "русский хит", "music 100", "new rap",
        "альбом", "album", "сборник", "soundtrack", "320 kbps", "320kbps", "128kbps", "kbps", "vinyl",
        "дискотека авария", "музыка ", "фото и картинки", "картинки с девушками", "обои для рабочего",
        "1000 шт", " jpg", "[jpg", "jpeg", "nsfw", "эротика",
        " pdf", ") pdf", "[pdf", ".pdf", "(pdf)", " djvu", ") djvu", "[djvu", " epub", " fb2", " mobi",
        " cbr", " cbz", "журнал ", "комикс",
    ]
    .iter()
    .any(|k| lower.contains(k))
        || lower.starts_with("va ")
        || lower.contains(" va ")
}

pub fn is_audio_or_non_video_matrix_item(item: &Value) -> bool {
    let cat = item
        .get("category")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if matches!(
        cat.as_str(),
        "music" | "audio" | "mp3" | "flac" | "games" | "game" | "soft" | "software" | "books" | "audiobook"
    ) {
        return true;
    }

    let files = extract_file_paths(item);
    let mut video_count = 0usize;
    let mut audio_count = 0usize;
    for p in &files {
        let pl = p.to_ascii_lowercase();
        if [
            ".mkv", ".mp4", ".avi", ".mov", ".m2ts", ".ts", ".wmv", ".webm", ".flv", ".iso",
            ".vob", ".mpg", ".mpeg", ".m4v",
        ]
        .iter()
        .any(|ext| pl.ends_with(ext))
        {
            video_count += 1;
        } else if [
            ".mp3", ".mr3", ".flac", ".wav", ".m4a", ".ogg", ".ape", ".wv", ".alac", ".cue", ".aac",
            ".opus", ".wma",
        ]
        .iter()
        .any(|ext| pl.ends_with(ext))
        {
            audio_count += 1;
        }
    }

    if audio_count > 0
        && (video_count == 0
            || audio_count >= video_count.saturating_mul(2)
            || (audio_count >= 3 && video_count <= 1))
    {
        return true;
    }
    if video_count > 0 {
        return false;
    }

    is_likely_audio_or_non_video_title(item_raw_title(item))
}

pub fn stamp_monotonic_timestamps(items: &mut [Value]) {
    let base_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(1_760_000_000);
    for (idx, it) in items.iter_mut().enumerate() {
        if let Some(obj) = it.as_object_mut() {
            obj.insert("timestamp".to_string(), Value::from(base_secs - (idx as i64)));
        }
    }
}

pub fn filter_and_sort_matrix_items(items: &mut Vec<Value>, ctx: &LampaSortContext) {
    let _ = filter_and_sort_matrix_items_with_stats(items, ctx);
}

pub fn filter_and_sort_matrix_items_with_stats(
    items: &mut Vec<Value>,
    ctx: &LampaSortContext,
) -> LampaSortStats {
    let raw_count = items.len();
    if let Some(allowed) = &ctx.allowed_hashes {
        items.retain(|it| allowed.contains(&item_hash(it)));
    }
    let after_playlist_count = items.len();
    items.retain(|it| !is_audio_or_non_video_matrix_item(it));
    let final_count = items.len();
    let stats = LampaSortStats {
        raw_count,
        after_playlist_count,
        audio_filtered: after_playlist_count.saturating_sub(final_count),
        final_count,
    };

    if items.len() <= 1 {
        return stats;
    }

    let mode = ctx.sort_mode.as_str();
    let desc = ctx.sort_desc;

    items.sort_by(|a, b| {
        let ha = item_hash(a);
        let hb = item_hash(b);
        if mode == "kp" {
            let ka = ctx.kp_map.get(&ha).copied().filter(|v| v.is_finite() && *v > 0.0);
            let kb = ctx.kp_map.get(&hb).copied().filter(|v| v.is_finite() && *v > 0.0);
            let ord = match (ka, kb) {
                (Some(a_kp), Some(b_kp)) => {
                    let c = a_kp.total_cmp(&b_kp);
                    if desc { c.reverse() } else { c }
                }
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            };
            return if ord == Ordering::Equal {
                let ta = item_timestamp(a, &ctx.added_map, &ha);
                let tb = item_timestamp(b, &ctx.added_map, &hb);
                cmp_opt_ts(ta, tb, true)
                    .then_with(|| item_title_lower(a).cmp(&item_title_lower(b)))
            } else {
                ord
            };
        }

        if mode == "new" {
            let ta = item_timestamp(a, &ctx.added_map, &ha);
            let tb = item_timestamp(b, &ctx.added_map, &hb);
            return cmp_opt_ts(ta, tb, desc)
                .then_with(|| item_title_lower(a).cmp(&item_title_lower(b)));
        }

        let cmp = match mode {
            "manual" => {
                let pa = ctx.pos_map.get(&ha).copied().unwrap_or(i64::MAX);
                let pb = ctx.pos_map.get(&hb).copied().unwrap_or(i64::MAX);
                pa.cmp(&pb).then_with(|| {
                    let ta = item_timestamp(a, &ctx.added_map, &ha);
                    let tb = item_timestamp(b, &ctx.added_map, &hb);
                    cmp_opt_ts(ta, tb, true)
                })
            }
            "name" => item_title_lower(a).cmp(&item_title_lower(b)),
            "seeds" => {
                let sa = item_seeds(a, &ctx.seeds_map, &ha);
                let sb = item_seeds(b, &ctx.seeds_map, &hb);
                sa.cmp(&sb)
            }
            "size" => item_size(a).cmp(&item_size(b)),
            _ => {
                let ta = item_timestamp(a, &ctx.added_map, &ha);
                let tb = item_timestamp(b, &ctx.added_map, &hb);
                cmp_opt_ts(ta, tb, desc)
            }
        };

        let ordered = if mode == "manual" {
            cmp
        } else if desc {
            cmp.reverse()
        } else {
            cmp
        };

        if ordered == Ordering::Equal {
            item_title_lower(a).cmp(&item_title_lower(b))
        } else {
            ordered
        }
    });

    stats
}
