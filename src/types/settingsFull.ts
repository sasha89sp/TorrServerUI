/**
 * Complete typed schema for all 14 Settings tabs in AsrX (Tauri v2),
 * matching 100% of fields from Slint crates/core/src/settings.rs and settings cards.
 */

export interface EngineFullSettings {
  mode: 'local' | 'remote';
  port: number;
  remote_url: string;
  basic_auth_user: string;
  basic_auth_pass: string;
  selected_release: string;
  cache_size_mb: number;
  preload_pct: number;
  readahead_pct: number;
  connections_limit: number;
  use_disk_cache: boolean;
  ipv6: boolean;
  dlna: boolean;
  rutor_search: boolean;
  keep_alive_on_exit: boolean;
  low_memory_mode: boolean;
  check_releases_on_start: boolean;
  seeds_refresh_interval_secs: number;
}

export interface AppearanceExtraSettings {
  ui_font_preset: 'default' | 'segoe_ui_variable' | 'inter' | 'roboto';
  mono_font_preset: 'default' | 'cascadia_mono' | 'consolas' | 'jetbrains_mono';
  compact_density: boolean;
  show_top_search_bar: boolean;
  link_open_mode: 'browser' | 'in_app';
  mobile_hide_bottom_nav: boolean;
  mobile_status_bar_pos: 'top' | 'bottom' | 'hidden';
  simple_mode: boolean;
  show_sparklines_diag: boolean;
  show_sparklines_torrents: boolean;
  heat_tint_metrics: boolean;
  show_sidebar_badges: boolean;
  show_status_bar: boolean;
  show_status_activity: boolean;
  show_status_telemetry: boolean;
  show_status_mode_switcher: boolean;
}

export interface SystemExtraSettings {
  high_priority_mode: boolean;
  minimize_on_start: boolean;
  refresh_lan_on_wake: boolean;
  wake_lock_enabled: boolean;
  os_notifications_enabled: boolean;
  remember_position: boolean;
  custom_player_args: string;
}

export interface SearchFullSettings {
  enable_rutor: boolean;
  enable_rutracker: boolean;
  enable_jacred: boolean;
  jacred_url: string;
  jacred_api_key: string;
  rutor_url: string;
  rutracker_url: string;
  rutracker_proxy: string;
  rutracker_cookie: string;
  series_tracker_enabled: boolean;
  series_check_interval_h: 3 | 6 | 12 | 24;
}

export interface MetadataFullSettings {
  auto_fetch: boolean;
  sync_posters_to_matrix: boolean;
  prefer_ru_for_cyrillic: boolean;
  skip_frames: boolean;
  compact_posters_only: boolean;
  search_preview_scope: 'all_matches' | 'selected_only' | 'full_query';
  enable_tracker_html: boolean;
  enable_kp_api: boolean;
  enable_tmdb_api: boolean;
  enable_kp_xml_rating: boolean;
  enable_ruwiki: boolean;
  enable_itunes: boolean;
  enable_imdb: boolean;
  enable_tvmaze: boolean;
  kinopoisk_api_key: string;
  tmdb_api_key: string;
  show_ratings_overview: boolean;
  show_ratings_cards: boolean;
  show_trailer_button: boolean;
}

export interface DownloadsFullSettings {
  backend: 'rqbit' | 'aria2c' | 'hybrid' | 'matrix';
  seeding_enabled: boolean;
  seeding_wifi_only: boolean;
  seeding_stop_mode: 'manual' | 'ratio_1' | 'ratio_2' | 'time_2h' | 'app_open';
  upload_limit_mb: 0 | 1 | 2 | 5 | 10;
  auto_pause_on_video: boolean;
  rqbit_upnp_enabled: boolean;
  rqbit_dht_pex_enabled: boolean;
  aria2_file_alloc_trunc: boolean;
  lan_bridge_enabled: boolean;
  lan_bridge_expose_offline: boolean;
  lan_bridge_auto_mark_viewed: boolean;
  dlna_server_enabled: boolean;
  lan_bridge_port: number;
  selected_tv_name: string;
}

export interface VpnFullSettings {
  mode: 'off' | 'auto' | 'always';
  backend: 'external' | 'embedded' | 'auto';
  fallback_to_direct: boolean;
  sys_proxy_enabled: boolean;
  sys_proxy_target: 'awg' | 'tor';
  tor_enabled: boolean;
  tor_idle_sleep_min: 0 | 10 | 15 | 30;
  tor_bridges_text: string;
}

export interface WebDavFullSettings {
  default_playlist: string;
  hide_other_playlists: boolean;
  publish_selected_only: boolean;
  published_playlists: string[];
  secret_store_mode: 'dpapi' | 'master_password';
  webdav_provider: 'yandex' | 'mailru' | 'custom';
  webdav_custom_url: string;
  webdav_folder: string;
  webdav_user: string;
  backup_schedule: 'off' | 'daily' | 'every_3d' | 'weekly';
  backup_include_secrets: boolean;
}

export interface MusicProviderItem {
  key: string;
  label: string;
  enabled: boolean;
}

export interface MusicFullSettings {
  show_bottom_player: boolean;
  show_sidebar_player: boolean;
  auto_download_liked: boolean;
  auto_seed_saved: boolean;
  auto_pause_on_video: boolean;
  pause_on_headphone_unplug: boolean;
  replay_gain_enabled: boolean;
  crossfade_enabled: boolean;
  ytdlp_enabled: boolean;
  quality_pref: 'any' | 'mp3' | 'flac';
  discovery_level: 'favorites_85' | 'balanced_75' | 'discovery_50';
  providers: MusicProviderItem[];
  custom_provider_name: string;
  custom_provider_url: string;
}

export interface P2pFullSettings {
  enabled: boolean;
  relay_only: boolean;
  bootstrap_repo: string;
  custom_relays: string;
  group_ttl_days: number;
  blobs_limit_gb: number;
  preserve_links: boolean;
}

export interface FullSettingsSections {
  engine: EngineFullSettings;
  appearance_extra: AppearanceExtraSettings;
  system_extra: SystemExtraSettings;
  search: SearchFullSettings;
  metadata: MetadataFullSettings;
  downloads: DownloadsFullSettings;
  vpn: VpnFullSettings;
  webdav: WebDavFullSettings;
  music: MusicFullSettings;
  p2p: P2pFullSettings;
}
