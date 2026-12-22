//! Atomic persistence for the 4-block Argus Studio Standard profile:
//! 1) `design.json` (theme, accent, sliders, grid, capsules, decorators)
//! 2) `layout.json` (device profiles, 7 zones, sparse tab overrides)
//! 3) `settings.json` (handled by `settings_store.rs` with portable/device_local split)
//! 4) `LibraryPlaylistsRef` (hook referencing existing SQLite `app_data.db` without mixing UI config)

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;
use torrserver_core::{
    DesignConfig, LayoutConfig, DESIGN_SCHEMA_VERSION, LAYOUT_SCHEMA_VERSION,
};

#[derive(Debug, Error)]
pub enum ProfileStoreError {
    #[error("I/O error accessing profile file: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse/serialize error in profile file: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Profile schema_version={found} is newer than supported version {supported}")]
    NewerSchema { found: u32, supported: u32 },
    #[error("Storage is in Read-Only mode; profile cannot be written to disk")]
    ReadOnly,
}

/// Block 4 descriptor pointing to the existing SQLite database for playlists, favorites,
/// notes, history, and watched positions (keeps personal library separate from UI config).
#[derive(Debug, Clone)]
pub struct LibraryPlaylistsRef {
    pub db_path: PathBuf,
    pub tables: &'static [&'static str],
}

impl LibraryPlaylistsRef {
    pub fn for_db(db_path: PathBuf) -> Self {
        Self {
            db_path,
            tables: &[
                "playlists",
                "playlist_items",
                "watched_files",
                "torrent_notes",
                "playback_positions",
                "music_playlists",
            ],
        }
    }
}

fn write_json_atomic<T: Serialize>(
    path: &Path,
    value: &T,
    read_only: bool,
) -> Result<(), ProfileStoreError> {
    if read_only {
        return Err(ProfileStoreError::ReadOnly);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(value)?;
    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
    }
    if let Err(first_err) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path).map_err(|_| first_err)?;
        } else {
            return Err(ProfileStoreError::Io(first_err));
        }
    }
    Ok(())
}

fn load_json_versioned<T: DeserializeOwned + Default>(
    path: &Path,
    supported: u32,
) -> Result<T, ProfileStoreError> {
    if !path.exists() {
        return Ok(T::default());
    }
    let raw_text = fs::read_to_string(path)?;
    let raw: Value = serde_json::from_str(&raw_text)?;
    if let Some(found) = raw.get("schema_version").and_then(Value::as_u64) {
        if (found as u32) > supported {
            return Err(ProfileStoreError::NewerSchema {
                found: found as u32,
                supported,
            });
        }
    }
    Ok(serde_json::from_value(raw)?)
}

pub fn load_design_config(path: &Path) -> Result<DesignConfig, ProfileStoreError> {
    let cfg: DesignConfig = load_json_versioned(path, DESIGN_SCHEMA_VERSION)?;
    Ok(cfg.normalized())
}

pub fn save_design_config_atomic(
    path: &Path,
    cfg: &DesignConfig,
    read_only: bool,
) -> Result<(), ProfileStoreError> {
    write_json_atomic(path, &cfg.clone().normalized(), read_only)
}

pub fn load_layout_config(path: &Path) -> Result<LayoutConfig, ProfileStoreError> {
    let cfg: LayoutConfig = load_json_versioned(path, LAYOUT_SCHEMA_VERSION)?;
    Ok(cfg.normalized())
}

pub fn save_layout_config_atomic(
    path: &Path,
    cfg: &LayoutConfig,
    read_only: bool,
) -> Result<(), ProfileStoreError> {
    write_json_atomic(path, &cfg.clone().normalized(), read_only)
}

/// Convenience helper loading `design.json` and `layout.json` while keeping `app_data.db`
/// referenced cleanly through `LibraryPlaylistsRef`.
pub struct ArgusProfileFiles {
    pub design: DesignConfig,
    pub layout: LayoutConfig,
    pub library_ref: LibraryPlaylistsRef,
    pub write_locked: bool,
    pub warnings: Vec<String>,
}

pub fn load_argus_profile_files(
    design_path: &Path,
    layout_path: &Path,
    db_path: &Path,
) -> ArgusProfileFiles {
    let mut warnings = Vec::new();
    let mut write_locked = false;

    let design = match load_design_config(design_path) {
        Ok(cfg) => cfg,
        Err(ProfileStoreError::NewerSchema { found, supported }) => {
            write_locked = true;
            warnings.push(format!(
                "design.json schema_version={found} newer than {supported}; write-locked"
            ));
            DesignConfig::default()
        }
        Err(err) => {
            warnings.push(format!("design.json load fallback: {err}"));
            DesignConfig::default()
        }
    };

    let layout = match load_layout_config(layout_path) {
        Ok(cfg) => cfg,
        Err(ProfileStoreError::NewerSchema { found, supported }) => {
            write_locked = true;
            warnings.push(format!(
                "layout.json schema_version={found} newer than {supported}; write-locked"
            ));
            LayoutConfig::default()
        }
        Err(err) => {
            warnings.push(format!("layout.json load fallback: {err}"));
            LayoutConfig::default()
        }
    };

    ArgusProfileFiles {
        design,
        layout,
        library_ref: LibraryPlaylistsRef::for_db(db_path.to_path_buf()),
        write_locked,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use torrserver_core::{ZoneId, ZoneState};

    #[test]
    fn atomic_save_reload_design_and_sparse_layout() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("asrx_profile_test_{stamp}"));
        let design_p = dir.join("design.json");
        let layout_p = dir.join("layout.json");

        let mut design = DesignConfig::default();
        design.sliders.table_row_height_px = 44;
        design.hide_gear_buttons = true;
        save_design_config_atomic(&design_p, &design, false).unwrap();

        let mut layout = LayoutConfig::default();
        layout.set_tab_zone_override_diff(
            "search",
            ZoneId::Inspector,
            &ZoneState { visible: false, ..ZoneState::default() },
        );
        save_layout_config_atomic(&layout_p, &layout, false).unwrap();

        let d2 = load_design_config(&design_p).unwrap();
        let l2 = load_layout_config(&layout_p).unwrap();
        assert_eq!(d2.sliders.table_row_height_px, 44);
        assert!(d2.hide_gear_buttons);
        assert_eq!(l2.tabs["search"].zone_overrides["inspector"].visible, Some(false));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_newer_design_schema_and_read_only_write() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("asrx_profile_ro_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let design_p = dir.join("design.json");
        fs::write(&design_p, r#"{"schema_version": 99}"#).unwrap();

        assert!(matches!(
            load_design_config(&design_p),
            Err(ProfileStoreError::NewerSchema { found: 99, .. })
        ));
        assert!(matches!(
            save_design_config_atomic(&design_p, &DesignConfig::default(), true),
            Err(ProfileStoreError::ReadOnly)
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
