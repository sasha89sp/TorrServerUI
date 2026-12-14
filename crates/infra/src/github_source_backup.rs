//! Downloads the project's GitHub source ZIP archive (`asrx_source.zip`) into a
//! completed `full_backup_*` directory when unlocked & enabled by the user.

use std::fs;
use std::path::{Path, PathBuf};
use torrserver_core::{normalize_update_repo, DEFAULT_UPDATE_REPO};

use crate::local_backup::append_file_to_backup_manifest;
use crate::vpn_proxy::build_search_http_client;

pub const BACKUP_SOURCE_ARCHIVE_NAME: &str = "asrx_source.zip";

/// Downloads `<repo>/archive/refs/heads/{main,master}.zip` into `backup_dir/asrx_source.zip`
/// and appends it to `manifest.json`.
pub async fn download_github_source_into_backup(
    backup_dir: &Path,
    repo_slug: &str,
    vpn_proxy: Option<&str>,
) -> Result<(PathBuf, u64), String> {
    let normalized = normalize_update_repo(repo_slug).unwrap_or_default();
    let slug = if normalized.is_empty() {
        DEFAULT_UPDATE_REPO.to_string()
    } else {
        normalized
    };

    let urls = [
        format!("https://github.com/{slug}/archive/refs/heads/main.zip"),
        format!("https://github.com/{slug}/archive/refs/heads/master.zip"),
    ];

    // Try Direct first, then VPN proxy if available (matching normal GitHub reachability).
    let mut ordered_proxies: Vec<Option<&str>> = vec![None];
    if let Some(p) = vpn_proxy.map(str::trim).filter(|s| !s.is_empty()) {
        ordered_proxies.push(Some(p));
    }

    let mut last_err = String::from("Не удалось скачать исходный код с GitHub.");
    for proxy in ordered_proxies {
        let Ok(client) = build_search_http_client(proxy, 10, 90) else {
            continue;
        };
        for url in &urls {
            match client.get(url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) if !bytes.is_empty() => {
                        let dst = backup_dir.join(BACKUP_SOURCE_ARCHIVE_NAME);
                        let tmp = backup_dir.join(format!("{BACKUP_SOURCE_ARCHIVE_NAME}.tmp"));
                        let data = bytes.to_vec();
                        let len = data.len() as u64;
                        let dst_c = dst.clone();
                        let dir_c = backup_dir.to_path_buf();
                        tokio::task::spawn_blocking(move || -> Result<(), String> {
                            fs::write(&tmp, &data)
                                .map_err(|e| format!("Ошибка записи {BACKUP_SOURCE_ARCHIVE_NAME}: {e}"))?;
                            fs::rename(&tmp, &dst_c).map_err(|e| {
                                let _ = fs::remove_file(&tmp);
                                format!("Ошибка сохранения {BACKUP_SOURCE_ARCHIVE_NAME}: {e}")
                            })?;
                            append_file_to_backup_manifest(&dir_c, BACKUP_SOURCE_ARCHIVE_NAME);
                            Ok(())
                        })
                        .await
                        .map_err(|e| format!("Task join error: {e}"))??;
                        return Ok((dst, len));
                    }
                    Ok(_) => last_err = "GitHub вернул пустой архив исходного кода.".to_string(),
                    Err(e) => last_err = format!("Ошибка чтения архива GitHub: {e}"),
                },
                Ok(resp) => {
                    last_err = format!("GitHub archive HTTP {}", resp.status().as_u16());
                }
                Err(e) => {
                    last_err = format!("Ошибка загрузки исходников с GitHub: {e}");
                }
            }
        }
    }

    Err(last_err)
}
