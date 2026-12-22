#[cfg(target_os = "android")]
pub mod android_audio;
pub mod android_bridge;
pub mod android_logcat;
pub mod android_share;
pub mod android_video;
pub mod audio_player;
#[cfg(all(not(target_os = "android"), feature = "rodio-audio"))]
mod audio_player_desktop;
#[cfg(all(not(target_os = "android"), not(feature = "rodio-audio")))]
mod audio_player_mpv;
#[cfg(all(not(target_os = "android"), feature = "rodio-audio"))]
mod audio_seek_fallback;
pub mod autostart;
pub mod bundled_player;
pub mod capabilities;
pub mod clipboard;
pub mod dialogs;
pub mod dpapi;
pub mod embedded_player;
mod embedded_player_ffi;
mod embedded_player_filters;
mod embedded_player_queries;
pub mod media_controls;
pub mod notify;
pub mod os_icon;
pub mod paths;
pub mod player;
pub mod player_ipc;
pub mod power;
pub mod priority;
pub mod process_guard;
pub mod profiler;
pub mod single_instance;
pub mod theme;
pub mod tray;
pub mod voice_recorder;
pub mod webview_macos;
pub mod webview_win;
pub mod win_capture;
pub mod win_icon;
pub mod win_proxy;
pub mod window_win;

pub use android_bridge::{
    android_internal_data_dir, android_log_error, android_log_info, android_log_warn,
    android_native_library_dir, android_safe_insets_dp, init_android_runtime,
    install_apk_from_path, is_android_tv, open_in_app_url, show_android_startup_error,
    ApkInstallPrompt,
};
pub use android_share::try_native_share;
pub use android_video::{
    open_builtin_video_player, prefer_builtin_android_player, set_prefer_builtin_android_player,
};
pub use audio_player::{AudioPlaybackState, AudioSnapshot, AudioSource, NativeAudioPlayer};
pub use autostart::{apply_autostart, inspect_autostart, AutostartStatus};
pub use bundled_player::{
    bundled_mpv_filename, find_bundled_mpv_exe, find_bundled_mpv_exe_with_root, BUNDLED_MPV_ID,
};
pub use capabilities::{
    free_disk_space_bytes, is_android_foreground_service_active, is_unmetered_wifi_network,
    open_directory_in_file_manager, reveal_in_file_manager, set_android_foreground_service,
    set_executable_permission, PlatformCapabilities, WakeLockGuard,
};
pub use clipboard::{get_clipboard_text, set_clipboard_text};
pub use dialogs::{
    pick_any_file, pick_directory, pick_executable_file, pick_identity_backup_file,
    pick_json_file, pick_torrent_file, pick_vpn_conf_file, save_json_file, save_zip_file,
};
pub use dpapi::{dpapi_protect, dpapi_unprotect};
pub use embedded_player::{
    create_video_child_hwnd, destroy_video_child_hwnd, get_parent_client_size,
    position_video_child_hwnd, probe_libmpv_library, EmbeddedOpenOptions, EmbeddedPlayerSession,
    EmbeddedRenderBackend,
};
pub use media_controls::{poll_android_media_action, OsMediaControls, OsMediaEvent};
pub use notify::send_os_notification;
pub use paths::{
    probe_directory_writable, resolve_data_paths, resolve_portable_path, to_portable_path,
    DataPaths, LegacyPaths,
};
pub use player::{
    discover_video_players, launch_video_player, launch_video_player_with_title, DetectedPlayer,
};
pub use player_ipc::{launch_video_player_with_ipc, PlayerIpcHandle, PlayerLaunchRequest};
pub use power::{execute_power_action, supports_os_power_actions};
pub use priority::{set_current_process_high_priority, set_process_priority_by_pid};
pub use process_guard::{
    init_process_guard, register_sidecar_child, register_sidecar_pid,
    terminate_orphaned_process_by_exe, unregister_sidecar_pid,
};
pub use profiler::{launch_external_module, sample_pid_memory_bytes, ProcessProfiler};
pub use single_instance::{
    acquire_single_instance, acquire_single_instance_with_wait, data_dir_fingerprint,
    wait_for_parent_exit, SingleInstanceGuard, SingleInstanceOutcome,
};
pub use theme::{detect_system_appearance, parse_hex_rgb, SystemAppearance};
pub use tray::{TrayAction, TrayHandle, TrayIconUpdater, TrayLabels};
pub use voice_recorder::{
    is_voice_recording, start_voice_recording, stop_voice_recording, RecordedVoiceNote,
    MAX_VOICE_RECORD_SECS,
};
pub use webview_macos::{open_in_app_webview, run_macos_webview_subprocess};
pub use webview_win::{open_rutracker_webview, open_url_webview, WebViewEvent};
pub use win_capture::capture_window_rgba;
pub use win_proxy::{
    cleanup_stale_asrx_win_proxy, enable_windows_system_proxy, restore_windows_system_proxy,
    supports_windows_system_proxy, WinProxySnapshot,
};
pub use os_icon::{apply_android_launcher_icon_alias, apply_os_window_icon_rgba};
pub use win_icon::{apply_window_icon, init_windows_app_identity};
pub use window_win::{
    apply_window_dark_titlebar, apply_window_geometry, capture_window_geometry,
    clamp_geometry_dimensions, hide_native_window, install_torrent_drop_handler, open_url_in_browser,
    restore_and_focus_window, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};


pub fn os_summary() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}
