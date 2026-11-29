use chrono::Utc;
use serde::{Deserialize, Serialize};
use crate::models::DiagnosticEvent;
use crate::torrents_logic::format_bytes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelfCheckStatus {
    Ok,
    Warn,
    Fail,
}

impl SelfCheckStatus {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfCheckItem {
    pub id: String,
    pub title: String,
    pub status: SelfCheckStatus,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfilerSample {
    pub timestamp: String,
    pub cpu_percent: f32,
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    pub handle_count: u32,
    pub gdi_objects: u32,
    pub user_objects: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashLogStatus {
    pub exists: bool,
    pub size_bytes: u64,
    pub modified_label: String,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub notes: String,
}

pub struct DiagnosticSnapshotInput<'a> {
    pub app_version: &'a str,
    pub os_summary: &'a str,
    pub data_dir: &'a str,
    pub read_only: bool,
    pub engine_mode: &'a str,
    pub engine_endpoint: &'a str,
    pub engine_online: bool,
    pub engine_version: &'a str,
    pub torrents_count: usize,
    pub webdav_status: &'a str,
    pub secret_store_status: &'a str,
    pub checks: &'a [SelfCheckItem],
    pub profiler: &'a ProfilerSample,
    pub crash: &'a CrashLogStatus,
    pub logs: &'a [DiagnosticEvent],
}

/// Builds a secret-free Markdown diagnostic report ready to paste into an AI assistant or GitHub issue.
pub fn build_ai_markdown_snapshot(input: &DiagnosticSnapshotInput<'_>) -> String {
    let now = Utc::now().format("%Y-%m-%d %H:%M:%S UTC");
    let mut md = String::with_capacity(2048);
    md.push_str("# TorrServerUI Diagnostic Snapshot\n\n");
    md.push_str(&format!("- **Generated:** {now}\n"));
    md.push_str(&format!("- **App Version:** {}\n", input.app_version));
    md.push_str(&format!("- **OS / Arch:** {}\n", input.os_summary));
    md.push_str(&format!(
        "- **Storage:** `{}` (read_only={})\n",
        input.data_dir, input.read_only
    ));
    md.push_str(&format!(
        "- **TorrServer:** mode={}, endpoint=`{}`, online={}, version=`{}`, torrents={}\n",
        input.engine_mode,
        input.engine_endpoint,
        input.engine_online,
        input.engine_version,
        input.torrents_count
    ));
    md.push_str(&format!("- **SecretStore:** {}\n", input.secret_store_status));
    md.push_str(&format!("- **WebDAV:** {}\n", input.webdav_status));
    md.push_str(&format!(
        "- **crash.log:** {}\n\n",
        if input.crash.exists {
            format!(
                "PRESENT ({}, {})",
                format_bytes(input.crash.size_bytes),
                input.crash.modified_label
            )
        } else {
            "none".to_string()
        }
    ));

    md.push_str("## Self-Check Results\n");
    for item in input.checks {
        md.push_str(&format!(
            "- **[{}]** {}: {}\n",
            item.status.code(),
            item.title,
            item.detail
        ));
    }

    md.push_str("\n## Live Profiler Telemetry\n");
    md.push_str(&format!(
        "- **CPU:** {:.1}%\n- **Working Set:** {}\n- **Private Bytes:** {}\n- **Handles:** {}\n- **GDI Objects:** {}\n- **USER Objects:** {}\n",
        input.profiler.cpu_percent,
        format_bytes(input.profiler.working_set_bytes),
        format_bytes(input.profiler.private_bytes),
        input.profiler.handle_count,
        input.profiler.gdi_objects,
        input.profiler.user_objects
    ));

    md.push_str("\n## Recent Logs (last 40 events, secrets excluded)\n```text\n");
    let start = input.logs.len().saturating_sub(40);
    for ev in &input.logs[start..] {
        md.push_str(&format!(
            "{} [{}] {}\n",
            ev.timestamp,
            ev.level.as_str(),
            ev.message
        ));
    }
    md.push_str("```\n");
    md
}

pub fn filter_diagnostic_logs(
    logs: &[DiagnosticEvent],
    level_filter: i32,
    query: &str,
) -> Vec<DiagnosticEvent> {
    let q = query.trim().to_lowercase();
    logs.iter()
        .filter(|ev| {
            let level_ok = match level_filter {
                1 => ev.level.as_str() == "INFO",
                2 => ev.level.as_str() == "WARN",
                3 => ev.level.as_str() == "ERROR",
                _ => true,
            };
            if !level_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            ev.message.to_lowercase().contains(&q)
                || ev.timestamp.to_lowercase().contains(&q)
                || ev.level.as_str().to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LogLevel;

    #[test]
    fn builds_markdown_snapshot_and_filters_logs() {
        let checks = vec![SelfCheckItem {
            id: "storage".into(),
            title: "Portable Storage".into(),
            status: SelfCheckStatus::Ok,
            detail: "Writable WAL".into(),
        }];
        let logs = vec![
            DiagnosticEvent {
                timestamp: "12:00:00".into(),
                level: LogLevel::Info,
                message: "Started".into(),
            },
            DiagnosticEvent {
                timestamp: "12:00:05".into(),
                level: LogLevel::Error,
                message: "WebDAV timeout".into(),
            },
        ];
        let snap = build_ai_markdown_snapshot(&DiagnosticSnapshotInput {
            app_version: "v1.0.0",
            os_summary: "windows-x86_64",
            data_dir: "UserData",
            read_only: false,
            engine_mode: "local",
            engine_endpoint: "http://127.0.0.1:8090",
            engine_online: true,
            engine_version: "MatriX.135",
            torrents_count: 3,
            webdav_status: "OK",
            secret_store_status: "DPAPI unlocked",
            checks: &checks,
            profiler: &ProfilerSample::default(),
            crash: &CrashLogStatus::default(),
            logs: &logs,
        });
        assert!(snap.contains("# TorrServerUI Diagnostic Snapshot"));
        assert!(snap.contains("[OK]"));
        assert_eq!(filter_diagnostic_logs(&logs, 3, "webdav").len(), 1);
    }
}
