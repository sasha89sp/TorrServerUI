use chrono::Utc;
use std::path::Path;
use std::sync::{Arc, Mutex};
use torrserver_core::{
    default_module_order, default_workspace_presets, ExternalPluginDescriptor, ModuleRegistry,
    WorkspaceLayoutPayload, WorkspacePreset,
};
use torrserver_infra::{scan_external_modules, AppDatabase};
use torrserver_platform::launch_external_module;
use torrserver_ui::slint::{self, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    ExternalModuleRow, MainWindow, ModuleOrderRow, WorkspacePresetRow, WorkspaceState,
};

use crate::detached_window::open_detached_window_for_tab;
use crate::viewmodel::{AppController, APP_VERSION};

pub struct WorkspaceContext {
    pub external_plugins: Mutex<Vec<ExternalPluginDescriptor>>,
    pub presets: Mutex<Vec<WorkspacePreset>>,
}

impl WorkspaceContext {
    pub fn bootstrap(modules_dir: &Path, db: &AppDatabase, read_only: bool) -> Self {
        let plugins = scan_plugins_on_disk(modules_dir, APP_VERSION);
        let presets = load_or_seed_presets(db, read_only);
        Self {
            external_plugins: Mutex::new(plugins),
            presets: Mutex::new(presets),
        }
    }
}

fn scan_plugins_on_disk(modules_dir: &Path, app_version: &str) -> Vec<ExternalPluginDescriptor> {
    let mut reg = ModuleRegistry::with_builtins(app_version);
    let _ = scan_external_modules(modules_dir, &mut reg);
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(modules_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
            {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("module")
                    .to_string();
                found.push(ExternalPluginDescriptor {
                    id: format!("ext-{}", stem.to_ascii_lowercase()),
                    title: stem,
                    version: "external".to_string(),
                    executable_path: path,
                    enabled: true,
                });
            }
        }
    }
    found
}

fn load_or_seed_presets(db: &AppDatabase, read_only: bool) -> Vec<WorkspacePreset> {
    let mut presets = db.list_workspace_presets().unwrap_or_default();
    if presets.is_empty() {
        presets = default_workspace_presets(Utc::now().timestamp());
        if !read_only {
            for p in &presets {
                let _ = db.upsert_workspace_preset(p);
            }
        }
    }
    presets
}

pub fn reload_presets_and_push(ctrl: &Arc<AppController>, weak: slint::Weak<MainWindow>) {
    let db = ctrl.db.clone();
    let ro = ctrl.storage.read_only;
    let c_bg = Arc::clone(ctrl);
    ctrl.runtime.spawn_blocking(move || {
        let presets = load_or_seed_presets(&db, ro);
        if let Ok(mut g) = c_bg.workspace.presets.lock() {
            *g = presets;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                push_workspace_to_ui(&c_bg, &win);
            }
        });
    });
}

pub fn push_workspace_to_ui(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let settings = ctrl.settings.lock().map(|g| g.clone()).unwrap_or_default();
    let presets = ctrl
        .workspace
        .presets
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let active_id = settings.workspace.active_preset_id.as_str();
    let preset_rows: Vec<WorkspacePresetRow> = presets
        .iter()
        .map(|p| {
            let slots = serde_json::from_str::<WorkspaceLayoutPayload>(&p.layout_json)
                .map(|l| l.layout_slots)
                .unwrap_or(2);
            WorkspacePresetRow {
                id: SharedString::from(p.id.as_str()),
                name: SharedString::from(p.name.as_str()),
                slots_label: SharedString::from(format!("{slots}/3")),
                active: p.id == active_id,
            }
        })
        .collect();

    let mut order = if settings.workspace.module_order.is_empty() {
        default_module_order()
    } else {
        settings.workspace.module_order.clone()
    };
    if !order.iter().any(|id| id == "music") {
        let pos = order
            .iter()
            .position(|id| id == "downloads")
            .map(|i| i + 1)
            .unwrap_or_else(|| order.len().min(3));
        order.insert(pos, "music".to_string());
    }
    if !order.iter().any(|id| id == "community") {
        let pos = order
            .iter()
            .position(|id| id == "music")
            .map(|i| i + 1)
            .unwrap_or_else(|| order.len().min(4));
        order.insert(pos, "community".to_string());
    }
    let module_rows: Vec<ModuleOrderRow> = order
        .iter()
        .map(|id| {
            let (title, tab_idx) = module_meta(id);
            let pinned = is_pinned_module(id);
            let visible =
                pinned || !settings.workspace.hidden_modules.iter().any(|h| h == id);
            ModuleOrderRow {
                id: SharedString::from(id.as_str()),
                title: SharedString::from(title),
                tab_index: tab_idx,
                visible,
                pinned,
            }
        })
        .collect();

    let ext_rows: Vec<ExternalModuleRow> = ctrl
        .workspace
        .external_plugins
        .lock()
        .map(|g| {
            g.iter()
                .map(|p| ExternalModuleRow {
                    id: SharedString::from(p.id.as_str()),
                    title: SharedString::from(p.title.as_str()),
                    version: SharedString::from(p.version.as_str()),
                    path: SharedString::from(p.executable_path.display().to_string()),
                })
                .collect()
        })
        .unwrap_or_default();

    let ws = ui.global::<WorkspaceState>();
    ws.set_layout_slots(settings.workspace.layout_slots as i32);
    ws.set_slot2_tab(settings.workspace.slot2_tab);
    ws.set_slot3_tab(settings.workspace.slot3_tab);
    ws.set_active_preset_id(SharedString::from(active_id));
    ws.set_presets(ModelRc::new(VecModel::from(preset_rows)));
    ws.set_modules(ModelRc::new(VecModel::from(module_rows)));
    ws.set_external_modules(ModelRc::new(VecModel::from(ext_rows)));
}

pub fn wire_workspace_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    let ws = ui.global::<WorkspaceState>();

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_set_layout_slots(move |slots| {
            let clamped = slots.clamp(1, 3) as u8;
            c.mutate_settings(|s| s.workspace.layout_slots = clamped);
            if let Some(win) = w.upgrade() {
                push_workspace_to_ui(&c, &win);
                win.global::<WorkspaceState>()
                    .set_status_note(SharedString::from(format!("Layout switched to {clamped}/3")));
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_create_preset(move |name| {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return;
            }
            let now = Utc::now().timestamp();
            let ws_cfg = c
                .settings
                .lock()
                .map(|s| s.workspace.clone())
                .unwrap_or_default();
            let payload = WorkspaceLayoutPayload {
                layout_slots: ws_cfg.layout_slots,
                module_order: ws_cfg.module_order,
                hidden_modules: ws_cfg.hidden_modules,
                slot2_tab: ws_cfg.slot2_tab,
                slot3_tab: ws_cfg.slot3_tab,
            };
            let id = format!("preset-{now}");
            let preset = WorkspacePreset {
                id: id.clone(),
                name: trimmed.to_string(),
                layout_json: serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string()),
                revision: 1,
                updated_at: now,
            };
            let db = c.db.clone();
            let ro = c.storage.read_only;
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let res = db.upsert_workspace_preset(&preset);
                if res.is_ok() {
                    c_bg.mutate_settings(|s| s.workspace.active_preset_id = id);
                }
                let presets = load_or_seed_presets(&db, ro);
                if let Ok(mut g) = c_bg.workspace.presets.lock() {
                    *g = presets;
                }
                let note = match res {
                    Ok(()) => format!("Saved preset '{}'", preset.name),
                    Err(e) => format!("Preset save failed: {e}"),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        push_workspace_to_ui(&c_bg, &win);
                        win.global::<WorkspaceState>()
                            .set_status_note(SharedString::from(note));
                    }
                });
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_apply_preset(move |id| {
            let target_id = id.to_string();
            let found = c
                .workspace
                .presets
                .lock()
                .ok()
                .and_then(|g| g.iter().find(|p| p.id == target_id).cloned());
            if let Some(preset) = found {
                if let Ok(payload) =
                    serde_json::from_str::<WorkspaceLayoutPayload>(&preset.layout_json)
                {
                    c.mutate_settings(|s| {
                        s.workspace.active_preset_id = preset.id.clone();
                        s.workspace.layout_slots = payload.layout_slots.clamp(1, 3);
                        if !payload.module_order.is_empty() {
                            s.workspace.module_order = payload.module_order;
                        }
                        s.workspace.hidden_modules = payload.hidden_modules;
                        s.workspace.slot2_tab = payload.slot2_tab;
                        s.workspace.slot3_tab = payload.slot3_tab;
                    });
                    c.logger
                        .info(format!("Applied workspace preset '{}'", preset.name));
                    if let Some(win) = w.upgrade() {
                        push_workspace_to_ui(&c, &win);
                        win.global::<WorkspaceState>()
                            .set_status_note(SharedString::from(format!(
                                "Applied preset '{}'",
                                preset.name
                            )));
                    }
                }
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_delete_preset(move |id| {
            let target = id.to_string();
            let db = c.db.clone();
            let ro = c.storage.read_only;
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let _ = db.delete_workspace_preset(&target);
                let presets = load_or_seed_presets(&db, ro);
                if let Ok(mut g) = c_bg.workspace.presets.lock() {
                    *g = presets;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        push_workspace_to_ui(&c_bg, &win);
                    }
                });
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_move_module(move |id, delta| {
            let target = id.to_string();
            c.mutate_settings(|s| {
                if s.workspace.module_order.is_empty() {
                    s.workspace.module_order = default_module_order();
                }
                if let Some(pos) = s.workspace.module_order.iter().position(|m| m == &target) {
                    let new_pos = (pos as isize + delta as isize)
                        .clamp(0, (s.workspace.module_order.len().saturating_sub(1)) as isize)
                        as usize;
                    if new_pos != pos {
                        let item = s.workspace.module_order.remove(pos);
                        s.workspace.module_order.insert(new_pos, item);
                    }
                }
            });
            if let Some(win) = w.upgrade() {
                push_workspace_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_toggle_module_visible(move |id| {
            let target = id.to_string();
            if is_pinned_module(&target) {
                return;
            }
            c.mutate_settings(|s| {
                if let Some(pos) = s.workspace.hidden_modules.iter().position(|h| h == &target) {
                    s.workspace.hidden_modules.remove(pos);
                } else {
                    s.workspace.hidden_modules.push(target.clone());
                }
            });
            if let Some(win) = w.upgrade() {
                push_workspace_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_set_slot_tab(move |slot, tab| {
            c.mutate_settings(|s| {
                if slot == 2 {
                    s.workspace.slot2_tab = tab;
                } else if slot == 3 {
                    s.workspace.slot3_tab = tab;
                }
            });
            if let Some(win) = w.upgrade() {
                push_workspace_to_ui(&c, &win);
            }
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_detach_module(move |tab_idx| {
            open_detached_window_for_tab(&c, w.clone(), tab_idx);
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_rescan_external_modules(move || {
            let dir = c.storage.paths.modules_dir.clone();
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let found = scan_plugins_on_disk(&dir, APP_VERSION);
                let count = found.len();
                if let Ok(mut g) = c_bg.workspace.external_plugins.lock() {
                    *g = found;
                }
                c_bg.logger
                    .info(format!("Rescanned UserData/modules/: {count} plugin(s)"));
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        push_workspace_to_ui(&c_bg, &win);
                        win.global::<WorkspaceState>()
                            .set_status_note(SharedString::from(format!(
                                "Found {count} external module(s)."
                            )));
                    }
                });
            });
        });
    }

    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ws.on_launch_external_module(move |id| {
            let target = id.to_string();
            let plugin = c
                .workspace
                .external_plugins
                .lock()
                .ok()
                .and_then(|g| g.iter().find(|p| p.id == target).cloned());
            let Some(p) = plugin else { return };
            let modules_dir = c.storage.paths.modules_dir.clone();
            let data_dir = c.storage.paths.root.clone();
            let logger = c.logger.clone();
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || {
                let note =
                    match launch_external_module(&p.executable_path, &modules_dir, &data_dir) {
                        Ok(()) => {
                            let msg = format!("Launched external module '{}'", p.title);
                            logger.info(msg.clone());
                            msg
                        }
                        Err(err) => {
                            logger.warn(err.clone());
                            err
                        }
                    };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w_bg.upgrade() {
                        win.global::<WorkspaceState>()
                            .set_status_note(SharedString::from(note));
                    }
                });
            });
        });
    }
}

fn is_pinned_module(id: &str) -> bool {
    matches!(id, "torrents" | "workspace" | "settings")
}

fn module_meta(id: &str) -> (&'static str, i32) {
    match id {
        "torrents" => ("Раздачи", 0),
        "search" => ("Поиск и Топ", 1),
        "downloads" => ("Загрузки (Офлайн)", 2),
        "music" => ("Моя волна (музыка)", 8),
        "community" => ("Сообщество", 9),
        "history" => ("История и Избранное", 3),
        "workspace" => ("Конструктор", 4),
        "diagnostics" => ("Диагностика", 5),
        "settings" => ("Настройки", 6),
        "about" => ("О программе", 7),
        _ => ("Модуль", 0),
    }
}
