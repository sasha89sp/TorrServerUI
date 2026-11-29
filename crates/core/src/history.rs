use serde::{Deserialize, Serialize};

pub const HISTORY_MAX_ITEMS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub hash: String,
    pub title: String,
    pub magnet: String,
    pub tracker: String,
    #[serde(default)]
    pub topic_url: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default = "default_play_count")]
    pub play_count: u32,
    pub last_played_at: i64,
    pub added_at: i64,
}

fn default_play_count() -> u32 {
    1
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryStore {
    pub entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    #[allow(clippy::too_many_arguments)]
    pub fn record_watch(
        &mut self,
        hash: &str,
        title: &str,
        magnet: &str,
        tracker: &str,
        topic_url: &str,
        size_bytes: u64,
        now: i64,
    ) {
        let norm_hash = hash.trim().to_ascii_lowercase();
        if norm_hash.is_empty() {
            return;
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.hash == norm_hash) {
            if !title.trim().is_empty() {
                existing.title = title.trim().to_string();
            }
            if !magnet.trim().is_empty() {
                existing.magnet = magnet.trim().to_string();
            }
            if !tracker.trim().is_empty() {
                existing.tracker = tracker.trim().to_string();
            }
            if !topic_url.trim().is_empty() {
                existing.topic_url = topic_url.trim().to_string();
            }
            if size_bytes > 0 {
                existing.size_bytes = size_bytes;
            }
            existing.play_count = existing.play_count.saturating_add(1);
            existing.last_played_at = now;
        } else {
            self.entries.push(HistoryEntry {
                hash: norm_hash,
                title: if title.trim().is_empty() {
                    hash.to_string()
                } else {
                    title.trim().to_string()
                },
                magnet: magnet.trim().to_string(),
                tracker: tracker.trim().to_string(),
                topic_url: topic_url.trim().to_string(),
                size_bytes,
                favorite: false,
                play_count: 1,
                last_played_at: now,
                added_at: now,
            });
        }
        self.sort_and_enforce_limit();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn toggle_favorite(
        &mut self,
        hash: &str,
        title: &str,
        magnet: &str,
        tracker: &str,
        topic_url: &str,
        size_bytes: u64,
        now: i64,
    ) -> bool {
        let norm_hash = hash.trim().to_ascii_lowercase();
        if norm_hash.is_empty() {
            return false;
        }
        let is_fav = if let Some(existing) = self.entries.iter_mut().find(|e| e.hash == norm_hash) {
            existing.favorite = !existing.favorite;
            if existing.last_played_at == 0 {
                existing.last_played_at = now;
            }
            existing.favorite
        } else {
            self.entries.push(HistoryEntry {
                hash: norm_hash,
                title: if title.trim().is_empty() {
                    hash.to_string()
                } else {
                    title.trim().to_string()
                },
                magnet: magnet.trim().to_string(),
                tracker: tracker.trim().to_string(),
                topic_url: topic_url.trim().to_string(),
                size_bytes,
                favorite: true,
                play_count: 0,
                last_played_at: now,
                added_at: now,
            });
            true
        };
        self.sort_and_enforce_limit();
        is_fav
    }

    pub fn is_favorite(&self, hash: &str) -> bool {
        let norm = hash.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .any(|e| e.hash == norm && e.favorite)
    }

    pub fn find(&self, hash: &str) -> Option<&HistoryEntry> {
        let norm = hash.trim().to_ascii_lowercase();
        self.entries.iter().find(|e| e.hash == norm)
    }

    pub fn remove_entry(&mut self, hash: &str) {
        let norm = hash.trim().to_ascii_lowercase();
        self.entries.retain(|e| e.hash != norm);
    }

    pub fn clear_non_favorites(&mut self) {
        self.entries.retain(|e| e.favorite);
    }

    pub fn counts(&self) -> (usize, usize) {
        let total = self.entries.len();
        let favs = self.entries.iter().filter(|e| e.favorite).count();
        (total, favs)
    }

    pub fn filtered(&self, favorites_only: bool, query: &str) -> Vec<&HistoryEntry> {
        let q = query.trim().to_lowercase();
        self.entries
            .iter()
            .filter(|e| !favorites_only || e.favorite)
            .filter(|e| {
                q.is_empty()
                    || e.title.to_lowercase().contains(&q)
                    || e.tracker.to_lowercase().contains(&q)
                    || e.hash.contains(&q)
            })
            .collect()
    }

    fn sort_and_enforce_limit(&mut self) {
        self.entries
            .sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));
        while self.entries.len() > HISTORY_MAX_ITEMS {
            if let Some(pos) = self.entries.iter().rposition(|e| !e.favorite) {
                self.entries.remove(pos);
            } else {
                self.entries.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_200_item_cap_while_preserving_favorites() {
        let mut store = HistoryStore::default();
        store.toggle_favorite("fav0", "Fav Film", "magnet:?xt=urn:btih:fav0", "RuTor", "", 100, 1);
        for i in 1..=220 {
            let h = format!("hash{i:04}");
            store.record_watch(&h, &format!("Movie {i}"), "", "RuTor", "", 1024, i as i64 + 10);
        }
        assert_eq!(store.entries.len(), HISTORY_MAX_ITEMS);
        assert!(store.is_favorite("fav0"));
    }
}
