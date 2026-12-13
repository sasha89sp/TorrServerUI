use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::metadata::clean_media_title;
use crate::models::{parse_quality_tags, QualityTag};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchProvider {
    RuTor,
    RuTracker,
    JacRed,
}

impl SearchProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::RuTor => "RuTor",
            Self::RuTracker => "RuTracker",
            Self::JacRed => "JacRed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchQualityFilter {
    All,
    Uhd4K,
    FullHd1080p,
    Hdr,
    Hevc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchProviderFilter {
    All,
    RuTor,
    RuTracker,
    JacRed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchTopPeriod {
    Day24h,
    Month1,
    Months3,
    Months6,
    Year1,
}

impl SearchTopPeriod {
    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Month1,
            2 => Self::Months3,
            3 => Self::Months6,
            4 => Self::Year1,
            _ => Self::Day24h,
        }
    }

    pub fn max_age_days(self) -> i64 {
        match self {
            Self::Day24h => 2,
            Self::Month1 => 31,
            Self::Months3 => 92,
            Self::Months6 => 183,
            Self::Year1 => 366,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Day24h => "Топ 24ч",
            Self::Month1 => "Топ за месяц",
            Self::Months3 => "Топ за 3 мес.",
            Self::Months6 => "Топ за 6 мес.",
            Self::Year1 => "Топ за год",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSort {
    Seeds,
    Size,
    Date,
    Title,
    RatingKp,
    RatingImdb,
}

/// Builds a clean search query ("Title Year") from a raw torrent release name to find all qualities (4K/1080p/etc.).
pub fn build_all_versions_query(raw_title: &str) -> String {
    let (clean, year) = clean_media_title(raw_title);
    let base = clean.trim();
    if base.is_empty() {
        return raw_title.trim().to_string();
    }
    match year {
        Some(y) if (1900..=2100).contains(&y) => format!("{base} {y}"),
        _ => base.to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: String,
    pub infohash: String,
    pub title: String,
    pub magnet: String,
    pub topic_url: String,
    pub provider: SearchProvider,
    pub size_bytes: u64,
    pub seeds: u32,
    pub leeches: u32,
    pub published_at: i64,
    pub published_label: String,
    pub quality_tags: Vec<QualityTag>,
    #[serde(default)]
    pub poster_url: String,
    #[serde(default)]
    pub kp_id: Option<u64>,
    #[serde(default)]
    pub imdb_id: String,
    #[serde(default)]
    pub rating_kp: Option<f32>,
    #[serde(default)]
    pub rating_imdb: Option<f32>,
}

impl SearchResult {
    pub fn populate_tags(&mut self) {
        if self.quality_tags.is_empty() {
            self.quality_tags = parse_quality_tags(&self.title);
        }
    }
}

/// Extracts a 40-char lowercase hex BTIH infohash from a `magnet:?xt=urn:btih:...` URI.
pub fn extract_infohash_from_magnet(magnet: &str) -> Option<String> {
    let lower = magnet.to_ascii_lowercase();
    let marker = "urn:btih:";
    let pos = lower.find(marker)?;
    let rest = &lower[pos + marker.len()..];
    let hash: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    if hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hash)
    } else if hash.len() == 32 {
        Some(hash)
    } else {
        None
    }
}

/// Deduplicates search results by lowercase `infohash` (primary) or normalized title + size bucket
/// (fallback when infohash is absent). Retains the higher-seeded record while preserving non-empty
/// `magnet` and `topic_url`.
pub fn deduplicate_search_results(items: Vec<SearchResult>) -> Vec<SearchResult> {
    let mut by_key: HashMap<String, SearchResult> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for mut item in items {
        item.populate_tags();
        let hash_norm = item.infohash.trim().to_ascii_lowercase();
        let key = if hash_norm.len() >= 32 {
            format!("h:{hash_norm}")
        } else {
            let (clean, year) = clean_media_title(&item.title);
            let norm_title: String = clean
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            let size_bucket = item.size_bytes / (100 * 1024 * 1024);
            format!("t:{norm_title}:{}:{size_bucket}", year.unwrap_or(0))
        };

        if let Some(existing) = by_key.get_mut(&key) {
            let replace_primary = item.seeds > existing.seeds
                || (item.seeds == existing.seeds
                    && !item.magnet.is_empty()
                    && existing.magnet.is_empty());
            if replace_primary {
                let fallback_magnet = existing.magnet.clone();
                let fallback_topic = existing.topic_url.clone();
                let fallback_hash = existing.infohash.clone();
                let fallback_poster = existing.poster_url.clone();
                let fallback_kp_id = existing.kp_id;
                let fallback_imdb_id = existing.imdb_id.clone();
                let fallback_rkp = existing.rating_kp;
                let fallback_rimdb = existing.rating_imdb;
                *existing = item;
                if existing.magnet.is_empty() {
                    existing.magnet = fallback_magnet;
                }
                if existing.topic_url.is_empty() {
                    existing.topic_url = fallback_topic;
                }
                if existing.infohash.is_empty() {
                    existing.infohash = fallback_hash;
                }
                if existing.poster_url.is_empty() {
                    existing.poster_url = fallback_poster;
                }
                if existing.kp_id.is_none() {
                    existing.kp_id = fallback_kp_id;
                }
                if existing.imdb_id.is_empty() {
                    existing.imdb_id = fallback_imdb_id;
                }
                if existing.rating_kp.is_none() {
                    existing.rating_kp = fallback_rkp;
                }
                if existing.rating_imdb.is_none() {
                    existing.rating_imdb = fallback_rimdb;
                }
            } else {
                if existing.magnet.is_empty() && !item.magnet.is_empty() {
                    existing.magnet = item.magnet;
                }
                if existing.topic_url.is_empty() && !item.topic_url.is_empty() {
                    existing.topic_url = item.topic_url;
                }
                if existing.poster_url.is_empty() && !item.poster_url.is_empty() {
                    existing.poster_url = item.poster_url;
                }
                if existing.kp_id.is_none() {
                    existing.kp_id = item.kp_id;
                }
                if existing.imdb_id.is_empty() && !item.imdb_id.is_empty() {
                    existing.imdb_id = item.imdb_id;
                }
                if existing.rating_kp.is_none() {
                    existing.rating_kp = item.rating_kp;
                }
                if existing.rating_imdb.is_none() {
                    existing.rating_imdb = item.rating_imdb;
                }
            }
        } else {
            order.push(key.clone());
            by_key.insert(key, item);
        }
    }

    order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect()
}

pub fn filter_and_sort_search_results(
    items: &[SearchResult],
    quality: SearchQualityFilter,
    provider: SearchProviderFilter,
    sort: SearchSort,
) -> Vec<SearchResult> {
    filter_and_sort_search_results_with_genres(
        items,
        quality,
        crate::genres::SearchGenreFilter::All,
        provider,
        sort,
        &HashMap::new(),
    )
}

pub fn filter_and_sort_search_results_with_genres(
    items: &[SearchResult],
    quality: SearchQualityFilter,
    genre: crate::genres::SearchGenreFilter,
    provider: SearchProviderFilter,
    sort: SearchSort,
    genres_by_key: &HashMap<String, Vec<String>>,
) -> Vec<SearchResult> {
    let mut filtered: Vec<SearchResult> = items
        .iter()
        .filter(|r| match provider {
            SearchProviderFilter::All => true,
            SearchProviderFilter::RuTor => r.provider == SearchProvider::RuTor,
            SearchProviderFilter::RuTracker => r.provider == SearchProvider::RuTracker,
            SearchProviderFilter::JacRed => r.provider == SearchProvider::JacRed,
        })
        .filter(|r| match quality {
            SearchQualityFilter::All => true,
            SearchQualityFilter::Uhd4K => r.quality_tags.contains(&QualityTag::Uhd4K),
            SearchQualityFilter::FullHd1080p => r.quality_tags.contains(&QualityTag::FullHd1080p),
            SearchQualityFilter::Hdr => {
                r.quality_tags.contains(&QualityTag::Hdr)
                    || r.quality_tags.contains(&QualityTag::DolbyVision)
            }
            SearchQualityFilter::Hevc => r.quality_tags.contains(&QualityTag::Hevc),
        })
        .filter(|r| {
            let extra = genres_by_key
                .get(&r.id.to_ascii_lowercase())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            crate::genres::matches_search_genre(r, extra, genre)
        })
        .cloned()
        .collect();

    match sort {
        SearchSort::Seeds => filtered.sort_by(|a, b| {
            b.seeds
                .cmp(&a.seeds)
                .then_with(|| b.leeches.cmp(&a.leeches))
        }),
        SearchSort::Size => filtered.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes)),
        SearchSort::Date => filtered.sort_by(|a, b| b.published_at.cmp(&a.published_at)),
        SearchSort::Title => filtered.sort_by(|a, b| {
            a.title
                .to_lowercase()
                .cmp(&b.title.to_lowercase())
        }),
        SearchSort::RatingKp => filtered.sort_by(|a, b| {
            let ka = a.rating_kp.unwrap_or(-1.0);
            let kb = b.rating_kp.unwrap_or(-1.0);
            kb.total_cmp(&ka)
                .then_with(|| b.rating_imdb.unwrap_or(-1.0).total_cmp(&a.rating_imdb.unwrap_or(-1.0)))
                .then_with(|| b.seeds.cmp(&a.seeds))
        }),
        SearchSort::RatingImdb => filtered.sort_by(|a, b| {
            let ia = a.rating_imdb.unwrap_or(-1.0);
            let ib = b.rating_imdb.unwrap_or(-1.0);
            ib.total_cmp(&ia)
                .then_with(|| b.rating_kp.unwrap_or(-1.0).total_cmp(&a.rating_kp.unwrap_or(-1.0)))
                .then_with(|| b.seeds.cmp(&a.seeds))
        }),
    }
    filtered
}

/// Parses human-readable tracker size strings (`14.5 GB`, `850 MB`, `12.3 ГБ`, `450 МБ`, `1.2 ТБ`).
pub fn parse_human_size(raw: &str) -> u64 {
    let cleaned = raw.replace('\u{a0}', " ").replace(',', ".");
    let mut num_str = String::new();
    let mut unit_str = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if unit_str.is_empty() {
                num_str.push(ch);
            }
        } else if ch.is_alphabetic() {
            unit_str.push(ch);
        }
    }
    let val: f64 = num_str.parse().unwrap_or(0.0);
    if val <= 0.0 {
        return 0;
    }
    let u = unit_str.to_uppercase();
    let mult: f64 = if u.starts_with("TB") || u.starts_with("ТБ") || u.starts_with("TI") {
        1024.0 * 1024.0 * 1024.0 * 1024.0
    } else if u.starts_with("GB") || u.starts_with("ГБ") || u.starts_with("GI") {
        1024.0 * 1024.0 * 1024.0
    } else if u.starts_with("MB") || u.starts_with("МБ") || u.starts_with("MI") {
        1024.0 * 1024.0
    } else if u.starts_with("KB") || u.starts_with("КБ") || u.starts_with("KI") {
        1024.0
    } else {
        1.0
    };
    (val * mult) as u64
}

/// Detects low-quality theater recordings (CAM / TS / TeleSync / экранка) to hide in Simple Mode.
pub fn is_camrip_release(title: &str) -> bool {
    let lower = title.to_lowercase();
    const CAM_MARKERS: &[&str] = &[
        "camrip", "hdcam", "telesync", "hdts", "telecine", "dvdscr", "экранка", "камрип",
        "скринер", " ts ", "| ts", "(ts)", "[ts]", " cam ", "(cam)", "[cam]",
    ];
    CAM_MARKERS.iter().any(|m| lower.contains(m))
}

/// Curates search results for Lite Mode ("Лайт"): hides dead & camrip releases (when clean alternatives exist)
/// and ranks releases strictly by highest seeds descending when default sort is selected.
pub fn curate_for_simple_mode(mut items: Vec<SearchResult>, sort: SearchSort) -> Vec<SearchResult> {
    if items.iter().any(|r| r.seeds > 0) {
        items.retain(|r| r.seeds > 0);
    }
    if items.iter().any(|r| !is_camrip_release(&r.title)) {
        items.retain(|r| !is_camrip_release(&r.title));
    }
    if sort == SearchSort::Seeds {
        items.sort_by(|a, b| {
            b.seeds
                .cmp(&a.seeds)
                .then_with(|| b.leeches.cmp(&a.leeches))
                .then_with(|| b.size_bytes.cmp(&a.size_bytes))
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str, hash: &str, title: &str, provider: SearchProvider, seeds: u32) -> SearchResult {
        SearchResult {
            id: id.into(),
            infohash: hash.into(),
            title: title.into(),
            magnet: if hash.is_empty() {
                String::new()
            } else {
                format!("magnet:?xt=urn:btih:{hash}")
            },
            topic_url: format!("https://example.org/{id}"),
            provider,
            size_bytes: 10 * 1024 * 1024 * 1024,
            seeds,
            leeches: 2,
            published_at: 1000,
            published_label: "Today".into(),
            quality_tags: Vec::new(),
            poster_url: String::new(),
            kp_id: None,
            imdb_id: String::new(),
            rating_kp: None,
            rating_imdb: None,
        }
    }

    #[test]
    fn deduplicates_by_infohash_keeping_higher_seeds() {
        let h = "0123456789abcdef0123456789abcdef01234567";
        let list = vec![
            sample("1", h, "Dune 2024 2160p HDR", SearchProvider::RuTor, 45),
            sample("2", h, "Dune 2024 2160p HDR", SearchProvider::JacRed, 180),
        ];
        let deduped = deduplicate_search_results(list);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].seeds, 180);
        assert_eq!(deduped[0].provider, SearchProvider::JacRed);
    }

    #[test]
    fn parses_english_and_russian_size_units() {
        assert_eq!(parse_human_size("10 GB"), 10 * 1024 * 1024 * 1024);
        assert_eq!(parse_human_size("512,0 МБ"), 512 * 1024 * 1024);
        assert_eq!(parse_human_size("2.5\u{a0}ГБ"), (2.5 * 1024.0 * 1024.0 * 1024.0) as u64);
    }

    #[test]
    fn sorts_by_kp_and_imdb_ratings_with_unrated_last() {
        let mut a = sample("1", "", "Movie A 2024", SearchProvider::RuTor, 500);
        let mut b = sample("2", "", "Movie B 2024", SearchProvider::JacRed, 50);
        b.rating_kp = Some(8.4);
        b.rating_imdb = Some(7.9);
        let mut c = sample("3", "", "Movie C 2024", SearchProvider::JacRed, 120);
        c.rating_kp = Some(7.2);
        c.rating_imdb = Some(8.6);
        a.rating_kp = None;

        let by_kp = filter_and_sort_search_results(
            &[a.clone(), b.clone(), c.clone()],
            SearchQualityFilter::All,
            SearchProviderFilter::All,
            SearchSort::RatingKp,
        );
        assert_eq!(by_kp[0].id, "2");
        assert_eq!(by_kp[1].id, "3");
        assert_eq!(by_kp[2].id, "1");

        let by_imdb = filter_and_sort_search_results(
            &[a, b, c],
            SearchQualityFilter::All,
            SearchProviderFilter::All,
            SearchSort::RatingImdb,
        );
        assert_eq!(by_imdb[0].id, "3");
        assert_eq!(by_imdb[1].id, "2");
    }

    #[test]
    fn builds_clean_all_versions_query() {
        let q = build_all_versions_query("Дюна: Часть вторая (2024) WEB-DL 1080p от ExKinoRay");
        assert!(q.contains("2024"));
        assert!(!q.to_lowercase().contains("1080p"));
    }
}
