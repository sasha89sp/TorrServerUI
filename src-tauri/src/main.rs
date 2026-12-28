#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn configure_portable_webview2() {
    #[cfg(target_os = "windows")]
    {
        if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                "--disable-features=Translate,msPdfOOUI,msWebOOUI,msSmartScreenProtection --renderer-process-limit=1",
            );
        }
        if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_some() {
            return;
        }
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let candidate = exe_dir.join("UserData").join("WebView2");
                if std::fs::create_dir_all(&candidate).is_ok() {
                    let probe = candidate.join(".write_probe");
                    if std::fs::write(&probe, b"ok").is_ok() {
                        let _ = std::fs::remove_file(&probe);
                        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &candidate);
                    }
                }
            }
        }
    }
}

fn main() {
    configure_portable_webview2();
    asrx_tauri_lib::run();
}
