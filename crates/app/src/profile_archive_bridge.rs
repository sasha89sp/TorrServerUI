//! App-layer bridge for Argus Studio Standard Step 5:
//! - Full portable profile export (`.zip` with `design.json`, `layout.json`, `settings_portable.json`,
//!   `table_v2_tabs.json`, `zones_state.json`, and `library_manifest.json`)
//! - Design+Layout JSON bundle export/import (auto-snapshots before import)
//! - Rolling 5-snapshot auto-backups under `UserData/Backups/argus_snapshots/`
//! - `⚙ Вид настроек` modal toggle state

use std::sync::Arc;
use torrserver_core::ActivityStatus;
use torrserver_infra::{
    argus_snapshots_dir, export_design_layout_json, export_profile_zip,
    import_design_layout_json, list_argus_snapshots, restore_argus_snapshot, save_argus_snapshot,
    ArgusSnapshotInfo,
};
use torrserver_platform::{
    open_directory_in_file_manager, pick_json_file, save_json_file, save_zip_file,
};
use torrserver_ui::slint::{self, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use torrserver_ui::{MainWindow, ProfileArchiveState};

use crate::activity_traces::record_quick_action;
use crate::design_bridge::{persist_design_async, persist_layout_async, sync_design_to_ui};
use crate::stage8_helpers::show_toast;
use crate::viewmodel::{AppController, APP_VERSION};

fn format_snapshot_label(s: &ArgusSnapshotInfo) -> String {
    let kb = (s.size_bytes / 1024).max(1);
    format!("{} · {} ({kb} КБ)", s.created_at, s.label)
}

fn apply_snapshots_to_ui(ui: &MainWindow, items: &[ArgusSnapshotInfo]) {
    let st = ui.global::<ProfileArchiveState>();
    let labels: Vec<SharedString> = items
        .iter()
        .map(|s| SharedString::from(format_snapshot_label(s)))
        .collect();
    let files: Vec<SharedString> = items
        .iter()
        .map(|s| SharedString::from(s.file_name.as_str()))
        .collect();
    st.set_snapshot_labels(ModelRc::new(VecModel::from(labels)));
    st.set_snapshot_files(ModelRc::new(VecModel::from(files)));
    if items.is_empty() {
        st.set_selected_snapshot_idx(0);
    } else if st.get_selected_snapshot_idx() >= items.len() as i32 {
        st.set_selected_snapshot_idx(0);
    }
}

pub fn refresh_snapshots_async(
    ctrl: &Arc<AppController>,
    weak: torrserver_ui::slint::Weak<MainWindow>,
) {
    let paths = ctrl.storage.paths.clone();
    ctrl.runtime.spawn_blocking(move || {
        let items = list_argus_snapshots(&paths);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                apply_snapshots_to_ui(&win, &items);
            }
        });
    });
}

/// Silently saves a rolling auto-backup snapshot before destructive edits (reset / import).
pub fn auto_snapshot_async(ctrl: &Arc<AppController>, label: &'static str) {
    let ro = ctrl.storage.read_only || ctrl.design.write_locked;
    if ro {
        return;
    }
    let paths = ctrl.storage.paths.clone();
    let design = ctrl.design.design.lock().map(|g| g.clone()).unwrap_or_default();
    let layout = ctrl.design.layout.lock().map(|g| g.clone()).unwrap_or_default();
    let logger = ctrl.logger.clone();
    ctrl.runtime.spawn_blocking(move || {
        if let Err(err) = save_argus_snapshot(&paths, &design, &layout, label, ro) {
            logger.warn(format!("Auto-snapshot skipped ({label}): {err}"));
        }
    });
}

fn set_status_and_busy(
    weak: &torrserver_ui::slint::Weak<MainWindow>,
    busy: bool,
    note: impl Into<String>,
) {
    let w = weak.clone();
    let txt = note.into();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(win) = w.upgrade() {
            let st = win.global::<ProfileArchiveState>();
            st.set_busy(busy);
            st.set_status_note(SharedString::from(txt));
        }
    });
}

pub fn wire_profile_archive_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    refresh_snapshots_async(ctrl, ui.as_weak());
    let st = ui.global::<ProfileArchiveState>();

    {
        let w = ui.as_weak();
        st.on_toggle_settings_view_modal(move || {
            if let Some(win) = w.upgrade() {
                let g = win.global::<ProfileArchiveState>();
                g.set_settings_view_modal_open(!g.get_settings_view_modal_open());
            }
        });
    }
    {
        let w = ui.as_weak();
        st.on_close_settings_view_modal(move || {
            if let Some(win) = w.upgrade() {
                win.global::<ProfileArchiveState>()
                    .set_settings_view_modal_open(false);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_refresh_snapshots(move || refresh_snapshots_async(&c, w.clone()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_open_backups_dir(move || {
            let dir = argus_snapshots_dir(&c.storage.paths);
            let _ = std::fs::create_dir_all(&dir);
            if let Err(err) = open_directory_in_file_manager(&dir) {
                show_toast(&c.runtime, &w, format!("Не удалось открыть папку: {err}"));
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_create_snapshot(move || {
            let ro = c.storage.read_only || c.design.write_locked;
            let paths = c.storage.paths.clone();
            let design = c.design.design.lock().map(|g| g.clone()).unwrap_or_default();
            let layout = c.design.layout.lock().map(|g| g.clone()).unwrap_or_default();
            let (c2, w2) = (Arc::clone(&c), w.clone());
            set_status_and_busy(&w, true, "Сохранение снимка...");
            c.runtime.spawn_blocking(move || {
                match save_argus_snapshot(&paths, &design, &layout, "Ручной снимок", ro) {
                    Ok(info) => {
                        let items = list_argus_snapshots(&paths);
                        let msg = format!("Снимок сохранён: {}", info.created_at);
                        let w_toast = w2.clone();
                        record_quick_action("Профиль", ActivityStatus::Success, "Снимок дизайна и раскладки", "Snapshot", &msg);
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w2.upgrade() {
                                apply_snapshots_to_ui(&win, &items);
                                let g = win.global::<ProfileArchiveState>();
                                g.set_busy(false);
                                g.set_status_note(SharedString::from(msg.as_str()));
                                g.set_selected_snapshot_idx(0);
                            }
                        });
                        show_toast(&c2.runtime, &w_toast, format!("Автобэкап создан: {}", info.created_at));
                    }
                    Err(err) => {
                        set_status_and_busy(&w2, false, format!("Ошибка снимка: {err}"));
                        show_toast(&c2.runtime, &w2, format!("Не удалось создать снимок: {err}"));
                    }
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_restore_snapshot(move |idx| {
            let file_name = w.upgrade().and_then(|win| {
                let g = win.global::<ProfileArchiveState>();
                let files = g.get_snapshot_files();
                if idx >= 0 && (idx as usize) < files.row_count() {
                    files.row_data(idx as usize).map(|s| s.to_string())
                } else {
                    None
                }
            });
            let Some(file_name) = file_name else {
                show_toast(&c.runtime, &w, "Нет доступных снимков для отката.");
                return;
            };
            let paths = c.storage.paths.clone();
            let (c2, w2) = (Arc::clone(&c), w.clone());
            set_status_and_busy(&w, true, "Восстановление снимка...");
            c.runtime.spawn_blocking(move || {
                match restore_argus_snapshot(&paths, &file_name) {
                    Ok((design, layout)) => {
                        if let Ok(mut g) = c2.design.design.lock() {
                            *g = design.clone();
                        }
                        if let Ok(mut g) = c2.design.layout.lock() {
                            *g = layout.clone();
                        }
                        persist_design_async(&c2, design);
                        persist_layout_async(&c2, layout);
                        record_quick_action("Профиль", ActivityStatus::Success, "Откат к снимку", "Snapshot", &file_name);
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(win) = w2.upgrade() {
                                sync_design_to_ui(&c2, &win);
                                let g = win.global::<ProfileArchiveState>();
                                g.set_busy(false);
                                g.set_status_note(SharedString::from(format!("Восстановлено из {file_name}")));
                            }
                        });
                    }
                    Err(err) => {
                        set_status_and_busy(&w2, false, format!("Ошибка отката: {err}"));
                        show_toast(&c2.runtime, &w2, format!("Ошибка отката к снимку: {err}"));
                    }
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_export_zip(move || {
            let Some(out_path) = save_zip_file(&format!("AsrX-profile-v{APP_VERSION}.zip")) else {
                return;
            };
            let paths = c.storage.paths.clone();
            let design = c.design.design.lock().map(|g| g.clone()).unwrap_or_default();
            let layout = c.design.layout.lock().map(|g| g.clone()).unwrap_or_default();
            let settings = c.settings.lock().map(|g| g.clone()).unwrap_or_default();
            let (c2, w2) = (Arc::clone(&c), w.clone());
            set_status_and_busy(&w, true, "Упаковка архива профиля (.zip)...");
            c.runtime.spawn_blocking(move || {
                match export_profile_zip(&paths, &out_path, &design, &layout, &settings, APP_VERSION) {
                    Ok(res) => {
                        let kb = (res.size_bytes / 1024).max(1);
                        let msg = format!("ZIP готов: {} файлов ({kb} КБ)", res.files_count);
                        record_quick_action("Профиль", ActivityStatus::Success, "Экспорт профиля (.zip)", "ZIP", &msg);
                        set_status_and_busy(&w2, false, msg.clone());
                        show_toast(&c2.runtime, &w2, msg);
                    }
                    Err(err) => {
                        set_status_and_busy(&w2, false, format!("Ошибка ZIP: {err}"));
                        show_toast(&c2.runtime, &w2, format!("Ошибка экспорта ZIP: {err}"));
                    }
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_export_design_layout(move || {
            let Some(out_path) = save_json_file("asrx-design-layout.json") else {
                return;
            };
            let design = c.design.design.lock().map(|g| g.clone()).unwrap_or_default();
            let layout = c.design.layout.lock().map(|g| g.clone()).unwrap_or_default();
            let (c2, w2) = (Arc::clone(&c), w.clone());
            set_status_and_busy(&w, true, "Экспорт дизайна и раскладки...");
            c.runtime.spawn_blocking(move || match export_design_layout_json(&out_path, &design, &layout) {
                Ok(bytes) => {
                    let msg = format!("Экспортировано design+layout ({} Б)", bytes);
                    record_quick_action("Профиль", ActivityStatus::Success, "Экспорт дизайна и раскладки", "JSON", &msg);
                    set_status_and_busy(&w2, false, msg.clone());
                    show_toast(&c2.runtime, &w2, msg);
                }
                Err(err) => {
                    set_status_and_busy(&w2, false, format!("Ошибка экспорта: {err}"));
                    show_toast(&c2.runtime, &w2, format!("Ошибка экспорта JSON: {err}"));
                }
            });
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        st.on_import_design_layout(move || {
            let Some(in_path) = pick_json_file() else {
                return;
            };
            auto_snapshot_async(&c, "before_import");
            let (c2, w2) = (Arc::clone(&c), w.clone());
            set_status_and_busy(&w, true, "Импорт дизайна и раскладки...");
            c.runtime.spawn_blocking(move || match import_design_layout_json(&in_path) {
                Ok((design, layout)) => {
                    if let Ok(mut g) = c2.design.design.lock() {
                        *g = design.clone();
                    }
                    if let Ok(mut g) = c2.design.layout.lock() {
                        *g = layout.clone();
                    }
                    persist_design_async(&c2, design);
                    persist_layout_async(&c2, layout);
                    let items = list_argus_snapshots(&c2.storage.paths);
                    record_quick_action("Профиль", ActivityStatus::Success, "Импорт дизайна и раскладки", "JSON", "Профиль применён");
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w2.upgrade() {
                            sync_design_to_ui(&c2, &win);
                            apply_snapshots_to_ui(&win, &items);
                            let g = win.global::<ProfileArchiveState>();
                            g.set_busy(false);
                            g.set_status_note(SharedString::from("Импорт выполнен (предыдущий вид сохранён в автобэкап)."));
                        }
                    });
                }
                Err(err) => {
                    set_status_and_busy(&w2, false, format!("Ошибка импорта: {err}"));
                    show_toast(&c2.runtime, &w2, format!("Не удалось импортировать профиль: {err}"));
                }
            });
        });
    }
}
