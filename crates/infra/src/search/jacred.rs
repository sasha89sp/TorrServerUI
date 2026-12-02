use chrono::{DateTime, Utc};
use reqwest::Client;
use serde_json::Value;
use std::time::Instant;
use torrserver_core::{
    build_magnet_with_trackers, extract_infohash_from_magnet, parse_quality_tags,
    percent_encode_basic, SearchProvider, SearchResult,
};

fn build_jacred_url(base: &str, api_key: &str, query_suffix: &str) -> String {
    let key = api_key.trim();
    if key.is_empty() {
        format!("{base}/api/v1.0/torrents?{query_suffix}")
    } else {
        format!(
            "{base}/api/v1.0/torrents?{query_suffix}&apikey={}",
            percent_encode_basic(key)
        )
    }
}

fn build_jackett_v2_url(base: &str, api_key: &str, query: &str) -> String {
    let key = api_key.trim();
    if key.is_empty() {
        format!(
            "{base}/api/v2.0/indexers/all/results?Query={}",
            percent_encode_basic(query)
        )
    } else {
        format!(
            "{base}/api/v2.0/indexers/all/results?apikey={}&Query={}",
            percent_encode_basic(key),
            percent_encode_basic(query)
        )
    }
}

const PUBLIC_JACRED_MIRRORS: &[&str] = &[
    "https://jacred.xyz",
    "https://jac.red",
    "https://jr.maxvol.pro",
];

fn build_jacred_candidates(raw_input: &str) -> Vec<String> {
    let mut list: Vec<String> = raw_input
        .split([',', ';', '\n'])
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(String::from)
        .collect();

    let is_public = list.iter().any(|u| {
        let l = u.to_ascii_lowercase();
        l.contains("jacred.xyz") || l.contains("jac.red") || l.contains("maxvol.pro")
    });
    if is_public {
        for mirror in PUBLIC_JACRED_MIRRORS {
            if !list.iter().any(|u| u.eq_ignore_ascii_case(mirror)) {
                list.push((*mirror).to_string());
            }
        }
    }
    list
}

pub async fn search_jacred(
    client: &Client,
    base_url: &str,
    api_key: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let candidates = build_jacred_candidates(base_url);
    if candidates.is_empty() {
        return Err("JacRed URL не задан".to_string());
    }
    let mut last_err = String::new();
    for base in &candidates {
        match search_jacred_single(client, base, api_key, query).await {
            Ok(items) => return Ok(items),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

async fn search_jacred_single(
    client: &Client,
    base: &str,
    api_key: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let url = build_jacred_url(
        base,
        api_key,
        &format!("search={}", percent_encode_basic(query)),
    );
    match fetch_and_parse_jacred(client, &url).await {
        Err(ref e) if e.contains("HTTP 404") => {
            let v2 = build_jackett_v2_url(base, api_key, query);
            fetch_and_parse_jacred(client, &v2).await
        }
        other => other,
    }
}

pub async fn fetch_jacred_top24(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<Vec<SearchResult>, String> {
    let candidates = build_jacred_candidates(base_url);
    if candidates.is_empty() {
        return Err("JacRed URL не задан".to_string());
    }
    let mut last_err = String::new();
    for base in &candidates {
        let url = build_jacred_url(base, api_key, "search=&sort=sid");
        match fetch_and_parse_jacred(client, &url).await {
            Ok(items) => return Ok(items),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

/// Tests connectivity against a JacRed / Jackett-compatible endpoint and returns `(results_count, ping_ms)`.
pub async fn test_jacred_connection(
    client: &Client,
    base_url: &str,
    api_key: &str,
) -> Result<(usize, u32), String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Укажите URL JacRed (например https://jacred.xyz)".to_string());
    }
    let started = Instant::now();
    let items = search_jacred(client, base, api_key, "matrix").await?;
    let ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
    Ok((items.len(), ms))
}

async fn fetch_and_parse_jacred(client: &Client, url: &str) -> Result<Vec<SearchResult>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("JacRed сеть: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("JacRed HTTP {}", status.as_u16()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("JacRed чтение ответа: {e}"))?;
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let val: Value = serde_json::from_str(trimmed).map_err(|e| format!("JacRed JSON: {e}"))?;
    Ok(parse_jacred_json(&val))
}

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
        let mut magnet = first_str(item, &["magnet", "MagnetUri", "magnetUri", "link"])
            .to_string();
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
                "url": "https://rutor.info/torrent/1"
            }
        ]);
        let parsed = parse_jacred_json(&payload);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].seeds, 210);
        assert_eq!(parsed[0].published_label, "2026-11-28");
        assert_eq!(parsed[0].infohash, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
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
                    "Details": "https://example.org/topic/42"
                }
            ]
        });
        let parsed = parse_jacred_json(&payload);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].infohash, "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        assert!(parsed[0].magnet.starts_with("magnet:?xt=urn:btih:"));
        assert_eq!(parsed[0].seeds, 88);
    }
}
