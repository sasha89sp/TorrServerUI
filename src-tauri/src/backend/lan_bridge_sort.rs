//! One-way sort & playlist filter engine for Smart LAN Bridge (`:8091`).
//! Reads `UserData/lampa_tv_prefs.json` + read-only `UserData/app_data.db`
//! (`playlists`, `playlist_torrents`, `asrx_seeds_cache`) and sorts MatriX
//! responses server-side before returning them to Lampa TV.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::Path;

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

fn item_title_lower(item: &Value) -> String {
    item.get("title")
        .or_else(|| item.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase()
}

fn item_size(item: &Value) -> u64 {
    item.get("torrent_size")
        .or_else(|| item.get("size"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

fn item_timestamp(item: &Value, added_map: &HashMap<String, i64>, hash: &str) -> i64 {
    if let Some(ts) = added_map.get(hash) {
        if *ts > 0 {
            return *ts;
        }
    }
    item.get("timestamp")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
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

pub fn filter_and_sort_matrix_items(items: &mut Vec<Value>, ctx: &LampaSortContext) {
    if let Some(allowed) = &ctx.allowed_hashes {
        items.retain(|it| allowed.contains(&item_hash(it)));
    }
    if items.len() <= 1 {
        return;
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
                tb.cmp(&ta)
                    .then_with(|| item_title_lower(a).cmp(&item_title_lower(b)))
            } else {
                ord
            };
        }

        let cmp = match mode {
            "manual" => {
                let pa = ctx.pos_map.get(&ha).copied().unwrap_or(i64::MAX);
                let pb = ctx.pos_map.get(&hb).copied().unwrap_or(i64::MAX);
                pa.cmp(&pb).then_with(|| {
                    let ta = item_timestamp(a, &ctx.added_map, &ha);
                    let tb = item_timestamp(b, &ctx.added_map, &hb);
                    tb.cmp(&ta)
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
                ta.cmp(&tb)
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
}
