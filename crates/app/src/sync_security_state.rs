use std::path::PathBuf;
use std::sync::Mutex;
use torrserver_core::{SecretBundle, SecretStoreMode};

#[derive(Debug, Clone)]
pub struct PendingDbConflict {
    pub cloud_snapshot_path: PathBuf,
    pub cloud_sha256: String,
    #[allow(dead_code)]
    pub local_sha256: String,
    #[allow(dead_code)]
    pub cloud_device_id: String,
}

pub struct SyncSecurityContext {
    pub mode: Mutex<SecretStoreMode>,
    pub unlocked: Mutex<bool>,
    pub master_unlock_required: Mutex<bool>,
    pub master_password: Mutex<Option<String>>,
    pub secrets: Mutex<SecretBundle>,
    pub webdav_status_label: Mutex<String>,
    pub pending_conflict: Mutex<Option<PendingDbConflict>>,
}

impl SyncSecurityContext {
    pub fn new(
        mode: SecretStoreMode,
        unlocked: bool,
        master_unlock_required: bool,
        secrets: SecretBundle,
        webdav_enabled: bool,
    ) -> Self {
        let wd_label = if webdav_enabled {
            "WebDAV: Ready".to_string()
        } else {
            "WebDAV: Off".to_string()
        };
        Self {
            mode: Mutex::new(mode),
            unlocked: Mutex::new(unlocked),
            master_unlock_required: Mutex::new(master_unlock_required),
            master_password: Mutex::new(None),
            secrets: Mutex::new(secrets),
            webdav_status_label: Mutex::new(wd_label),
            pending_conflict: Mutex::new(None),
        }
    }

    pub fn snapshot_secrets(&self) -> SecretBundle {
        self.secrets
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn current_mode(&self) -> SecretStoreMode {
        self.mode
            .lock()
            .map(|g| *g)
            .unwrap_or(SecretStoreMode::Dpapi)
    }

    pub fn is_unlocked(&self) -> bool {
        self.unlocked.lock().map(|g| *g).unwrap_or(false)
    }

    pub fn is_master_unlock_required(&self) -> bool {
        self.master_unlock_required
            .lock()
            .map(|g| *g)
            .unwrap_or(false)
    }

    pub fn status_summary(&self) -> String {
        let mode = self.current_mode();
        let unlocked = self.is_unlocked();
        match (mode, unlocked) {
            (SecretStoreMode::Dpapi, true) => "DPAPI Unlocked".to_string(),
            (SecretStoreMode::Dpapi, false) => "DPAPI Unavailable".to_string(),
            (SecretStoreMode::MasterPassword, true) => "Master Password Unlocked".to_string(),
            (SecretStoreMode::MasterPassword, false) => "Locked (Enter Master Password)".to_string(),
        }
    }

    pub fn webdav_status(&self) -> String {
        self.webdav_status_label
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "WebDAV: Off".to_string())
    }
}
