//! Cross-platform native OS notifications without extra crates:
//! - Windows: hidden PowerShell WinRT Toast (`ToastText02`) with XML & single-quote escaping
//! - macOS: `osascript` passing title/body via `argv` (zero script injection)
//! - Linux: `notify-send` passing arguments directly
//! - Android: JNI call to `MainActivity.showNotification` (`NotificationHelper`)

/// Dispatches a native OS notification in a detached background thread (never blocks UI).
/// Silently no-ops if the host OS lacks notification support or permission.
pub fn send_os_notification(title: &str, body: &str) {
    let t = title.trim().chars().take(120).collect::<String>();
    let b = body.trim().chars().take(320).collect::<String>();
    if t.is_empty() && b.is_empty() {
        return;
    }

    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        let _ = std::thread::Builder::new()
            .name("asrx-notify".to_string())
            .spawn(move || {
                crate::android_bridge::with_android_activity(|env, activity| {
                    let j_title = env.new_string(&t).ok()?;
                    let j_body = env.new_string(&b).ok()?;
                    let _ = env.call_method(
                        activity,
                        "showNotification",
                        "(Ljava/lang/String;Ljava/lang/String;)Z",
                        &[JValue::Object(&j_title), JValue::Object(&j_body)],
                    );
                    if env.exception_check().unwrap_or(false) {
                        let _ = env.exception_clear();
                    }
                    Some(())
                });
            });
    }

    #[cfg(target_os = "windows")]
    {
        let _ = std::thread::Builder::new()
            .name("asrx-notify".to_string())
            .spawn(move || {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let tx = xml_escape(&t).replace('\'', "''");
                let bx = xml_escape(&b).replace('\'', "''");
                let ps = format!(
                    "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; \
                     [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null; \
                     $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
                     $xml.LoadXml('<toast><visual><binding template=\"ToastText02\"><text id=\"1\">{tx}</text><text id=\"2\">{bx}</text></binding></visual></toast>'); \
                     $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
                     [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('AsrX').Show($toast)"
                );
                let _ = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            });
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::thread::Builder::new()
            .name("asrx-notify".to_string())
            .spawn(move || {
                let script = "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run";
                let _ = std::process::Command::new("osascript")
                    .args(["-e", script, "--", &t, &b])
                    .status();
            });
    }

    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        let _ = std::thread::Builder::new()
            .name("asrx-notify".to_string())
            .spawn(move || {
                let _ = std::process::Command::new("notify-send")
                    .args(["--app-name=AsrX", &t, &b])
                    .status();
            });
    }
}

#[cfg(target_os = "windows")]
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
