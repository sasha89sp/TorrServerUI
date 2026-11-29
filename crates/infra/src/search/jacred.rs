use chrono::{DateTime, Utc};
use reqwest::Client;
use serde_json::Value;
use torrserver_core::{
    extract_infohash_from_magnet, parse_quality_tags, percent_encode_basic, SearchProvider,
    SearchResult,
};

pub async fn search_jacred(
    client: &Client,
    base_url: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("JacRed URL is empty".to_string());
    }
    let url = format!("{base}/api/v1.0/torrents?search={}", percent_encode_basic(query));
    fetch_and_parse_jacred(client, &url).await
}

pub async fn fetch_jacred_top24(
    client: &Client,
    base_url: &str,
) -> Result<Vec<SearchResult>, String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("JacRed URL is empty".to_string());
    }
    let url = format!("{base}/api/v1.0/torrents?search=&sort=sid");
    fetch_and_parse_jacred(client, &url).await
}

async fn fetch_and_parse_jacred(client: &Client, url: &str) -> Result<Vec<SearchResult>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("JacRed network error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("JacRed HTTP {}", resp.status().as_u16()));
    }
    let val = resp
        .json::<Value>()
        .await
        .map_err(|e| format!("JacRed JSON error: {e}"))?;
    Ok(parse_jacred_json(&val))
}

pub fn parse_jacred_json(val: &Value) -> Vec<SearchResult> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let now = Utc::now().timestamp();
    let mut out = Vec::new();

    for (idx, item) in arr.iter().take(120).enumerate() {
        let title = item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let magnet = item
            .get("magnet")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let infohash = extract_infohash_from_magnet(&magnet).unwrap_or_default();
        let topic_url = item
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let size_bytes = item.get("size").and_then(Value::as_u64).unwrap_or(0);
        let seeds = item.get("sid").and_then(Value::as_u64).unwrap_or(0) as u32;
        let leeches = item.get("pir").and_then(Value::as_u64).unwrap_or(0) as u32;
        let create_time = item
            .get("createTime")
            .and_then(Value::as_str)
            .unwrap_or("");
        let published_at = DateTime::parse_from_rfc3339(create_time)
            .map(|dt| dt.timestamp())
            .unwrap_or_else(|_| now.saturating_sub((idx as i64) * 60));
        let published_label = create_time
            .get(0..10)
            .unwrap_or("JacRed")
            .to_string();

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
}
