use std::sync::Arc;
use torrserver_infra::detect_network_endpoints;
use torrserver_platform::{open_url_in_browser, pick_executable_file, set_clipboard_text};
use torrserver_ui::slint::{self, ComponentHandle, SharedString};
use torrserver_ui::{MainWindow, MiniConsoleState};

use crate::engine_actions::{
    download_matrix_action, pick_local_engine_exe_action, pull_engine_settings_action,
    push_engine_settings_action, refresh_endpoints_action, refresh_matrix_releases_action,
    rescan_players_action, restart_engine_action, sync_engine_settings_bg,
    toggle_engine_low_memory_action,
};
use crate::engine_bridge::re_render_torrents_from_cache;
use crate::stage8_helpers::show_toast;
use crate::sync_security_bridge::persist_secret_mutation;
use crate::torrent_actions::{
    add_magnet_action, copy_magnet_action, delete_torrent_action, download_m3u_action,
    drop_all_cache_action, drop_torrent_action, export_torrents_json_action,
    import_torrents_json_action, paste_and_add_action, pick_and_upload_torrent_action,
    play_torrent_action,
};
use crate::ui_sync::{
    index_to_engine_mode, index_to_filter, index_to_sort, push_engine_settings_to_ui,
    push_players_to_ui,
};
use crate::viewmodel::AppController;

pub fn wire_stage3_callbacks(ctrl: &Arc<AppController>, ui: &MainWindow) {
    // Torrents toolbar & row callbacks
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_add_magnet(move |raw| add_magnet_action(&c, w.clone(), raw.to_string())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_paste_and_add(move || paste_and_add_action(&c, w.clone())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_pick_torrent_file(move || pick_and_upload_torrent_action(&c, w.clone())); }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ui.on_toggle_clipboard_monitor(move || {
            let next = c.mutate_settings(|s| s.clipboard_monitor = !s.clipboard_monitor);
            if let Some(win) = w.upgrade() { win.set_clipboard_monitor(next.clipboard_monitor); }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ui.on_set_torrent_filter(move |idx| {
            if let Ok(mut g) = c.engine.active_filter.lock() { *g = index_to_filter(idx); }
            if let Some(win) = w.upgrade() { re_render_torrents_from_cache(&c, &win); }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ui.on_set_torrent_sort(move |idx| {
            let next_sort = index_to_sort(idx);
            if let Ok(mut g) = c.engine.active_sort.lock() { *g = next_sort; }
            c.downloads.lan_bridge.set_sort(next_sort);
            let (col, desc) = match idx {
                1 => (torrserver_core::TableColumnId::Date, false),
                2 => (torrserver_core::TableColumnId::Title, false),
                3 => (torrserver_core::TableColumnId::Size, true),
                4 => (torrserver_core::TableColumnId::Speed, true),
                _ => (torrserver_core::TableColumnId::Date, true),
            };
            c.mutate_settings(|s| { s.table_config.sort_col = col; s.table_config.sort_desc = desc; });
            crate::torrents_ui::invalidate_torrents_ui_fingerprint();
            if let Some(win) = w.upgrade() {
                crate::table_bridge::sync_table_config_to_ui(&c, &win);
                re_render_torrents_from_cache(&c, &win);
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        ui.on_set_torrents_search(move |q| {
            if let Ok(mut g) = c.engine.search_query.lock() { *g = q.to_string(); }
            if let Some(win) = w.upgrade() { re_render_torrents_from_cache(&c, &win); }
        });
    }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_play_torrent(move |hash| play_torrent_action(&c, w.clone(), hash.to_string())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_drop_torrent(move |hash| drop_torrent_action(&c, w.clone(), hash.to_string())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_copy_torrent_magnet(move |hash| copy_magnet_action(&c, w.clone(), hash.to_string())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_download_torrent_m3u(move |hash| download_m3u_action(&c, w.clone(), Some(hash.to_string()))); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_delete_torrent(move |hash| delete_torrent_action(&c, w.clone(), hash.to_string())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_download_all_m3u(move || download_m3u_action(&c, w.clone(), None)); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_export_torrents_json(move || export_torrents_json_action(&c, w.clone())); }
    { let (c, w) = (Arc::clone(ctrl), ui.as_weak()); ui.on_import_torrents_json(move || import_torrents_json_action(&c, w.clone())); }

    // Engine Settings callbacks
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_set_engine_mode(move |idx| {
            let next = c.mutate_settings(|s| {
                s.engine.mode = index_to_engine_mode(idx);
            });
            let ep = detect_network_endpoints(next.engine.port);
            if let Some(win) = w.upgrade() {
                push_engine_settings_to_ui(&win, &next, &ep);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_save_engine_connection(move |port_str, remote_url, auth_user, auth_pass| {
            let pass_str = auth_pass.to_string();
            if let Ok(mut pass_guard) = c.engine.basic_auth_pass.lock() {
                *pass_guard = pass_str.clone();
            }
            persist_secret_mutation(&c, |b| b.engine_auth_pass = pass_str);
            let parsed_port = port_str.trim().parse::<u16>().ok().filter(|&p| p >= 1024);
            let next = c.mutate_settings(|s| {
                if let Some(p) = parsed_port {
                    s.engine.port = p;
                }
                let trimmed_url = remote_url.trim();
                if !trimmed_url.is_empty() {
                    s.engine.remote_url = trimmed_url.to_string();
                }
                s.engine.basic_auth_user = auth_user.trim().to_string();
            });
            let ep = detect_network_endpoints(next.engine.port);
            c.logger.info(format!(
                "Updated engine connection: {}",
                next.engine.effective_base_url()
            ));
            if let Some(win) = w.upgrade() {
                push_engine_settings_to_ui(&win, &next, &ep);
                win.set_engine_download_status(SharedString::from("Connection settings saved."));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_discover_lan_engine(move || {
            crate::lan_discover::discover_lan_engine_action(&c, w.clone());
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_select_matrix_release(move |tag| {
            let next = c.mutate_settings(|s| {
                s.engine.selected_release = tag.to_string();
            });
            if let Some(win) = w.upgrade() {
                win.set_engine_selected_release(SharedString::from(
                    next.engine.selected_release.as_str(),
                ));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_refresh_matrix_releases(move || refresh_matrix_releases_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_download_matrix_release(move || download_matrix_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_pick_local_engine_exe(move || pick_local_engine_exe_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_restart_engine(move || restart_engine_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_copy_text(move |txt| {
            let text = txt.to_string();
            let weak_ui = w.clone();
            c.runtime.spawn_blocking(move || {
                let note = match set_clipboard_text(&text) {
                    Ok(()) => format!("Copied: {text}"),
                    Err(e) => format!("Copy error: {e}"),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = weak_ui.upgrade() {
                        win.set_engine_download_status(SharedString::from(note));
                    }
                });
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_refresh_network_endpoints(move || refresh_endpoints_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        ui.on_open_web_ui(move || {
            let url = c
                .settings
                .lock()
                .map(|s| s.engine.effective_base_url())
                .unwrap_or_else(|_| "http://127.0.0.1:8090".to_string());
            if let Err(err) = open_url_in_browser(&url) {
                c.logger.warn(format!("Failed to open Web UI {url}: {err}"));
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_set_engine_cache_mb(move |mb| {
            let next = c.mutate_settings(|s| s.engine.cache_size_mb = mb.max(16) as u32);
            if let Some(win) = w.upgrade() {
                win.set_engine_cache_mb(next.engine.cache_size_mb as i32);
                win.global::<MiniConsoleState>()
                    .set_engine_mem_limit_hint(SharedString::from(format!(
                        "{} МБ",
                        next.engine.go_memory_limit_mb()
                    )));
            }
            sync_engine_settings_bg(&c);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_set_engine_preload_pct(move |pct| {
            let next = c.mutate_settings(|s| s.engine.preload_pct = pct.clamp(0, 100) as u8);
            if let Some(win) = w.upgrade() {
                win.set_engine_preload_pct(next.engine.preload_pct as i32);
            }
            sync_engine_settings_bg(&c);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_set_engine_readahead_pct(move |pct| {
            let next = c.mutate_settings(|s| s.engine.readahead_pct = pct.clamp(0, 100) as u8);
            if let Some(win) = w.upgrade() {
                win.set_engine_readahead_pct(next.engine.readahead_pct as i32);
            }
            sync_engine_settings_bg(&c);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_set_engine_connections(move |conn| {
            let next = c.mutate_settings(|s| s.engine.connections_limit = conn.max(5) as u32);
            if let Some(win) = w.upgrade() {
                win.set_engine_connections(next.engine.connections_limit as i32);
            }
            sync_engine_settings_bg(&c);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_toggle_engine_flag(move |idx| {
            let next = c.mutate_settings(|s| match idx {
                0 => s.engine.use_disk_cache = !s.engine.use_disk_cache,
                1 => s.engine.ipv6 = !s.engine.ipv6,
                2 => s.engine.dlna = !s.engine.dlna,
                3 => s.engine.rutor_search = !s.engine.rutor_search,
                4 => s.engine.keep_alive_on_exit = !s.engine.keep_alive_on_exit,
                _ => {}
            });
            c.engine
                .manager
                .set_keep_alive_on_exit(next.engine.keep_alive_on_exit);
            if let Some(win) = w.upgrade() {
                win.set_engine_disk_cache(next.engine.use_disk_cache);
                win.set_engine_ipv6(next.engine.ipv6);
                win.set_engine_dlna(next.engine.dlna);
                win.set_engine_rutor(next.engine.rutor_search);
                win.set_engine_keep_alive(next.engine.keep_alive_on_exit);
                win.global::<MiniConsoleState>()
                    .set_engine_mem_limit_hint(SharedString::from(format!(
                        "{} МБ",
                        next.engine.go_memory_limit_mb()
                    )));
            }
            if idx <= 3 {
                sync_engine_settings_bg(&c);
            }
            if idx == 3 && !next.engine.rutor_search {
                show_toast(
                    &c.runtime,
                    &w,
                    "Встроенная база RuTor выключена — перезапустите MatriX для освобождения ~500 МБ ОЗУ",
                );
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_save_engine_seeds_interval(move |raw| {
            let Ok(parsed) = raw.trim().parse::<u64>() else {
                show_toast(&c.runtime, &w, "Введите число секунд (0 = выкл, или 5..86400)");
                return;
            };
            let next = c.mutate_settings(|s| s.engine.seeds_refresh_interval_secs = parsed);
            let secs = next.engine.seeds_refresh_interval_secs;
            c.engine.scrape_notify.notify_one();
            if let Some(win) = w.upgrade() {
                win.set_engine_seeds_interval_text(SharedString::from(secs.to_string()));
            }
            let note = if secs == 0 {
                "Автообновление сидов выключено".to_string()
            } else {
                format!("Интервал обновления сидов: {secs} сек")
            };
            show_toast(&c.runtime, &w, note);
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_push_engine_settings(move || push_engine_settings_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_pull_engine_settings(move || pull_engine_settings_action(&c, w.clone()));
    }

    // Video players callbacks
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_select_player(move |id| {
            if id.as_str() == "__custom__" {
                return;
            }
            let next = c.mutate_settings(|s| {
                s.player.selected_player = id.to_string();
                s.player.custom_exe_path.clear();
            });
            let players = c.engine.players.lock().map(|g| g.clone()).unwrap_or_default();
            if let Some(win) = w.upgrade() {
                push_players_to_ui(&win, &players, &next);
            }
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_rescan_players(move || rescan_players_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_pick_custom_player_exe(move || {
            let ctrl_bg = Arc::clone(&c);
            let weak_ui = w.clone();
            c.runtime.spawn_blocking(move || {
                if let Some(path) = pick_executable_file() {
                    let portable = torrserver_platform::to_portable_path(
                        &ctrl_bg.storage.paths.app_root(),
                        &path,
                    );
                    let next = ctrl_bg.mutate_settings(|s| {
                        s.player.custom_exe_path = portable;
                        s.player.selected_player.clear();
                    });
                    let players = ctrl_bg
                        .engine
                        .players
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = weak_ui.upgrade() {
                            push_players_to_ui(&win, &players, &next);
                        }
                    });
                }
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        ui.on_save_player_args(move |args| {
            let next = c.mutate_settings(|s| s.player.custom_args = args.trim().to_string());
            if let Some(win) = w.upgrade() {
                win.set_custom_player_args(SharedString::from(next.player.custom_args.as_str()));
            }
        });
    }

    // Stage 8 Mini-Console & Mobile Header callbacks
    let mc = ui.global::<MiniConsoleState>();
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_copy_lan_ip(move || {
            let (ip, bridge_active) = w
                .upgrade()
                .map(|win| {
                    let g = win.global::<MiniConsoleState>();
                    (g.get_lan_ip_short().to_string(), g.get_lan_bridge_active())
                })
                .unwrap_or_default();
            if ip.is_empty() {
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || match set_clipboard_text(&ip) {
                Ok(()) => {
                    let label = if bridge_active {
                        format!("Адрес Lampa (LAN-мост) скопирован: {ip}")
                    } else {
                        format!("LAN IP скопирован: {ip}")
                    };
                    show_toast(&c_bg.runtime, &w_bg, label);
                }
                Err(e) => show_toast(&c_bg.runtime, &w_bg, format!("Ошибка буфера: {e}")),
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_copy_matrix_lan_ip(move || {
            let ip = w
                .upgrade()
                .map(|win| {
                    win.global::<MiniConsoleState>()
                        .get_matrix_lan_ip_short()
                        .to_string()
                })
                .unwrap_or_default();
            if ip.is_empty() {
                return;
            }
            let c_bg = Arc::clone(&c);
            let w_bg = w.clone();
            c.runtime.spawn_blocking(move || match set_clipboard_text(&ip) {
                Ok(()) => show_toast(
                    &c_bg.runtime,
                    &w_bg,
                    format!("Прямой LAN IP MatriX скопирован: {ip}"),
                ),
                Err(e) => show_toast(&c_bg.runtime, &w_bg, format!("Ошибка буфера: {e}")),
            });
        });
    }
    {
        let c = Arc::clone(ctrl);
        let w = ui.as_weak();
        mc.on_restart_matrix(move || restart_engine_action(&c, w.clone()));
    }
    {
        let c = Arc::clone(ctrl);
        mc.on_open_matrix_web(move || {
            let url = c
                .settings
                .lock()
                .map(|s| s.engine.effective_base_url())
                .unwrap_or_else(|_| "http://127.0.0.1:8090".to_string());
            if let Err(err) = open_url_in_browser(&url) {
                c.logger.warn(format!("Failed to open Web UI {url}: {err}"));
            }
        });
    }
    {
        let w = ui.as_weak();
        mc.on_dismiss_toast(move || {
            if let Some(win) = w.upgrade() {
                win.global::<MiniConsoleState>()
                    .set_toast_message(SharedString::from(""));
            }
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        mc.on_trigger_wake_refresh(move || {
            refresh_endpoints_action(&c, w.clone());
            show_toast(&c.runtime, &w, "LAN IP и статус TorrServer обновлены");
        });
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        mc.on_toggle_engine_low_memory(move || toggle_engine_low_memory_action(&c, w.clone()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        mc.on_drop_all_cache(move || drop_all_cache_action(&c, w.clone()));
    }
    {
        let (c, w) = (Arc::clone(ctrl), ui.as_weak());
        mc.on_open_router_admin(move || crate::lan_discover::open_router_admin_action(&c, w.clone()));
    }
}
