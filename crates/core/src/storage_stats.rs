use serde::{Deserialize, Serialize};

/// Extensible storage category summary displayed in the unified "Хранилище и очистка" screen.
/// Designed so Phase 2 modules (`chat.db`, `torrents_index.db`, P2P attachment caches) register
/// additional `StorageStatsProvider` implementations without modifying UI layout code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageCategoryStats {
    pub id: String,
    pub title: String,
    pub description: String,
    pub bytes: u64,
    pub item_count: u64,
    pub can_clear: bool,
    pub clear_label: String,
    /// Visual accent hint: 0 = neutral, 1 = accent, 2 = warning, 3 = success.
    pub tone: u8,
}

/// Pluggable provider interface for the unified "Хранилище и очистка" screen.
pub trait StorageStatsProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn collect(&self) -> StorageCategoryStats;
}

/// Registry holding all active storage usage providers (Phase 1 + Phase 2 extensible).
#[derive(Default)]
pub struct StorageStatsRegistry {
    providers: Vec<Box<dyn StorageStatsProvider>>,
}

impl StorageStatsRegistry {
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
        }
    }

    pub fn register<P: StorageStatsProvider + 'static>(&mut self, provider: P) {
        self.providers.push(Box::new(provider));
    }

    pub fn collect_all(&self) -> Vec<StorageCategoryStats> {
        self.providers.iter().map(|p| p.collect()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyProvider;
    impl StorageStatsProvider for DummyProvider {
        fn id(&self) -> &'static str {
            "dummy"
        }
        fn collect(&self) -> StorageCategoryStats {
            StorageCategoryStats {
                id: "dummy".into(),
                title: "Test".into(),
                description: "Desc".into(),
                bytes: 2048,
                item_count: 2,
                can_clear: true,
                clear_label: "Очистить".into(),
                tone: 1,
            }
        }
    }

    #[test]
    fn registry_collects_registered_providers() {
        let mut reg = StorageStatsRegistry::new();
        reg.register(DummyProvider);
        let items = reg.collect_all();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "dummy");
        assert_eq!(items[0].bytes, 2048);
    }
}
