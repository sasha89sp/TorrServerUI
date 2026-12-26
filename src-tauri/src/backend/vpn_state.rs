//! Extended Tauri v2 VPN settings wrapper (without modifying frozen `crates/core`):
//! - Per-profile enable/disable state (`disabled_config_ids`)
//! - Configurable multi-profile auto-failover (`auto_failover`)
//! - Persisted last working profile & WinProxy state across restarts.

use std::path::Path;

use serde::{Deserialize, Serialize};
use torrserver_core::vpn::{AmneziaConfigEntry, AmneziaSettings};

use crate::backend::settings_modules::{load_section, save_section};

pub const VPN_SETTINGS_FILE: &str = "amnezia_settings.json";
pub const VPN_SETTINGS_KEY: &str = "amnezia";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TauriVpnSettings {
    #[serde(flatten)]
    pub base: AmneziaSettings,
    /// IDs of profiles disabled by user (kept in list, skipped during start/failover).
    pub disabled_config_ids: Vec<String>,
    /// Automatically switch to the next enabled profile in priority order when active drops/fails.
    pub auto_failover: bool,
    /// Last profile ID that connected cleanly, restored across restarts.
    pub last_working_config_id: String,
    /// Remembered Windows/OS system proxy toggle state across restarts.
    pub sys_proxy_enabled: bool,
    /// YouTube audio routing mode for Hum & LibreGet: `auto` | `direct` | `vpn_only`.
    #[serde(default = "default_youtube_route_mode")]
    pub youtube_route_mode: String,
}

fn default_youtube_route_mode() -> String {
    "auto".to_string()
}

impl Default for TauriVpnSettings {
    fn default() -> Self {
        Self {
            base: AmneziaSettings::default(),
            disabled_config_ids: Vec::new(),
            auto_failover: true,
            last_working_config_id: String::new(),
            sys_proxy_enabled: false,
            youtube_route_mode: default_youtube_route_mode(),
        }
    }
}

pub fn normalize_tauri_vpn_settings(mut cfg: TauriVpnSettings) -> TauriVpnSettings {
    cfg.youtube_route_mode = crate::backend::youtube_route::normalize_youtube_route_mode(&cfg.youtube_route_mode);
    if cfg.base.local_socks_port < 1024 {
        cfg.base.local_socks_port = 10808;
    }
    if cfg.base.tor.local_socks_port < 1024 {
        cfg.base.tor.local_socks_port = 10809;
    }
    if cfg.base.sys_proxy_port < 1024 {
        cfg.base.sys_proxy_port = 10810;
    }
    // Keep only existing profile IDs in disabled_config_ids and deduplicate.
    let valid_ids: Vec<String> = cfg.base.configs_meta.iter().map(|m| m.id.clone()).collect();
    let mut deduped = Vec::new();
    for id in &cfg.disabled_config_ids {
        if valid_ids.iter().any(|v| v == id) && !deduped.contains(id) {
            deduped.push(id.clone());
        }
    }
    cfg.disabled_config_ids = deduped;

    // Normalize priority sequence 1..=N in configs_meta.
    for (idx, meta) in cfg.base.configs_meta.iter_mut().enumerate() {
        meta.priority = (idx as u8).saturating_add(1);
    }

    if !cfg.base.active_config_id.is_empty() && !is_profile_enabled(&cfg, &cfg.base.active_config_id) {
        cfg.base.active_config_id = cfg
            .base
            .configs_meta
            .iter()
            .find(|m| is_profile_enabled(&cfg, &m.id))
            .map(|m| m.id.clone())
            .unwrap_or_default();
    }
    cfg
}

pub fn load_tauri_vpn_settings(userdata_dir: &Path) -> TauriVpnSettings {
    let loaded: TauriVpnSettings = load_section(userdata_dir, VPN_SETTINGS_FILE, VPN_SETTINGS_KEY);
    normalize_tauri_vpn_settings(loaded)
}

pub fn save_tauri_vpn_settings(
    userdata_dir: &Path,
    cfg: &TauriVpnSettings,
) -> Result<TauriVpnSettings, String> {
    let normalized = normalize_tauri_vpn_settings(cfg.clone());
    save_section(userdata_dir, VPN_SETTINGS_FILE, VPN_SETTINGS_KEY, &normalized)?;
    Ok(normalized)
}

pub fn is_profile_enabled(cfg: &TauriVpnSettings, profile_id: &str) -> bool {
    !cfg.disabled_config_ids.iter().any(|d| d == profile_id)
}

/// Returns enabled VPN entries ordered by:
/// 1) preferred active/last working profile (if enabled)
/// 2) remaining enabled profiles ordered by `configs_meta` / `priority`.
pub fn ordered_enabled_entries(
    cfg: &TauriVpnSettings,
    entries: &[AmneziaConfigEntry],
) -> Vec<AmneziaConfigEntry> {
    let mut ordered_by_meta: Vec<AmneziaConfigEntry> = Vec::new();
    for meta in &cfg.base.configs_meta {
        if !is_profile_enabled(cfg, &meta.id) {
            continue;
        }
        if let Some(entry) = entries.iter().find(|e| e.id == meta.id) {
            ordered_by_meta.push(entry.clone());
        }
    }
    for entry in entries {
        if is_profile_enabled(cfg, &entry.id)
            && !ordered_by_meta.iter().any(|x| x.id == entry.id)
        {
            ordered_by_meta.push(entry.clone());
        }
    }

    let preferred_id = if !cfg.base.active_config_id.trim().is_empty()
        && ordered_by_meta.iter().any(|e| e.id == cfg.base.active_config_id)
    {
        Some(cfg.base.active_config_id.as_str())
    } else if !cfg.last_working_config_id.trim().is_empty()
        && ordered_by_meta.iter().any(|e| e.id == cfg.last_working_config_id)
    {
        Some(cfg.last_working_config_id.as_str())
    } else {
        None
    };

    if let Some(pref) = preferred_id {
        if let Some(pos) = ordered_by_meta.iter().position(|e| e.id == pref) {
            let chosen = ordered_by_meta.remove(pos);
            ordered_by_meta.insert(0, chosen);
        }
    }
    ordered_by_meta
}
