//! Update package download, SHA-256 verification, and Windows hot-swap installer (split from updater.rs).

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static UPDATE_CANCELLED: AtomicBool = AtomicBool::new(false);

pub fn cancel_current_update() {
    UPDATE_CANCELLED.store(true, Ordering::SeqCst);
}

pub fn is_update_cancelled() -> bool {
    UPDATE_CANCELLED.load(Ordering::SeqCst)
}

use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use torrserver_core::parse_sha256_checksums;

use crate::backend::activity::emit_activity;
use crate::backend::sidecars::export_profile_zip;
use crate::backend::updater::UpdateProgressEvent;
use crate::backend::updater_net::github_get_with_proxy_fallback;
use crate::backend::BackendState;

fn emit_upd(app: &AppHandle, stage: &str, pct: u8, dl_mb: f64, total_mb: f64, msg: &str) {
    let _ = app.emit(
        "asrx://update-progress",
        &UpdateProgressEvent {
            stage: stage.to_string(),
            progress_pct: pct.min(100),
            downloaded_mb: (dl_mb * 10.0).round() / 10.0,
            total_mb: (total_mb * 10.0).round() / 10.0,
            message: msg.to_string(),
        },
    );
}

pub async fn download_and_install_update(
    app: &AppHandle,
    backend: &BackendState,
    asset_url: &str,
    asset_name: &str,
    checksums_url: Option<&str>,
) -> Result<String, String> {
    if asset_url.trim().is_empty() || asset_name.trim().is_empty() {
        return Err("В релизе не найден установочный файл для вашей системы".to_string());
    }

    UPDATE_CANCELLED.store(false, Ordering::SeqCst);

    let staging_dir = backend.userdata_dir.join("Updates");
    fs::create_dir_all(&staging_dir)
        .map_err(|e| format!("Не удалось создать папку Updates: {e}"))?;

    let mut expected_sha: Option<String> = None;
    if let Some(csum) = checksums_url.map(str::trim).filter(|s| !s.is_empty()) {
        emit_upd(app, "verifying", 3, 0.0, 0.0, "Проверка контрольной суммы checksums.txt...");
        let resp = github_get_with_proxy_fallback(
            &backend.http,
            Some(&backend.userdata_dir),
            csum,
            None,
            Duration::from_secs(15),
        )
        .await
        .map_err(|e| format!("Не удалось загрузить checksums.txt для проверки обновления: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("checksums.txt недоступен (HTTP {}) — установка отменена", resp.status().as_u16()));
        }
        let text = resp
            .text()
            .await
            .map_err(|e| format!("Ошибка чтения checksums.txt: {e}"))?;
        let map = parse_sha256_checksums(&text);
        let found = map
            .get(&asset_name.to_ascii_lowercase())
            .cloned()
            .ok_or_else(|| format!("SHA-256 для {asset_name} отсутствует в checksums.txt — установка отменена"))?;
        expected_sha = Some(found);
    }

    emit_upd(
        app,
        "downloading",
        6,
        0.0,
        0.0,
        &format!("Скачивание {asset_name}..."),
    );

    let mut resp = github_get_with_proxy_fallback(
        &backend.http,
        Some(&backend.userdata_dir),
        asset_url,
        None,
        Duration::from_secs(1800),
    )
    .await
    .map_err(|e| format!("Ошибка сети при скачивании обновления: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub вернул HTTP {} при скачивании обновления",
            resp.status().as_u16()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let total_mb = total_bytes as f64 / (1024.0 * 1024.0);
    let safe_name: String = asset_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let part_path = staging_dir.join(format!("{safe_name}.part"));
    let final_path = staging_dir.join(&safe_name);
    let _ = fs::remove_file(&part_path);

    let mut file =
        File::create(&part_path).map_err(|e| format!("Не удалось создать файл обновления: {e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_tick = Instant::now();

    while !UPDATE_CANCELLED.load(Ordering::SeqCst) {
        let chunk_res = tokio::time::timeout(Duration::from_secs(60), resp.chunk()).await;
        let chunk_opt = match chunk_res {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                let _ = fs::remove_file(&part_path);
                return Err(format!("Обрыв скачивания обновления: {e}"));
            }
            Err(_) => {
                let _ = fs::remove_file(&part_path);
                return Err("Таймаут скачивания: данные не поступали более 60 секунд. Проверьте интернет или VPN.".to_string());
            }
        };

        let Some(chunk) = chunk_opt else {
            break;
        };

        if UPDATE_CANCELLED.load(Ordering::SeqCst) {
            let _ = fs::remove_file(&part_path);
            emit_upd(app, "cancelled", 0, 0.0, 0.0, "Загрузка обновления отменена пользователем");
            return Err("Загрузка обновления отменена".to_string());
        }

        file.write_all(&chunk)
            .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
        hasher.update(&chunk);
        downloaded = downloaded.saturating_add(chunk.len() as u64);

        if last_tick.elapsed() >= Duration::from_millis(120) {
            last_tick = Instant::now();
            let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
            let pct = if total_bytes > 0 {
                ((downloaded as f64 / total_bytes as f64) * 76.0).round() as u8 + 6
            } else {
                45
            };
            let msg = if total_bytes > 0 {
                format!("Скачивание: {dl_mb:.1} / {total_mb:.1} МБ")
            } else {
                format!("Скачивание: {dl_mb:.1} МБ")
            };
            emit_upd(app, "downloading", pct.min(82), dl_mb, total_mb, &msg);
        }
    }

    if UPDATE_CANCELLED.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&part_path);
        emit_upd(app, "cancelled", 0, 0.0, 0.0, "Загрузка обновления отменена пользователем");
        return Err("Загрузка обновления отменена".to_string());
    }
    let _ = file.sync_all();
    drop(file);

    if downloaded < 250_000 {
        let _ = fs::remove_file(&part_path);
        return Err("Скачанный файл обновления слишком мал или повреждён".to_string());
    }

    if let Some(exp) = expected_sha {
        let actual = format!("{:x}", hasher.finalize());
        if actual != exp {
            let _ = fs::remove_file(&part_path);
            return Err("SHA-256 контрольная сумма не совпала! Обновление отменено.".to_string());
        }
    }

    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Не удалось сохранить пакет обновления: {e}"))?;

    emit_upd(app, "backup", 86, total_mb, total_mb, "Создание резервной копии профиля...");
    let _ = export_profile_zip(&backend.userdata_dir);
    let _ = backend.db.checkpoint_truncate();

    emit_upd(app, "applying", 92, total_mb, total_mb, "Остановка встроенных служб и замена файлов...");
    let saved_engines = crate::backend::engine_restore::save_exit_snapshot_once(
        &backend.userdata_dir,
        &backend.process_mgr,
        backend.lan_bridge.is_running(),
        backend.libreget_bridge.status(&backend.userdata_dir).running,
    );
    backend.process_mgr.stop_all(&backend.userdata_dir);

    emit_activity(
        app,
        &backend.userdata_dir,
        "Обновление",
        "ok",
        "Установка обновления AsrX",
        &format!(
            "Пакет {safe_name} подготовлен ({:.1} МБ) · снимок движков: {} [{}]",
            downloaded as f64 / (1024.0 * 1024.0),
            saved_engines.len(),
            saved_engines.join(", ")
        ),
        "GitHub Releases",
        100,
        None,
    );

    #[cfg(target_os = "windows")]
    {
        let res = apply_windows_package(&final_path)?;
        emit_upd(app, "done", 100, total_mb, total_mb, "Обновление установлено. Перезапуск...");
        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            app_clone.exit(0);
        });
        return Ok(res);
    }

    #[cfg(target_os = "macos")]
    {
        let (msg, will_restart) = crate::backend::updater_macos::apply_macos_dmg(&final_path)?;
        emit_upd(app, "done", 100, total_mb, total_mb, &msg);
        if will_restart {
            let app_clone = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                app_clone.exit(0);
            });
        }
        return Ok(msg);
    }

    #[cfg(target_os = "android")]
    {
        let msg = crate::platform::android_bridge::install_apk(&final_path.to_string_lossy())?;
        emit_upd(app, "done", 100, total_mb, total_mb, &msg);
        return Ok(msg);
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "android")))]
    {
        let dir = staging_dir.to_string_lossy().to_string();
        emit_upd(
            app,
            "done",
            100,
            total_mb,
            total_mb,
            "Файл скачан в UserData/Updates — откройте его для завершения установки.",
        );
        Ok(format!("Пакет скачан: {}", final_path.display().to_string().if_empty(&dir)))
    }
}

#[cfg(target_os = "windows")]
fn validate_pe_header(path: &Path) -> Result<(), String> {
    use std::io::Read;
    let meta = fs::metadata(path).map_err(|e| format!("Файл не найден: {e}"))?;
    if meta.len() < 500_000 {
        return Err("Повреждённый исполняемый файл обновления (размер < 500 КБ)".to_string());
    }
    let mut f = File::open(path).map_err(|e| format!("Ошибка чтения .exe: {e}"))?;
    let mut sig = [0u8; 2];
    f.read_exact(&mut sig).map_err(|e| format!("Ошибка чтения заголовка .exe: {e}"))?;
    if &sig != b"MZ" {
        return Err("Некорректный формат Windows EXE (нет сигнатуры MZ)".to_string());
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_windows_package(pkg_path: &Path) -> Result<String, String> {
    let is_zip = pkg_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("zip"))
        .unwrap_or(false);

    if !is_zip {
        return swap_windows_exe(pkg_path);
    }

    let staging = pkg_path
        .parent()
        .ok_or_else(|| "Неверный путь к архиву обновления".to_string())?;
    let unpack_dir = staging.join("_unpacked_win");
    let _ = fs::remove_dir_all(&unpack_dir);
    fs::create_dir_all(&unpack_dir)
        .map_err(|e| format!("Ошибка создания папки распаковки: {e}"))?;

    {
        let file = File::open(pkg_path).map_err(|e| format!("Не удалось открыть ZIP: {e}"))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("Повреждённый ZIP-архив обновления: {e}"))?;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Ошибка чтения архива: {e}"))?;
            let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                continue;
            };
            let target = unpack_dir.join(&rel);
            if entry.is_dir() {
                let _ = fs::create_dir_all(&target);
            } else {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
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
            .ok_or_else(|| "В архиве обновления не найден AsrX.exe".to_string())?;
        let exe_p = nested.join("AsrX.exe");
        (nested, exe_p)
    };

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Не найден путь текущего exe: {e}"))?;
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| "Не найдена папка программы".to_string())?;

    copy_sidecars_skip_userdata(&bundle_root, &bundle_root, install_dir)?;
    let msg = swap_windows_exe(&new_exe)?;
    let _ = fs::remove_dir_all(&unpack_dir);
    let _ = fs::remove_file(pkg_path);
    Ok(msg)
}

#[cfg(target_os = "windows")]
fn copy_sidecars_skip_userdata(
    root: &Path,
    cur: &Path,
    install_dir: &Path,
) -> Result<(), String> {
    let Ok(rd) = fs::read_dir(cur) else {
        return Ok(());
    };
    for entry in rd.flatten() {
        let src = entry.path();
        let Ok(rel) = src.strip_prefix(root) else {
            continue;
        };
        let first = rel
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str())
            .unwrap_or("");
        if first.eq_ignore_ascii_case("userdata") {
            continue;
        }
        if src.is_dir() {
            copy_sidecars_skip_userdata(root, &src, install_dir)?;
            continue;
        }
        if rel.components().count() == 1 && first.eq_ignore_ascii_case("AsrX.exe") {
            continue;
        }
        let dest = install_dir.join(rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::copy(&src, &dest).is_err() && dest.is_file() {
            let fname = dest.file_name().and_then(|s| s.to_str()).unwrap_or("bin");
            let bak = dest.with_file_name(format!("{fname}.asrx_old"));
            let _ = fs::remove_file(&bak);
            if fs::rename(&dest, &bak).is_ok() {
                if fs::copy(&src, &dest).is_err() {
                    let _ = fs::rename(&bak, &dest);
                }
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn swap_windows_exe(new_exe: &Path) -> Result<String, String> {
    validate_pe_header(new_exe)?;
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Не найден путь текущего exe: {e}"))?;
    let old_exe = current_exe.with_extension("old.exe");
    let _ = fs::remove_file(&old_exe);

    fs::rename(&current_exe, &old_exe).map_err(|e| {
        format!(
            "Нет прав на замену AsrX.exe ({}): {e}",
            current_exe.display()
        )
    })?;

    if let Err(err) = fs::copy(new_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("Ошибка записи нового AsrX.exe: {err}"));
    }
    let _ = fs::remove_file(new_exe);

    let pid = std::process::id().to_string();
    std::process::Command::new(&current_exe)
        .args(["--after-update", "--wait-pid", &pid])
        .spawn()
        .map_err(|e| format!("Обновление записано, но перезапуск не удался: {e}"))?;
    Ok("Обновление применено. Программа перезапускается...".to_string())
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "android")))]
trait StrFallback {
    fn if_empty(self, fallback: &str) -> String;
}
#[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "android")))]
impl StrFallback for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.trim().is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

pub fn cleanup_after_update() {
    #[cfg(target_os = "windows")]
    {
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|a| a == "--after-update") {
            let wait_pid = args
                .windows(2)
                .find(|w| w[0] == "--wait-pid")
                .and_then(|w| w[1].parse::<u32>().ok());
            if let Some(pid) = wait_pid {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while std::time::Instant::now() < deadline {
                    let alive = unsafe {
                        let h = windows_sys::Win32::System::Threading::OpenProcess(
                            windows_sys::Win32::System::Threading::PROCESS_SYNCHRONIZE,
                            0,
                            pid,
                        );
                        if h.is_null() {
                            false
                        } else {
                            let res = windows_sys::Win32::System::Threading::WaitForSingleObject(h, 200);
                            windows_sys::Win32::Foundation::CloseHandle(h);
                            res == windows_sys::Win32::Foundation::WAIT_TIMEOUT
                        }
                    };
                    if !alive {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
            } else {
                std::thread::sleep(Duration::from_millis(650));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for cand in [exe.with_extension("old.exe"), dir.join("AsrX.old.exe")] {
                    if cand.is_file() {
                        let _ = fs::remove_file(cand);
                    }
                }
                if let Ok(rd) = fs::read_dir(dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        let name = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if name.ends_with(".asrx_old") {
                            let _ = fs::remove_file(p);
                        }
                    }
                }
                // Trim stale packages inside UserData/Updates/ (keep at most the newest file).
                let upd_dir = dir.join("UserData").join("Updates");
                if upd_dir.is_dir() {
                    if let Ok(rd) = fs::read_dir(&upd_dir) {
                        let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
                            .flatten()
                            .filter_map(|e| {
                                let p = e.path();
                                let m = e.metadata().ok()?;
                                if !m.is_file() { return None; }
                                Some((m.modified().unwrap_or(std::time::UNIX_EPOCH), p))
                            })
                            .collect();
                        files.sort_by(|a, b| b.0.cmp(&a.0));
                        for (_, old_p) in files.into_iter().skip(1) {
                            let _ = fs::remove_file(old_p);
                        }
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        crate::backend::updater_macos::cleanup_macos_after_update();
    }
    #[cfg(target_os = "android")]
    {
        if let Ok(files_dir) = std::env::var("ASRX_FILES_DIR") {
            let upd_dir = Path::new(&files_dir).join("UserData").join("Updates");
            if let Ok(rd) = fs::read_dir(&upd_dir) {
                let mut apks: Vec<(std::time::SystemTime, PathBuf)> = rd
                    .flatten()
                    .filter_map(|e| {
                        let p = e.path();
                        let m = e.metadata().ok()?;
                        if !m.is_file() { return None; }
                        Some((m.modified().unwrap_or(std::time::UNIX_EPOCH), p))
                    })
                    .collect();
                apks.sort_by(|a, b| b.0.cmp(&a.0));
                for (_, old_p) in apks.into_iter().skip(1) {
                    let _ = fs::remove_file(old_p);
                }
            }
        }
    }
}

pub fn updates_folder_path(userdata_dir: &Path) -> PathBuf {
    let dir = userdata_dir.join("Updates");
    let _ = fs::create_dir_all(&dir);
    dir
}
