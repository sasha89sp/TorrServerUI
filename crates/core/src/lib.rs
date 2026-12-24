pub mod activity_log;
pub mod activity_query;
pub mod activity_types;
pub mod argus_themes;
pub mod asrx_icon_geom;
pub mod asrx_icon_render;
pub mod cli;
pub mod credits;
pub mod design_config;
pub mod diagnostics;
pub mod downloads;
pub mod downloads_ext;
pub mod downloads_search;
pub mod events;
pub mod genres;
pub mod header_registry;
pub mod history;
pub mod i18n;
pub mod icon_config;
pub mod layout_config;
pub mod metadata;
pub mod metadata_settings;
pub mod mirrors;
pub mod models;
pub mod modules;
pub mod music;
pub mod music_clean;
pub mod music_ext;
pub mod music_filter;
pub mod music_match;
pub mod music_playlists;
pub mod music_providers;
pub mod music_query;
pub mod p2p_settings;
pub mod player_models;
pub mod playlists;
pub mod power;
pub mod search;
pub mod search_advice;
pub mod series_tracker;
pub mod settings;
pub mod settings_merge;
pub mod settings_split;
pub mod storage_stats;
pub mod summary_registry;
pub mod sync;
pub mod table_catalog_actions;
pub mod table_catalog_audio_torrent;
pub mod table_catalog_general_video;
pub mod table_catalog_types;
pub mod table_config;
pub mod table_types;
pub mod table_v2_config;
pub mod table_v2_presets;
pub mod table_v2_registry;
pub mod title_clean;
pub mod torrents_logic;
pub mod ui_appearance;
pub mod updates;
pub mod vpn;
pub mod vpn_traffic;
pub mod vpn_types;
pub mod zone_layout_state;

pub use activity_log::{
    classify_logger_message, format_duration_compact_ru, format_event_disk_line,
    global_activity_store, ActivityDiskHook, ActivityEvent, ActivityFilter, ActivityStatus,
    ActivityStatusBarSummary, ActivityStore, ActivityTraceSummary, MAX_ACTIVITY_EVENTS,
    MAX_ACTIVITY_TRACES,
};
pub use argus_themes::{is_valid_hex_color, ArgusPalette, ArgusThemeId, ARGUS_ACCENT_PRESETS};
pub use design_config::{
    BadgeStyle, CapsuleConfig, CapsuleStyle, DecoratorConfig, DesignConfig, DesignSliders,
    GridMode, MotionLevel, RowStyle, SelectionStyle, DESIGN_SCHEMA_VERSION,
};
pub use asrx_icon_geom::{build_cubes, cached_cubes, palette_for, IconCube, IconPalette};
pub use asrx_icon_render::{
    render_animated_icon_frame, render_settled_slot_rgba, render_static_icon_rgba,
};
pub use icon_config::{
    IconAnimMode, IconHeaderConfig, IconHeaderIdleMode, IconMoodPreset, IconOsConfig,
    IconSplashConfig, IconStyle, IconSystemConfig,
};
pub use layout_config::{
    DeviceProfileKind, DeviceProfileLayout, FactoryCatalogItem, LayoutConfig,
    LayoutCustomPresets, ResolvedItem, ResolvedView, ResolvedZoneView, TabLayoutOverride,
    ZoneId, ZoneOverride, ZoneState, FACTORY_ZONE_CATALOG, LAYOUT_SCHEMA_VERSION,
};
pub use settings_split::{settings_from_json_compat, settings_to_split_json};
pub use header_registry::{
    HeaderConfig, HeaderPresetKind, HeaderWidgetSpec, HeaderWidgetState, WidgetPlacement,
    HEADER_WIDGET_CATALOG,
};
pub use summary_registry::{
    compute_summary_chips, default_enabled_summary_keys, summary_metric_by_key,
    SummaryComputeInput, SummaryDisplayChip, SummaryMetricId, SummaryMetricSpec, SUMMARY_METRICS,
};
pub use table_catalog_actions::{
    columns_in_group, find_column_spec, is_default_visible_column, master_column_catalog,
    ACTION_COLUMNS, MASTER_COLUMN_COUNT,
};
pub use table_catalog_audio_torrent::{AUDIO_COLUMNS, TORRENT_P2P_COLUMNS};
pub use table_catalog_general_video::{GENERAL_COLUMNS, VIDEO_COLUMNS};
pub use table_catalog_types::{
    CheckboxShowMode, ColumnDataType, ColumnGroup, ColumnPin, ColumnRuntimeState, ColumnSpec,
    DateFormatKind, HeatmapRule, SortKey, SummaryOp,
};
pub use table_v2_config::{TableV2Config, TableV2PresetSnapshot, TABLE_V2_SCHEMA_VERSION};
pub use table_v2_presets::{
    build_table_v2_preset, default_table_v2_for_tab, header_context_ru,
    is_builtin_table_v2_preset, is_music_tab_id, normalize_managed_tab_id, preset_id_for_tab,
    tab_preset_label_ru, MANAGED_VIDEO_TABS, TAB_ALL_PLAYLISTS, TAB_FAVORITES, TAB_HISTORY,
    TAB_MUSIC, TAB_MUSIC_PLAYLISTS, TAB_MUSIC_SEARCH, TAB_MUSIC_TOP_CHART, TAB_MUSIC_TOP_TRACKERS,
    TAB_MY_MUSIC, TAB_MY_TRACKS, TAB_MY_WAVE, TAB_MY_WAVE_ALL_PLAYLISTS, TAB_MY_WAVE_SUB,
    TAB_OFFLINE_DOWNLOADS, TAB_OFFLINE_DOWNLOADS_SEARCH, TAB_QUEUE, TAB_RELEASES, TAB_SEARCH,
    TAB_SEARCH_AND_TOP, TAB_TOP,
};
pub use music_clean::{
    format_replay_gain, is_lossless_format_tag, music_audio_heat, music_cache_status_label,
    music_track_group_key, split_music_clean_title_and_edition,
};
pub use table_v2_registry::{PerTabTableStore, PER_TAB_STORE_VERSION};
pub use zone_layout_state::{
    default_zone_settings, BreakpointMode, ModularZoneItem, SingleZoneSettings,
    ZonesWorkspaceConfig, ZONES_STATE_SCHEMA_VERSION,
};
pub use diagnostics::{
    analyze_bottlenecks, build_ai_markdown_snapshot, filter_diagnostic_logs, AppUpdateInfo,
    BottleneckLevel, BottleneckReport, CrashLogStatus, DiagnosticSnapshotInput, ProfilerSample,
    SelfCheckItem, SelfCheckStatus, SlowOpRecord,
};
pub use downloads::{
    format_mmss, DownloadBackendKind, DownloadSettings, DownloadStatus, LampaSyncRow,
    OfflineDownloadRecord, OfflineTrafficStats, PlaybackPosition, SeedingMode,
    StorageUsageSummary,
};
pub use downloads_ext::{
    format_files_json, infer_download_category_folder, is_quarantine_filename,
    is_ready_to_stream, matches_search_quality_filter, parse_files_json,
    selected_one_based_indices_csv, DownloadFileEntry, DownloadsOnCompleteAction,
    QueuePriorityRule,
};
pub use downloads_search::{
    classify_downloads_category, matches_downloads_search_category, DownloadsSearchCategory,
};
pub use storage_stats::{StorageCategoryStats, StorageStatsProvider, StorageStatsRegistry};
pub use events::{AppEvent, EventBus};
pub use genres::{
    is_likely_non_video_release, match_genre_filter_by_name, matches_custom_genre,
    matches_search_genre, matches_search_kind, SearchGenreFilter, SearchKindFilter,
};
pub use history::{HistoryEntry, HistoryStore, HISTORY_MAX_ITEMS};
pub use i18n::{strings_for, StringsBundle};
pub use metadata::{
    build_youtube_trailer_search_url, clean_media_title, detect_file_codec, is_valid_poster_url,
    media_title_cache_key, normalize_yo, split_media_title_variants, FrameItem, MetadataSource,
    SpeedHistory, TorrentDetailsData, TorrentMetadata, SPEED_HISTORY_POINTS,
};
pub use metadata_settings::{MetadataSettings, SearchPreviewScope};
pub use cli::CliArgs;
pub use models::{
    compute_layout_mode, format_watched_files_json, parse_quality_tags, parse_watched_files_json,
    DiagnosticEvent, EngineHealth, LayoutMode, LogLevel, PeerInfo, QualityTag, TorrentFile,
    TorrentFilter, TorrentItem, TorrentNote, TorrentSort, TorrentStatus, WorkspacePreset,
};
pub use modules::{AppModule, BuiltinModule, ExternalPluginDescriptor, ModuleRegistry};
pub use music::{
    audio_extension, audio_mime_for_filename, estimate_duration_ms, format_music_duration,
    format_taste_summary_ru, infer_genre_tags, is_acceptable_audio_file,
    is_acceptable_wave_audio_file, is_audio_filename, is_lossless_audio_filename,
    is_rejected_music_torrent, is_rejected_music_torrent_with_genre, parse_track_metadata,
    pick_next_wave_query, pick_smart_wave_query, rutor_music_category_id,
    rutracker_forum_ids_for_genre, sanitize_windows_filename, torrent_has_cue_album_image,
    track_dedup_key, MusicChartItem, MusicDiscoveryLevel, MusicGenre, MusicLanguageFilter,
    MusicMood, MusicQualityPref, MusicReleaseItem, MusicSearchFormat, MusicSettings, MusicSubgenre,
    MusicTasteEntry, MusicTopMode, MusicTopPeriod, MusicTrack, MusicVibeFilter, MusicWaveFilter,
};
pub use music_ext::{rgb_to_hex, MusicRepeatMode, PinnedMusicPlaylist, SleepTimerPreset};
pub use music_match::{
    clean_music_search_query, music_query_track_relevance, music_track_match_score,
    strip_track_noise, transliterate_cyrillic_to_latin,
};
pub use music_playlists::{
    parse_m3u_playlist, split_playlist_artist_title, CustomMusicPlaylist, M3uParsedEntry,
};
pub use music_providers::{MusicProviderId, MusicProviderSettings};
pub use music_query::pick_smart_wave_query_with_chart;
pub use player_models::{
    eq_preset_gains, format_player_time, parse_timecode_to_secs, PlayerAudioDevice, PlayerBookmark,
    PlayerCacheRange, PlayerChapterInfo, PlayerPlaylistEntry, PlayerRenderMode,
    PlayerStatsSnapshot, PlayerTrackInfo, PlayerTrackKind, EQ_BAND_FREQS,
};
pub use playlists::{
    export_playlist_json, export_playlist_m3u, extract_episode_code, select_next_unwatched_file,
    Playlist, PlaylistExportBundle, PlaylistExportItem, PlaylistSettings, SmartPlayTarget,
    PLAYLIST_ALL_ID, PLAYLIST_MINE_ID, PLAYLIST_SHARED_ID,
};
pub use power::{
    format_power_remaining, power_minutes_from_index, PowerAction, PowerTrigger,
    POWER_COUNTDOWN_WARNING_SECS, POWER_DURATION_PRESETS_MIN,
};
pub use search::{
    build_all_versions_query, curate_for_simple_mode, deduplicate_search_results,
    extract_infohash_from_magnet, filter_and_sort_search_results,
    filter_and_sort_search_results_with_genres, is_camrip_release, parse_human_size, SearchProvider,
    SearchProviderFilter, SearchQualityFilter, SearchResult, SearchSort, SearchTopPeriod,
};
pub use search_advice::{analyze_search_result, SearchAdvice, SearchAdviceKind};
pub use series_tracker::{
    extract_max_episode_number, extract_season_number, format_series_update_badge,
    SeriesTrackerSettings, SeriesUpdateNotice,
};
pub use p2p_settings::P2pSettings;
pub use settings::{
    merge_settings, validate_schema_version, AppSettings, AutostartMode, EngineMode,
    EngineSettings, Language, LinkOpenMode, MobileStatusBarPos, PlayerSettings, SearchSettings,
    SecretStoreMode, SettingsMergeResult, SettingsVersionError, SidebarMode, ThemeMode,
    WindowGeometry, SETTINGS_SCHEMA_VERSION,
};
pub use sync::{
    default_module_order, default_workspace_presets, is_newer_version, BackupSchedule,
    DbConflictResolution, SecretBundle, WebDavProvider, WebDavSettings, WorkspaceLayoutPayload,
    WorkspaceSettings,
};
pub use table_config::{
    compute_seeds_heat, compute_size_heat, split_clean_title_and_release, TableActionId,
    TableActionState, TableColumnId, TableColumnState, TableConfig, TableDensity, TablePreset,
    TableWidthMode,
};
pub use torrents_logic::{
    build_magnet_with_trackers, count_filters, detect_is_series, extract_magnet_from_clipboard,
    filter_and_sort_torrents, format_bytes, format_speed, normalize_magnet_or_hash,
    percent_encode_basic, FilterCounts,
};
pub use ui_appearance::{
    AnimationMode, MonoFontPreset, NavPosition, UiAppearanceSettings, UiFontPreset,
};
pub use updates::{
    expected_os_asset_keywords, normalize_update_repo, parse_sha256_checksums, releases_page_url,
    DEFAULT_UPDATE_REPO,
};
pub use credits::{OpenSourceCredit, OPEN_SOURCE_CREDITS};
pub use mirrors::{
    append_mirror_if_missing, is_onion_url, normalize_mirror_url, parse_mirror_list,
    DEFAULT_RUTOR_MIRRORS, DEFAULT_RUTRACKER_MIRRORS, RUTRACKER_ONION_MIRROR,
};
pub use vpn::{
    extract_config_endpoint, is_cloudflare_warp_config, parse_amnezia_import,
    parse_secret_vpn_configs, replace_endpoint_in_config, split_host_port, AmneziaConfigEntry,
    AmneziaConfigMeta, AmneziaMode, AmneziaSettings, TrackerFailCache, CLOUDFLARE_WARP_ENDPOINTS,
    CLOUDFLARE_WARP_PUBKEY, TRACKER_DIRECT_TTL_SECS,
};
pub use vpn_traffic::{current_month_key, VpnTrafficStats};
pub use vpn_types::{
    detect_awg2_unsupported_params, parse_awg_obfs_params, AwgObfsParams, SysProxyTarget,
    TorSettings, VpnBackendKind, VpnRouteMode, VpnRoutingScope,
};
