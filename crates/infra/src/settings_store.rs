use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use thiserror::Error;
use torrserver_core::{
    validate_schema_version, AppSettings, SettingsVersionError, SETTINGS_SCHEMA_VERSION,
};

#[derive(Debug, Error)]
pub enum SettingsStoreError {
    #[error("I/O error accessing settings.json: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse/serialize error in settings.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Version(#[from] SettingsVersionError),
    #[error("Storage is in Read-Only mode; settings cannot be written to disk")]
    ReadOnly,
}

pub fn load_settings(path: &Path) -> Result<AppSettings, SettingsStoreError> {
    if !path.exists() {
        return Ok(AppSettings::default());
    }
    let content = fs::read_to_string(path)?;
    let raw: Value = serde_json::from_str(&content)?;

    if let Some(found) = raw.get("schema_version").and_then(Value::as_u64) {
        validate_schema_version(found as u32)?;
    }

    let mut settings: AppSettings = serde_json::from_value(raw)?;
    settings.schema_version = SETTINGS_SCHEMA_VERSION;
    settings.engine = settings.engine.normalized();
    Ok(settings)
}

/// Writes `settings.json` atomically via `.tmp` + `sync_all` + `rename`.
pub fn save_settings_atomic(
    path: &Path,
    settings: &AppSettings,
    read_only: bool,
) -> Result<(), SettingsStoreError> {
    if read_only {
        return Err(SettingsStoreError::ReadOnly);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(settings)?;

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
            return Err(SettingsStoreError::Io(first_err));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn atomic_save_and_reload_preserves_extra() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tsui_settings_test_{stamp}"));
        let path = dir.join("settings.json");

        let mut s = AppSettings::default();
        s.extra
            .insert("future_key".into(), Value::String("keep-me".into()));
        save_settings_atomic(&path, &s, false).expect("save settings");

        let reloaded = load_settings(&path).expect("reload settings");
        assert_eq!(
            reloaded.extra.get("future_key"),
            Some(&Value::String("keep-me".into()))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_downgrade_over_newer_schema() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tsui_schema_test_{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, r#"{"schema_version": 99}"#).unwrap();

        let res = load_settings(&path);
        assert!(matches!(res, Err(SettingsStoreError::Version(_))));
        let _ = fs::remove_dir_all(&dir);
    }
}
