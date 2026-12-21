use std::path::PathBuf;
use std::sync::Arc;
use torrserver_core::{
    extract_infohash_from_magnet, normalize_magnet_or_hash, DownloadsOnCompleteAction,
};
use torrserver_platform::{pick_torrent_file, supports_os_power_actions};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{DownloadsState, MainWindow};

use crate::downloads_security::{
    enqueue_with_preflight_checks, set_alert_banner, PendingPreflightDownload,
};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::AppController;

pub fn submit_smart_bar_input(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    raw: String,
) {
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        if let Some(win) = weak.upgrade() {
            let ds = win.global::<DownloadsState>();
            ds.set_search_mode(false);
            ds.set_smart_query(SharedString::from(""));
        }
        return;
    }
    if trimmed.starts_with("magnet:?") || normalize_magnet_or_hash(&trimmed).is_some() {
        submit_add_magnet_or_url(ctrl, weak, trimmed);
        return;
    }
    if let Some(win) = weak.upgrade() {
        win.global::<DownloadsState>().set_search_mode(true);
        win.global::<torrserver_ui::DownloadsSearchState>()
            .set_query(SharedString::from(trimmed.as_str()));
        win.global::<torrserver_ui::DownloadsSearchState>()
            .invoke_submit_search(SharedString::from(trimmed.as_str()));
    }
}

pub fn submit_add_magnet_or_url(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    raw: String,
) {
    let trimmed = raw.trim().to_string();
    let Some(norm_magnet) = normalize_magnet_or_hash(&trimmed) else {
        set_alert_banner(
            ctrl,
            &weak,
            "broken_magnet",
            "Некорректная magnet-ссылка или infohash (ожидается magnet:?xt=urn:btih:… или 40 hex-символов).",
            "",
        );
        show_toast(&ctrl.runtime, &weak, "Некорректная magnet-ссылка или infohash");
        return;
    };
    let hash = extract_infohash_from_magnet(&norm_magnet).unwrap_or_default();
    if hash.is_empty() {
        set_alert_banner(
            ctrl,
            &weak,
            "broken_magnet",
            "Не удалось извлечь BTIH-хеш из magnet-ссылки.",
            "",
        );
        return;
    }
    let title = extract_dn_from_magnet(&norm_magnet)
        .unwrap_or_else(|| format!("Torrent {}", &hash[..8.min(hash.len())]));
    if let Some(win) = weak.upgrade() {
        let ds = win.global::<DownloadsState>();
        ds.set_add_magnet_open(false);
        ds.set_add_magnet_input(SharedString::from(""));
    }
    crate::activity_traces::record_quick_action(
        "Загрузчик",
        torrserver_core::ActivityStatus::Running,
        format!("В очередь загрузки: {title}"),
        "Magnet",
        &hash,
    );
    enqueue_with_preflight_checks(
        ctrl,
        weak,
        PendingPreflightDownload {
            hash,
            torrent_title: title.clone(),
            file_id: 0,
            file_name: title,
            size_bytes: 0,
            is_multi: true,
            magnet_uri: norm_magnet,
            source_label: "Magnet-ссылка".to_string(),
        },
    );
}

fn extract_dn_from_magnet(magnet: &str) -> Option<String> {
    let pos = magnet.find("dn=")?;
    let rest = &magnet[pos + 3..];
    let val = rest.split('&').next()?.trim();
    if val.is_empty() {
        None
    } else {
        Some(val.replace('+', " "))
    }
}

pub fn pick_and_add_torrent_file(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let (c_bg, w_bg) = (Arc::clone(ctrl), weak);
    ctrl.runtime.spawn_blocking(move || {
        if let Some(path) = pick_torrent_file() {
            handle_dropped_torrent_files(&c_bg, w_bg, vec![path]);
        }
    });
}

pub fn handle_dropped_torrent_files(
    ctrl: &Arc<AppController>,
    weak: slint::Weak<MainWindow>,
    paths: Vec<PathBuf>,
) {
    let torrent_paths: Vec<PathBuf> = paths
        .into_iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("torrent"))
                .unwrap_or(false)
        })
        .collect();
    if torrent_paths.is_empty() {
        return;
    }
    let eng = ctrl.settings.lock().map(|s| s.engine.clone()).unwrap_or_default();
    let client = ctrl.engine.build_client(&eng);
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn(async move {
        for p in torrent_paths {
            let file_title = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("torrent")
                .to_string();
            match client.upload_torrent_file(&p).await {
                Ok(hash) => {
                    let h = hash.trim().to_ascii_lowercase();
                    if let Ok(bytes) = std::fs::read(&p) {
                        let _ = torrserver_rqbit::save_torrent_meta_bytes(
                            &c_bg.storage.paths.torrents_meta_dir,
                            &h,
                            &bytes,
                        );
                    }
                    enqueue_with_preflight_checks(
                        &c_bg,
                        weak.clone(),
                        PendingPreflightDownload {
                            hash: h,
                            torrent_title: file_title.clone(),
                            file_id: 0,
                            file_name: file_title,
                            size_bytes: 0,
                            is_multi: true,
                            magnet_uri: String::new(),
                            source_label: ".torrent файл".to_string(),
                        },
                    );
                }
                Err(err) => show_toast(&c_bg.runtime, &weak, format!("Ошибка .torrent: {err}")),
            }
        }
    });
}

/// Applies `DownloadSettings::on_complete_action` once no active downloads remain.
pub fn apply_on_complete_policy(ctrl: &Arc<AppController>, weak: &slint::Weak<MainWindow>) {
    if ctrl.downloads.has_active_downloads() {
        return;
    }
    let action = ctrl
        .settings
        .lock()
        .map(|s| s.downloads.on_complete_action)
        .unwrap_or_default();
    match action {
        DownloadsOnCompleteAction::Nothing => {}
        DownloadsOnCompleteAction::StopSeeding => {
            crate::downloads_rqbit::stop_all_seeding_now(ctrl, weak.clone());
            show_toast(&ctrl.runtime, weak, "Загрузки завершены: сидирование остановлено.");
        }
        DownloadsOnCompleteAction::SleepPc => {
            if supports_os_power_actions() {
                ctrl.power.arm_after_downloads_sleep_now();
                crate::power_bridge::sync_power_ui_async(ctrl, weak);
                crate::diagnostics_autofix::notify_os_if_enabled(
                    ctrl,
                    "AsrX • Таймер сна",
                    "Все загрузки завершены: через 60 сек ПК перейдёт в сон (можно отменить)",
                );
                show_toast(
                    &ctrl.runtime,
                    weak,
                    "Все загрузки завершены: переход в сон через 60с (можно отменить)",
                );
            }
        }
    }
}
