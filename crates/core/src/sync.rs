use serde::{Deserialize, Serialize};
use crate::models::WorkspacePreset;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebDavProvider {
    Yandex,
    MailRu,
    Custom,
}

impl Default for WebDavProvider {
    fn default() -> Self {
        Self::Yandex
    }
}

impl WebDavProvider {
    pub fn default_endpoint(self) -> &'static str {
        match self {
            Self::Yandex => "https://webdav.yandex.ru",
            Self::MailRu => "https://webdav.cloud.mail.ru",
            Self::Custom => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Yandex => "Yandex Disk",
            Self::MailRu => "Mail.ru Cloud",
            Self::Custom => "Custom WebDAV",
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Yandex => 0,
            Self::MailRu => 1,
            Self::Custom => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::MailRu,
            2 => Self::Custom,
            _ => Self::Yandex,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupSchedule {
    Off,
    Daily,
    Every3Days,
    Weekly,
}

impl Default for BackupSchedule {
    fn default() -> Self {
        Self::Off
    }
}

impl BackupSchedule {
    pub fn interval_secs(self) -> Option<i64> {
        match self {
            Self::Off => None,
            Self::Daily => Some(24 * 60 * 60),
            Self::Every3Days => Some(3 * 24 * 60 * 60),
            Self::Weekly => Some(7 * 24 * 60 * 60),
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::Daily => 1,
            Self::Every3Days => 2,
            Self::Weekly => 3,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Daily,
            2 => Self::Every3Days,
            3 => Self::Weekly,
            _ => Self::Off,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebDavSettings {
    pub enabled: bool,
    pub provider: WebDavProvider,
    pub custom_url: String,
    pub remote_folder: String,
    pub username: String,
    pub backup_schedule: BackupSchedule,
    pub backup_include_secrets: bool,
    pub backup_include_github_source: bool,
    pub source_backup_unlocked: bool,
    pub last_sync_at: i64,
    pub last_backup_at: i64,
    pub last_synced_db_hash: String,
}

impl Default for WebDavSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: WebDavProvider::Yandex,
            custom_url: String::new(),
            remote_folder: "TorrServerUI".to_string(),
            username: String::new(),
            backup_schedule: BackupSchedule::Off,
            backup_include_secrets: false,
            backup_include_github_source: false,
            source_backup_unlocked: false,
            last_sync_at: 0,
            last_backup_at: 0,
            last_synced_db_hash: String::new(),
        }
    }
}

impl WebDavSettings {
    pub fn effective_base_url(&self) -> String {
        let base = match self.provider {
            WebDavProvider::Custom => self.custom_url.trim(),
            other => other.default_endpoint(),
        };
        base.trim_end_matches('/').to_string()
    }

    pub fn sanitized_folder(&self) -> String {
        let cleaned: String = self
            .remote_folder
            .trim()
            .trim_matches('/')
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
            .collect();
        if cleaned.is_empty() || cleaned.contains("..") {
            "TorrServerUI".to_string()
        } else {
            cleaned
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceSettings {
    pub active_preset_id: String,
    /// 1 = 1/3 focused (single view), 2 = 2/3 split, 3 = 3/3 full studio
    pub layout_slots: u8,
    pub module_order: Vec<String>,
    pub hidden_modules: Vec<String>,
    pub slot2_tab: i32,
    pub slot3_tab: i32,
}

impl Default for WorkspaceSettings {
    fn default() -> Self {
        Self {
            active_preset_id: "preset-focus".to_string(),
            layout_slots: 1,
            module_order: default_module_order(),
            hidden_modules: Vec::new(),
            slot2_tab: 1,
            slot3_tab: 2,
        }
    }
}

pub fn default_module_order() -> Vec<String> {
    vec![
        "torrents".to_string(),
        "search".to_string(),
        "downloads".to_string(),
        "music".to_string(),
        "community".to_string(),
        "history".to_string(),
        "workspace".to_string(),
        "diagnostics".to_string(),
        "settings".to_string(),
        "about".to_string(),
    ]
}

fn default_slot2_tab() -> i32 {
    1
}

fn default_slot3_tab() -> i32 {
    2
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLayoutPayload {
    pub layout_slots: u8,
    pub module_order: Vec<String>,
    #[serde(default)]
    pub hidden_modules: Vec<String>,
    #[serde(default = "default_slot2_tab")]
    pub slot2_tab: i32,
    #[serde(default = "default_slot3_tab")]
    pub slot3_tab: i32,
}

pub fn default_workspace_presets(now: i64) -> Vec<WorkspacePreset> {
    let make = |id: &str, name: &str, slots: u8, slot2: i32, slot3: i32| {
        let payload = WorkspaceLayoutPayload {
            layout_slots: slots,
            module_order: default_module_order(),
            hidden_modules: Vec::new(),
            slot2_tab: slot2,
            slot3_tab: slot3,
        };
        WorkspacePreset {
            id: id.to_string(),
            name: name.to_string(),
            layout_json: serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string()),
            revision: 1,
            updated_at: now,
        }
    };
    vec![
        make("preset-focus", "Focus (1/3)", 1, 1, 2),
        make("preset-studio", "Split (2/3)", 2, 1, 2),
        make("preset-full", "Full Deck (3/3)", 3, 1, 2),
    ]
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SecretBundle {
    pub engine_auth_pass: String,
    pub kinopoisk_api_key: String,
    pub tmdb_api_key: String,
    pub rutracker_cookie: String,
    pub jacred_api_key: String,
    pub webdav_password: String,
    pub amnezia_configs_json: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbConflictResolution {
    KeepLocal,
    UseCloud,
    BackupAndUseCloud,
}

/// Compares semantic versions (`v1.0.0`, `v1.4.0-rc-9`, `v1.4.0-rc-10`) returning true if `latest` is strictly newer.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let parse = |raw: &str| -> (u64, u64, u64, bool, u64) {
        let cleaned = raw.trim().trim_start_matches(['v', 'V']);
        let mut split = cleaned.splitn(2, '-');
        let core = split.next().unwrap_or(cleaned);
        let suffix = split.next().unwrap_or("").trim();
        let mut parts = core.split('.');
        let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        if suffix.is_empty() {
            return (major, minor, patch, true, 0);
        }
        let lower = suffix.to_ascii_lowercase();
        let rc_num = lower
            .strip_prefix("rc")
            .map(|rest| rest.trim_start_matches(['-', '.']))
            .and_then(|digits| digits.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        (major, minor, patch, false, rc_num)
    };
    parse(latest) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags_correctly() {
        assert!(is_newer_version("v0.5.0", "v1.0.0"));
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(!is_newer_version("v1.0.0", "v1.0.0"));
        assert!(!is_newer_version("v1.2.0", "v1.1.9"));
        assert!(is_newer_version("v1.4.0-rc-9", "v1.4.0-rc-10"));
        assert!(!is_newer_version("v1.4.0-rc-10", "v1.4.0-rc-9"));
        assert!(is_newer_version("v1.4.0-rc-10", "v1.4.0"));
        assert!(!is_newer_version("v1.4.0", "v1.4.0-rc-11"));
        assert!(is_newer_version("v1.4.0", "v1.4.1-rc-1"));
    }

    #[test]
    fn sanitizes_webdav_folder_against_traversal() {
        let mut cfg = WebDavSettings::default();
        cfg.remote_folder = "../escape/dir".to_string();
        assert_eq!(cfg.sanitized_folder(), "TorrServerUI");
        cfg.remote_folder = "/MyBackup/TSUI/".to_string();
        assert_eq!(cfg.sanitized_folder(), "MyBackup/TSUI");
    }
}
