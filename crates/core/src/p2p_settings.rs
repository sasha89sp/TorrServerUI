use serde::{Deserialize, Serialize};

use crate::updates::DEFAULT_UPDATE_REPO;

/// Settings for optional decentralized P2P community (`asrx-p2p`), default OFF (Eco-mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct P2pSettings {
    /// Master toggle: `false` by default (0 RAM/CPU overhead, `iroh` stopped).
    pub enabled: bool,
    /// Hide real IP in public `Group`/`Catalog` rooms by forcing `iroh` relay-only transport.
    pub relay_only: bool,
    /// GitHub `owner/repo` used to fetch signed `bootstrap.json` & M-of-N updates.
    pub bootstrap_repo: String,
    /// Custom community relay URLs (merged with signed `DynamicConfig`).
    pub custom_relays: Vec<String>,
    /// Default retention TTL (in days) for `Group` / geo rooms (default 90 days; DMs/Catalog = forever).
    pub group_ttl_days: u32,
    /// LRU attachment cache limit in GiB (default 5 GiB, enforced minimum 1 GiB).
    pub blobs_limit_gb: u32,
    /// Keep old messages containing `magnet:?` or P2P `FileTicket` links during retention cleanup.
    pub preserve_magnet_and_tickets: bool,
    /// Last daily SQLite `VACUUM` timestamp (Unix seconds).
    pub last_vacuum_at: i64,
    /// Optional typing indicator strictly inside small private/DM chats (<= 12 peers).
    pub typing_enabled: bool,
    /// Optional voice notes strictly inside small private/DM chats (<= 12 peers).
    pub voice_enabled: bool,
    /// Native OS notifications for incoming unmuted P2P messages when not viewing the room.
    pub os_notifications_enabled: bool,
    pub display_name: String,
    pub first_run_banner_dismissed: bool,
}

impl Default for P2pSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            relay_only: false,
            bootstrap_repo: DEFAULT_UPDATE_REPO.to_string(),
            custom_relays: Vec::new(),
            group_ttl_days: 90,
            blobs_limit_gb: 5,
            preserve_magnet_and_tickets: true,
            last_vacuum_at: 0,
            typing_enabled: true,
            voice_enabled: true,
            os_notifications_enabled: true,
            display_name: String::new(),
            first_run_banner_dismissed: false,
        }
    }
}

impl P2pSettings {
    pub fn normalized(mut self) -> Self {
        if self.bootstrap_repo.trim().is_empty() {
            self.bootstrap_repo = DEFAULT_UPDATE_REPO.to_string();
        }
        self.group_ttl_days = self.group_ttl_days.clamp(7, 3650);
        self.blobs_limit_gb = self.blobs_limit_gb.clamp(1, 500);
        self.custom_relays = self
            .custom_relays
            .into_iter()
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty())
            .collect();
        self
    }
}
