/** Exact TypeScript mirror of torrserver-core Modules 5-7: VPN/Tor, Music, and P2P Community. */

export type AmneziaMode = 'off' | 'auto' | 'always';
export type VpnBackendKind = 'external' | 'embedded_rust' | 'auto';
export type SysProxyTarget = 'awg' | 'tor';
export type VpnRouteMode = 'proxy' | 'system_proxy' | 'tun';
export type VpnRoutingScope = 'all' | 'bypass_ru_lan' | 'proxy_list_only';

export interface AmneziaConfigMeta {
  id: string;
  name: string;
  priority: number;
  endpoint: string;
  protocol_tag: string;
}

export interface TorSettings {
  enabled: boolean;
  local_socks_port: number;
  bridges_text: string;
  idle_sleep_minutes: number;
}

export interface VpnTrafficStats {
  month_key: string;
  month_rx_bytes: number;
  month_tx_bytes: number;
  total_rx_bytes: number;
  total_tx_bytes: number;
  updated_at: number;
}

export interface VpnHostTrafficItem {
  host: string;
  rx_bytes: number;
  tx_bytes: number;
  active: boolean;
  last_seen_ms: number;
}

export interface VpnTrafficDetailsPayload {
  vpn_running: boolean;
  clash_api_ok: boolean;
  controller_port: number;
  active_profile_name: string;
  route_mode: string;
  vpn_dl_bps: number;
  vpn_ul_bps: number;
  session_vpn_rx: number;
  session_vpn_tx: number;
  session_direct_rx: number;
  session_direct_tx: number;
  session_tor_rx: number;
  session_tor_tx: number;
  month_rx_bytes: number;
  month_tx_bytes: number;
  total_rx_bytes: number;
  total_tx_bytes: number;
  active_vpn_conns: number;
  hosts: VpnHostTrafficItem[];
  updated_at_ms: number;
}

export interface P2pTrafficDetailsPayload {
  matrix_online: boolean;
  rqbit_online: boolean;
  server_url: string;
  ping_ms: number;
  cache_bytes: number;
  free_disk_gb: number;
  active_torrents: number;
  offline_count: number;
  dl_bps: number;
  ul_bps: number;
  matrix_dl_bps: number;
  matrix_ul_bps: number;
  rqbit_dl_bps: number;
  rqbit_ul_bps: number;
  peak_dl_bps: number;
  peak_ul_bps: number;
  session_rx_bytes: number;
  session_tx_bytes: number;
  session_matrix_rx: number;
  session_matrix_tx: number;
  session_rqbit_rx: number;
  session_rqbit_tx: number;
  month_key: string;
  month_rx_bytes: number;
  month_tx_bytes: number;
  total_rx_bytes: number;
  total_tx_bytes: number;
  awg_mode: string;
  tor_on: boolean;
  updated_at_ms: number;
}

export interface AmneziaSettings {
  mode: AmneziaMode;
  backend: VpnBackendKind;
  fallback_to_direct: boolean;
  local_socks_port: number;
  active_config_id: string;
  configs_meta: AmneziaConfigMeta[];
  tor: TorSettings;
  traffic: VpnTrafficStats;
  sys_proxy_target: SysProxyTarget;
  sys_proxy_port: number;
  route_mode: VpnRouteMode;
  routing_scope: VpnRoutingScope;
  bypass_lan: boolean;
  dns_mode: 'doh' | 'udp' | 'system';
  tun_stack: 'mixed' | 'system' | 'gvisor';
  tun_strict_route: boolean;
  custom_proxy_domains: string;
  custom_direct_domains: string;
  disabled_config_ids: string[];
  auto_failover: boolean;
  last_working_config_id: string;
  sys_proxy_enabled: boolean;
  youtube_route_mode: YoutubeRouteMode;
}

export type YoutubeRouteMode = 'auto' | 'direct' | 'vpn_only';

export type MusicQualityPref = 'any' | 'prefer_mp3' | 'prefer_flac';
export type MusicDiscoveryLevel = 'familiar85' | 'balanced75' | 'explore50';
export type MusicRepeatMode = 'off' | 'queue' | 'one';

export type MusicProviderKey =
  | 'hitmotop'
  | 'sefon'
  | 'audius'
  | 'soundcloud'
  | 'youtube_music'
  | 'drivemusic'
  | 'archive'
  | 'custom'
  | 'ytdlp';

export interface MusicProviderSettings {
  enable_hitmotop: boolean;
  enable_sefon: boolean;
  enable_soundcloud: boolean;
  enable_youtube_music: boolean;
  enable_audius: boolean;
  enable_drivemusic: boolean;
  enable_archive: boolean;
  enable_ytdlp: boolean;
  enable_custom: boolean;
  priority_order: string[];
  custom_name: string;
  custom_url_template: string;
}

export interface MusicSettings {
  auto_download_liked: boolean;
  music_dir: string;
  quality_pref: MusicQualityPref;
  discovery_level: MusicDiscoveryLevel;
  auto_pause_on_video: boolean;
  volume: number;
  show_bottom_player: boolean;
  show_sidebar_player: boolean;
  pause_on_headphone_unplug: boolean;
  replay_gain_enabled: boolean;
  auto_seed_saved_tracks: boolean;
  crossfade_enabled: boolean;
  shuffle_enabled: boolean;
  repeat_mode: MusicRepeatMode;
  ytdlp_enabled: boolean;
  providers: MusicProviderSettings;
}

export interface P2pSettings {
  enabled: boolean;
  relay_only: boolean;
  bootstrap_repo: string;
  custom_relays: string[];
  group_ttl_days: number;
  blobs_limit_gb: number;
  preserve_magnet_and_tickets: boolean;
  last_vacuum_at: number;
  typing_enabled: boolean;
  voice_enabled: boolean;
  os_notifications_enabled: boolean;
  display_name: string;
  first_run_banner_dismissed: boolean;
}

export interface VpnImportResult {
  config: AmneziaSettings;
  added: AmneziaConfigMeta;
}

export const MUSIC_PROVIDER_LABELS: Record<string, string> = {
  hitmotop: 'Hitmotop',
  sefon: 'Sefon',
  audius: 'Audius',
  soundcloud: 'SoundCloud',
  youtube_music: 'YouTube Music',
  drivemusic: 'Drivemusic',
  archive: 'Internet Archive',
  custom: 'Свой источник',
  ytdlp: 'yt-dlp',
};

export const MUSIC_PROVIDER_DEFAULT_ORDER: string[] = [
  'hitmotop',
  'sefon',
  'audius',
  'soundcloud',
  'youtube_music',
  'drivemusic',
  'archive',
  'custom',
  'ytdlp',
];

export const DEFAULT_AMNEZIA_SETTINGS: AmneziaSettings = {
  mode: 'auto',
  backend: 'external',
  fallback_to_direct: false,
  local_socks_port: 10808,
  active_config_id: '',
  configs_meta: [],
  tor: {
    enabled: true,
    local_socks_port: 10809,
    bridges_text: '',
    idle_sleep_minutes: 15,
  },
  traffic: {
    month_key: '',
    month_rx_bytes: 0,
    month_tx_bytes: 0,
    total_rx_bytes: 0,
    total_tx_bytes: 0,
    updated_at: 0,
  },
  sys_proxy_target: 'awg',
  sys_proxy_port: 10810,
  route_mode: 'proxy',
  routing_scope: 'all',
  bypass_lan: true,
  dns_mode: 'doh',
  tun_stack: 'mixed',
  tun_strict_route: false,
  custom_proxy_domains: 'rutracker.org\nmusic.youtube.com\nyoutube.com\nyoutu.be\ngooglevideo.com',
  custom_direct_domains: 'lampa.mx\nkinopoisk.ru',
  disabled_config_ids: [],
  auto_failover: true,
  last_working_config_id: '',
  sys_proxy_enabled: false,
  youtube_route_mode: 'auto',
};

export const DEFAULT_MUSIC_SETTINGS: MusicSettings = {
  auto_download_liked: false,
  music_dir: '',
  quality_pref: 'prefer_mp3',
  discovery_level: 'balanced75',
  auto_pause_on_video: true,
  volume: 0.85,
  show_bottom_player: true,
  show_sidebar_player: true,
  pause_on_headphone_unplug: true,
  replay_gain_enabled: true,
  auto_seed_saved_tracks: false,
  crossfade_enabled: false,
  shuffle_enabled: false,
  repeat_mode: 'off',
  ytdlp_enabled: true,
  providers: {
    enable_hitmotop: true,
    enable_sefon: true,
    enable_soundcloud: true,
    enable_youtube_music: true,
    enable_audius: true,
    enable_drivemusic: true,
    enable_archive: true,
    enable_ytdlp: true,
    enable_custom: false,
    priority_order: [...MUSIC_PROVIDER_DEFAULT_ORDER],
    custom_name: '',
    custom_url_template: '',
  },
};

export const DEFAULT_P2P_SETTINGS: P2pSettings = {
  enabled: false,
  relay_only: false,
  bootstrap_repo: 'sasha89sp/TorrServerUI',
  custom_relays: [],
  group_ttl_days: 90,
  blobs_limit_gb: 5,
  preserve_magnet_and_tickets: true,
  last_vacuum_at: 0,
  typing_enabled: true,
  voice_enabled: true,
  os_notifications_enabled: true,
  display_name: '',
  first_run_banner_dismissed: false,
};
