use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use thiserror::Error;
use crate::metadata_settings::MetadataSettings;
use crate::music::MusicSettings;
use crate::p2p_settings::P2pSettings;
use crate::playlists::{DownloadSettings, PlaylistSettings};
use crate::series_tracker::SeriesTrackerSettings;
pub use crate::settings_merge::{merge_settings, SettingsMergeResult};
use crate::settings_merge::generate_device_id;
use crate::sync::{WebDavSettings, WorkspaceSettings};
use crate::table_config::TableConfig;
use crate::ui_appearance::UiAppearanceSettings;
use crate::vpn::AmneziaSettings;

pub const SETTINGS_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SettingsVersionError {
    #[error("settings.json schema_version={found} is newer than supported version {supported}")]
    NewerSchema { found: u32, supported: u32 },
}

pub fn validate_schema_version(found: u32) -> Result<(), SettingsVersionError> {
    if found > SETTINGS_SCHEMA_VERSION {
        return Err(SettingsVersionError::NewerSchema {
            found,
            supported: SETTINGS_SCHEMA_VERSION,
        });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Dark,
    Light,
    Auto,
}

impl Default for ThemeMode {
    fn default() -> Self { Self::Dark }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ru,
    En,
}

impl Default for Language { fn default() -> Self { Self::Ru } }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarMode {
    Full,
    IconsOnly,
    Hidden,
}

impl Default for SidebarMode { fn default() -> Self { Self::Full } }

impl SidebarMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Full => Self::IconsOnly,
            Self::IconsOnly => Self::Hidden,
            Self::Hidden => Self::Full,
        }
    }

    pub fn as_index(self) -> i32 {
        match self {
            Self::Full => 0,
            Self::IconsOnly => 1,
            Self::Hidden => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::IconsOnly,
            2 => Self::Hidden,
            _ => Self::Full,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileStatusBarPos {
    Top,
    Bottom,
    Hidden,
}

impl Default for MobileStatusBarPos {
    fn default() -> Self {
        Self::Top
    }
}

impl MobileStatusBarPos {
    pub fn as_index(self) -> i32 {
        match self {
            Self::Top => 0,
            Self::Bottom => 1,
            Self::Hidden => 2,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::Bottom,
            2 => Self::Hidden,
            _ => Self::Top,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode {
    Local,
    Remote,
}

impl Default for EngineMode {
    fn default() -> Self {
        Self::Local
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutostartMode {
    Off,
    Shortcut,
    Registry,
}

impl Default for AutostartMode {
    fn default() -> Self {
        Self::Off
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretStoreMode {
    Dpapi,
    MasterPassword,
}

impl Default for SecretStoreMode {
    fn default() -> Self {
        Self::Dpapi
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            x: 120,
            y: 80,
            width: 1280,
            height: 800,
            maximized: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineSettings {
    pub mode: EngineMode,
    pub port: u16,
    pub remote_url: String,
    pub basic_auth_user: String,
    pub selected_release: String,
    pub custom_binary_path: String,
    pub cache_size_mb: u32,
    pub preload_pct: u8,
    pub readahead_pct: u8,
    pub connections_limit: u32,
    pub use_disk_cache: bool,
    pub ipv6: bool,
    pub dlna: bool,
    pub rutor_search: bool,
    pub keep_alive_on_exit: bool,
    /// Enable Go runtime memory optimizations (`GOGC=50`, dynamic `GOMEMLIMIT`) for local MatriX.
    pub low_memory_mode: bool,
    /// Periodic UDP swarm seeds/peers refresh interval in seconds (0 = disabled).
    pub seeds_refresh_interval_secs: u64,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            mode: EngineMode::Local,
            port: 8090,
            remote_url: "http://127.0.0.1:8090".to_string(),
            basic_auth_user: String::new(),
            selected_release: "auto".to_string(),
            custom_binary_path: String::new(),
            cache_size_mb: 128,
            preload_pct: 50,
            readahead_pct: 95,
            connections_limit: 25,
            use_disk_cache: false,
            ipv6: false,
            dlna: true,
            rutor_search: false,
            keep_alive_on_exit: false,
            low_memory_mode: true,
            seeds_refresh_interval_secs: 60,
        }
    }
}

impl EngineSettings {
    pub fn normalized(mut self) -> Self {
        if self.cache_size_mb < 16 {
            self.cache_size_mb = 16;
        }
        if self.connections_limit < 5 {
            self.connections_limit = 5;
        }
        self.preload_pct = self.preload_pct.min(100);
        self.readahead_pct = self.readahead_pct.min(100);
        if self.seeds_refresh_interval_secs > 0 {
            self.seeds_refresh_interval_secs = self.seeds_refresh_interval_secs.clamp(5, 86400);
        }
        self
    }

    /// Computes a safe Go `GOMEMLIMIT` (in MiB) for the local TorrServer MatriX process.
    /// Accounts for RAM cache size (2x overhead + headroom) and MatriX's optional built-in
    /// RuTor in-memory index (+640 MiB when enabled) to avoid GC thrashing.
    pub fn go_memory_limit_mb(&self) -> u32 {
        let base = if self.use_disk_cache {
            192
        } else {
            self.cache_size_mb
                .saturating_mul(2)
                .saturating_add(128)
                .max(256)
        };
        if self.rutor_search {
            base.saturating_add(640)
        } else {
            base
        }
    }

    pub fn effective_base_url(&self) -> String {
        match self.mode {
            EngineMode::Local => format!("http://127.0.0.1:{}", self.port),
            EngineMode::Remote => self.remote_url.trim().trim_end_matches('/').to_string(),
        }
    }
}

fn default_use_embedded_player() -> bool {
    true
}

fn default_player_render_mode() -> String {
    "auto".to_string()
}

fn default_auto_hide_osd_secs() -> u32 {
    3
}

fn default_volume_boost_max() -> u32 {
    150
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerSettings {
    #[serde(default = "default_use_embedded_player")]
    pub use_embedded_player: bool,
    #[serde(default = "default_player_render_mode")]
    pub render_mode: String,
    #[serde(default = "default_use_embedded_player")]
    pub remember_position: bool,
    #[serde(default = "default_auto_hide_osd_secs")]
    pub auto_hide_osd_secs: u32,
    #[serde(default = "default_volume_boost_max")]
    pub volume_boost_max: u32,
    pub selected_player: String,
    pub custom_exe_path: String,
    pub custom_args: String,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            use_embedded_player: true,
            render_mode: "auto".to_string(),
            remember_position: true,
            auto_hide_osd_secs: 3,
            volume_boost_max: 150,
            selected_player: String::new(),
            custom_exe_path: String::new(),
            custom_args: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchSettings {
    pub rutor_url: String,
    pub rutracker_url: String,
    pub jacred_url: String,
    pub rutracker_proxy: String,
    pub enable_rutor: bool,
    pub enable_rutracker: bool,
    pub enable_jacred: bool,
    pub show_search_inspector: bool,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            rutor_url: "https://rutor.info".to_string(),
            rutracker_url: "https://rutracker.org".to_string(),
            jacred_url: "auto".to_string(),
            rutracker_proxy: String::new(),
            enable_rutor: true,
            enable_rutracker: true,
            enable_jacred: true,
            show_search_inspector: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkOpenMode {
    DefaultBrowser,
    InApp,
}

impl Default for LinkOpenMode {
    fn default() -> Self {
        Self::DefaultBrowser
    }
}

impl LinkOpenMode {
    pub fn as_index(self) -> i32 {
        match self {
            Self::DefaultBrowser => 0,
            Self::InApp => 1,
        }
    }

    pub fn from_index(idx: i32) -> Self {
        match idx {
            1 => Self::InApp,
            _ => Self::DefaultBrowser,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub revision: u64,
    pub device_id: String,
    pub updated_at: i64,
    pub theme: ThemeMode,
    pub use_system_accent: bool,
    pub accent_color: String,
    pub language: Language,
    pub custom_title_mode: u8,
    pub link_open_mode: LinkOpenMode,
    pub simple_mode: bool,
    pub sidebar_mode: SidebarMode,
    pub mobile_hide_bottom_nav: bool,
    pub mobile_status_bar_pos: MobileStatusBarPos,
    pub minimize_to_tray_on_start: bool,
    pub minimize_to_tray_on_close: bool,
    #[serde(default = "default_use_embedded_player")]
    pub webview_sleep_on_minimize: bool,
    pub autostart_mode: AutostartMode,
    pub high_priority_mode: bool,
    pub clipboard_monitor: bool,
    pub secret_store_mode: SecretStoreMode,
    pub window: WindowGeometry,
    pub engine: EngineSettings,
    pub player: PlayerSettings,
    pub search: SearchSettings,
    pub webdav: WebDavSettings,
    pub workspace: WorkspaceSettings,
    pub amnezia: AmneziaSettings,
    pub playlists: PlaylistSettings,
    pub downloads: DownloadSettings,
    pub music: MusicSettings,
    pub metadata: MetadataSettings,
    pub series_tracker: SeriesTrackerSettings,
    pub p2p: P2pSettings,
    pub ui: UiAppearanceSettings,
    pub table_config: TableConfig,
    pub update_repo: String,
    pub update_include_prereleases: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            revision: 1,
            device_id: generate_device_id(),
            updated_at: Utc::now().timestamp(),
            theme: ThemeMode::Dark,
            use_system_accent: false,
            accent_color: "#4CC2FF".to_string(),
            language: Language::Ru,
            custom_title_mode: 0,
            link_open_mode: LinkOpenMode::DefaultBrowser,
            simple_mode: cfg!(target_os = "macos"),
            sidebar_mode: SidebarMode::Full,
            mobile_hide_bottom_nav: false,
            mobile_status_bar_pos: MobileStatusBarPos::Top,
            minimize_to_tray_on_start: false,
            minimize_to_tray_on_close: true,
            webview_sleep_on_minimize: true,
            autostart_mode: AutostartMode::Off,
            high_priority_mode: false,
            clipboard_monitor: true,
            secret_store_mode: SecretStoreMode::Dpapi,
            window: WindowGeometry::default(),
            engine: EngineSettings::default(),
            player: PlayerSettings::default(),
            search: SearchSettings::default(),
            webdav: WebDavSettings::default(),
            workspace: WorkspaceSettings::default(),
            amnezia: AmneziaSettings::default(),
            playlists: PlaylistSettings::default(),
            downloads: DownloadSettings::default(),
            music: MusicSettings::default(),
            metadata: MetadataSettings::default(),
            series_tracker: SeriesTrackerSettings::default(),
            p2p: P2pSettings::default(),
            ui: UiAppearanceSettings::default(),
            table_config: TableConfig::default(),
            update_repo: "sasha89sp/TorrServerUI".to_string(),
            update_include_prereleases: None,
            extra: BTreeMap::new(),
        }
    }
}

impl AppSettings {
    pub fn bump_revision(&mut self) {
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        self.revision = self.revision.saturating_add(1);
        self.updated_at = Utc::now().timestamp();
        self.engine = self.engine.clone().normalized();
        self.ui = self.ui.clone().normalized();
        self.table_config = self.table_config.clone().normalized();
    }

    pub fn effective_app_title(&self) -> &'static str {
        match self.custom_title_mode {
            1 => "Special for Elena Vasilievna Е.",
            2 => "Special for Masha",
            _ => "AsrX",
        }
    }

    pub fn has_custom_heart(&self) -> bool { matches!(self.custom_title_mode, 1 | 2) }
}
#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
