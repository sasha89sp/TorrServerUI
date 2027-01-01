import type { HeaderConfig, PerTabTableStore } from './tableV2';

export type ThemeId =
  | 'argus_graphite'
  | 'midnight_slate'
  | 'warm_obsidian'
  | 'deep_nord'
  | 'pure_dark'
  | 'light_mica';

export type GridMode = 'none' | 'rows_only' | 'full';
export type CapsuleStyle = 'outline' | 'soft' | 'pill';
export type RowStyle = 'flat' | 'zebra';
export type SelectionStyle = 'left_bar' | 'soft_fill' | 'outline';
export type BadgeStyle = 'outline' | 'soft' | 'plain';
export type MotionLevel = 'off' | 'subtle' | 'fluent';
export type DeviceProfileId = 'desktop' | 'tablet' | 'android' | 'tv';
export type NavPosition = 'left' | 'top';
export type WidthMode = 'auto' | 'full';
export type DateFormatKind = 'dd.mm.yy' | 'dd_mon_yy' | 'relative';
export type SearchPresetId = 'movies' | 'all_torrents' | 'music';
export type SearchMusicSourceFilter = 'all' | 'parsers' | 'trackers';

export type IconStyleId =
  | 'classic_blue'
  | 'argus_dark'
  | 'nobg_white_x'
  | 'nobg_blue_x';

export type IconAnimMode =
  | 'swarm'
  | 'tetris'
  | 'vortex'
  | 'live'
  | 'scatter_hover'
  | 'random'
  | 'off';

export type IconHeaderIdleMode = 'static' | 'scatter_hover';

export interface IconSystemConfig {
  enabled: boolean;
  grid_size: 14 | 18 | 24;
  seam_opacity_pct: number;
  splash: {
    style: IconStyleId;
    mode: Exclude<IconAnimMode, 'live' | 'scatter_hover'>;
    glow_on_complete: boolean;
  };
  header: {
    style: IconStyleId;
    idle_mode: IconHeaderIdleMode;
    hover_click_mode: Exclude<IconAnimMode, 'random' | 'scatter_hover'>;
    active_task_live: boolean;
  };
  os_icon: {
    taskbar_style: IconStyleId;
    tray_style: IconStyleId;
    sync_with_header: boolean;
  };
}

export interface DesignSliders {
  font_px: number;
  table_row_px: number;
  settings_row_px: number;
  poster_px: number;
  radius_px: number;
  left_nav_px: number;
  inspector_px: number;
  search_px: number;
  header_r1_px: number;
  header_r2_px: number;
  header_sb_px: number;
  bottom_sb_px: number;
  settings_col2_px: number;
  settings_col3_px: number;
}

export interface DesignConfig {
  schema_version: 2;
  theme: ThemeId;
  accent: string;
  use_system_accent: boolean;
  hide_gear_buttons: boolean;
  grid: { mode: GridMode; opacity_pct: number };
  capsules: {
    enabled: boolean;
    style: CapsuleStyle;
    width_px: number;
    height_px: number;
  };
  sizes: DesignSliders;
  decorators: {
    mica_glow_pct: number;
    heatmaps: boolean;
    progress_underline: boolean;
    row_style: RowStyle;
    selection_style: SelectionStyle;
    badge_style: BadgeStyle;
    ambient_poster_tint: boolean;
    active_row_pulse: boolean;
    cell_sparklines: boolean;
    motion_level: MotionLevel;
    panel_depth_contrast?: boolean;
    accent_thead_tint?: boolean;
    expanded_card_accent?: boolean;
    soft_metric_pills?: boolean;
  };
  icon_system: IconSystemConfig;
}

export type ZoneId =
  | 'left_nav'
  | 'quick_settings'
  | 'header'
  | 'header_status'
  | 'table'
  | 'inspector'
  | 'bottom_status';

export interface ZoneConfig {
  visible: boolean;
  collapsed?: boolean;
  grid: GridMode | 'inherit';
  capsules: CapsuleStyle | 'off' | 'inherit';
  scope?: 'global' | 'tab';
}

export type TabId =
  | 'search_and_top'
  | 'search'
  | 'top'
  | 'releases'
  | 'offline_downloads'
  | 'offline_downloads_search'
  | 'history'
  | 'favorites'
  | 'trash'
  | 'all_playlists'
  | 'music'
  | 'my_music'
  | 'my_tracks'
  | 'queue'
  | 'music_playlists'
  | 'my_wave'
  | 'hum'
  | 'my_wave_sub'
  | 'my_wave_all_playlists'
  | 'libreget'
  | 'community'
  | 'constructor'
  | 'settings';

export type LeftBlockKey = 'nav' | 'audio' | 'quick_panel';
export type CenterSlotKey =
  | 'widgets'
  | 'search'
  | 'quick_1'
  | 'quick_2'
  | 'playlists'
  | 'albums';

export type SettingsTabId =
  | 'appearance'
  | 'layout'
  | 'tables_panels'
  | 'playlists'
  | 'system'
  | 'animations'
  | 'matrix'
  | 'search_cfg'
  | 'metadata'
  | 'downloads'
  | 'vpn'
  | 'webdav'
  | 'storage'
  | 'music'
  | 'p2p'
  | 'notifications'
  | 'diagnostics'
  | 'about';

export type BottomStatusWidgetId =
  | 'online'
  | 'awg'
  | 'tor'
  | 'webdav'
  | 'lampa_tv'
  | 'services'
  | 'power'
  | 'mini_player'
  | 'speed_spark'
  | 'vpn_speed'
  | 'activity'
  | 'cpu_ram'
  | 'profile'
  | 'version';

export type TelemetryWidgetId = 'spark' | 'dl' | 'ul' | 'cache' | 'ping';

export type TelemetryBarPosition = 'above_table' | 'above_bottom' | 'hidden';

export type TopStatusSection =
  | 'my_wave'
  | 'offline_downloads'
  | 'releases'
  | 'search'
  | 'history'
  | 'trash'
  | 'hum'
  | 'libreget'
  | 'settings';
export type TopStatusMode = 'cards' | 'slim';

export interface TopStatusConfig {
  mode: TopStatusMode;
  perSection: Record<TopStatusSection, string[]>;
  showHeaderBtn: boolean;
  showTableBtn: boolean;
}

export interface WorkspaceDesignSnapshot {
  theme?: ThemeId;
  accent?: string;
  use_system_accent?: boolean;
  hide_gear_buttons?: boolean;
  grid?: { mode: GridMode; opacity_pct: number };
  capsules?: {
    enabled: boolean;
    style: CapsuleStyle;
    width_px: number;
    height_px: number;
  };
  sizes?: Partial<DesignSliders>;
  decorators?: Partial<DesignConfig['decorators']>;
  icon_system?: IconSystemConfig;
}

export interface WorkspacePreset {
  id: string;
  label: string;
  zones: Record<ZoneId, boolean>;
  zone_styles?: Partial<
    Record<
      ZoneId,
      {
        grid?: ZoneConfig['grid'];
        capsules?: ZoneConfig['capsules'];
        collapsed?: boolean;
        scope?: ZoneConfig['scope'];
      }
    >
  >;
  header_rows?: 1 | 2 | 3;
  nav_collapsed?: boolean;
  nav_position?: NavPosition;
  nav_tree_mode?: boolean;
  panels_swapped?: boolean;
  left_blocks?: Partial<Record<LeftBlockKey, boolean>>;
  nav_order?: NavModuleItemConfig[];
  tab_center_slots?: Record<string, Partial<Record<CenterSlotKey, boolean>>>;
  tab_zone_overrides?: Record<string, Partial<Record<ZoneId, Partial<ZoneConfig>>>>;
  tab_sort_overrides?: Record<string, { sort_col?: string; sort_dir?: 'asc' | 'desc' }>;
  tab_row_view_modes?: Record<string, 'compact' | 'expanded_poster'>;
  table_store?: PerTabTableStore;
  header_config?: HeaderConfig;
  top_status_config?: TopStatusConfig;
  telemetry_bar_position?: TelemetryBarPosition;
  telemetry_bar_widgets?: TelemetryWidgetId[];
  bottom_status_widgets?: BottomStatusWidgetId[];
  show_slot_restore_bar?: boolean;
  width_mode?: WidthMode;
  date_format?: DateFormatKind;
  hover_freeze?: boolean;
  show_dev_toolbar?: boolean;
  sidebar_power_expanded?: boolean;
  design_snapshot?: WorkspaceDesignSnapshot;
}

export interface NavModuleItemConfig {
  id: TabId;
  visible: boolean;
}

export interface LayoutConfig {
  schema_version: 2;
  active_device_profile: DeviceProfileId;
  sync_search_position: boolean;
  nav_position: NavPosition;
  header_rows: 1 | 2 | 3;
  zones: Record<ZoneId, ZoneConfig>;
  width_mode: WidthMode;
  date_format: DateFormatKind;
  hover_freeze: boolean;
  panels_swapped?: boolean;
  show_dev_toolbar?: boolean;
  show_slot_restore_bar?: boolean;
  bottom_status_widgets?: BottomStatusWidgetId[];
  telemetry_bar_position?: TelemetryBarPosition;
  telemetry_bar_widgets?: TelemetryWidgetId[];
  nav_order?: NavModuleItemConfig[];
  workspace_presets?: WorkspacePreset[];
  active_workspace_preset_id?: string;
  left_blocks?: Partial<Record<LeftBlockKey, boolean>>;
  tab_overrides: Record<
    string,
    {
      zone_overrides?: Partial<Record<ZoneId, Partial<ZoneConfig>>>;
      center_slots?: Partial<Record<CenterSlotKey, boolean>>;
      sort_col?: string;
      sort_dir?: 'asc' | 'desc';
    }
  >;
}

export interface PortableSettings {
  language: 'ru' | 'en';
  minimize_to_tray: boolean;
  webview_sleep_on_minimize: boolean;
  autostart: 'off' | 'normal' | 'minimized';
  player_mode: 'embedded_mpv' | 'external_exe' | 'system_default';
  mpv_render: 'gpu' | 'gpu-next' | 'software';
  replay_gain: 'track' | 'album' | 'off';
  eco_mode: boolean;
  sleep_timer_min: number;
  tracker_timeout_sec: number;
  proxy_mode: 'direct' | 'auto' | 'amneziawg' | 'tor';
  webdav_enabled: boolean;
  p2p_enabled: boolean;
}

export interface DeviceLocalSettings {
  external_player_path: string;
  downloads_dir: string;
  music_cache_dir: string;
  torrserver_url: string;
  userdata_path: string;
}

export interface AppSettingsSplit {
  schema_version: 2;
  portable: PortableSettings;
  device_local: DeviceLocalSettings;
}

export type ActivityStatus = 'running' | 'ok' | 'retry' | 'skip' | 'warn' | 'error';

export interface ActivityEvent {
  id: number;
  trace_id: string;
  action_title: string;
  module: string;
  status: ActivityStatus;
  message: string;
  source: string;
  timestamp_ms: number;
  duration_ms: number;
  details?: string;
  update_key?: string;
  screenshot_path?: string;
}

export type NotificationLevel = 'ok' | 'info' | 'warn' | 'error';

export interface AppNotificationItem {
  id: string;
  module: string;
  level: NotificationLevel;
  title: string;
  message: string;
  timestamp_ms: number;
  read?: boolean;
}

export interface NotificationPrefs {
  show_popups: boolean;
  popup_duration_sec: number;
  important_only: boolean;
  vpn_alerts: boolean;
  max_visible_popups: number;
}

export interface LiveTelemetry {
  online: boolean;
  server_url: string;
  dl_bps: number;
  ul_bps: number;
  cache_bytes: number;
  ping_ms: number;
  cpu_pct: number;
  ram_mb: number;
  awg_mode: 'on' | 'auto' | 'off';
  tor_on: boolean;
  webdav_rev: number;
  active_torrents: number;
  offline_count: number;
  free_disk_gb: number;
  vpn_dl_bps?: number;
  vpn_ul_bps?: number;
  vpn_session_bytes?: number;
  vpn_active_conns?: number;
  matrix_dl_bps?: number;
  matrix_ul_bps?: number;
  rqbit_dl_bps?: number;
  rqbit_ul_bps?: number;
  p2p_session_bytes?: number;
  p2p_month_bytes?: number;
}

export interface MediaRow {
  id: string;
  title: string;
  year: number;
  type: 'Фильм' | 'Сериал' | 'Трек' | 'Альбом' | 'Плейлист' | 'Файл' | 'Игра' | 'Софт';
  raw_name: string;
  studio: string;
  tracker: string;
  playlist: string;
  quality: string;
  hdr: string;
  kp: number | null;
  imdb: number | null;
  seeds: number;
  leechers: number;
  peers: number;
  size_gb: number;
  downloaded_gb: number;
  speed_dl_mb: number;
  speed_ul_mb: number;
  progress: number;
  ratio: number;
  eta: string;
  status: string;
  paused?: boolean;
  date_ts: number;
  in_lib: boolean;
  watched: boolean;
  resume: string;
  opens: number;
  artist?: string;
  album?: string;
  format?: string;
  bitrate?: number;
  duration?: string;
  source?: string;
  stream_url?: string;
  rgain?: string;
  liked?: boolean;
  offline_state?: 'offline' | 'cached' | 'online';
  has_p2p?: boolean;
  poster_tint: string;
  poster_code: string;
  poster_url?: string;
  imdb_id?: string;
  kp_id?: number;
  trailer_url?: string;
  magnet?: string;
  topic_url?: string;
  not_in_matrix?: boolean;
  infohash: string;
  note: string;
  files: string[];
  description: string;
  output_folder?: string;
  rqbit_id?: number;
  seeds_updated_at?: number;
  finished_at?: number;
  trash_key?: string;
  trash_source?: string;
  trash_playlist_id?: string;
}

export interface ServiceItem {
  id: string;
  label: string;
  value: string;
  status: 'ok' | 'warn' | 'muted' | 'accent';
  action?: string;
  copy_value?: string;
  group?: string;
}

export interface ProfileSnapshot {
  id: string;
  label: string;
  created_at: number;
  design: DesignConfig;
  layout: LayoutConfig;
}

export interface RuntimeInfo {
  is_tauri: boolean;
  os: string;
  arch: string;
  version: string;
  build_number?: number | null;
  userdata_path: string;
  portable_mode: boolean;
  started_minimized?: boolean;
  db_in_memory?: boolean;
  db_error?: string | null;
  db_path?: string;
  engines_booted?: boolean;
  matrix_expected_at_boot?: boolean;
}

export type SearchMatchMode = 'default' | 'exact' | 'all' | 'any';
export type SearchScopeMode = 'title' | 'all';
export type SearchSortBy = 'seeds' | 'date' | 'size' | 'name';
export type SearchSortDir = 'desc' | 'asc';

export interface SearchQueryOptions {
  match_mode: SearchMatchMode;
  scope: SearchScopeMode;
  category: string;
  sort_by: SearchSortBy;
  sort_dir: SearchSortDir;
}

export const DEFAULT_SEARCH_QUERY_OPTIONS: SearchQueryOptions = {
  match_mode: 'default',
  scope: 'title',
  category: '0',
  sort_by: 'seeds',
  sort_dir: 'desc',
};

export function isSearchQueryOptionsDefault(opts: SearchQueryOptions): boolean {
  return (
    opts.match_mode === 'default' &&
    opts.scope === 'title' &&
    (!opts.category || opts.category === '0') &&
    opts.sort_by === 'seeds' &&
    opts.sort_dir === 'desc'
  );
}

export function hasQuotedSearchPhrase(raw: string): boolean {
  const t = raw.trim();
  return (
    (t.startsWith('"') && t.endsWith('"') && t.length >= 3) ||
    (t.startsWith('«') && t.endsWith('»') && t.length >= 3)
  );
}

export function isComplexSearchQuery(raw: string): boolean {
  const t = raw.trim();
  if (!t || /^magnet:\?|^[0-9a-f]{32,40}$/i.test(t)) return false;
  if (hasQuotedSearchPhrase(t) || /["«»]/.test(t)) return true;
  const words = t.split(/\s+/).filter((w) => w.length >= 2);
  return words.length >= 4;
}

export function resolveEffectiveSearchOptions(
  query: string,
  opts: SearchQueryOptions
): SearchQueryOptions {
  if (opts.match_mode === 'default' && hasQuotedSearchPhrase(query)) {
    return { ...opts, match_mode: 'exact' };
  }
  return opts;
}

