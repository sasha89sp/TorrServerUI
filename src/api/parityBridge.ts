import { invokeTauri, isTauriRuntime } from './tauriBridge';

export interface LanBridgeStatus {
  running: boolean;
  port: number;
  lan_ip: string;
  base_url: string;
  m3u_url: string;
  msx_url: string;
  lampa_plugin_url: string;
  dlna_enabled?: boolean;
  dlna_xml_url?: string;
}

export interface DlnaTvDevice {
  name: string;
  model?: string;
  manufacturer?: string;
  host_ip?: string;
  location: string;
  control_url: string;
  rendering_control_url?: string;
  is_legacy_tv?: boolean;
}

export type LegacyTvRemuxMode = 'auto' | 'always' | 'off';

const PREFERRED_TV_KEY = 'asrx.dlna.selected_tv.v1';
const LEGACY_TV_MODE_KEY = 'asrx.dlna.legacy_remux.v1';

export function getPreferredDlnaTv(): string {
  try {
    return localStorage.getItem(PREFERRED_TV_KEY) || '';
  } catch {
    return '';
  }
}

export function setPreferredDlnaTv(controlUrl: string): void {
  try {
    if (!controlUrl || controlUrl === 'auto') {
      localStorage.removeItem(PREFERRED_TV_KEY);
    } else {
      localStorage.setItem(PREFERRED_TV_KEY, controlUrl);
    }
  } catch {
    // ignore storage errors
  }
}

export function getLegacyTvRemuxMode(): LegacyTvRemuxMode {
  try {
    const v = localStorage.getItem(LEGACY_TV_MODE_KEY);
    return v === 'always' || v === 'off' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

export function setLegacyTvRemuxMode(mode: LegacyTvRemuxMode): void {
  try {
    localStorage.setItem(LEGACY_TV_MODE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

export interface LampaTvPrefs {
  lampa_playlist_id: string;
  seeds_refresh_minutes: number;
  lampa_sort_col: string;
  lampa_sort_desc: boolean;
  playlist_sort_dirs: Record<string, boolean>;
}

export interface StorageCategoryItem {
  id: string;
  label: string;
  path: string;
  files_count: number;
  size_bytes: number;
  size_text: string;
  cleanable: boolean;
}

export interface P2pDaemonStatus {
  online: boolean;
  endpoint: string;
  peers_count: number;
  node_id: string;
}

export const parityBridge = {
  async getLanBridgeStatus(): Promise<LanBridgeStatus | null> {
    if (!isTauriRuntime()) return null;
    return invokeTauri<LanBridgeStatus>('lan_bridge_status');
  },
  async startLanBridge(): Promise<LanBridgeStatus> {
    return invokeTauri<LanBridgeStatus>('lan_bridge_start');
  },
  async stopLanBridge(): Promise<LanBridgeStatus> {
    return invokeTauri<LanBridgeStatus>('lan_bridge_stop');
  },
  async discoverTvs(timeoutMs = 2400): Promise<DlnaTvDevice[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<DlnaTvDevice[]>('dlna_discover_tvs', { timeoutMs });
  },
  async castUrlToTv(
    controlUrl: string,
    mediaUrl: string,
    title: string,
    opts?: { posterUrl?: string; remuxLegacy?: boolean }
  ): Promise<void> {
    await invokeTauri('dlna_cast_url', {
      controlUrl,
      mediaUrl,
      title,
      posterUrl: opts?.posterUrl ?? null,
      remuxLegacy: opts?.remuxLegacy ?? false,
    });
  },
  async controlTv(controlUrl: string, action: 'play' | 'pause' | 'stop'): Promise<void> {
    await invokeTauri('dlna_control_tv', { controlUrl, action });
  },
  async scanStorageCategories(): Promise<StorageCategoryItem[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<StorageCategoryItem[]>('storage_scan_categories');
  },
  async cleanStorageCategory(categoryId: string): Promise<StorageCategoryItem[]> {
    return invokeTauri<StorageCategoryItem[]>('storage_clean_category', { categoryId });
  },
  async createDbBackup(): Promise<string> {
    return invokeTauri<string>('storage_create_db_backup');
  },
  async getP2pDaemonStatus(port = 17890): Promise<P2pDaemonStatus | null> {
    if (!isTauriRuntime()) return null;
    return invokeTauri<P2pDaemonStatus>('p2p_daemon_status', { port });
  },
  async sendP2pDaemonMessage(roomId: string, text: string, port = 17890): Promise<unknown> {
    return invokeTauri('p2p_daemon_send_message', { roomId, text, port });
  },
  async setWindowsSystemProxy(enable: boolean, hostPort: string): Promise<void> {
    await invokeTauri('os_set_system_proxy', { enable, hostPort });
  },
  async setWindowsAutostart(mode: 'off' | 'normal' | 'minimized'): Promise<void> {
    await invokeTauri('os_set_autostart', { mode });
  },
  async aria2Probe(port = 16800): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invokeTauri<string | null>('aria2_probe', { port });
  },
  async aria2AddUri(uri: string, port = 16800): Promise<string> {
    return invokeTauri<string>('aria2_add_uri', { uri, port });
  },
  async aria2ListActive(port = 16800): Promise<unknown[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<unknown[]>('aria2_list_active', { port });
  },
  async aria2Control(gid: string, action: 'pause' | 'unpause' | 'remove', port = 16800): Promise<unknown> {
    return invokeTauri('aria2_control', { gid, action, port });
  },
  async aria2SetSpeedLimit(maxDlMbps: number, port = 16800): Promise<unknown> {
    return invokeTauri('aria2_set_speed_limit', { maxDlMbps, port });
  },
  async tvProbeAudioTracks(mediaUrl: string): Promise<{ ffmpeg_found: boolean; ffmpeg_path: string; tracks: Array<{ index: number; lang: string; codec: string; summary: string }>; raw_summary: string }> {
    return invokeTauri('tv_remux_probe_tracks', { mediaUrl });
  },
  async webdavSyncUpload(baseUrl: string, user: string, pass: string): Promise<import('../types/stage3').WebDavSyncReport> {
    return invokeTauri('webdav_sync_upload', { baseUrl, user, pass });
  },
  async webdavSyncDownload(baseUrl: string, user: string, pass: string): Promise<import('../types/stage3').WebDavSyncReport> {
    return invokeTauri('webdav_sync_download', { baseUrl, user, pass });
  },
  async webdavCheckRevision(baseUrl: string, user: string, pass: string): Promise<import('../types/stage3').WebDavRevisionCheck> {
    return invokeTauri('webdav_check_revision', { baseUrl, user, pass });
  },
  async webdavGetStatus(): Promise<import('../types/stage3').WebDavLiveStatus> {
    return invokeTauri('webdav_get_status');
  },
  async webdavSavePrefs(config: { enabled: boolean; provider: string; schedule: string; url: string; folder: string; username: string; password: string }): Promise<void> {
    return invokeTauri('webdav_save_prefs', { config });
  },
  async vpnProbeProxyPort(port: number): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invokeTauri<boolean>('vpn_probe_proxy_port', { port });
  },
  async vpnCheckExternalIp(
    socksPort?: number,
    label?: string
  ): Promise<{ reachable: boolean; host_port: string; external_ip: string; latency_ms: number; error: string | null }> {
    return invokeTauri('vpn_check_external_ip', {
      socksPort: socksPort ?? null,
      label: label ?? null,
    });
  },
  async mpvLaunchIpc(mediaUrl: string, title: string, startSecs?: number): Promise<number> {
    return invokeTauri<number>('mpv_launch_ipc', { mediaUrl, title, startSecs: startSecs ?? null });
  },
  async mpvGetStatus(): Promise<{ connected: boolean; position_secs: number; duration_secs: number; paused: boolean }> {
    return invokeTauri('mpv_get_status');
  },
  async loadLampaTvPrefs(): Promise<LampaTvPrefs> {
    if (!isTauriRuntime()) {
      try {
        const raw = localStorage.getItem('asrx.lampa_tv_prefs.v1');
        if (raw) {
          const parsed = JSON.parse(raw) as Partial<LampaTvPrefs>;
          return {
            lampa_playlist_id: typeof parsed.lampa_playlist_id === 'string' ? parsed.lampa_playlist_id : '',
            seeds_refresh_minutes:
              typeof parsed.seeds_refresh_minutes === 'number' ? parsed.seeds_refresh_minutes : 60,
            lampa_sort_col: typeof parsed.lampa_sort_col === 'string' ? parsed.lampa_sort_col : '',
            lampa_sort_desc: typeof parsed.lampa_sort_desc === 'boolean' ? parsed.lampa_sort_desc : true,
            playlist_sort_dirs:
              parsed.playlist_sort_dirs && typeof parsed.playlist_sort_dirs === 'object'
                ? parsed.playlist_sort_dirs
                : {},
          };
        }
      } catch {
        // ignore storage errors
      }
      return {
        lampa_playlist_id: '',
        seeds_refresh_minutes: 60,
        lampa_sort_col: '',
        lampa_sort_desc: true,
        playlist_sort_dirs: {},
      };
    }
    const loaded = await invokeTauri<Partial<LampaTvPrefs>>('load_lampa_tv_prefs');
    return {
      lampa_playlist_id: loaded?.lampa_playlist_id ?? '',
      seeds_refresh_minutes: loaded?.seeds_refresh_minutes ?? 60,
      lampa_sort_col: loaded?.lampa_sort_col ?? '',
      lampa_sort_desc: loaded?.lampa_sort_desc ?? true,
      playlist_sort_dirs: loaded?.playlist_sort_dirs ?? {},
    };
  },
  async saveLampaTvPrefs(prefs: LampaTvPrefs): Promise<void> {
    if (!isTauriRuntime()) {
      try {
        localStorage.setItem('asrx.lampa_tv_prefs.v1', JSON.stringify(prefs));
      } catch {
        // ignore storage errors
      }
      return;
    }
    return invokeTauri('save_lampa_tv_prefs', { prefs });
  },
  async refreshTorrentSeeds(
    items: Array<{ infohash: string; title?: string }>
  ): Promise<Record<string, { seeds: number; leechers: number; peers: number; updated_at: number }>> {
    if (!isTauriRuntime()) return {};
    return invokeTauri('refresh_torrent_seeds', { items });
  },
};
