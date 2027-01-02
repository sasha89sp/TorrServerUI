export type TopPlayMode = 'auto' | 'ask' | 'list';
export type TopReleaseProfile = 'auto' | 'light_6gb' | 'hd_1080p' | 'max_4k' | 'tv_compat';

export interface SearchSettingsConfig {
  rutor_url: string;
  rutracker_url: string;
  jacred_url: string;
  rutracker_proxy: string;
  enable_rutor: boolean;
  enable_rutracker: boolean;
  enable_jacred: boolean;
  show_search_inspector: boolean;
  smart_omnibox_enabled: boolean;
  top_play_mode: TopPlayMode;
  top_release_profile: TopReleaseProfile;
}

export const DEFAULT_SEARCH_SETTINGS: SearchSettingsConfig = {
  rutor_url: 'https://rutor.info',
  rutracker_url: 'https://rutracker.org',
  jacred_url: 'auto',
  rutracker_proxy: '',
  enable_rutor: true,
  enable_rutracker: true,
  enable_jacred: true,
  show_search_inspector: true,
  smart_omnibox_enabled: false,
  top_play_mode: 'auto',
  top_release_profile: 'auto',
};

export interface SearchSecretsStatus {
  has_jacred_api_key: boolean;
  has_rutracker_cookie: boolean;
  jacred_masked: string;
  cookie_masked: string;
}

export interface JacRedProbeResult {
  ok: boolean;
  mirror: string;
  hits: number;
  latency_ms: number;
  message: string;
}

export const JACRED_MIRROR_PRESETS: { value: string; label: string }[] = [
  { value: 'auto', label: 'Все 12 публичных зеркал (auto)' },
  { value: 'https://jac.red', label: 'https://jac.red' },
  { value: 'https://ru.jac.black', label: 'https://ru.jac.black' },
  { value: 'https://ru.jacred.stream', label: 'https://ru.jacred.stream' },
  { value: 'https://jac-red.ru', label: 'https://jac-red.ru' },
  { value: 'https://jacred.su', label: 'https://jacred.su' },
  { value: 'http://jacblack.ru:9117', label: 'http://jacblack.ru:9117' },
  { value: 'https://jr.maxvol.pro', label: 'https://jr.maxvol.pro' },
  { value: 'https://jacred.viewbox.dev', label: 'https://jacred.viewbox.dev' },
  { value: 'https://jac.stull.xyz', label: 'https://jac.stull.xyz' },
  { value: 'https://nmjc.duckdns.org', label: 'https://nmjc.duckdns.org' },
  { value: 'http://127.0.0.1:9117', label: 'http://127.0.0.1:9117' },
];

export type EngineMode = 'local' | 'remote';

export interface EngineSettingsConfig {
  mode: EngineMode;
  port: number;
  remote_url: string;
  basic_auth_user: string;
  selected_release: string;
  custom_binary_path: string;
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
  seeds_refresh_interval_secs: number;
  idle_autostop_mins: number;
  wake_on_lan_request: boolean;
  auto_drop_cache_after_stream: boolean;
}

export const DEFAULT_ENGINE_SETTINGS: EngineSettingsConfig = {
  mode: 'local',
  port: 8090,
  remote_url: 'http://127.0.0.1:8090',
  basic_auth_user: '',
  selected_release: 'auto',
  custom_binary_path: '',
  cache_size_mb: 64,
  preload_pct: 50,
  readahead_pct: 95,
  connections_limit: 25,
  use_disk_cache: false,
  ipv6: false,
  dlna: true,
  rutor_search: false,
  keep_alive_on_exit: false,
  low_memory_mode: true,
  seeds_refresh_interval_secs: 60,
  idle_autostop_mins: 0,
  wake_on_lan_request: false,
  auto_drop_cache_after_stream: false,
};

export type PlayerFallbackMode = 'builtin_hls' | 'ask' | 'off';
export type BuiltinPlayerEngine = 'auto' | 'hlsjs' | 'native';

export interface PlayerSettingsConfig {
  use_embedded_player: boolean;
  render_mode: 'auto' | 'gpu' | 'sw';
  remember_position: boolean;
  auto_hide_osd_secs: number;
  volume_boost_max: number;
  selected_player: string;
  custom_exe_path: string;
  custom_args: string;
  player_fallback_mode: PlayerFallbackMode;
  builtin_player_engine: BuiltinPlayerEngine;
  auto_pick_single_file: boolean;
  startup_status_hints: boolean;
}

export const DEFAULT_PLAYER_SETTINGS: PlayerSettingsConfig = {
  use_embedded_player: true,
  render_mode: 'auto',
  remember_position: true,
  auto_hide_osd_secs: 3,
  volume_boost_max: 150,
  selected_player: '',
  custom_exe_path: '',
  custom_args: '',
  player_fallback_mode: 'builtin_hls',
  builtin_player_engine: 'auto',
  auto_pick_single_file: true,
  startup_status_hints: true,
};

export type DownloadBackendKind = 'rqbit' | 'matrix';
export type SeedingMode = 'off' | 'ratio1' | 'ratio2' | 'timed_hours' | 'until_exit';
export type DownloadsOnCompleteAction = 'nothing' | 'stop_seeding' | 'sleep_pc';

export interface DownloadSettingsConfig {
  backend: DownloadBackendKind;
  speed_limit_mbps: number;
  upload_limit_mbps: number;
  parallel_downloads: number;
  seeding_enabled: boolean;
  seeding_wifi_only: boolean;
  seeding_time_limit_mins: number;
  seeding_mode: SeedingMode;
  auto_pause_on_play: boolean;
  fallback_matrix: boolean;
  rqbit_bt_port: number;
  rqbit_upnp_enabled: boolean;
  rqbit_dht_pex_enabled: boolean;
  custom_downloads_dir: string;
  wake_lock_enabled: boolean;
  wake_lock_on_lan_stream: boolean;
  refresh_lan_on_wake: boolean;
  check_matrix_releases_on_start: boolean;
  lan_bridge_enabled: boolean;
  lan_bridge_port: number;
  lan_bridge_expose_offline_only: boolean;
  lan_bridge_auto_mark_viewed: boolean;
  dlna_server_enabled: boolean;
  preferred_tv_udn: string;
  category_folders: boolean;
  quiet_schedule_enabled: boolean;
  quiet_limit_mbps: number;
  on_complete_action: DownloadsOnCompleteAction;
  search_history: string[];
}

export const DEFAULT_DOWNLOAD_SETTINGS: DownloadSettingsConfig = {
  backend: 'rqbit',
  speed_limit_mbps: 0,
  upload_limit_mbps: 2,
  parallel_downloads: 2,
  seeding_enabled: false,
  seeding_wifi_only: true,
  seeding_time_limit_mins: 120,
  seeding_mode: 'ratio1',
  auto_pause_on_play: true,
  fallback_matrix: true,
  rqbit_bt_port: 51513,
  rqbit_upnp_enabled: true,
  rqbit_dht_pex_enabled: true,
  custom_downloads_dir: '',
  wake_lock_enabled: true,
  wake_lock_on_lan_stream: true,
  refresh_lan_on_wake: true,
  check_matrix_releases_on_start: true,
  lan_bridge_enabled: true,
  lan_bridge_port: 8091,
  lan_bridge_expose_offline_only: true,
  lan_bridge_auto_mark_viewed: true,
  dlna_server_enabled: true,
  preferred_tv_udn: '',
  category_folders: true,
  quiet_schedule_enabled: false,
  quiet_limit_mbps: 5,
  on_complete_action: 'nothing',
  search_history: [],
};
