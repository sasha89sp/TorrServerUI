//! Independent per-`tab_id` persistence for `UnifiedTableV2` configurations.
//! Each tab keeps its own columns, widths, order, sort stack, filters, grouping,
//! preset, and Zone 4 summaries across restarts, while supporting explicit
//! Global (`Общая как везде`) ↔ Custom (`Своя для этой вкладки`) scoping and
//! bulk view copying («Применить вид этой вкладки к…»).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::table_v2_config::TableV2Config;
use crate::table_v2_presets::{
    build_table_v2_preset, default_table_v2_for_tab, normalize_managed_tab_id, MANAGED_VIDEO_TABS,
};

pub const PER_TAB_STORE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerTabTableStore {
    pub schema_version: u32,
    pub shared_config: TableV2Config,
    /// Tab-specific configurations keyed by `tab_id`.
    pub tabs: BTreeMap<String, TableV2Config>,
    /// True = tab uses its own independent config; false = follows `shared_config`.
    pub custom_scope: BTreeMap<String, bool>,
}

impl Default for PerTabTableStore {
    fn default() -> Self {
        let mut tabs = BTreeMap::new();
        let mut custom_scope = BTreeMap::new();
        for (id, _) in MANAGED_VIDEO_TABS {
            tabs.insert((*id).to_string(), default_table_v2_for_tab(id));
            custom_scope.insert((*id).to_string(), true);
        }
        Self {
            schema_version: PER_TAB_STORE_VERSION,
            shared_config: build_table_v2_preset("basic_search_top"),
            tabs,
            custom_scope,
        }
    }
}

impl PerTabTableStore {
    pub fn normalized(mut self) -> Self {
        self.schema_version = PER_TAB_STORE_VERSION;
        self.shared_config = self.shared_config.normalized();
        for (id, _) in MANAGED_VIDEO_TABS {
            self.tabs
                .entry((*id).to_string())
                .and_modify(|cfg| *cfg = cfg.clone().normalized())
                .or_insert_with(|| default_table_v2_for_tab(id));
            self.custom_scope.entry((*id).to_string()).or_insert(true);
        }
        for (k, cfg) in self.tabs.iter_mut() {
            let _ = k;
            *cfg = cfg.clone().normalized();
        }
        self
    }

    pub fn is_custom_scope(&self, tab_id: &str) -> bool {
        let key = normalize_managed_tab_id(tab_id);
        self.custom_scope.get(key).copied().unwrap_or(true)
    }

    pub fn set_custom_scope(&mut self, tab_id: &str, custom: bool) {
        let key = normalize_managed_tab_id(tab_id).to_string();
        if custom && !self.tabs.contains_key(&key) {
            self.tabs.insert(key.clone(), self.shared_config.clone());
        }
        self.custom_scope.insert(key, custom);
    }

    pub fn config_for(&self, tab_id: &str) -> &TableV2Config {
        let key = normalize_managed_tab_id(tab_id);
        if self.is_custom_scope(key) {
            self.tabs.get(key).unwrap_or(&self.shared_config)
        } else {
            &self.shared_config
        }
    }

    pub fn config_for_mut(&mut self, tab_id: &str) -> &mut TableV2Config {
        let key = normalize_managed_tab_id(tab_id).to_string();
        if self.is_custom_scope(&key) {
            self.tabs
                .entry(key.clone())
                .or_insert_with(|| default_table_v2_for_tab(&key))
        } else {
            &mut self.shared_config
        }
    }

    pub fn apply_tab_view_to(&mut self, source_tab_id: &str, target_tab_ids: &[String]) {
        let src = self.config_for(source_tab_id).clone();
        for raw_target in target_tab_ids {
            let key = normalize_managed_tab_id(raw_target).to_string();
            self.tabs.insert(key.clone(), src.clone());
            self.custom_scope.insert(key, true);
        }
    }

    pub fn reset_tab(&mut self, tab_id: &str) {
        let key = normalize_managed_tab_id(tab_id).to_string();
        self.tabs.insert(key.clone(), default_table_v2_for_tab(&key));
        self.custom_scope.insert(key, true);
    }

    pub fn apply_named_preset(&mut self, tab_id: &str, preset_id: &str) {
        let saved_custom = self.config_for(tab_id).custom_presets.clone();
        let mut next = if matches!(
            preset_id,
            "basic_search_top"
                | "releases"
                | "offline_downloads"
                | "history_favorites"
                | "all_playlists"
                | "minimal"
                | "extended"
        ) {
            build_table_v2_preset(preset_id)
        } else {
            let mut cur = self.config_for(tab_id).clone();
            cur.apply_preset_by_name(preset_id);
            cur
        };
        next.custom_presets = saved_custom;
        *self.config_for_mut(tab_id) = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_keep_independent_sort_and_columns_across_serde() {
        let mut store = PerTabTableStore::default();
        store.config_for_mut("search_and_top").set_sort_dir("seeds", true);
        store.config_for_mut("releases").set_sort_dir("added_at", false);
        store.config_for_mut("offline_downloads").set_visible("eta", false);

        let json = serde_json::to_string(&store).unwrap();
        let loaded: PerTabTableStore = serde_json::from_str(&json).unwrap();
        let loaded = loaded.normalized();

        assert_eq!(loaded.config_for("search_and_top").sort_stack[0].col_id, "seeds");
        assert!(loaded.config_for("search_and_top").sort_stack[0].desc);
        assert_eq!(loaded.config_for("releases").sort_stack[0].col_id, "added_at");
        assert!(!loaded.config_for("releases").sort_stack[0].desc);
        assert!(
            !loaded
                .config_for("offline_downloads")
                .columns
                .iter()
                .find(|c| c.id == "eta")
                .unwrap()
                .visible
        );
        assert!(
            loaded
                .config_for("search_and_top")
                .columns
                .iter()
                .find(|c| c.id == "size")
                .unwrap()
                .visible
        );
    }

    #[test]
    fn apply_view_copies_config_to_selected_targets() {
        let mut store = PerTabTableStore::default();
        store.apply_named_preset("releases", "minimal");
        store.apply_tab_view_to("releases", &["history".to_string(), "favorites".to_string()]);
        assert_eq!(store.config_for("history").active_preset, "minimal");
        assert_eq!(store.config_for("favorites").active_preset, "minimal");
        assert_ne!(store.config_for("search_and_top").active_preset, "minimal");
    }
}
