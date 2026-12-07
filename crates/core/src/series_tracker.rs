use serde::{Deserialize, Serialize};

/// Settings for the optional new-episode tracker for series in the user's library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeriesTrackerSettings {
    /// Master toggle in Settings (off by default until enabled by user, or toggleable anytime).
    pub enabled: bool,
    /// Periodic check interval in hours (3, 6, 12, or 24).
    pub interval_hours: u32,
    /// Optional list of lowercase torrent hashes excluded from tracking (e.g. completed series).
    pub excluded_hashes: Vec<String>,
}

impl Default for SeriesTrackerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_hours: 6,
            excluded_hashes: Vec::new(),
        }
    }
}

impl SeriesTrackerSettings {
    pub fn interval_index(&self) -> i32 {
        match self.interval_hours {
            0..=4 => 0,
            5..=9 => 1,
            10..=18 => 2,
            _ => 3,
        }
    }

    pub fn hours_from_index(idx: i32) -> u32 {
        match idx {
            0 => 3,
            1 => 6,
            2 => 12,
            _ => 24,
        }
    }

    pub fn is_excluded(&self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        self.excluded_hashes.iter().any(|x| x == &h)
    }

    pub fn toggle_excluded(&mut self, hash: &str) -> bool {
        let h = hash.trim().to_ascii_lowercase();
        if h.is_empty() {
            return false;
        }
        if let Some(pos) = self.excluded_hashes.iter().position(|x| x == &h) {
            self.excluded_hashes.remove(pos);
            false
        } else {
            self.excluded_hashes.push(h);
            true
        }
    }
}

/// Detected update for an ongoing series torrent (new hash / additional episodes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesUpdateNotice {
    pub old_hash: String,
    pub new_hash: String,
    pub new_magnet: String,
    pub new_title: String,
    pub old_episodes: u32,
    pub new_episodes: u32,
    pub badge_text: String,
    pub source: String,
    pub tracker_url: String,
    pub detected_at: i64,
}

/// Extracts the highest episode number mentioned in a torrent title, such as
/// `(Серии 1-8 из 10)`, `S01E01-E09`, `1-12 серии`, `[01-07/12]`.
pub fn extract_max_episode_number(title: &str) -> Option<u32> {
    let lower = title.to_ascii_lowercase();
    let mut best: Option<u32> = None;

    // Pattern 1: S01E01-E08 or S01E08
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'e' && bytes[i + 1].is_ascii_digit() {
            let prev_ok = i == 0
                || !bytes[i - 1].is_ascii_alphabetic()
                || (i >= 3 && bytes[i - 1].is_ascii_digit());
            if prev_ok {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if let Ok(n) = lower[i + 1..j].parse::<u32>() {
                    if (1..=300).contains(&n) {
                        best = Some(best.map_or(n, |cur| cur.max(n)));
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }

    // Pattern 2: numeric range `1-8` / `01-08` / `1..8` near series keywords (`сери`, `эпиз`, `ep`, `из`, `/`)
    let has_series_hint = lower.contains("сери")
        || lower.contains("эпиз")
        || lower.contains("сезон")
        || lower.contains("season")
        || lower.contains("из ")
        || lower.contains("ep.");
    if has_series_hint {
        for token in lower.split(|c: char| !c.is_ascii_digit() && c != '-' && c != '–' && c != '/') {
            if let Some((a, b)) = token
                .split_once('-')
                .or_else(|| token.split_once('–'))
            {
                let right = b.split('/').next().unwrap_or(b);
                if let (Ok(start), Ok(end)) = (a.parse::<u32>(), right.parse::<u32>()) {
                    if start >= 1 && end >= start && end <= 300 && !(1900..=2100).contains(&end) {
                        best = Some(best.map_or(end, |cur| cur.max(end)));
                    }
                }
            }
        }
    }

    best
}

/// Extracts season number (`1..=50`) if present in a torrent title.
pub fn extract_season_number(title: &str) -> Option<u32> {
    let lower = title.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b's' && bytes[i + 1].is_ascii_digit() {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            if prev_ok {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if let Ok(s) = lower[i + 1..j].parse::<u32>() {
                    if (1..=50).contains(&s) {
                        return Some(s);
                    }
                }
            }
        }
    }
    for word in ["сезон", "season"] {
        if let Some(pos) = lower.find(word) {
            let before = lower[..pos].trim_end();
            if let Some(tok) = before.split(|c: char| !c.is_ascii_digit()).rfind(|s| !s.is_empty()) {
                if let Ok(s) = tok.parse::<u32>() {
                    if (1..=50).contains(&s) {
                        return Some(s);
                    }
                }
            }
            let after = lower[pos + word.len()..].trim_start();
            if let Some(tok) = after.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()) {
                if let Ok(s) = tok.parse::<u32>() {
                    if (1..=50).contains(&s) {
                        return Some(s);
                    }
                }
            }
        }
    }
    None
}

/// Builds a concise Russian badge label for a series update notice (e.g. `+2 серии (до 9)` or `Обновлено`).
pub fn format_series_update_badge(old_ep: u32, new_ep: u32) -> String {
    if new_ep > old_ep && old_ep > 0 {
        let diff = new_ep - old_ep;
        let noun = match diff % 10 {
            1 if diff % 100 != 11 => "серия",
            2..=4 if !(12..=14).contains(&(diff % 100)) => "серии",
            _ => "серий",
        };
        format!("+{diff} {noun} (до {new_ep})")
    } else if new_ep > 0 {
        format!("Новые серии (до {new_ep})")
    } else {
        "Раздача обновлена".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_episode_counts_and_seasons() {
        assert_eq!(
            extract_max_episode_number("Укрытие / Silo [S02E01-E08] (2024) WEB-DL"),
            Some(8)
        );
        assert_eq!(
            extract_max_episode_number("Разделение (2 сезон: 1-7 серии из 10) [2025]"),
            Some(7)
        );
        assert_eq!(extract_season_number("Разделение (2 сезон: 1-7 серии)"), Some(2));
        assert_eq!(extract_season_number("Silo S02E01-E08 1080p"), Some(2));
        assert_eq!(format_series_update_badge(7, 8), "+1 серия (до 8)");
        assert_eq!(format_series_update_badge(7, 10), "+3 серии (до 10)");
    }
}
