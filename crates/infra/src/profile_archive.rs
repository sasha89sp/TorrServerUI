//! Argus Studio Standard Step 5: Profile archive (.zip), design+layout bundle JSON export/import,
//! and rolling auto-backup snapshots (`UserData/Backups/argus_snapshots/`).
//! Reuses existing `zip`, `chrono`, `serde_json`, and `settings_to_split_json` — zero new crates.

use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use torrserver_core::{
    settings_to_split_json, AppSettings, DesignConfig, LayoutConfig, DESIGN_SCHEMA_VERSION,
    LAYOUT_SCHEMA_VERSION,
};
use torrserver_platform::DataPaths;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::profile_store::ProfileStoreError;
use crate::table_v2_store::{table_v2_tabs_path, zones_state_path};

pub const MAX_ARGUS_SNAPSHOTS: usize = 5;
pub const DESIGN_LAYOUT_BUNDLE_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArgusSnapshotInfo {
    pub file_name: String,
    pub label: String,
    pub created_at: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArgusSnapshotPayload {
    pub schema_version: u32,
    pub label: String,
    pub created_at: String,
    pub design: DesignConfig,
    pub layout: LayoutConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignLayoutBundle {
    pub bundle_version: u32,
    pub exported_at: String,
    pub design: DesignConfig,
    pub layout: LayoutConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileZipOutcome {
    pub path: PathBuf,
    pub files_count: usize,
    pub size_bytes: u64,
}

pub fn argus_snapshots_dir(paths: &DataPaths) -> PathBuf {
    paths.backups_dir.join("argus_snapshots")
}

fn sanitize_label_slug(raw: &str) -> String {
    let slug: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = slug.trim_matches('_');
    if trimmed.is_empty() {
        "manual".to_string()
    } else {
        trimmed.chars().take(24).collect()
    }
}

/// Saves a timestamped snapshot of `design.json` + `layout.json` and prunes older files beyond 5.
pub fn save_argus_snapshot(
    paths: &DataPaths,
    design: &DesignConfig,
    layout: &LayoutConfig,
    label: &str,
    read_only: bool,
) -> Result<ArgusSnapshotInfo, ProfileStoreError> {
    if read_only {
        return Err(ProfileStoreError::ReadOnly);
    }
    let dir = argus_snapshots_dir(paths);
    fs::create_dir_all(&dir)?;

    let now = Local::now();
    let stamp = now.format("%Y%m%d_%H%M%S_%3f").to_string();
    let slug = sanitize_label_slug(label);
    let file_name = format!("snap_{stamp}_{slug}.json");
    let target = dir.join(&file_name);
    let tmp = dir.join(format!("{file_name}.tmp"));

    let payload = ArgusSnapshotPayload {
        schema_version: DESIGN_LAYOUT_BUNDLE_SCHEMA,
        label: if label.trim().is_empty() {
            "Автоснимок".to_string()
        } else {
            label.trim().to_string()
        },
        created_at: now.format("%Y-%m-%d %H:%M:%S").to_string(),
        design: design.clone().normalized(),
        layout: layout.clone().normalized(),
    };
    let bytes = serde_json::to_vec_pretty(&payload)?;
    {
        let mut f = File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, &target)?;

    prune_old_snapshots(&dir, MAX_ARGUS_SNAPSHOTS);
    Ok(ArgusSnapshotInfo {
        file_name,
        label: payload.label,
        created_at: payload.created_at,
        size_bytes: bytes.len() as u64,
    })
}

fn prune_old_snapshots(dir: &Path, keep: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("snap_") && name.ends_with(".json") {
                Some((name, e.path()))
            } else {
                None
            }
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}

/// Lists available Argus snapshots sorted newest first.
pub fn list_argus_snapshots(paths: &DataPaths) -> Vec<ArgusSnapshotInfo> {
    let dir = argus_snapshots_dir(paths);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("snap_") || !name.ends_with(".json") {
            continue;
        }
        let path = entry.path();
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let parsed = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<ArgusSnapshotPayload>(&s).ok());
        if let Some(p) = parsed {
            items.push(ArgusSnapshotInfo {
                file_name: name,
                label: p.label,
                created_at: p.created_at,
                size_bytes,
            });
        }
    }
    items.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    items
}

/// Restores a snapshot by filename inside `argus_snapshots_dir`.
pub fn restore_argus_snapshot(
    paths: &DataPaths,
    file_name: &str,
) -> Result<(DesignConfig, LayoutConfig), ProfileStoreError> {
    if file_name.contains("..") || file_name.contains('/') || file_name.contains('\\') {
        return Err(ProfileStoreError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid snapshot filename",
        )));
    }
    let path = argus_snapshots_dir(paths).join(file_name);
    let text = fs::read_to_string(&path)?;
    let raw: Value = serde_json::from_str(&text)?;
    let payload: ArgusSnapshotPayload = serde_json::from_value(raw)?;
    Ok((payload.design.normalized(), payload.layout.normalized()))
}

/// Exports only `design.json` + `layout.json` as a portable JSON bundle.
pub fn export_design_layout_json(
    out_path: &Path,
    design: &DesignConfig,
    layout: &LayoutConfig,
) -> Result<u64, ProfileStoreError> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bundle = DesignLayoutBundle {
        bundle_version: DESIGN_LAYOUT_BUNDLE_SCHEMA,
        exported_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        design: design.clone().normalized(),
        layout: layout.clone().normalized(),
    };
    let bytes = serde_json::to_vec_pretty(&bundle)?;
    let tmp = out_path.with_extension("json.tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    if let Err(first_err) = fs::rename(&tmp, out_path) {
        if out_path.exists() {
            let _ = fs::remove_file(out_path);
            fs::rename(&tmp, out_path).map_err(|_| first_err)?;
        } else {
            return Err(ProfileStoreError::Io(first_err));
        }
    }
    Ok(bytes.len() as u64)
}

/// Imports a `design.json` + `layout.json` JSON bundle with schema checks.
pub fn import_design_layout_json(
    in_path: &Path,
) -> Result<(DesignConfig, LayoutConfig), ProfileStoreError> {
    let text = fs::read_to_string(in_path)?;
    let raw: Value = serde_json::from_str(&text)?;
    if let Some(bv) = raw.get("bundle_version").and_then(Value::as_u64) {
        if bv as u32 > DESIGN_LAYOUT_BUNDLE_SCHEMA {
            return Err(ProfileStoreError::NewerSchema {
                found: bv as u32,
                supported: DESIGN_LAYOUT_BUNDLE_SCHEMA,
            });
        }
    }
    if let Some(dv) = raw
        .get("design")
        .and_then(|d| d.get("schema_version"))
        .and_then(Value::as_u64)
    {
        if dv as u32 > DESIGN_SCHEMA_VERSION {
            return Err(ProfileStoreError::NewerSchema {
                found: dv as u32,
                supported: DESIGN_SCHEMA_VERSION,
            });
        }
    }
    if let Some(lv) = raw
        .get("layout")
        .and_then(|l| l.get("schema_version"))
        .and_then(Value::as_u64)
    {
        if lv as u32 > LAYOUT_SCHEMA_VERSION {
            return Err(ProfileStoreError::NewerSchema {
                found: lv as u32,
                supported: LAYOUT_SCHEMA_VERSION,
            });
        }
    }
    let bundle: DesignLayoutBundle = serde_json::from_value(raw)?;
    Ok((bundle.design.normalized(), bundle.layout.normalized()))
}

/// Packs full portable Argus profile into a single `.zip` archive (excluding device secrets/paths).
pub fn export_profile_zip(
    paths: &DataPaths,
    out_path: &Path,
    design: &DesignConfig,
    layout: &LayoutConfig,
    settings: &AppSettings,
    app_version: &str,
) -> Result<ProfileZipOutcome, ProfileStoreError> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = out_path.with_extension("zip.tmp");
    let file = File::create(&tmp_path)?;
    let mut writer = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut count = 0usize;

    let write_bytes = |w: &mut ZipWriter<File>, name: &str, data: &[u8]| -> io::Result<()> {
        w.start_file(name, opts)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
        w.write_all(data)
    };

    let design_bytes = serde_json::to_vec_pretty(&design.clone().normalized())?;
    write_bytes(&mut writer, "design.json", &design_bytes)?;
    count += 1;

    let layout_bytes = serde_json::to_vec_pretty(&layout.clone().normalized())?;
    write_bytes(&mut writer, "layout.json", &layout_bytes)?;
    count += 1;

    let split = settings_to_split_json(settings)?;
    let portable_only = split.get("portable").cloned().unwrap_or(Value::Null);
    let settings_bytes = serde_json::to_vec_pretty(&json!({
        "schema_version": split.get("schema_version").cloned().unwrap_or(Value::from(2)),
        "portable": portable_only,
    }))?;
    write_bytes(&mut writer, "settings_portable.json", &settings_bytes)?;
    count += 1;

    for (zip_name, src) in [
        ("table_v2_tabs.json", table_v2_tabs_path(&paths.root)),
        ("zones_state.json", zones_state_path(&paths.root)),
    ] {
        if src.exists() {
            if let Ok(bytes) = fs::read(&src) {
                write_bytes(&mut writer, zip_name, &bytes)?;
                count += 1;
            }
        }
    }

    let db_size = fs::metadata(&paths.app_data_db).map(|m| m.len()).unwrap_or(0);
    let manifest = json!({
        "app": "AsrX",
        "version": app_version,
        "exported_at": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "files_count": count + 1,
        "library_db_ref": {
            "file": "app_data.db",
            "size_bytes": db_size,
            "tables": ["playlists", "playlist_items", "watched_files", "torrent_notes", "playback_positions", "music_playlists"],
        }
    });
    write_bytes(
        &mut writer,
        "library_manifest.json",
        &serde_json::to_vec_pretty(&manifest)?,
    )?;
    count += 1;

    let finished = writer
        .finish()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    finished.sync_all()?;
    drop(finished);

    if let Err(first_err) = fs::rename(&tmp_path, out_path) {
        if out_path.exists() {
            let _ = fs::remove_file(out_path);
            fs::rename(&tmp_path, out_path).map_err(|_| first_err)?;
        } else {
            return Err(ProfileStoreError::Io(first_err));
        }
    }
    let size_bytes = fs::metadata(out_path).map(|m| m.len()).unwrap_or(0);
    Ok(ProfileZipOutcome {
        path: out_path.to_path_buf(),
        files_count: count,
        size_bytes,
    })
}
