//! macOS `.dmg` silent mount, `.app` bundle replacement, quarantine removal, and cleanup.

#[cfg(target_os = "macos")]
use std::path::Path;

#[cfg(target_os = "macos")]
fn find_current_app_bundle() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // Expected: /Applications/AsrX.app/Contents/MacOS/AsrX
    let macos_dir = exe.parent()?;
    let contents_dir = macos_dir.parent()?;
    let app_bundle = contents_dir.parent()?;
    if macos_dir.file_name().and_then(|s| s.to_str()) == Some("MacOS")
        && contents_dir.file_name().and_then(|s| s.to_str()) == Some("Contents")
        && app_bundle.extension().and_then(|s| s.to_str()) == Some("app")
    {
        Some(app_bundle.to_path_buf())
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn can_write_dir(dir: &Path) -> bool {
    let probe = dir.join(format!(".asrx_upd_probe_{}", std::process::id()));
    if std::fs::write(&probe, b"ok").is_ok() {
        let _ = std::fs::remove_file(&probe);
        true
    } else {
        false
    }
}

#[cfg(target_os = "macos")]
pub fn apply_macos_dmg(dmg_path: &Path) -> Result<(String, bool), String> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    let Some(app_bundle) = find_current_app_bundle() else {
        let _ = Command::new("open").arg(dmg_path).spawn();
        return Ok((
            "DMG-образ открыт. Перетащите AsrX.app в «Программы» для завершения обновления.".to_string(),
            false,
        ));
    };

    let Some(parent_dir) = app_bundle.parent() else {
        let _ = Command::new("open").arg(dmg_path).spawn();
        return Ok((
            "DMG-образ открыт вручную (не найден родительский каталог .app).".to_string(),
            false,
        ));
    };

    if !can_write_dir(parent_dir) {
        let _ = Command::new("open").arg(dmg_path).spawn();
        return Ok((
            "Нет прав записи в каталог программ без пароля — DMG открыт вручную. Перетащите AsrX.app в «Программы».".to_string(),
            false,
        ));
    }

    let pid = std::process::id();
    let script_path = std::env::temp_dir().join(format!("asrx-update-{pid}.sh"));
    let mount_dir = std::env::temp_dir().join(format!("asrx-dmg-{pid}"));
    let dmg_esc = dmg_path.to_string_lossy().replace('\'', "'\\''");
    let app_esc = app_bundle.to_string_lossy().replace('\'', "'\\''");
    let mnt_esc = mount_dir.to_string_lossy().replace('\'', "'\\''");
    let scr_esc = script_path.to_string_lossy().replace('\'', "'\\''");

    let script = format!(
        "#!/bin/sh\n\
         OLD_PID='{pid}'\n\
         DMG='{dmg_esc}'\n\
         APP='{app_esc}'\n\
         MNT='{mnt_esc}'\n\
         SCR='{scr_esc}'\n\
         i=0\n\
         while kill -0 \"$OLD_PID\" 2>/dev/null && [ $i -lt 60 ]; do\n\
           sleep 0.25\n\
           i=$((i + 1))\n\
         done\n\
         mkdir -p \"$MNT\"\n\
         if /usr/bin/hdiutil attach -nobrowse -readonly -mountpoint \"$MNT\" \"$DMG\" >/dev/null 2>&1; then\n\
           SRC=\"$(find \"$MNT\" -maxdepth 2 -name '*.app' -type d | head -n 1)\"\n\
           if [ -n \"$SRC\" ] && [ -d \"$SRC\" ]; then\n\
             rm -rf \"$APP.bak\"\n\
             mv \"$APP\" \"$APP.bak\" 2>/dev/null || true\n\
             if /usr/bin/ditto \"$SRC\" \"$APP\"; then\n\
               /usr/bin/xattr -cr \"$APP\" 2>/dev/null || true\n\
               rm -rf \"$APP.bak\" \"$DMG\"\n\
             else\n\
               rm -rf \"$APP\"\n\
               mv \"$APP.bak\" \"$APP\" 2>/dev/null || true\n\
             fi\n\
           fi\n\
           /usr/bin/hdiutil detach \"$MNT\" -force >/dev/null 2>&1 || true\n\
         fi\n\
         rmdir \"$MNT\" 2>/dev/null || true\n\
         rm -f \"$SCR\"\n\
         /usr/bin/open -a \"$APP\"\n"
    );

    fs::write(&script_path, script.as_bytes())
        .map_err(|e| format!("Не удалось создать скрипт обновления macOS: {e}"))?;
    let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));

    Command::new("/bin/sh")
        .arg(&script_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Не удалось запустить установщик macOS: {e}"))?;

    Ok(("Обновление macOS применяется. Приложение перезапустится...".to_string(), true))
}

#[cfg(target_os = "macos")]
pub fn cleanup_macos_after_update() {
    if let Some(app_bundle) = find_current_app_bundle() {
        let bak = app_bundle.with_extension("app.bak");
        if bak.is_dir() {
            let _ = std::fs::remove_dir_all(bak);
        }
    }
    if let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name.starts_with("asrx-update-") && name.ends_with(".sh") {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}
