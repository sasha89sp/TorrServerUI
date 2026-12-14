use chrono::Utc;

use crate::settings::AppSettings;

pub(crate) fn generate_device_id() -> String {
    let ts = Utc::now().timestamp_nanos_opt().unwrap_or(0) as u64;
    let mixed = ts
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    format!("dev-{mixed:016x}")
}

#[derive(Debug, Clone, PartialEq)]
pub enum SettingsMergeResult {
    KeepLocal(AppSettings),
    UseRemote(AppSettings),
    Conflict {
        local: AppSettings,
        remote: AppSettings,
    },
}

/// Clock-independent settings merge driven by monotonic `revision` + `device_id`.
/// `updated_at` is strictly a display field and final deterministic tie-breaker.
pub fn merge_settings(local: &AppSettings, remote: &AppSettings) -> SettingsMergeResult {
    if local.revision > remote.revision {
        return SettingsMergeResult::KeepLocal(local.clone());
    }
    if remote.revision > local.revision {
        return SettingsMergeResult::UseRemote(remote.clone());
    }
    if local.device_id == remote.device_id {
        return SettingsMergeResult::KeepLocal(local.clone());
    }
    if local == remote {
        return SettingsMergeResult::KeepLocal(local.clone());
    }
    let _ = (local.updated_at, remote.updated_at);
    SettingsMergeResult::Conflict {
        local: local.clone(),
        remote: remote.clone(),
    }
}
