//! AsrX (TorrServerUI) Tauri v2 backend entry module.
#![recursion_limit = "256"]

pub mod backend;
pub mod commands;
pub mod commands_activity;
pub mod commands_cast;
pub mod commands_dlna_diag;
pub mod commands_extra;
pub mod commands_hum;
pub mod commands_kodi;
pub mod commands_libreget;
pub mod commands_media;
pub mod commands_metadata;
pub mod commands_modules;
pub mod commands_modules_ext;
pub mod commands_music; pub mod commands_music_ext;
pub mod commands_playback;
pub mod commands_playlists;
pub mod commands_rest;
pub mod commands_system;
pub mod commands_system_ops;
pub mod commands_trash;
pub mod commands_tv;
pub mod commands_tv_adb;
pub mod commands_tv_probe;
pub mod commands_vpn_routes;
pub mod platform {
    pub mod android_bridge;
    pub mod android_tools;
    pub mod macos_power; pub mod os_icon;
    pub mod process_guard;
    pub mod webview_trim;
}
pub mod ui {
    pub mod asrx_icon_engine;
}

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicU8;
use std::sync::Arc;

#[cfg(desktop)]
use tauri::image::Image;
#[cfg(desktop)]
use tauri::menu::{MenuBuilder, MenuItemBuilder};
#[cfg(desktop)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
#[cfg(desktop)]
use tauri::Emitter;
use tauri::Manager;
#[cfg(desktop)]
use torrserver_core::icon_config::IconStyle;

use crate::backend::matrix::spawn_telemetry_loop;
use crate::backend::updater::cleanup_after_update;
use crate::backend::BackendState;
#[cfg(desktop)]
use crate::platform::os_icon::MAIN_TRAY_ID;
#[cfg(desktop)]
use crate::ui::asrx_icon_engine::render_cached_icon;

pub struct AppState {
    pub userdata_dir: PathBuf,
    pub portable_mode: bool,
    pub started_minimized: bool,
    pub boot_progress: AtomicU8,
}

fn resolve_userdata_dir(app: &tauri::App) -> (PathBuf, bool) {
    // Portable default on Windows/Linux: keep `UserData/` next to executable (never inside macOS .app bundle).
    #[cfg(all(not(target_os = "android"), not(target_os = "macos")))]
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let candidate = exe_dir.join("UserData");
            if fs::create_dir_all(&candidate).is_ok() {
                let probe = candidate.join(".write_probe");
                if fs::write(&probe, b"ok").is_ok() {
                    let _ = fs::remove_file(&probe);
                    return (candidate, true);
                }
            }
        }
    }

    // Fallback for read-only app bundles (Android, macOS /Applications, Linux AppImage).
    let fallback = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("UserData"))
        .join("UserData");
    let _ = fs::create_dir_all(&fallback);
    (fallback, false)
}

#[cfg(desktop)]
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItemBuilder::with_id("show", "Показать AsrX").build(app)?;
    let rescue_item = MenuItemBuilder::with_id("rescue", "Сброс компоновки (Rescue)").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Выход").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&show_item)
        .item(&rescue_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let rgba = render_cached_icon(32, IconStyle::ClassicBlue, 18, 35);
    let tray_icon = Image::new_owned(rgba.as_ref().clone(), 32, 32);

    TrayIconBuilder::with_id(MAIN_TRAY_ID)
        .icon(tray_icon)
        .tooltip("AsrX")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                    crate::backend::webview_suspend::on_main_window_activity(app);
                }
            }
            "rescue" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                    crate::backend::webview_suspend::on_main_window_activity(app);
                    let _ = win.emit("asrx://rescue-layout", ());
                }
            }
            "quit" => {
                if let Some(backend) = app.try_state::<Arc<BackendState>>() {
                    crate::backend::engine_restore::save_exit_snapshot_once(&backend.userdata_dir, &backend.process_mgr, backend.lan_bridge.is_running(), backend.libreget_bridge.status(&backend.userdata_dir).running);
                    crate::backend::os_utils::clear_owned_system_proxy(&backend.userdata_dir);
                    crate::backend::tv_remux_hls::stop_all_hls_sessions(&backend.userdata_dir);
                    let _ = backend.db.checkpoint_truncate();
                    backend.process_mgr.stop_all(&backend.userdata_dir);
                    crate::backend::activity_writer::flush_activity_writer();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                    crate::backend::webview_suspend::on_main_window_activity(app);
                }
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg(desktop)]
fn should_minimize_to_tray(userdata_dir: &PathBuf) -> bool {
    let Ok(raw) = fs::read_to_string(userdata_dir.join("settings.json")) else {
        return true;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return true;
    };
    val.get("portable")
        .and_then(|p| p.get("minimize_to_tray"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            #[cfg(desktop)]
            {
                if window.label() == "main" {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        if let Some(backend) = window.app_handle().try_state::<Arc<BackendState>>() {
                            #[cfg(desktop)] if let Some(w) = window.app_handle().get_webview_window("main") { crate::backend::window_state::capture_and_save_window_state(&w, &backend.userdata_dir); } let _ = backend.db.checkpoint_truncate();
                        }
                        let minimize = window
                            .app_handle()
                            .try_state::<AppState>()
                            .map(|s| should_minimize_to_tray(&s.userdata_dir))
                            .unwrap_or(true);
                        if minimize {
                            api.prevent_close();
                            let _ = window.hide();
                            crate::backend::webview_suspend::on_main_window_hidden("tray");
                        }
                    } else if matches!(event, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_)) {
                        if let Some(backend) = window.app_handle().try_state::<Arc<BackendState>>() {
                            crate::backend::window_state::schedule_save_window_state(window.app_handle().clone(), backend.userdata_dir.clone());
                        }
                        if matches!(event, tauri::WindowEvent::Resized(_)) {
                            crate::backend::webview_suspend::on_main_window_activity(window.app_handle());
                        }
                    } else if matches!(event, tauri::WindowEvent::Focused(true)) {
                        crate::backend::webview_suspend::on_main_window_activity(window.app_handle());
                    }
                }
            }
            #[cfg(not(desktop))]
            let _ = (window, event);
        })
        .setup(|app| {
            let setup_t0 = std::time::Instant::now();
            cleanup_after_update();
            let (userdata_dir, portable_mode) = resolve_userdata_dir(app);
            let backend = Arc::new(BackendState::new(userdata_dir.clone(), portable_mode));
            let (db_in_mem, db_err) = backend.db.storage_status();
            if db_in_mem {
                let db_path = userdata_dir.join("app_data.db");
                let err_detail = format!(
                    "Путь: {}. {}",
                    db_path.display(),
                    db_err.unwrap_or_else(|| "app_data.db недоступен для записи — изменения потеряются при перезапуске".to_string())
                );
                eprintln!("[AsrX DB ERROR] {err_detail}");
                crate::backend::activity::emit_activity(
                    app.handle(),
                    &userdata_dir,
                    "БД",
                    "error",
                    "SQLite работает в памяти (данные не сохраняются!)",
                    &err_detail,
                    "SQLite",
                    0,
                    None,
                );
            }
            let started_minimized = std::env::args()
                .any(|a| a == "--minimized" || a == "-m" || a == "--tray");
            app.manage(AppState {
                userdata_dir,
                portable_mode,
                started_minimized,
                boot_progress: AtomicU8::new(10),
            });
            app.manage(backend.clone());
            crate::backend::webview_suspend::init_from_userdata(&backend.userdata_dir);
            crate::backend::net_lan::init_preferred_lan_ip(&backend.userdata_dir);
            if started_minimized {
                crate::backend::webview_suspend::on_main_window_hidden("tray");
            }
            crate::backend::hum_audio_proxy::init_relay_logger(
                app.handle().clone(),
                backend.userdata_dir.clone(),
            );
            let setup_ms = setup_t0.elapsed().as_millis() as u64;
            crate::backend::activity::emit_activity(
                app.handle(),
                &backend.userdata_dir,
                "Система",
                "ok",
                "=== Старт AsrX ===",
                &format!("AsrX v{} запущен (portable={}, init={} ms)", env!("CARGO_PKG_VERSION"), portable_mode, setup_ms),
                "Boot",
                setup_ms,
                None,
            );
            #[cfg(desktop)]
            crate::backend::window_state::setup_startup_windows(app.handle(), &backend.userdata_dir, started_minimized);
            spawn_telemetry_loop(app.handle().clone(), backend.clone());
            crate::backend::boot::spawn_boot_engines(app.handle().clone(), backend.clone());
            #[cfg(desktop)]
            {
                if let Err(err) = setup_tray(app) {
                    eprintln!("Tray setup warning: {err}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_runtime_info,
            commands::load_design_config,
            commands::save_design_config,
            commands::load_layout_config,
            commands::save_layout_config,
            commands::load_settings_split,
            commands::save_settings_split,
            commands::set_webview_audio_active,
            commands::apply_os_icon,
            commands::open_rutracker_auth_window,
            commands::open_in_app_browser,
            commands::load_table_tabs,
            commands::save_table_tabs,
            commands::load_header_config,
            commands::save_header_config,
            commands::get_boot_progress,
            commands::report_boot_progress,
            commands::finish_splash_transition,
            commands_media::get_live_telemetry,
            commands_media::get_p2p_traffic_details,
            commands_media::reset_p2p_traffic_stats,
            commands_media::probe_matrix_engine,
            commands_media::list_matrix_torrents,
            commands_media::add_matrix_torrent,
            commands_media::remove_matrix_torrent,
            commands_media::get_matrix_stream_url,
            commands_media::get_matrix_torrent_info,
            commands_media::inspect_torrent_files,
            commands_media::search_torrents,
            commands_media::fetch_top24,
            commands_media::upsert_media_note,
            commands_media::toggle_media_flag,
            commands_media::get_media_states_map,
            commands_media::list_history_rows,
            commands_media::clear_history_rows,
            commands_media::record_history_play,
            commands_media::remove_history_row,
            commands_media::get_p2p_messages,
            commands_media::post_p2p_message,
            commands_system::inspect_sidecars,
            commands_system::launch_player_stream,
            commands_system::probe_webdav_endpoint,
            commands_system::list_profile_snapshots,
            commands_system::save_profile_snapshot,
            commands_system::load_profile_snapshot,
            commands_system::export_profile_archive_zip,
            commands_system::reveal_userdata_folder,
            commands_system::reveal_downloads_folder,
            commands_system_ops::pick_and_add_torrent_file, commands_system_ops::read_clipboard_text, commands_system_ops::write_clipboard_text, commands_system_ops::detect_external_players, commands_system_ops::pick_external_player, commands_system_ops::open_local_rqbit_file, commands_system_ops::get_lan_stream_url, commands_system_ops::verify_rqbit_files,
            commands_system::start_sidecar_process,
            commands_system::stop_sidecar_process,
            commands_system::get_running_sidecars,
            commands_system::check_app_update,
            commands_system::download_and_install_app_update,
            commands_system::cancel_app_update,
            commands_system::open_updates_folder,
            commands_system::get_about_bundle_cmd,
            commands_system::open_external_url,
            commands_system_ops::get_activity_log, commands_system_ops::clear_activity_log,
            commands_activity::record_ui_activity,
            commands_activity::read_log_source_tail,
            commands_activity::export_unified_log_bundle, commands_activity::get_session_passport,
            commands_activity::capture_monitor_screenshot,
            commands_activity::list_session_screenshots_cmd,
            commands_activity::copy_session_screenshots_clipboard,
            commands_activity::read_screenshot_data_url,
            commands_system_ops::get_diagnostics_snapshot, commands_system_ops::run_system_self_check_cmd, commands_system_ops::run_diagnostics_one_click_fix, commands_system_ops::clear_crash_log, commands_system_ops::export_diagnostics_report, commands_system_ops::clear_browser_cache,
            commands_metadata::load_metadata_config,
            commands_metadata::save_metadata_config,
            commands_metadata::get_metadata_cache_stats,
            commands_metadata::clear_metadata_cache,
            commands_metadata::get_metadata_keys_status,
            commands_metadata::save_metadata_keys,
            commands_metadata::test_metadata_lookup,
            commands_metadata::resolve_media_metadata,
            commands_metadata::prune_metadata_cache_frames,
            commands_metadata::get_search_meta_cache,
            commands_metadata::save_search_meta_entry,
            commands_metadata::clear_search_meta_cache,
            commands_metadata::get_search_meta_count,
            commands_modules::load_search_config,
            commands_modules::save_search_config,
            commands_modules::get_search_secrets_info,
            commands_modules::save_search_secrets_config,
            commands_modules::test_jacred_mirror,
            commands_modules::load_engine_config,
            commands_modules::save_engine_config,
            commands_modules::load_player_config,
            commands_modules::save_player_config,
            commands_modules::push_engine_settings_to_matrix,
            commands_modules::drop_matrix_ram_cache,
            commands_modules::pull_engine_settings_from_matrix,
            commands_modules::check_matrix_latest_release,
            commands_modules::load_downloads_config,
            commands_modules::save_downloads_config,
            commands_modules_ext::load_vpn_config,
            commands_modules_ext::save_vpn_config,
            commands_modules_ext::vpn_start_amnezia_box,
            commands_modules_ext::vpn_stop_amnezia_box,
            commands_modules_ext::vpn_start_tor,
            commands_modules_ext::vpn_stop_tor,
            commands_modules_ext::vpn_tor_newnym,
            commands_modules_ext::read_tor_log_tail,
            commands_modules_ext::import_vpn_profile_text,
            commands_modules_ext::pick_and_import_vpn_config,
            commands_modules_ext::remove_vpn_profile,
            commands_modules_ext::reset_vpn_traffic_stats,
            commands_modules_ext::get_vpn_traffic_details,
            commands_modules_ext::read_vpn_log_tail,
            commands_modules_ext::load_music_config,
            commands_modules_ext::save_music_config,
            commands_modules_ext::reset_music_taste_cache,
            commands_modules_ext::load_p2p_config,
            commands_modules_ext::save_p2p_config,
            commands_music::music_fetch_charts,
            commands_music::music_search_tracks,
            commands_music::music_build_wave,
            commands_music::music_resolve_stream_url,
            commands_music::music_save_track_offline,
            commands_hum::hum_proxy_info,
            commands_hum::hum_home_picks,
            commands_hum::hum_search,
            commands_hum::hum_browse,
            commands_hum::hum_get_radio,
            commands_hum::hum_resolve_stream,
            commands_hum::hum_get_lyrics,
            commands_hum::hum_get_library,
            commands_hum::hum_toggle_like,
            commands_hum::hum_record_play,
            commands_hum::hum_clear_history,
            commands_hum::hum_save_offline,
            commands_hum::hum_mpv_play,
            commands_hum::hum_mpv_command,
            commands_hum::hum_mpv_status,
            commands_playlists::list_playlists_state,
            commands_playlists::create_playlist,
            commands_playlists::rename_playlist,
            commands_playlists::delete_playlist,
            commands_playlists::reorder_playlists,
            commands_playlists::set_playlist_sort_mode,
            commands_playlists::toggle_torrent_playlist,
            commands_playlists::transfer_torrent_playlist,
            commands_playlists::reorder_playlist_torrents,
            commands_playlists::import_playlists_from_slint_db,
            commands_playlists::export_playlists_json,
            commands_playlists::import_playlists_json,
            commands_playlists::export_playlists_m3u,
            commands_playlists::restore_missing_playlist_torrents,
            commands_playlists::load_playlist_meta_cache,
            commands_playlists::save_playlist_meta_entry,
            commands_trash::list_trash_items,
            commands_trash::move_to_trash,
            commands_trash::restore_trash_items,
            commands_trash::delete_trash_items,
            commands_trash::empty_trash,
            commands_playlists::rqbit_probe,
            commands_playlists::rqbit_list_torrents,
            commands_playlists::rqbit_add_torrent,
            commands_playlists::rqbit_control_torrent,
            commands_tv::lan_bridge_status,
            commands_tv::lan_bridge_start,
            commands_tv::lan_bridge_stop,
            commands_tv::lan_list_interfaces,
            commands_tv::lan_set_preferred_ip,
            commands_tv::dlna_discover_tvs,
            commands_tv::dlna_cast_url,
            commands_tv::dlna_control_tv,
            commands_tv::dlna_get_position,
            commands_tv::dlna_seek,
            commands_tv::dlna_get_volume,
            commands_tv::dlna_set_volume,
            commands_tv::dlna_set_mute,
            commands_tv::dlna_recast_remux,
            commands_dlna_diag::dlna_get_protocol_info,
            commands_dlna_diag::dlna_self_check,
            commands_tv_probe::cast_discover_tvs,
            commands_tv_probe::cast_probe_ip,
            commands_tv_probe::tv_probe_ip,
            commands_tv_adb::tv_adb_status,
            commands_tv_adb::tv_adb_install_tools,
            commands_tv_adb::tv_adb_run_action,
            commands_cast::cast_url,
            commands_cast::cast_control,
            commands_cast::cast_seek,
            commands_cast::cast_get_status,
            commands_cast::cast_set_volume,
            commands_cast::cast_set_mute,
            commands_cast::hls_start_remux,
            commands_cast::hls_stop_remux,
            commands_cast::dlna_cast_hls,
            commands_kodi::kodi_url,
            commands_kodi::kodi_control,
            commands_kodi::kodi_seek,
            commands_kodi::kodi_get_status_cmd,
            commands_kodi::kodi_set_volume_cmd,
            commands_kodi::kodi_set_mute_cmd,
            commands_tv::load_lampa_tv_prefs,
            commands_tv::save_lampa_tv_prefs,
            commands_tv::refresh_torrent_seeds,
            commands_extra::storage_scan_categories,
            commands_extra::storage_clean_category,
            commands_extra::storage_create_db_backup,
            commands_extra::p2p_daemon_status, commands_extra::p2p_daemon_send_message,
            commands_extra::p2p_daemon_command, commands_extra::p2p_daemon_events,
            commands_extra::os_set_system_proxy,
            commands_extra::os_set_autostart,
            commands_extra::scan_user_modules,
            commands_extra::delete_profile_snapshot,
            commands_rest::tv_remux_probe_tracks,
            commands_rest::webdav_sync_upload,
            commands_rest::webdav_sync_download,
            commands_rest::webdav_check_revision,
            commands_rest::webdav_get_status,
            commands_rest::webdav_save_prefs,
            commands_rest::vpn_probe_proxy_port,
            commands_rest::vpn_check_external_ip,
            commands_rest::mpv_launch_ipc,
            commands_rest::mpv_get_status,
            commands_libreget::libreget_get_config,
            commands_libreget::libreget_save_config,
            commands_libreget::libreget_tools_status,
            commands_libreget::libreget_check_tool_update,
            commands_libreget::libreget_install_tool,
            commands_libreget::libreget_probe_url,
            commands_libreget::libreget_start_download,
            commands_libreget::libreget_list_tasks,
            commands_libreget::libreget_pause_task,
            commands_libreget::libreget_retry_task,
            commands_libreget::libreget_remove_task,
            commands_libreget::libreget_clear_completed,
            commands_libreget::libreget_open_folder,
            commands_libreget::libreget_pick_folder,
            commands_libreget::libreget_play_file,
            commands_libreget::libreget_get_lan_url,
            commands_libreget::libreget_bridge_status,
            commands_libreget::libreget_toggle_bridge,
            commands_libreget::libreget_export_extension,
            commands_libreget::libreget_import_cookies,
            commands_libreget::libreget_search_media,
            commands_libreget::libreget_resolve_audio,
            commands_playback::save_media_position, commands_playback::get_media_episode_position, commands_playback::get_player_auto_resume, commands_playback::set_player_auto_resume, commands_playback::launch_tracked_player_cmd, commands_playback::tracked_player_status, commands_vpn_routes::get_all_module_vpn_routes, commands_vpn_routes::set_module_vpn_mode, commands_vpn_routes::toggle_tracked_player_pause_cmd, commands_vpn_routes::get_lampa_tv_clients, commands_playback::list_browser_bookmarks, commands_playback::add_browser_bookmark, commands_playback::remove_browser_bookmark, commands_playback::get_browser_network_status,
            commands_playback::get_engine_restore_mode, commands_playback::set_engine_restore_mode,
            commands_playback::load_smart_playlists_prefs, commands_playback::save_smart_playlists_prefs, commands_playback::apply_secret_store_mode,
            commands_playback::get_window_state_remember, commands_playback::set_window_state_remember, commands_playback::get_playlist_meta_cache, commands_playback::save_playlist_meta_cache, commands_playback::load_ui_state, commands_playback::save_ui_state, commands_music_ext::music_record_feedback, commands_music_ext::music_get_taste_summary, commands_music_ext::create_music_playlist, commands_music_ext::rename_music_playlist, commands_music_ext::delete_music_playlist, commands_music_ext::list_music_playlist_tracks, commands_music_ext::list_music_playlist_links, commands_music_ext::toggle_music_playlist_track, commands_music_ext::transfer_music_playlist_track,
        ])
        .build(tauri::generate_context!())
        .expect("error while building AsrX Tauri v2 application")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(backend) = app.try_state::<Arc<BackendState>>() {
                    #[cfg(desktop)] if let Some(w) = app.get_webview_window("main") { crate::backend::window_state::capture_and_save_window_state(&w, &backend.userdata_dir); }
                    crate::backend::engine_restore::save_exit_snapshot_once(&backend.userdata_dir, &backend.process_mgr, backend.lan_bridge.is_running(), backend.libreget_bridge.status(&backend.userdata_dir).running);
                    crate::backend::os_utils::clear_owned_system_proxy(&backend.userdata_dir);
                    crate::backend::tv_remux_hls::stop_all_hls_sessions(&backend.userdata_dir);
                    let _ = backend.db.checkpoint_truncate();
                    backend.process_mgr.stop_all(&backend.userdata_dir);
                    crate::platform::android_bridge::stop_vpn_tun();
                    crate::platform::android_bridge::update_foreground_service(false, "", "");
                    crate::platform::macos_power::stop_keepalive();
                    crate::backend::activity_writer::flush_activity_writer();
                }
            }
        });
}
