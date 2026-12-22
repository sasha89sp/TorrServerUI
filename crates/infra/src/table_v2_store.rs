//! Atomic persistence for Step 2 configs: `table_v2_config.json` and `header_config.json`.

use std::path::{Path, PathBuf};
use torrserver_core::{HeaderConfig, PerTabTableStore, TableV2Config, ZonesWorkspaceConfig};

use crate::profile_store::ProfileStoreError;

pub fn table_v2_config_path(data_root: &Path) -> PathBuf {
    data_root.join("table_v2_config.json")
}

pub fn header_config_path(data_root: &Path) -> PathBuf {
    data_root.join("header_config.json")
}

pub fn table_v2_tabs_path(data_root: &Path) -> PathBuf {
    data_root.join("table_v2_tabs.json")
}

pub fn zones_state_path(data_root: &Path) -> PathBuf {
    data_root.join("zones_state.json")
}

pub fn load_table_v2_config(path: &Path) -> (TableV2Config, Option<String>) {
    if !path.exists() {
        return (TableV2Config::default(), None);
    }
    match std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<TableV2Config>(&s).ok())
    {
        Some(cfg) => (cfg.normalized(), None),
        None => (
            TableV2Config::default(),
            Some("Не удалось прочитать table_v2_config.json — применены настройки по умолчанию.".into()),
        ),
    }
}

pub fn save_table_v2_config_atomic(
    path: &Path,
    cfg: &TableV2Config,
    write_locked: bool,
) -> Result<(), ProfileStoreError> {
    if write_locked {
        return Err(ProfileStoreError::ReadOnly);
    }
    let normalized = cfg.clone().normalized();
    write_json_atomic(path, &normalized)
}

pub fn load_header_config(path: &Path) -> (HeaderConfig, Option<String>) {
    if !path.exists() {
        return (HeaderConfig::default(), None);
    }
    match std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<HeaderConfig>(&s).ok())
    {
        Some(cfg) => (cfg.normalized(), None),
        None => (
            HeaderConfig::default(),
            Some("Не удалось прочитать header_config.json — применены настройки по умолчанию.".into()),
        ),
    }
}

pub fn save_header_config_atomic(
    path: &Path,
    cfg: &HeaderConfig,
    write_locked: bool,
) -> Result<(), ProfileStoreError> {
    if write_locked {
        return Err(ProfileStoreError::ReadOnly);
    }
    let normalized = cfg.clone().normalized();
    write_json_atomic(path, &normalized)
}

pub fn load_per_tab_table_store(path: &Path) -> (PerTabTableStore, Option<String>) {
    if !path.exists() {
        return (PerTabTableStore::default(), None);
    }
    match std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<PerTabTableStore>(&s).ok())
    {
        Some(store) => (store.normalized(), None),
        None => (
            PerTabTableStore::default(),
            Some("Не удалось прочитать table_v2_tabs.json — применены пресеты по умолчанию.".into()),
        ),
    }
}

pub fn save_per_tab_table_store_atomic(
    path: &Path,
    store: &PerTabTableStore,
    write_locked: bool,
) -> Result<(), ProfileStoreError> {
    if write_locked {
        return Err(ProfileStoreError::ReadOnly);
    }
    write_json_atomic(path, &store.clone().normalized())
}

pub fn load_zones_workspace_config(path: &Path) -> (ZonesWorkspaceConfig, Option<String>) {
    if !path.exists() {
        return (ZonesWorkspaceConfig::default(), None);
    }
    match std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<ZonesWorkspaceConfig>(&s).ok())
    {
        Some(cfg) => (cfg.normalized(), None),
        None => (
            ZonesWorkspaceConfig::default(),
            Some("Не удалось прочитать zones_state.json — применена раскладка по умолчанию.".into()),
        ),
    }
}

pub fn save_zones_workspace_config_atomic(
    path: &Path,
    cfg: &ZonesWorkspaceConfig,
    write_locked: bool,
) -> Result<(), ProfileStoreError> {
    if write_locked {
        return Err(ProfileStoreError::ReadOnly);
    }
    write_json_atomic(path, &cfg.clone().normalized())
}

fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), ProfileStoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ProfileStoreError::Io(e.to_string()))?;
    }
    let bytes =
        serde_json::to_vec_pretty(value).map_err(|e| ProfileStoreError::Parse(e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    {
        use std::io::Write;
        let mut file =
            std::fs::File::create(&tmp).map_err(|e| ProfileStoreError::Io(e.to_string()))?;
        file.write_all(&bytes)
            .map_err(|e| ProfileStoreError::Io(e.to_string()))?;
        file.sync_all()
            .map_err(|e| ProfileStoreError::Io(e.to_string()))?;
    }
    std::fs::rename(&tmp, path).map_err(|e| ProfileStoreError::Io(e.to_string()))?;
    Ok(())
}
