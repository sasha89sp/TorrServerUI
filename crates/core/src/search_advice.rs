use crate::metadata::clean_media_title;
use crate::search::SearchResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SearchAdviceKind {
    Normal = 0,
    Optimal = 1,
    LargeFile = 2,
    Dead = 3,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchAdvice {
    pub kind: SearchAdviceKind,
    pub badge: &'static str,
    pub is_dead: bool,
    pub is_cam_or_low: bool,
}

const OPTIMAL_MAX_BYTES: u64 = 12 * 1024 * 1024 * 1024;
const LARGE_FILE_MIN_BYTES: u64 = 25 * 1024 * 1024 * 1024;

/// Classifies a torrent search result into user-friendly guidance badges
/// ("Оптимально", "Большой файл", "Нет источников") without blocking power users.
pub fn analyze_search_result(item: &SearchResult) -> SearchAdvice {
    let lower = item.title.to_ascii_lowercase();
    let is_cam = lower.contains("camrip")
        || lower.contains("ts ")
        || lower.contains("ts.")
        || lower.contains("telesync")
        || lower.contains("hdcam")
        || lower.contains("экранка");

    if item.seeds == 0 {
        return SearchAdvice {
            kind: SearchAdviceKind::Dead,
            badge: "Нет источников",
            is_dead: true,
            is_cam_or_low: is_cam,
        };
    }

    if item.size_bytes > LARGE_FILE_MIN_BYTES {
        return SearchAdvice {
            kind: SearchAdviceKind::LargeFile,
            badge: "Большой файл",
            is_dead: false,
            is_cam_or_low: is_cam,
        };
    }

    let (_, year) = clean_media_title(&item.title);
    let is_1080 = lower.contains("1080p") || lower.contains("fullhd");
    let healthy_size = item.size_bytes > 0 && item.size_bytes <= OPTIMAL_MAX_BYTES;
    if !is_cam && item.seeds >= 5 && (is_1080 || (healthy_size && year.is_some())) && healthy_size {
        return SearchAdvice {
            kind: SearchAdviceKind::Optimal,
            badge: "Оптимально",
            is_dead: false,
            is_cam_or_low: false,
        };
    }

    SearchAdvice {
        kind: SearchAdviceKind::Normal,
        badge: "",
        is_dead: false,
        is_cam_or_low: is_cam,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::SearchProvider;

    fn make_item(title: &str, seeds: u32, size_gb: u64) -> SearchResult {
        SearchResult {
            id: "1".into(),
            infohash: "a".repeat(40),
            title: title.into(),
            magnet: String::new(),
            topic_url: String::new(),
            provider: SearchProvider::RuTor,
            size_bytes: size_gb * 1024 * 1024 * 1024,
            seeds,
            leeches: 1,
            published_at: 0,
            published_label: String::new(),
            quality_tags: Vec::new(),
            poster_url: String::new(),
            kp_id: None,
            imdb_id: String::new(),
            rating_kp: None,
            rating_imdb: None,
        }
    }

    #[test]
    fn marks_zero_seed_as_dead() {
        let adv = analyze_search_result(&make_item("Фильм (2025) 1080p", 0, 5));
        assert!(adv.is_dead);
        assert_eq!(adv.kind, SearchAdviceKind::Dead);
        assert_eq!(adv.badge, "Нет источников");
    }

    #[test]
    fn marks_optimal_1080p_healthy_torrent() {
        let adv = analyze_search_result(&make_item("Фильм (2025) WEB-DL 1080p", 42, 6));
        assert_eq!(adv.kind, SearchAdviceKind::Optimal);
        assert_eq!(adv.badge, "Оптимально");
    }

    #[test]
    fn marks_over_25gb_as_large_file() {
        let adv = analyze_search_result(&make_item("Фильм (2025) 2160p Remux", 30, 48));
        assert_eq!(adv.kind, SearchAdviceKind::LargeFile);
        assert_eq!(adv.badge, "Большой файл");
    }
}
