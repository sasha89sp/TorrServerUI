use reqwest::Client;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use torrserver_core::parse_sha256_checksums;

use crate::updates::AppReleaseDetails;

#[derive(Debug, Clone)]
pub enum UpdateApplyOutcome {
    RelaunchingExit,
    AndroidPromptApk(PathBuf),
    NeedsManualInstall { path: PathBuf, reason: String },
}

/// Removes lingering `.old.exe` / `.asrx_old` binaries left behind after Windows self-replacement.
pub fn cleanup_old_windows_exe() {
    #[cfg(target_os = "windows")]
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                exe.with_extension("old.exe"),
                dir.join("AsrX.old.exe"),
                dir.join("TorrServerUI.old.exe"),
                exe.with_extension("exe.old"),
                dir.join("AsrX.exe.old"),
                dir.join("TorrServerUI.exe.old"),
            ] {
                if candidate.is_file() {
                    let _ = fs::remove_file(candidate);
                }
            }
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if name.ends_with(".asrx_old") || name.ends_with(".old.dll") {
                            let _ = fs::remove_file(p);
                        }
                    }
                }
            }
        }
    }
}

pub async fn download_and_verify_release_asset<F>(
    details: &AppReleaseDetails,
    staging_dir: &Path,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(f32, &str),
{
    if details.download_url.trim().is_empty() || details.asset_name.trim().is_empty() {
        return Err("В релизе не найден установочный файл для вашей ОС.".to_string());
    }
    let Some(ref csum_url) = details.checksums_url else {
        return Err(
            "В релизе отсутствует файл контрольных сумм checksums.txt. Установка отменена для безопасности."
                .to_string(),
        );
    };
    fs::create_dir_all(staging_dir)
        .map_err(|e| format!("Не удалось создать папку обновлений: {e}"))?;

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .user_agent("AsrX-Updater/1.5")
        .build()
        .map_err(|e| format!("Ошибка HTTP клиента обновления: {e}"))?;

    on_progress(0.02, "Загрузка checksums.txt (SHA-256)...");
    let csum_resp = client
        .get(csum_url)
        .send()
        .await
        .map_err(|e| format!("Не удалось загрузить checksums.txt: {e}"))?;
    if !csum_resp.status().is_success() {
        return Err(format!(
            "Не удалось загрузить checksums.txt (HTTP {}). Установка отменена.",
            csum_resp.status().as_u16()
        ));
    }
    let csum_text = csum_resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения checksums.txt: {e}"))?;
    let csum_map = parse_sha256_checksums(&csum_text);
    let expected_sha = csum_map
        .get(&details.asset_name.to_ascii_lowercase())
        .cloned()
        .ok_or_else(|| {
            format!(
                "В checksums.txt отсутствует SHA-256 для {}. Установка отменена.",
                details.asset_name
            )
        })?;

    on_progress(0.05, &format!("Загрузка {}...", details.asset_name));
    let mut resp = client
        .get(&details.download_url)
        .send()
        .await
        .map_err(|e| format!("Ошибка сети при скачивании обновления: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub вернул HTTP {} при скачивании файла",
            resp.status().as_u16()
        ));
    }

    let total = resp.content_length().or(if details.asset_size_bytes > 0 {
        Some(details.asset_size_bytes)
    } else {
        None
    });

    #[cfg(target_os = "android")]
    let final_name = "AsrX-update.apk".to_string();
    #[cfg(not(target_os = "android"))]
    let final_name: String = details
        .asset_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();

    let part_path = staging_dir.join(format!("{final_name}.part"));
    let final_path = staging_dir.join(&final_name);
    let _ = fs::remove_file(&part_path);

    let mut file = File::create(&part_path)
        .map_err(|e| format!("Не удалось создать временный файл обновления: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_ui = Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Обрыв загрузки обновления: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("Ошибка записи обновления на диск: {e}"))?;
        hasher.update(&chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);

        if last_ui.elapsed() >= Duration::from_millis(120) {
            last_ui = Instant::now();
            let pct = total
                .filter(|t| *t > 0)
                .map(|t| (downloaded as f32 / t as f32).clamp(0.05, 0.96))
                .unwrap_or(0.5);
            let mb = downloaded as f64 / (1024.0 * 1024.0);
            let label = match total {
                Some(t) if t > 0 => format!(
                    "Скачивание: {:.1} / {:.1} МБ",
                    mb,
                    t as f64 / (1024.0 * 1024.0)
                ),
                _ => format!("Скачивание: {:.1} МБ", mb),
            };
            on_progress(pct, &label);
        }
    }

    file.sync_all()
        .map_err(|e| format!("Ошибка записи файла обновления: {e}"))?;
    drop(file);

    if downloaded < 100_000 {
        let _ = fs::remove_file(&part_path);
        return Err("Скачанный файл обновления слишком мал или повреждён.".to_string());
    }

    let actual_sha = format!("{:x}", hasher.finalize());
    if actual_sha != expected_sha {
        let _ = fs::remove_file(&part_path);
        return Err(
            "Контрольная сумма SHA-256 не совпала! Скачанный файл удалён, установка отменена."
                .to_string(),
        );
    }

    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Не удалось финализировать файл обновления: {e}"))?;
    on_progress(1.0, "Проверка SHA-256 пройдена успешно.");
    Ok(final_path)
}

pub fn apply_downloaded_update_and_relaunch(
    downloaded_path: &Path,
) -> Result<UpdateApplyOutcome, String> {
    #[cfg(target_os = "windows")]
    {
        let is_zip = downloaded_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("zip"))
            .unwrap_or(false);
        if is_zip {
            return apply_windows_zip_update(downloaded_path);
        }
        return apply_windows_exe_update(downloaded_path);
    }
    #[cfg(target_os = "macos")]
    {
        return apply_macos_zip_update(downloaded_path);
    }
    #[cfg(target_os = "android")]
    {
        return apply_android_apk_update(downloaded_path);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        Ok(UpdateApplyOutcome::NeedsManualInstall {
            path: downloaded_path.to_path_buf(),
            reason: "Файл скачан; установите его вручную.".to_string(),
        })
    }
}

#[cfg(target_os = "windows")]
fn apply_windows_zip_update(zip_path: &Path) -> Result<UpdateApplyOutcome, String> {
    let staging_dir = zip_path
        .parent()
        .ok_or_else(|| "Неверный путь архива обновления".to_string())?;
    let unpack_dir = staging_dir.join("_unpacked_win");
    let _ = fs::remove_dir_all(&unpack_dir);
    fs::create_dir_all(&unpack_dir)
        .map_err(|e| format!("Не удалось создать папку распаковки: {e}"))?;

    {
        let file = File::open(zip_path)
            .map_err(|e| format!("Не удалось открыть ZIP-архив обновления: {e}"))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("Повреждённый ZIP-архив обновления: {e}"))?;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Ошибка чтения элемента архива: {e}"))?;
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let target = unpack_dir.join(&rel);
            if entry.is_dir() {
                let _ = fs::create_dir_all(&target);
            } else {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Ошибка создания папки распаковки: {e}"))?;
                }
                let mut out = File::create(&target)
                    .map_err(|e| format!("Ошибка распаковки {}: {e}", rel.display()))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("Ошибка записи {}: {e}", rel.display()))?;
            }
        }
    }

    let direct_exe = unpack_dir.join("AsrX.exe");
    let (bundle_root, new_exe) = if direct_exe.is_file() {
        (unpack_dir.clone(), direct_exe)
    } else {
        let nested = fs::read_dir(&unpack_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_dir() && p.join("AsrX.exe").is_file())
            .ok_or_else(|| "Внутри архива обновления не найден AsrX.exe".to_string())?;
        let exe_p = nested.join("AsrX.exe");
        (nested, exe_p)
    };
    crate::torrserver::validate_pe_binary(&new_exe, 500_000)?;

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Не удалось определить путь текущего .exe: {e}"))?;
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| "Не удалось определить каталог установки".to_string())?;

    copy_bundle_sidecars_recursive(&bundle_root, &bundle_root, install_dir)?;

    let outcome = apply_windows_exe_update(&new_exe);
    let _ = fs::remove_dir_all(&unpack_dir);
    if outcome.is_ok() {
        let _ = fs::remove_file(zip_path);
    }
    outcome
}

#[cfg(target_os = "windows")]
fn copy_bundle_sidecars_recursive(
    root: &Path,
    cur: &Path,
    install_dir: &Path,
) -> Result<(), String> {
    let entries = fs::read_dir(cur)
        .map_err(|e| format!("Ошибка чтения распакованного пакета: {e}"))?;
    for entry in entries.flatten() {
        let src = entry.path();
        let Ok(rel) = src.strip_prefix(root) else {
            continue;
        };
        let first_comp = rel
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .unwrap_or("");
        if first_comp.eq_ignore_ascii_case("userdata") {
            continue;
        }
        if src.is_dir() {
            copy_bundle_sidecars_recursive(root, &src, install_dir)?;
            continue;
        }
        if rel.components().count() == 1 && first_comp.eq_ignore_ascii_case("AsrX.exe") {
            continue;
        }
        let dest = install_dir.join(rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::copy(&src, &dest).is_err() && dest.is_file() {
            let fname = dest
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("module");
            let backup = dest.with_file_name(format!("{fname}.asrx_old"));
            let _ = fs::remove_file(&backup);
            if fs::rename(&dest, &backup).is_ok() {
                if let Err(err) = fs::copy(&src, &dest) {
                    let _ = fs::rename(&backup, &dest);
                    return Err(format!("Не удалось обновить модуль {fname}: {err}"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_windows_exe_update(new_exe: &Path) -> Result<UpdateApplyOutcome, String> {
    crate::torrserver::validate_pe_binary(new_exe, 500_000)?;
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Не удалось определить путь текущего .exe: {e}"))?;
    let old_exe = current_exe.with_extension("old.exe");
    let _ = fs::remove_file(&old_exe);

    fs::rename(&current_exe, &old_exe).map_err(|e| {
        format!(
            "Нет прав на замену текущего файла ({}): {e}",
            current_exe.display()
        )
    })?;

    if let Err(err) = fs::copy(new_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("Не удалось записать новый AsrX.exe: {err}"));
    }
    let _ = fs::remove_file(new_exe);

    let pid = std::process::id().to_string();
    std::process::Command::new(&current_exe)
        .args(["--after-update", "--wait-pid", &pid])
        .spawn()
        .map_err(|e| format!("Обновление установлено, но не удалось перезапустить: {e}"))?;
    Ok(UpdateApplyOutcome::RelaunchingExit)
}

#[cfg(target_os = "macos")]
fn apply_macos_zip_update(zip_path: &Path) -> Result<UpdateApplyOutcome, String> {
    use std::process::Command;

    let staging_dir = zip_path
        .parent()
        .ok_or_else(|| "Неверный путь архива обновления".to_string())?;
    let unpack_dir = staging_dir.join("_unpacked_app");
    let _ = fs::remove_dir_all(&unpack_dir);
    fs::create_dir_all(&unpack_dir)
        .map_err(|e| format!("Не удалось создать папку распаковки: {e}"))?;

    let status = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(zip_path)
        .arg(&unpack_dir)
        .status()
        .map_err(|e| format!("Не удалось запустить ditto для распаковки обновления: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Ошибка распаковки ZIP-обновления через ditto (код {status})."
        ));
    }

    let extracted_app = fs::read_dir(&unpack_dir)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .find(|p| p.is_dir() && p.extension().and_then(|s| s.to_str()) == Some("app"))
        })
        .ok_or_else(|| "Внутри архива обновления не найден бандл AsrX.app".to_string())?;

    let _ = Command::new("xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&extracted_app)
        .status();
    let _ = Command::new("codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(&extracted_app)
        .status();

    let current_bundle = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent()?.parent()?.parent().map(Path::to_path_buf))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("app"));

    if let Some(target_app) = current_bundle {
        let running_from_dmg = target_app.to_string_lossy().starts_with("/Volumes/");
        if !running_from_dmg {
            let backup_app = target_app.with_extension("app.old");
            let _ = fs::remove_dir_all(&backup_app);
            if fs::rename(&target_app, &backup_app).is_ok() {
                if let Err(err) = fs::rename(&extracted_app, &target_app) {
                    let _ = fs::rename(&backup_app, &target_app);
                    let _ = Command::new("open").arg("-R").arg(&extracted_app).spawn();
                    return Ok(UpdateApplyOutcome::NeedsManualInstall {
                        path: extracted_app,
                        reason: format!("Не удалось заменить AsrX.app ({err}). Перетащите новый AsrX.app в «Программы»."),
                    });
                }
                let _ = fs::remove_dir_all(&backup_app);
                let _ = fs::remove_file(zip_path);
                let pid = std::process::id().to_string();
                let _ = Command::new("open")
                    .arg("-n")
                    .arg(&target_app)
                    .args(["--args", "--after-update", "--wait-pid", &pid])
                    .spawn();
                return Ok(UpdateApplyOutcome::RelaunchingExit);
            }
        }
    }

    let _ = Command::new("open").arg("-R").arg(&extracted_app).spawn();
    Ok(UpdateApplyOutcome::NeedsManualInstall {
        path: extracted_app,
        reason: "Нет прав на замену в текущей папке (открыто в Finder — перетащите новый AsrX.app в «Программы»).".to_string(),
    })
}

#[cfg(target_os = "android")]
fn apply_android_apk_update(apk_path: &Path) -> Result<UpdateApplyOutcome, String> {
    use std::io::Read;
    let mut f = File::open(apk_path).map_err(|e| format!("Не удалось открыть APK: {e}"))?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Не удалось прочитать заголовок APK: {e}"))?;
    if &magic != b"PK\x03\x04" {
        return Err("Скачанный APK файл повреждён (неверный заголовок ZIP).".to_string());
    }
    Ok(UpdateApplyOutcome::AndroidPromptApk(apk_path.to_path_buf()))
}
