use torrserver_core::{
    count_filters, filter_and_sort_torrents, filter_diagnostic_logs, format_bytes, format_speed,
    strings_for, AppSettings, AutostartMode, DiagnosticEvent, EngineMode, Language, ThemeMode,
    TorrentFilter, TorrentItem, TorrentSort, TorrentStatus,
};
use torrserver_infra::NetworkEndpoints;
use torrserver_platform::{
    apply_window_dark_titlebar, parse_hex_rgb, DetectedPlayer, SystemAppearance,
};
use torrserver_ui::slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};
use torrserver_ui::{
    DiagnosticLogRow, DiagnosticsState, MainWindow, MiniConsoleState, PlayerRow, Strings, Theme,
    TorrentSummaryRow,
};

use crate::downloads_bridge::DownloadsContext;
use crate::playlists_bridge::PlaylistsContext;
use crate::stage8_helpers::{apply_stage8_strings, extract_lan_short};

pub fn push_logs_to_ui(ui: &MainWindow, logs: &[DiagnosticEvent]) {
    let rows: Vec<DiagnosticLogRow> = logs
        .iter()
        .map(|ev| DiagnosticLogRow {
            timestamp: SharedString::from(ev.timestamp.as_str()),
            level: SharedString::from(ev.level.as_str()),
            message: SharedString::from(ev.message.as_str()),
        })
        .collect();
    ui.set_logs(ModelRc::new(VecModel::from(rows)));

    let ds = ui.global::<DiagnosticsState>();
    let err_cnt = logs.iter().filter(|e| e.level == torrserver_core::LogLevel::Error).count() as i32;
    let warn_cnt = logs.iter().filter(|e| e.level == torrserver_core::LogLevel::Warn).count() as i32;
    ds.set_error_count(err_cnt);
    ds.set_warn_count(warn_cnt);
    let level = ds.get_log_level_filter();
    let query = ds.get_log_search_query().to_string();
    let filtered = filter_diagnostic_logs(logs, level, &query);
    let filtered_rows: Vec<DiagnosticLogRow> = filtered
        .iter()
        .rev()
        .map(|ev| DiagnosticLogRow {
            timestamp: SharedString::from(ev.timestamp.as_str()),
            level: SharedString::from(ev.level.as_str()),
            message: SharedString::from(ev.message.as_str()),
        })
        .collect();
    ds.set_filtered_logs(ModelRc::new(VecModel::from(filtered_rows)));
}

pub fn push_engine_settings_to_ui(
    ui: &MainWindow,
    settings: &AppSettings,
    endpoints: &NetworkEndpoints,
) {
    let eng = &settings.engine;
    ui.set_engine_mode(engine_mode_to_index(eng.mode));
    ui.set_engine_port_text(SharedString::from(eng.port.to_string()));
    ui.set_engine_remote_url(SharedString::from(eng.remote_url.as_str()));
    ui.set_engine_auth_user(SharedString::from(eng.basic_auth_user.as_str()));
    ui.set_engine_selected_release(SharedString::from(eng.selected_release.as_str()));
    ui.set_engine_endpoint(SharedString::from(eng.effective_base_url()));
    ui.set_local_endpoint_url(SharedString::from(endpoints.local_url.as_str()));
    ui.set_lan_endpoint_url(SharedString::from(
        endpoints.lan_url.as_deref().unwrap_or(""),
    ));
    let mc = ui.global::<MiniConsoleState>();
    mc.set_lan_ip_short(SharedString::from(extract_lan_short(
        endpoints.lan_url.as_deref(),
        &endpoints.local_url,
    )));
    mc.set_webdav_rev_label(SharedString::from(format!("rev. {}", settings.revision)));
    ui.set_engine_cache_mb(eng.cache_size_mb as i32);
    ui.set_engine_preload_pct(eng.preload_pct as i32);
    ui.set_engine_readahead_pct(eng.readahead_pct as i32);
    ui.set_engine_connections(eng.connections_limit as i32);
    ui.set_engine_disk_cache(eng.use_disk_cache);
    ui.set_engine_ipv6(eng.ipv6);
    ui.set_engine_dlna(eng.dlna);
    ui.set_engine_rutor(eng.rutor_search);
    ui.set_engine_keep_alive(eng.keep_alive_on_exit);
    ui.set_clipboard_monitor(settings.clipboard_monitor);
}

pub fn push_players_to_ui(ui: &MainWindow, players: &[DetectedPlayer], settings: &AppSettings) {
    let sel_id = settings.player.selected_player.as_str();
    let custom_exe = settings.player.custom_exe_path.as_str();
    let rows: Vec<PlayerRow> = players
        .iter()
        .map(|p| PlayerRow {
            id: SharedString::from(p.id.as_str()),
            name: SharedString::from(p.name.as_str()),
            path: SharedString::from(p.exe_path.display().to_string()),
            selected: !sel_id.is_empty() && p.id == sel_id,
        })
        .collect();

    let mut labels = vec![SharedString::from("Системный (.m3u)")];
    let mut ids = vec![SharedString::from("")];
    let mut selected_index: i32 = 0;

    for (i, p) in players.iter().enumerate() {
        labels.push(SharedString::from(format!(
            "{} ({})",
            p.name,
            p.exe_path.display()
        )));
        ids.push(SharedString::from(p.id.as_str()));
        if !sel_id.is_empty() && p.id == sel_id {
            selected_index = (i + 1) as i32;
        }
    }

    if !custom_exe.is_empty() {
        let short_name = std::path::Path::new(custom_exe)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(custom_exe);
        labels.push(SharedString::from(format!("Свой: {short_name} ({custom_exe})")));
        ids.push(SharedString::from("__custom__"));
        if sel_id.is_empty() {
            selected_index = (labels.len() - 1) as i32;
        }
    }

    ui.set_players(ModelRc::new(VecModel::from(rows)));
    ui.set_player_option_labels(ModelRc::new(VecModel::from(labels)));
    ui.set_player_option_ids(ModelRc::new(VecModel::from(ids)));
    ui.set_selected_player_index(selected_index);
    ui.set_selected_player_id(SharedString::from(sel_id));
    ui.set_custom_player_exe(SharedString::from(custom_exe));
    ui.set_custom_player_args(SharedString::from(settings.player.custom_args.as_str()));
}

#[allow(clippy::too_many_arguments)]
pub fn push_torrents_view_to_ui(
    ui: &MainWindow,
    all_torrents: &[TorrentItem],
    playlists: &PlaylistsContext,
    downloads: &DownloadsContext,
    posters_dir: &std::path::Path,
    filter: TorrentFilter,
    sort: TorrentSort,
    down_bps: u64,
    up_bps: u64,
    cache_bytes: u64,
    ping_ms: u32,
    online: bool,
    version_label: &str,
    silo_warning: &str,
) {
    let scoped = playlists.filter_torrents(all_torrents);
    let counts = count_filters(&scoped);
    ui.set_filter_all_count(counts.all as i32);
    ui.set_filter_active_count(counts.active as i32);
    ui.set_filter_4k_count(counts.uhd_4k_hdr as i32);
    ui.set_filter_series_count(counts.series as i32);
    ui.set_filter_done_count(counts.done as i32);
    ui.set_active_filter(filter_to_index(filter));
    ui.set_active_sort(sort_to_index(sort));

    ui.set_engine_online(online);
    ui.set_engine_version_label(SharedString::from(version_label));
    ui.set_engine_silo_warning(SharedString::from(silo_warning));
    ui.set_telemetry_down(SharedString::from(format_speed(down_bps)));
    ui.set_telemetry_up(SharedString::from(format_speed(up_bps)));
    ui.set_telemetry_cache(SharedString::from(format_bytes(cache_bytes)));
    ui.set_telemetry_ping(SharedString::from(if online {
        format!("{ping_ms} ms")
    } else {
        "-- ms".to_string()
    }));

    let visible = filter_and_sort_torrents(&scoped, filter, sort);
    let rows: Vec<TorrentSummaryRow> = visible
        .into_iter()
        .map(|t| {
            let quality = t
                .tags
                .iter()
                .map(|tag| tag.label())
                .collect::<Vec<_>>()
                .join(" ");
            let is_active = matches!(t.status, TorrentStatus::Active | TorrentStatus::Buffering)
                || t.down_speed_bps > 0;
            let is_downloaded = downloads.is_torrent_downloaded(&t.hash);
            let is_queued = downloads.is_torrent_queued(&t.hash);
            let playlists_label = playlists.playlists_label_for_hash(&t.hash);
            let play_label = if t.is_series { "▶ Продолжить" } else { "▶" };
            let poster_tag = extract_poster_tag(&t.title, &quality);
            let poster_palette = (t.hash.bytes().fold(0u32, |acc, b| acc.wrapping_add(b as u32)) % 6) as i32;
            let (has_poster, poster_image) =
                crate::poster_sync::load_card_poster_cached(posters_dir, &t.hash);
            TorrentSummaryRow {
                hash: SharedString::from(t.hash.as_str()),
                title: SharedString::from(t.title.as_str()),
                tracker: SharedString::from(t.tracker.as_str()),
                quality_badge: SharedString::from(quality),
                poster_tag: SharedString::from(poster_tag),
                poster_palette,
                has_poster,
                poster_image,
                speed_text: SharedString::from(format_speed(t.down_speed_bps)),
                up_speed_text: SharedString::from(format_speed(t.up_speed_bps)),
                size_text: SharedString::from(format_bytes(t.size_bytes)),
                peers_text: SharedString::from(format!("▲ {}/{}", t.seeds, t.peers)),
                cache_text: SharedString::from(format!("RAM {}", format_bytes(t.cache_bytes))),
                pct_text: SharedString::from(format!("{}%", t.preload_pct.min(100))),
                progress: (t.preload_pct as f32 / 100.0).clamp(0.0, 1.0),
                is_active,
                play_label: SharedString::from(play_label),
                is_downloaded,
                is_queued,
                playlists_label: SharedString::from(playlists_label),
            }
        })
        .collect();
    ui.set_torrents(ModelRc::new(VecModel::from(rows)));
}

fn extract_poster_tag(title: &str, quality: &str) -> String {
    for tok in title.split(|c: char| !c.is_ascii_digit()) {
        if tok.len() == 4 && (tok.starts_with("19") || tok.starts_with("20")) {
            return tok.to_string();
        }
    }
    if quality.contains("4K") || quality.contains("2160") {
        "4K".to_string()
    } else if quality.contains("HDR") {
        "HDR".to_string()
    } else if quality.contains("1080") {
        "FHD".to_string()
    } else {
        "HD".to_string()
    }
}

pub fn apply_theme(
    ui: &MainWindow,
    settings: &AppSettings,
    appearance: &SystemAppearance,
    hwnd: isize,
) -> bool {
    let theme = ui.global::<Theme>();
    let is_dark = match settings.theme {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::Auto => appearance.is_dark,
    };
    theme.set_dark_mode(is_dark);
    apply_window_dark_titlebar(hwnd, is_dark);

    if settings.use_system_accent {
        if let Some((mut r, mut g, mut b)) = appearance.accent_hex.as_deref().and_then(parse_hex_rgb) {
            if is_dark {
                // Keep Windows accent vivid in Dark Mode (scale luminance while preserving saturation).
                let lum = 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32);
                if lum < 145.0 {
                    let scale = (175.0 / lum.max(45.0)).min(2.2);
                    r = ((r as f32) * scale + 24.0).min(255.0) as u8;
                    g = ((g as f32) * scale + 28.0).min(255.0) as u8;
                    b = ((b as f32) * scale + 32.0).min(255.0) as u8;
                }
            }
            theme.set_custom_accent(Color::from_rgb_u8(r, g, b));
            theme.set_use_custom_accent(true);
        } else {
            theme.set_use_custom_accent(false);
        }
    } else if let Some((r, g, b)) = parse_hex_rgb(settings.accent_color.trim()) {
        // Apply user-selected custom accent color (default #60CDFF in Dark / #0067C0 in Light).
        let is_default_dark_hex = settings.accent_color.trim().eq_ignore_ascii_case("#60CDFF");
        if !is_dark && is_default_dark_hex {
            theme.set_use_custom_accent(false);
        } else {
            theme.set_custom_accent(Color::from_rgb_u8(r, g, b));
            theme.set_use_custom_accent(true);
        }
    } else {
        theme.set_use_custom_accent(false);
    }
    is_dark
}

pub fn apply_strings(ui: &MainWindow, language: Language) {
    let b = strings_for(language);
    let s = ui.global::<Strings>();
    s.set_app_title(SharedString::from(b.app_title));
    s.set_nav_torrents(SharedString::from(b.nav_torrents));
    s.set_nav_search(SharedString::from(b.nav_search));
    s.set_nav_history(SharedString::from(b.nav_history));
    s.set_nav_workspace(SharedString::from(b.nav_workspace));
    s.set_nav_diagnostics(SharedString::from(b.nav_diagnostics));
    s.set_nav_settings(SharedString::from(b.nav_settings));
    s.set_nav_about(SharedString::from(b.nav_about));
    s.set_mobile_torrents(SharedString::from(b.mobile_torrents));
    s.set_mobile_search(SharedString::from(b.mobile_search));
    s.set_mobile_history(SharedString::from(b.mobile_history));
    s.set_mobile_settings(SharedString::from(b.mobile_settings));
    s.set_detach_tab(SharedString::from(b.detach_tab));
    s.set_back(SharedString::from(b.back));
    s.set_read_only_banner(SharedString::from(b.read_only_banner));
    s.set_quick_add_placeholder(SharedString::from(b.quick_add_placeholder));
    s.set_btn_add(SharedString::from(b.btn_add));
    s.set_btn_paste_add(SharedString::from(b.btn_paste_add));
    s.set_btn_open_torrent(SharedString::from(b.btn_open_torrent));
    s.set_btn_clipboard_mon(SharedString::from(b.btn_clipboard_mon));
    s.set_btn_m3u_all(SharedString::from(b.btn_m3u_all));
    s.set_btn_export_json(SharedString::from(b.btn_export_json));
    s.set_btn_import_json(SharedString::from(b.btn_import_json));
    s.set_filter_all(SharedString::from(b.filter_all));
    s.set_filter_active(SharedString::from(b.filter_active));
    s.set_filter_4k(SharedString::from(b.filter_4k));
    s.set_filter_series(SharedString::from(b.filter_series));
    s.set_filter_done(SharedString::from(b.filter_done));
    s.set_sort_newest(SharedString::from(b.sort_newest));
    s.set_sort_oldest(SharedString::from(b.sort_oldest));
    s.set_sort_name(SharedString::from(b.sort_name));
    s.set_sort_size(SharedString::from(b.sort_size));
    s.set_sort_speed(SharedString::from(b.sort_speed));
    s.set_action_play(SharedString::from(b.action_play));
    s.set_action_drop(SharedString::from(b.action_drop));
    s.set_action_magnet(SharedString::from(b.action_magnet));
    s.set_action_delete(SharedString::from(b.action_delete));
    s.set_tab_overview(SharedString::from(b.tab_overview));
    s.set_tab_files(SharedString::from(b.tab_files));
    s.set_tab_frames(SharedString::from(b.tab_frames));
    s.set_tab_peers(SharedString::from(b.tab_peers));
    s.set_btn_watch(SharedString::from(b.btn_watch));
    s.set_btn_m3u(SharedString::from(b.btn_m3u));
    s.set_status_offline(SharedString::from(b.status_offline));
    s.set_status_online(SharedString::from(b.status_online));
    s.set_settings_title(SharedString::from(b.settings_title));
    s.set_settings_engine(SharedString::from(b.settings_engine));
    s.set_engine_mode_local(SharedString::from(b.engine_mode_local));
    s.set_engine_mode_remote(SharedString::from(b.engine_mode_remote));
    s.set_engine_port(SharedString::from(b.engine_port));
    s.set_engine_remote_url(SharedString::from(b.engine_remote_url));
    s.set_engine_auth_user(SharedString::from(b.engine_auth_user));
    s.set_engine_auth_pass(SharedString::from(b.engine_auth_pass));
    s.set_engine_btn_save_conn(SharedString::from(b.engine_btn_save_conn));
    s.set_engine_matrix_section(SharedString::from(b.engine_matrix_section));
    s.set_engine_btn_download(SharedString::from(b.engine_btn_download));
    s.set_engine_btn_pick_exe(SharedString::from(b.engine_btn_pick_exe));
    s.set_engine_btn_restart(SharedString::from(b.engine_btn_restart));
    s.set_engine_net_section(SharedString::from(b.engine_net_section));
    s.set_engine_btn_copy(SharedString::from(b.engine_btn_copy));
    s.set_engine_btn_refresh_ip(SharedString::from(b.engine_btn_refresh_ip));
    s.set_engine_btn_open_web(SharedString::from(b.engine_btn_open_web));
    s.set_engine_sync_section(SharedString::from(b.engine_sync_section));
    s.set_engine_disk_cache(SharedString::from(b.engine_disk_cache));
    s.set_engine_ipv6(SharedString::from(b.engine_ipv6));
    s.set_engine_dlna(SharedString::from(b.engine_dlna));
    s.set_engine_rutor(SharedString::from(b.engine_rutor));
    s.set_engine_keep_alive(SharedString::from(b.engine_keep_alive));
    s.set_engine_btn_apply_remote(SharedString::from(b.engine_btn_apply_remote));
    s.set_engine_btn_pull_remote(SharedString::from(b.engine_btn_pull_remote));
    s.set_settings_players(SharedString::from(b.settings_players));
    s.set_players_system_default(SharedString::from(b.players_system_default));
    s.set_players_btn_rescan(SharedString::from(b.players_btn_rescan));
    s.set_players_btn_custom_exe(SharedString::from(b.players_btn_custom_exe));
    s.set_players_args_placeholder(SharedString::from(b.players_args_placeholder));
    s.set_players_btn_save_args(SharedString::from(b.players_btn_save_args));
    s.set_settings_appearance(SharedString::from(b.settings_appearance));
    s.set_settings_theme(SharedString::from(b.settings_theme));
    s.set_theme_dark(SharedString::from(b.theme_dark));
    s.set_theme_light(SharedString::from(b.theme_light));
    s.set_theme_auto(SharedString::from(b.theme_auto));
    s.set_settings_system_accent(SharedString::from(b.settings_system_accent));
    s.set_settings_language(SharedString::from(b.settings_language));
    s.set_settings_windows(SharedString::from(b.settings_windows));
    s.set_settings_autostart(SharedString::from(b.settings_autostart));
    s.set_autostart_off(SharedString::from(b.autostart_off));
    s.set_autostart_shortcut(SharedString::from(b.autostart_shortcut));
    s.set_autostart_registry(SharedString::from(b.autostart_registry));
    s.set_autostart_needs_repair(SharedString::from(b.autostart_needs_repair));
    s.set_btn_repair_autostart(SharedString::from(b.btn_repair_autostart));
    s.set_settings_min_start(SharedString::from(b.settings_min_start));
    s.set_settings_min_close(SharedString::from(b.settings_min_close));
    s.set_settings_high_priority(SharedString::from(b.settings_high_priority));
    s.set_settings_storage(SharedString::from(b.settings_storage));
    s.set_settings_data_dir(SharedString::from(b.settings_data_dir));
    s.set_settings_storage_rw(SharedString::from(b.settings_storage_rw));
    s.set_settings_storage_ro(SharedString::from(b.settings_storage_ro));
    s.set_settings_backup_now(SharedString::from(b.settings_backup_now));
    s.set_diagnostics_title(SharedString::from(b.diagnostics_title));
    s.set_diagnostics_log_header(SharedString::from(b.diagnostics_log_header));
    s.set_about_title(SharedString::from(b.about_title));
    s.set_about_changelog(SharedString::from(b.about_changelog));
    s.set_empty_torrents_title(SharedString::from(b.empty_torrents_title));
    s.set_empty_torrents_hint(SharedString::from(b.empty_torrents_hint));
    s.set_details_placeholder(SharedString::from(b.details_placeholder));
    s.set_details_refresh_meta(SharedString::from(b.details_refresh_meta));
    s.set_details_open_tracker(SharedString::from(b.details_open_tracker));
    s.set_details_note_placeholder(SharedString::from(b.details_note_placeholder));
    s.set_details_save_note(SharedString::from(b.details_save_note));
    s.set_details_files_video_only(SharedString::from(b.details_files_video_only));
    s.set_details_files_empty(SharedString::from(b.details_files_empty));
    s.set_details_frames_empty(SharedString::from(b.details_frames_empty));
    s.set_details_peers_speed_chart(SharedString::from(b.details_peers_speed_chart));
    s.set_details_peers_empty(SharedString::from(b.details_peers_empty));
    s.set_details_lightbox_close(SharedString::from(b.details_lightbox_close));
    s.set_engine_kp_key_placeholder(SharedString::from(b.engine_kp_key_placeholder));
    s.set_search_placeholder(SharedString::from(b.search_placeholder));
    s.set_search_btn_find(SharedString::from(b.search_btn_find));
    s.set_search_tab_search(SharedString::from(b.search_tab_search));
    s.set_search_tab_top24(SharedString::from(b.search_tab_top24));
    s.set_search_btn_webview(SharedString::from(b.search_btn_webview));
    s.set_search_proxy_placeholder(SharedString::from(b.search_proxy_placeholder));
    s.set_search_cookie_placeholder(SharedString::from(b.search_cookie_placeholder));
    s.set_search_btn_save_cfg(SharedString::from(b.search_btn_save_cfg));
    s.set_search_sort_seeds(SharedString::from(b.search_sort_seeds));
    s.set_search_sort_size(SharedString::from(b.search_sort_size));
    s.set_search_sort_date(SharedString::from(b.search_sort_date));
    s.set_search_sort_title(SharedString::from(b.search_sort_title));
    s.set_search_empty_title(SharedString::from(b.search_empty_title));
    s.set_search_empty_hint(SharedString::from(b.search_empty_hint));
    s.set_history_all(SharedString::from(b.history_all));
    s.set_history_favorites(SharedString::from(b.history_favorites));
    s.set_history_filter_placeholder(SharedString::from(b.history_filter_placeholder));
    s.set_history_clear_btn(SharedString::from(b.history_clear_btn));
    s.set_history_readd_btn(SharedString::from(b.history_readd_btn));
    s.set_history_empty_title(SharedString::from(b.history_empty_title));
    s.set_history_empty_hint(SharedString::from(b.history_empty_hint));
    crate::ui_strings_stage67::apply_stage67_strings(ui, &b);
    apply_stage8_strings(ui, &b);
}

pub fn theme_to_index(mode: ThemeMode) -> i32 {
    match mode { ThemeMode::Dark => 0, ThemeMode::Light => 1, ThemeMode::Auto => 2 }
}

pub fn index_to_theme(idx: i32) -> ThemeMode {
    match idx { 0 => ThemeMode::Dark, 1 => ThemeMode::Light, _ => ThemeMode::Auto }
}

pub fn lang_to_index(lang: Language) -> i32 {
    match lang { Language::Ru => 0, Language::En => 1 }
}

pub fn index_to_lang(idx: i32) -> Language {
    match idx { 1 => Language::En, _ => Language::Ru }
}

pub fn autostart_to_index(mode: AutostartMode) -> i32 {
    match mode { AutostartMode::Off => 0, AutostartMode::Shortcut => 1, AutostartMode::Registry => 2 }
}

pub fn index_to_autostart(idx: i32) -> AutostartMode {
    match idx { 1 => AutostartMode::Shortcut, 2 => AutostartMode::Registry, _ => AutostartMode::Off }
}

pub fn engine_mode_to_index(mode: EngineMode) -> i32 {
    match mode { EngineMode::Local => 0, EngineMode::Remote => 1 }
}

pub fn index_to_engine_mode(idx: i32) -> EngineMode {
    match idx { 1 => EngineMode::Remote, _ => EngineMode::Local }
}

pub fn filter_to_index(filter: TorrentFilter) -> i32 {
    match filter {
        TorrentFilter::All => 0,
        TorrentFilter::Active => 1,
        TorrentFilter::Uhd4kHdr => 2,
        TorrentFilter::Series => 3,
        TorrentFilter::Done => 4,
    }
}

pub fn index_to_filter(idx: i32) -> TorrentFilter {
    match idx {
        1 => TorrentFilter::Active,
        2 => TorrentFilter::Uhd4kHdr,
        3 => TorrentFilter::Series,
        4 => TorrentFilter::Done,
        _ => TorrentFilter::All,
    }
}

pub fn sort_to_index(sort: TorrentSort) -> i32 {
    match sort {
        TorrentSort::Newest => 0,
        TorrentSort::Oldest => 1,
        TorrentSort::Name => 2,
        TorrentSort::Size => 3,
        TorrentSort::Speed => 4,
    }
}

pub fn index_to_sort(idx: i32) -> TorrentSort {
    match idx {
        1 => TorrentSort::Oldest,
        2 => TorrentSort::Name,
        3 => TorrentSort::Size,
        4 => TorrentSort::Speed,
        _ => TorrentSort::Newest,
    }
}
