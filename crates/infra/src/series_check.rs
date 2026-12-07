use chrono::Utc;
use torrserver_core::{
    build_magnet_with_trackers, clean_media_title, extract_infohash_from_magnet,
    extract_max_episode_number, extract_season_number, format_series_update_badge, SearchSettings,
    SeriesUpdateNotice,
};

use crate::search::{build_search_client, run_aggregated_search_with_proxy};

/// Input descriptor for checking whether a series torrent in the user's library has new episodes.
#[derive(Debug, Clone)]
pub struct SeriesCheckInput {
    pub hash: String,
    pub title: String,
    pub tracker_url: Option<String>,
    pub known_episodes: u32,
    pub size_bytes: u64,
}

/// Checks for new episodes of a series torrent:
/// 1. If a RuTor / RuTracker topic URL is known, fetches the topic page (via AmneziaWG SOCKS5 when active)
///    and compares the current `magnet:` infohash & episode count in the topic title.
/// 2. Otherwise (or if topic check yielded no update), searches enabled indexers (JacRed/RuTor)
///    for the same show & season with strictly more episodes.
pub async fn check_series_for_update(
    input: &SeriesCheckInput,
    search_cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    vpn_socks5h: Option<&str>,
) -> Option<SeriesUpdateNotice> {
    let old_hash = input.hash.trim().to_ascii_lowercase();
    if old_hash.len() < 16 {
        return None;
    }
    let old_ep = extract_max_episode_number(&input.title)
        .unwrap_or(0)
        .max(input.known_episodes);

    // Strategy 1: Direct tracker topic HTML (highest accuracy — same release author/voiceover)
    if let Some(url) = input
        .tracker_url
        .as_deref()
        .map(str::trim)
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
    {
        if let Some(notice) =
            check_tracker_topic_html(&old_hash, &input.title, old_ep, url, rutracker_cookie, vpn_socks5h).await
        {
            return Some(notice);
        }
    }

    // Strategy 2: Fallback search via JacRed / RuTor for same show & season with higher episode count
    check_via_search(
        &old_hash,
        &input.title,
        old_ep,
        input.size_bytes,
        search_cfg,
        rutracker_cookie,
        jacred_api_key,
        vpn_socks5h,
    )
    .await
}

async fn check_tracker_topic_html(
    old_hash: &str,
    old_title: &str,
    old_ep: u32,
    topic_url: &str,
    rutracker_cookie: &str,
    vpn_socks5h: Option<&str>,
) -> Option<SeriesUpdateNotice> {
    let low_url = topic_url.to_ascii_lowercase();
    let is_rutracker = low_url.contains("rutracker");
    let client = build_search_client(vpn_socks5h, 10);

    let mut req = client.get(topic_url);
    if is_rutracker && !rutracker_cookie.trim().is_empty() {
        req = req.header("Cookie", rutracker_cookie.trim());
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    let html = if is_rutracker {
        let (decoded, _, _) = encoding_rs::WINDOWS_1251.decode(&bytes);
        decoded.into_owned()
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };

    let magnet = extract_first_magnet_from_html(&html)?;
    let new_hash = extract_infohash_from_magnet(&magnet)?.to_ascii_lowercase();
    if new_hash == old_hash {
        return None;
    }

    let page_title = extract_html_heading(&html).unwrap_or_else(|| old_title.to_string());
    let new_ep = extract_max_episode_number(&page_title).unwrap_or(0);
    // Avoid regressing to fewer episodes if a topic had a corrupted parse
    if old_ep > 0 && new_ep > 0 && new_ep < old_ep {
        return None;
    }
    let source = if is_rutracker {
        "RuTracker"
    } else if low_url.contains("rutor") {
        "RuTor"
    } else {
        "Трекер"
    };
    let badge_text = format_series_update_badge(old_ep, new_ep);

    Some(SeriesUpdateNotice {
        old_hash: old_hash.to_string(),
        new_hash,
        new_magnet: magnet,
        new_title: page_title,
        old_episodes: old_ep,
        new_episodes: new_ep,
        badge_text,
        source: source.to_string(),
        tracker_url: topic_url.to_string(),
        detected_at: Utc::now().timestamp(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn check_via_search(
    old_hash: &str,
    old_title: &str,
    old_ep: u32,
    old_size_bytes: u64,
    search_cfg: &SearchSettings,
    rutracker_cookie: &str,
    jacred_api_key: &str,
    vpn_socks5h: Option<&str>,
) -> Option<SeriesUpdateNotice> {
    if old_ep == 0 {
        return None;
    }
    let (base_name, _) = clean_media_title(old_title);
    if base_name.chars().count() < 3 {
        return None;
    }
    let season = extract_season_number(old_title);
    let query = match season {
        Some(s) => format!("{base_name} S{s:02}"),
        None => base_name.clone(),
    };

    // Keep search light: prefer JacRed (fast JSON) + RuTor, skip RuTracker HTML scraping in background
    let mut light_cfg = search_cfg.clone();
    light_cfg.enable_rutracker = false;
    if !light_cfg.enable_jacred && !light_cfg.enable_rutor {
        return None;
    }

    let outcome = run_aggregated_search_with_proxy(
        &light_cfg,
        rutracker_cookie,
        jacred_api_key,
        &query,
        vpn_socks5h,
    )
    .await;

    let norm_base = normalize_for_match(&base_name);
    let mut best_candidate: Option<(u32, u32, torrserver_core::SearchResult, String)> = None;

    for item in outcome.results {
        if item.seeds == 0 {
            continue;
        }
        let cand_hash = extract_infohash_from_magnet(&item.magnet)
            .unwrap_or_default()
            .to_ascii_lowercase();
        if cand_hash.len() < 16 || cand_hash == old_hash {
            continue;
        }
        let (cand_title_clean, _) = clean_media_title(&item.title);
        let cand_clean = normalize_for_match(&cand_title_clean);
        if !titles_compatible(&norm_base, &cand_clean) {
            continue;
        }
        if let Some(s) = season {
            if let Some(cs) = extract_season_number(&item.title) {
                if cs != s {
                    continue;
                }
            }
        }
        let Some(cand_ep) = extract_max_episode_number(&item.title) else {
            continue;
        };
        if cand_ep <= old_ep || cand_ep > old_ep.saturating_add(40) {
            continue;
        }
        // Reject drastically tiny suspicious torrents if we know the current size
        if old_size_bytes > 500_000_000 && item.size_bytes > 0 && item.size_bytes < old_size_bytes / 4 {
            continue;
        }

        let replace = match best_candidate {
            None => true,
            Some((best_ep, best_seeds, _, _)) => {
                cand_ep > best_ep || (cand_ep == best_ep && item.seeds > best_seeds)
            }
        };
        if replace {
            best_candidate = Some((cand_ep, item.seeds, item, cand_hash));
        }
    }

    let (new_ep, _, chosen, new_hash) = best_candidate?;
    let magnet = if chosen.magnet.trim().starts_with("magnet:?") {
        chosen.magnet.clone()
    } else {
        build_magnet_with_trackers(&new_hash, &chosen.title)
    };
    let badge_text = format_series_update_badge(old_ep, new_ep);

    Some(SeriesUpdateNotice {
        old_hash: old_hash.to_string(),
        new_hash,
        new_magnet: magnet,
        new_title: chosen.title,
        old_episodes: old_ep,
        new_episodes: new_ep,
        badge_text,
        source: chosen.provider.label().to_string(),
        tracker_url: chosen.topic_url,
        detected_at: Utc::now().timestamp(),
    })
}

fn extract_first_magnet_from_html(html: &str) -> Option<String> {
    let idx = html.find("magnet:?xt=urn:btih:")?;
    let rest = &html[idx..];
    let end = rest
        .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\n' | '\r' | '\t'))
        .unwrap_or(rest.len());
    let raw = rest[..end].replace("&amp;", "&");
    if raw.len() >= 40 {
        Some(raw)
    } else {
        None
    }
}

fn extract_html_heading(html: &str) -> Option<String> {
    for (open, close) in [("<h1", "</h1>"), ("<title", "</title>")] {
        let low = html.to_ascii_lowercase();
        if let Some(start) = low.find(open) {
            if let Some(gt) = html[start..].find('>') {
                let content_start = start + gt + 1;
                if let Some(end_rel) = low[content_start..].find(close) {
                    let raw = &html[content_start..content_start + end_rel];
                    let stripped = strip_html_tags(raw)
                        .replace("&quot;", "\"")
                        .replace("&amp;", "&")
                        .replace("&#39;", "'")
                        .replace("&laquo;", "«")
                        .replace("&raquo;", "»");
                    let trimmed = stripped.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
    }
    None
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn normalize_for_match(s: &str) -> String {
    s.to_lowercase()
        .replace('ё', "е")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn titles_compatible(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b || a.contains(b) || b.contains(a) {
        return true;
    }
    let words_a: Vec<&str> = a.split_whitespace().filter(|w| w.chars().count() >= 3).collect();
    if words_a.is_empty() {
        return false;
    }
    let matched = words_a.iter().filter(|w| b.contains(*w)).count();
    matched * 100 >= words_a.len() * 75
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_magnet_and_heading_from_topic_html() {
        let html = r#"<html><head><title>Укрытие [S02E01-E09] :: RuTor</title></head>
            <body><a href="magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&amp;dn=Silo">Magnet</a></body></html>"#;
        let mag = extract_first_magnet_from_html(html).expect("magnet");
        assert!(mag.contains("0123456789abcdef0123456789abcdef01234567"));
        assert!(!mag.contains("&amp;"));
        let title = extract_html_heading(html).expect("title");
        assert!(title.contains("S02E01-E09"));
    }
}
