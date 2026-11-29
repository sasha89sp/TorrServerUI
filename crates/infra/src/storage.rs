use std::fs;
use std::path::Path;
use torrserver_core::{ExternalPluginDescriptor, ModuleRegistry};
use torrserver_platform::{probe_directory_writable, resolve_data_paths, DataPaths, LegacyPaths};

#[derive(Debug, Clone)]
pub struct StorageState {
    pub paths: DataPaths,
    pub read_only: bool,
    pub migrated_from_legacy: bool,
    pub warnings: Vec<String>,
}

pub fn bootstrap_storage(cli_data_dir: Option<&Path>) -> StorageState {
    let (paths, legacy) = resolve_data_paths(cli_data_dir);
    let mut warnings = Vec::new();
    let writable = probe_directory_writable(&paths.root);
    let mut migrated_from_legacy = false;

    if writable {
        for dir in paths.required_directories() {
            if let Err(err) = fs::create_dir_all(dir) {
                warnings.push(format!("Cannot create directory {}: {err}", dir.display()));
            }
        }
        let _ = fs::create_dir_all(&paths.webview2_dir);

        match migrate_legacy_layout(&paths, &legacy) {
            Ok(true) => migrated_from_legacy = true,
            Ok(false) => {}
            Err(err) => warnings.push(format!("Legacy migration warning: {err}")),
        }
    } else {
        warnings.push(format!(
            "Directory {} is not writable; running in Read-Only Fallback mode.",
            paths.root.display()
        ));
    }

    StorageState {
        paths,
        read_only: !writable,
        migrated_from_legacy,
        warnings,
    }
}

/// Migrates legacy `config.json` and `data/` directory into `UserData/` on first run.
fn migrate_legacy_layout(paths: &DataPaths, legacy: &LegacyPaths) -> std::io::Result<bool> {
    let mut migrated = false;

    if !paths.settings_json.exists() && legacy.legacy_config_json.is_file() {
        fs::copy(&legacy.legacy_config_json, &paths.settings_json)?;
        migrated = true;
    }

    if legacy.legacy_data_dir.is_dir() && !paths.app_data_db.exists() {
        copy_dir_non_destructive(&legacy.legacy_data_dir, &paths.torrserver_dir)?;
        migrated = true;
    }

    Ok(migrated)
}

fn copy_dir_non_destructive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_non_destructive(&src_path, &dst_path)?;
        } else if file_type.is_file() && !dst_path.exists() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

/// Scans `UserData/modules/` for external `.exe` plugins and registers them in `ModuleRegistry`.
pub fn scan_external_modules(modules_dir: &Path, registry: &mut ModuleRegistry) -> usize {
    let Ok(entries) = fs::read_dir(modules_dir) else {
        return 0;
    };
    let mut added = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_exe = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !is_exe {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("plugin")
            .to_string();
        registry.register(Box::new(ExternalPluginDescriptor {
            id: format!("ext_{}", stem.to_lowercase()),
            title: stem,
            version: "external".to_string(),
            executable_path: path,
            enabled: true,
        }));
        added += 1;
    }
    added
}
