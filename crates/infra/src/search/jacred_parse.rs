use chrono::{DateTime, Utc};
use serde_json::Value;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, parse_quality_tags, SearchProvider,
    SearchResult,
};

fn extract_items_array(val: &Value) -> Option<&Vec<Value>> {
    if let Some(arr) = val.as_array() {
        return Some(arr);
    }
    for key in ["Results", "results", "torrents", "data", "items"] {
        if let Some(arr) = val.get(key).and_then(Value::as_array) {
            return Some(arr);
        }
    }
    None
}

fn first_str<'a>(item: &'a Value, keys: &[&str]) -> &'a str {
    for k in keys {
        if let Some(s) = item.get(*k).and_then(Value::as_str) {
            let t = s.trim();
            if !t.is_empty() {
                return t;
            }
        }
    }
    ""
}

fn first_u64(item: &Value, keys: &[&str]) -> u64 {
    for k in keys {
        if let Some(v) = item.get(*k) {
            if let Some(n) = v.as_u64() {
                return n;
            }
            if let Some(n) = v.as_i64() {
                if n > 0 {
                    return n as u64;
                }
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u64>() {
                    return n;
                }
            }
        }
    }
    0
}

fn first_f32(item: &Value, keys: &[&str]) -> Option<f32> {
    for k in keys {
        if let Some(v) = item.get(*k) {
            if let Some(n) = v.as_f64() {
                let f = n as f32;
                if f > 0.0 && f <= 10.0 {
                    return Some(f);
                }
            } else if let Some(s) = v.as_str() {
                if let Ok(f) = s.trim().replace(',', ".").parse::<f32>() {
                    if f > 0.0 && f <= 10.0 {
                        return Some(f);
                    }
                }
            }
        }
    }
    None
}

fn nested_str<'a>(item: &'a Value, keys: &[&str]) -> &'a str {
    let top = first_str(item, keys);
    if !top.is_empty() {
        return top;
    }
    if let Some(info) = item.get("info") {
        return first_str(info, keys);
    }
    ""
}

fn nested_u64(item: &Value, keys: &[&str]) -> u64 {
    let top = first_u64(item, keys);
    if top > 0 {
        return top;
    }
    if let Some(info) = item.get("info") {
        return first_u64(info, keys);
    }
    0
}

fn nested_f32(item: &Value, keys: &[&str]) -> Option<f32> {
    if let Some(top) = first_f32(item, keys) {
        return Some(top);
    }
    item.get("info").and_then(|info| first_f32(info, keys))
}

fn normalize_imdb_id(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t == "0" {
        return String::new();
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("tt") && lower[2..].chars().all(|c| c.is_ascii_digit()) && lower.len() >= 6
    {
        return lower;
    }
    if t.chars().all(|c| c.is_ascii_digit()) && t.len() >= 5 {
        return format!("tt{t}");
    }
    String::new()
}

pub fn parse_jacred_json(val: &Value) -> Vec<SearchResult> {
    let Some(arr) = extract_items_array(val) else {
        return Vec::new();
    };
    let now = Utc::now().timestamp();
    let mut out = Vec::new();

    for (idx, item) in arr.iter().take(150).enumerate() {
        let title = first_str(item, &["title", "Title", "name"]).to_string();
        if title.is_empty() {
            continue;
        }
        let mut magnet =
            first_str(item, &["magnet", "MagnetUri", "magnetUri", "link"]).to_string();
        let raw_hash = first_str(item, &["infoHash", "InfoHash", "hash"]);
        let infohash = extract_infohash_from_magnet(&magnet)
            .or_else(|| {
                if raw_hash.len() == 40 && raw_hash.chars().all(|c| c.is_ascii_hexdigit()) {
                    Some(raw_hash.to_ascii_lowercase())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        if !magnet.starts_with("magnet:") && !infohash.is_empty() {
            magnet = build_magnet_with_trackers(&infohash, &title);
        }
        let topic_url = first_str(item, &["url", "Details", "details", "guid"]).to_string();
        let size_bytes = first_u64(item, &["size", "Size"]);
        let seeds = first_u64(item, &["sid", "Seeders", "seeders"]) as u32;
        let leeches = first_u64(item, &["pir", "Peers", "peers", "Leechers"]) as u32;
        let create_time = first_str(item, &["createTime", "PublishDate", "publishDate"]);
        let published_at = DateTime::parse_from_rfc3339(create_time)
            .map(|dt| dt.timestamp())
            .unwrap_or_else(|_| now.saturating_sub((idx as i64) * 60));
        let published_label = create_time.get(0..10).unwrap_or("JacRed").to_string();

        let poster_raw = nested_str(
            item,
            &["poster", "Poster", "img", "image", "cover", "poster_url", "poster_path"],
        );
        let poster_url = if poster_raw.starts_with("http://") || poster_raw.starts_with("https://") {
            poster_raw.to_string()
        } else if poster_raw.starts_with("//") && poster_raw.len() > 2 {
            format!("https:{poster_raw}")
        } else if poster_raw.starts_with('/') && poster_raw.len() > 4 {
            format!("https://image.tmdb.org/t/p/w500{poster_raw}")
        } else {
            String::new()
        };
        let kp_val = nested_u64(item, &["kp", "kinopoisk", "kpId", "kp_id", "kinopoisk_id"]);
        let kp_id = if kp_val > 0 { Some(kp_val) } else { None };
        let imdb_id = normalize_imdb_id(nested_str(item, &["imdb", "imdbId", "imdb_id", "Imdb"]));
        let rating_kp = nested_f32(
            item,
            &["kp_rating", "rating_kp", "kinopoisk_rating", "kpRating"],
        );
        let rating_imdb = nested_f32(
            item,
            &["imdb_rating", "rating_imdb", "imdbRating", "rating"],
        );

        let id = if !infohash.is_empty() {
            format!("jacred:{infohash}")
        } else {
            format!("jacred:{idx}")
        };
        let tags = parse_quality_tags(&title);

        out.push(SearchResult {
            id,
            infohash,
            title,
            magnet,
            topic_url,
            provider: SearchProvider::JacRed,
            size_bytes,
            seeds,
            leeches,
            published_at,
            published_label,
            quality_tags: tags,
            poster_url,
            kp_id,
            imdb_id,
            rating_kp,
            rating_imdb,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_jacred_torrent_entries() {
        let payload = json!([
            {
                "title": "Blade Runner 2049 (2017) 2160p HDR HEVC",
                "magnet": "magnet:?xt=urn:btih:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "size": 32212254720u64,
                "sid": 210,
                "pir": 15,
                "createTime": "2026-11-28T12:00:00Z",
                "url": "https://rutor.info/torrent/1",
                "poster": "https://image.tmdb.org/t/p/w500/test.jpg",
                "kp_rating": 7.8,
                "imdb_rating": "8.0",
                "imdb": "tt1856101"
            }
        ]);
        let parsed = parse_jacred_json(&payload);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].seeds, 210);
        assert_eq!(parsed[0].published_label, "2026-11-28");
        assert_eq!(parsed[0].infohash, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert_eq!(parsed[0].poster_url, "https://image.tmdb.org/t/p/w500/test.jpg");
        assert_eq!(parsed[0].imdb_id, "tt1856101");
        assert!(parsed[0].rating_kp.unwrap_or(0.0) > 7.7);
    }

    #[test]
    fn parses_jackett_results_object_and_infohash_fallback() {
        let payload = json!({
            "Results": [
                {
                    "Title": "Dune Part Two (2024) 1080p",
                    "InfoHash": "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
                    "Size": 10737418240u64,
                    "Seeders": 88,
                    "Peers": 12,
                    "PublishDate": "2026-11-30T10:00:00Z",
                    "Details": "https://example.org/topic/42",
                    "info": {
                        "kp": 4540126,
                        "kp_rating": 8.2
                    }
                }
            ]
        });
        let parsed = parse_jacred_json(&payload);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].infohash, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        assert!(parsed[0].magnet.starts_with("magnet:?xt=urn:btih:"));
        assert_eq!(parsed[0].seeds, 88);
        assert_eq!(parsed[0].kp_id, Some(4540126));
    }
}
