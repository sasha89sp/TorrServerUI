use chrono::Utc;
use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic;
use std::path::PathBuf;
use torrserver_platform::{android_log_error, os_summary};

/// Installs a panic hook that writes structured crash reports with backtraces to `UserData/crash.log`
/// and forwards them to Android Logcat on Android builds.
pub fn install_panic_hook(crash_log_path: PathBuf, app_version: &'static str, read_only: bool) {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let payload = if let Some(msg) = info.payload().downcast_ref::<&str>() {
            (*msg).to_string()
        } else if let Some(msg) = info.payload().downcast_ref::<String>() {
            msg.clone()
        } else {
            "Unknown panic payload".to_string()
        };

        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown location".to_string());

        let backtrace = Backtrace::force_capture();
        let timestamp = Utc::now().to_rfc3339();
        let os = os_summary();
        let report = format!(
            "=== CRASH REPORT ===\nTimestamp: {timestamp}\nVersion: {app_version}\nOS: {os}\nLocation: {location}\nMessage: {payload}\nBacktrace:\n{backtrace}\n"
        );

        android_log_error(&report);

        if !read_only {
            if let Some(parent) = crash_log_path.parent() {
                let _ = fs::create_dir_all(parent);
            }

            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&crash_log_path)
            {
                let _ = writeln!(file, "{report}");
            }
        }
        previous(info);
    }));
}
