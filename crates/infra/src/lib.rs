pub mod activity_trace;
pub mod app_updater;
pub mod crash;
pub mod db;
pub mod db_browser;
pub mod db_lampa;
pub mod db_music;
pub mod db_music_custom;
pub mod db_music_playlists;
pub mod db_music_sync;
pub mod db_player;
pub mod db_stage8;
pub mod downloads;
pub mod ffmpeg_probe;
pub mod ffmpeg_tool;
pub mod github_source_backup;
pub mod history_store;
pub mod local_backup;
pub mod logging;
pub mod metadata;
pub mod monitor_store;
pub mod music_charts;
pub mod music_charts_yandex;
pub mod music_download;
pub mod music_radio;
pub mod music_search_direct;
pub mod music_search_extra;
pub mod music_search_soundcloud;
pub mod music_search_web;
pub mod music_search_yt_mirrors;
pub mod music_search_youtube;
pub mod music_tags;
pub mod music_ytdlp;
pub mod p2p_index_ro;
pub mod profile_archive;
pub mod profile_store;
pub mod search;
pub mod secrets;
pub mod series_check;
pub mod settings_store;
pub mod sidecar_hub;
pub mod sidecar_verify;
pub mod storage;
pub mod storage_providers;
pub mod table_v2_store;
pub mod torrents_backup;
pub mod torrents_import_parser;
pub mod torrserver;
pub mod updates;
pub mod vpn;
pub mod vpn_installer;
pub mod vpn_proxy;
pub mod webdav;

pub use activity_trace::{
    attach_logger_to_activity_store, current_trace_id, trace_step, trace_step_timed,
    trace_upsert, with_trace, TraceHandle, TraceScope,
};
pub use app_updater::{
    apply_downloaded_update_and_relaunch, cleanup_old_windows_exe,
    download_and_verify_release_asset, UpdateApplyOutcome,
};
pub use crash::install_panic_hook;
pub use db::{AppDatabase, DbError};
pub use db_browser::BrowserBookmark;
pub use db_music::{MusicSyncBundle, MusicSyncTrack};
pub use db_stage8::peek_recorded_app_version;
pub use downloads::{
    cast_audio_to_renderer, cast_media_to_renderer, cast_stream_to_renderer, clear_poster_cache,
    compute_file_blake3_hex, compute_storage_usage, delete_watched_downloads,
    directory_size_bytes, discover_tv_renderers, download_aria2_binary_with_proxy,
    download_via_matrix_http, effective_download_limit_mbps, format_dlna_hms,
    get_renderer_position_info, get_renderer_transport_state, get_renderer_volume,
    is_dlna_connection_error, match_aria2_file_index, merge_magnet_trackers, parse_dlna_hms, pause_renderer,
    resolve_category_download_dir, resolve_download_target_path, resume_renderer,
    sanitize_fs_segment, seek_renderer, set_renderer_mute, set_renderer_volume, stop_renderer,
    Aria2FileEntry, Aria2Manager, Aria2RuntimeState, Aria2TaskStatus, DlnaPositionInfo,
    DlnaRendererDevice, LanBridgeManager, LanBridgeState, LanBridgeTelemetry, LanMusicEntry,
    LanOfflineEntry, LanViewedEvent, MatrixDownloadOutcome, MatrixDownloadRequest,
    MatrixProgressUpdate, StreamWakeGuard, TvRemuxRegistry, TvRemuxSpec,
};
pub use storage_providers::{clear_music_temp_cache_all, compute_unified_storage_usage};
pub use github_source_backup::download_github_source_into_backup;
pub use history_store::{load_history, save_history_atomic};
pub use local_backup::{
    append_file_to_backup_manifest, collect_backup_files, create_full_local_backup,
    create_pre_upgrade_backup_if_needed, is_version_downgrade, restore_full_local_backup,
    FullBackupInfo,
};
pub use logging::{set_log_mirror_hook, AppLogger, LogMirrorHook};
pub use metadata::{
    cached_metadata_missing_ratings, clone_cached_metadata_to_hash, compact_posters_cache,
    detect_image_extension, ensure_card_thumbnail, find_cached_card_thumb_path,
    find_cached_poster_path, load_cached_genres_map, load_cached_ratings_map, load_downscaled_rgba,
    resolve_metadata_cascade, resolve_metadata_cascade_with_proxy, resolve_metadata_with_options,
    try_reuse_cached_by_title, MetadataResolveOptions, METADATA_CACHE_TTL_SECS,
    METADATA_NEGATIVE_CACHE_TTL_SECS,
};
pub use monitor_store::{append_monitor_line, save_rgba_png};
pub use music_charts::{
    fetch_music_chart, fetch_similar_artists, lookup_music_track_context, MusicTrackContext,
};
pub use music_download::{
    download_audio_to_file_proxied, download_audio_to_file_proxied_fallback,
    is_proxied_cdn_stream,
};
pub use music_radio::{
    cleanup_music_temp_cache, download_audio_to_file, download_audio_to_file_with_progress,
    extract_playable_tracks_from_torrent, extract_playable_tracks_with_options,
    fetch_itunes_track_cover, fetch_track_cover_rgba, find_cover_file_in_torrent,
    resolve_music_save_path,
};
pub use music_search_direct::{
    music_provider_health_summary, resolve_direct_track_playback_url, search_direct_music_tracks,
    search_direct_music_tracks_with_settings, DirectMusicSearchOutcome,
};
pub use music_tags::{
    apply_probe_to_track, decode_cover_bytes_to_rgba, extract_dominant_ambient_rgb,
    fix_mojibake_cp1251, probe_audio_file_metadata, replay_gain_multiplier, AudioFileProbeInfo,
};
pub use ffmpeg_probe::{
    needs_aac_transcode_for_tv, parse_ffmpeg_probe_stderr, probe_media_tracks,
    MediaAudioTrackInfo, MediaProbeResult,
};
pub use ffmpeg_tool::{
    audio_transcode_args_for_tv, download_ffmpeg_binary, extract_video_preview_frame,
    ffmpeg_binary_filename, find_ffmpeg_binary, probe_ffmpeg_version,
};
pub use music_ytdlp::{download_ytdlp_binary, find_ytdlp_binary, ytdlp_ffmpeg_args};
pub use p2p_index_ro::{read_p2p_index_verified_count, search_p2p_index_offline};
pub use profile_archive::{
    argus_snapshots_dir, export_design_layout_json, export_profile_zip,
    import_design_layout_json, list_argus_snapshots, restore_argus_snapshot, save_argus_snapshot,
    ArgusSnapshotInfo, ProfileZipOutcome,
};
pub use profile_store::{
    load_argus_profile_files, load_design_config, load_layout_config, save_design_config_atomic,
    save_layout_config_atomic, ArgusProfileFiles, LibraryPlaylistsRef, ProfileStoreError,
};
pub use table_v2_store::{
    header_config_path, load_header_config, load_per_tab_table_store, load_table_v2_config,
    load_zones_workspace_config, save_header_config_atomic, save_per_tab_table_store_atomic,
    save_table_v2_config_atomic, save_zones_workspace_config_atomic, table_v2_config_path,
    table_v2_tabs_path, zones_state_path,
};
pub use sidecar_hub::{
    inspect_all_sidecars, rollback_sidecar_override, update_sidecar_with_sha256,
    user_override_dir, SidecarEntryInfo, SidecarId, SidecarLiveSnapshot, SidecarSource,
};
pub use sidecar_verify::{
    download_bytes_verified, extract_github_asset_digest, fetch_checksum_for_asset,
    sha256_bytes_hex, verify_sha256_bytes, write_binary_atomic,
};
pub use search::{
    build_search_client, fetch_rutracker_topic_magnet, run_aggregated_search,
    run_aggregated_search_with_proxies, run_aggregated_search_with_proxy,
    run_music_search_with_proxies, run_music_search_with_proxy, run_top24_fetch,
    run_top24_fetch_with_proxies, run_top24_fetch_with_proxy, run_top_period_fetch_with_proxies,
    run_top_period_fetch_with_proxy, test_jacred_connection, test_jacred_detailed,
    JacRedTestReport, SearchAggregateOutcome,
};
pub use secrets::{
    inspect_secrets_file_mode, load_secrets_dpapi, load_secrets_master, save_secrets_dpapi,
    save_secrets_master,
};
pub use series_check::{check_series_for_update, SeriesCheckInput};
pub use settings_store::{load_settings, save_settings_atomic, SettingsStoreError};
pub use storage::{bootstrap_storage, scan_external_modules, StorageState};
pub use torrents_backup::{merge_live_with_backup, SavedTorrentRecord, TorrentsBackupStore};
pub use torrserver::{
    bundled_android_binary_path, detect_network_endpoints, discover_lan_torrservers,
    download_matrix_binary, download_matrix_binary_with_proxy, fallback_matrix_releases,
    fetch_matrix_releases, fetch_matrix_releases_with_proxy, fetch_torrent_details,
    install_local_binary, latest_direct_release, scrape_udp_targets_blocking,
    scrape_udp_trackers_blocking, validate_pe_binary, DiscoveredLanServer, EngineProbe,
    LocalEngineManager, MatriXRelease, NetworkEndpoints, SwarmCounts, TorrServerClient,
    TorrServerError, TorrServerRemoteSettings, WatchdogSnapshot,
};
pub use torrserver_core::{
    extract_config_endpoint, is_cloudflare_warp_config, replace_endpoint_in_config,
    CLOUDFLARE_WARP_ENDPOINTS, CLOUDFLARE_WARP_PUBKEY,
};
pub use updates::{
    check_github_app_update, clear_crash_log, decode_amnezia_vpn_uri, export_text_artifact,
    fetch_github_release_details, fetch_github_release_details_with_channel, inspect_crash_log,
    poll_vlc_http_position, prepare_wireproxy_ini, resolve_endpoint_host_via_doh_blocking,
    AppReleaseDetails,
};
pub use vpn_installer::{
    download_vpn_proxy_binary, find_installed_vpn_proxy, install_local_vpn_proxy_binary,
};
pub use vpn::{
    fetch_text_via_vpn_fallback, EmbeddedRustAwgBackend, EmbeddedTorBackend, ExternalAwgBackend,
    HybridVpnManager, TorRuntimeStatus, VpnBackend, VpnStartError, VpnTrafficSnapshot,
};
pub use vpn::tor_bridges::{
    extract_bridge_lines_from_text, probe_bridges_reachability, BridgeProbeReport,
};
pub use vpn::tor_pt_installer::{download_lyrebird_binary, is_lyrebird_installed};
pub use vpn_proxy::{
    build_search_http_client, probe_tor_tunnel, probe_vpn_tunnel, select_ordered_configs,
    AmneziaProxyManager, VpnRuntimeStatus,
};
pub use webdav::{sha256_hex, RemoteDbMeta, WebDavClient, WebDavLock, SYNC_LOCK_TTL_SECS};
