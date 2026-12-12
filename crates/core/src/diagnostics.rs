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
    #[serde(default)]
    pub matrix_rss_bytes: u64,
    pub handle_count: u32,
    pub gdi_objects: u32,
    pub user_objects: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlowOpRecord {
    pub timestamp: String,
    pub operation: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BottleneckLevel {
    Ok,
    Warn,
    Critical,
}

impl BottleneckLevel {
    pub fn as_i32(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Warn => 1,
            Self::Critical => 2,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Critical => "CRIT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BottleneckReport {
    pub level: BottleneckLevel,
    pub summary: String,
    pub findings: Vec<String>,
    pub advice: Vec<String>,
    pub peak_cpu_pct: f32,
    pub peak_ui_ram_bytes: u64,
    pub peak_matrix_ram_bytes: u64,
    pub slow_ops_count: usize,
}

impl BottleneckReport {
    pub fn format_multiline(&self, slow_ops: &[SlowOpRecord]) -> String {
        let mut out = String::with_capacity(512);
        out.push_str(&format!("[{}] {}\n", self.level.code(), self.summary));
        out.push_str(&format!(
            "Пики за сессию: CPU {:.1}%  •  UI RAM {}  •  MatriX RAM {}  •  Операции >100 мс: {}\n",
            self.peak_cpu_pct,
            format_bytes(self.peak_ui_ram_bytes),
            if self.peak_matrix_ram_bytes > 0 {
                format_bytes(self.peak_matrix_ram_bytes)
            } else {
                "н/д".to_string()
            },
            self.slow_ops_count
        ));
        if !self.findings.is_empty() {
            out.push_str("\nНаблюдения:\n");
            for f in &self.findings {
                out.push_str(&format!("• {f}\n"));
            }
        }
        if !self.advice.is_empty() {
            out.push_str("\nРекомендации:\n");
            for a in &self.advice {
                out.push_str(&format!("→ {a}\n"));
            }
        }
        if !slow_ops.is_empty() {
            out.push_str("\nПоследние медленные операции (>100 мс):\n");
            for op in slow_ops.iter().take(6) {
                out.push_str(&format!(
                    "  {}  {} — {} мс\n",
                    op.timestamp, op.operation, op.duration_ms
                ));
            }
        }
        out.trim_end().to_string()
    }
}

/// Evaluates current + peak telemetry and slow operations (>100ms) into an actionable report.
pub fn analyze_bottlenecks(
    sample: &ProfilerSample,
    peak_cpu_pct: f32,
    peak_ui_ram_bytes: u64,
    peak_matrix_ram_bytes: u64,
    slow_ops: &[SlowOpRecord],
    torrents_count: usize,
) -> BottleneckReport {
    const MB: u64 = 1024 * 1024;
    let mut level = BottleneckLevel::Ok;
    let mut findings = Vec::new();
    let mut advice = Vec::new();
    let mut escalate = |next: BottleneckLevel| {
        if next.as_i32() > level.as_i32() {
            level = next;
        }
    };

    if sample.cpu_percent >= 25.0 {
        escalate(BottleneckLevel::Critical);
        findings.push(format!("Высокая нагрузка CPU: {:.1}%", sample.cpu_percent));
        advice.push("Проверьте активные раздачи/поиск или увеличьте интервал сидов в Настройках → Движок.".into());
    } else if sample.cpu_percent >= 10.0 {
        escalate(BottleneckLevel::Warn);
        findings.push(format!("Повышенный CPU: {:.1}%", sample.cpu_percent));
    }

    if sample.working_set_bytes >= 500 * MB {
        escalate(BottleneckLevel::Critical);
        findings.push(format!(
            "Повышенное ОЗУ интерфейса (UI RAM): {}",
            format_bytes(sample.working_set_bytes)
        ));
        advice.push("Включите режим предзагрузки постеров «Только выбранный» в Настройках → Метаданные.".into());
    } else if sample.working_set_bytes >= 300 * MB {
        escalate(BottleneckLevel::Warn);
        findings.push(format!(
            "Умеренно высокое UI RAM: {}",
            format_bytes(sample.working_set_bytes)
        ));
    }

    if sample.matrix_rss_bytes >= 900 * MB {
        escalate(BottleneckLevel::Critical);
        findings.push(format!(
            "Высокое ОЗУ движка MatriX: {}",
            format_bytes(sample.matrix_rss_bytes)
        ));
        advice.push("Включите «Экономия RAM (64 МБ)» и отключите встроенную базу RuTor в Настройках → Движок.".into());
    } else if sample.matrix_rss_bytes >= 500 * MB {
        escalate(BottleneckLevel::Warn);
        findings.push(format!(
            "MatriX занимает {}",
            format_bytes(sample.matrix_rss_bytes)
        ));
        advice.push("При просмотре 4K-фильмов это нормально; для экономии ОЗУ нажмите «Экономия RAM (64 МБ)».".into());
    }

    if sample.handle_count >= 4000 {
        escalate(BottleneckLevel::Critical);
        findings.push(format!("Много системных дескрипторов (Handles): {}", sample.handle_count));
        advice.push("Перезапустите TorrServerUI и движок MatriX для освобождения сокетов.".into());
    } else if sample.handle_count >= 2000 {
        escalate(BottleneckLevel::Warn);
        findings.push(format!("Повышенное число Handles: {}", sample.handle_count));
    }

    if sample.gdi_objects >= 1000 || sample.user_objects >= 1000 {
        escalate(BottleneckLevel::Critical);
        findings.push(format!(
            "Рост графических объектов: GDI={}, USER={}",
            sample.gdi_objects, sample.user_objects
        ));
    } else if sample.gdi_objects >= 500 || sample.user_objects >= 500 {
        escalate(BottleneckLevel::Warn);
        findings.push(format!(
            "Повышенные GDI/USER: GDI={}, USER={}",
            sample.gdi_objects, sample.user_objects
        ));
    }

    let max_slow = slow_ops.iter().map(|s| s.duration_ms).max().unwrap_or(0);
    if max_slow >= 1500 || slow_ops.len() >= 10 {
        escalate(BottleneckLevel::Warn);
        if let Some(worst) = slow_ops.iter().max_by_key(|s| s.duration_ms) {
            findings.push(format!(
                "Медленные операции (>100 мс): {} шт., макс. «{}» ({} мс)",
                slow_ops.len(),
                worst.operation,
                worst.duration_ms
            ));
        }
        advice.push("Задержки чаще всего вызваны ответом трекеров или пингом удалённого TorrServer.".into());
    }

    if torrents_count >= 250 {
        findings.push(format!("Большая библиотека раздач ({torrents_count} шт.)"));
    }

    let summary = match level {
        BottleneckLevel::Ok => {
            if slow_ops.is_empty() {
                "Система работает ровно • узких мест не обнаружено".to_string()
            } else {
                format!(
                    "Система в норме • зафиксировано {} редких задержек >100 мс",
                    slow_ops.len()
                )
            }
        }
        BottleneckLevel::Warn => format!(
            "Есть нагрузка ({} замеч.) — проверьте рекомендации",
            findings.len()
        ),
        BottleneckLevel::Critical => format!(
            "Обнаружены узкие места ({} крит./замеч.) — требуется оптимизация",
            findings.len()
        ),
    };

    BottleneckReport {
        level,
        summary,
        findings,
        advice,
        peak_cpu_pct,
        peak_ui_ram_bytes,
        peak_matrix_ram_bytes,
        slow_ops_count: slow_ops.len(),
    }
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
    pub slow_ops: &'a [SlowOpRecord],
    pub bottleneck: Option<&'a BottleneckReport>,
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
        "- **CPU:** {:.1}%\n- **UI RAM (Working Set):** {}\n- **UI Private Bytes:** {}\n- **MatriX RAM (RSS):** {}\n- **Handles:** {}\n- **GDI Objects:** {}\n- **USER Objects:** {}\n",
        input.profiler.cpu_percent,
        format_bytes(input.profiler.working_set_bytes),
        format_bytes(input.profiler.private_bytes),
        if input.profiler.matrix_rss_bytes > 0 {
            format_bytes(input.profiler.matrix_rss_bytes)
        } else {
            "external / stopped".to_string()
        },
        input.profiler.handle_count,
        input.profiler.gdi_objects,
        input.profiler.user_objects
    ));

    if let Some(report) = input.bottleneck {
        md.push_str("\n## Bottleneck Analysis & Slow Ops (>100ms)\n");
        md.push_str("```text\n");
        md.push_str(&report.format_multiline(input.slow_ops));
        md.push_str("\n```\n");
    }

    md.push_str("\n## Recent Logs (last 40 events, newest first, secrets excluded)\n```text\n");
    for ev in input.logs.iter().take(40) {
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
    fn builds_markdown_snapshot_and_analyzes_bottlenecks() {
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
        let prof = ProfilerSample {
            cpu_percent: 28.0,
            working_set_bytes: 180 * 1024 * 1024,
            matrix_rss_bytes: 950 * 1024 * 1024,
            ..ProfilerSample::default()
        };
        let slow = vec![SlowOpRecord {
            timestamp: "12:00:04".into(),
            operation: "Search".into(),
            duration_ms: 1650,
        }];
        let report = analyze_bottlenecks(&prof, 28.0, prof.working_set_bytes, prof.matrix_rss_bytes, &slow, 12);
        assert_eq!(report.level, BottleneckLevel::Critical);
        assert!(!report.advice.is_empty());

        let snap = build_ai_markdown_snapshot(&DiagnosticSnapshotInput {
            app_version: "v1.3.1",
            os_summary: "windows-x86_64",
            data_dir: "UserData",
            read_only: false,
            engine_mode: "local",
            engine_endpoint: "http://127.0.0.1:8090",
            engine_online: true,
            engine_version: "MatriX.152",
            torrents_count: 3,
            webdav_status: "OK",
            secret_store_status: "DPAPI unlocked",
            checks: &checks,
            profiler: &prof,
            slow_ops: &slow,
            bottleneck: Some(&report),
            crash: &CrashLogStatus::default(),
            logs: &logs,
        });
        assert!(snap.contains("# TorrServerUI Diagnostic Snapshot"));
        assert!(snap.contains("## Bottleneck Analysis"));
        assert_eq!(filter_diagnostic_logs(&logs, 3, "webdav").len(), 1);
    }
}
