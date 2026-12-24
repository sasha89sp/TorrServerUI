/** Dual-mode Tauri IPC + localStorage preview bridge for Modules 5-7 (VPN/Tor, Music, P2P). */
import { invokeTauri, isTauriRuntime } from './tauriBridge';
import {
  DEFAULT_AMNEZIA_SETTINGS,
  DEFAULT_MUSIC_SETTINGS,
  DEFAULT_P2P_SETTINGS,
  type AmneziaConfigMeta,
  type AmneziaSettings,
  type MusicSettings,
  type P2pSettings,
  type VpnImportResult,
} from '../types/modules567';

const LS_VPN = 'asrx_vpn_config_v1';
const LS_MUSIC = 'asrx_music_config_v1';
const LS_P2P = 'asrx_p2p_config_v1';

function readJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<T>;
    return { ...fallback, ...parsed };
  } catch {
    return fallback;
  }
}

function writeJson<T>(key: string, value: T): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // ignore quota errors in browser preview
  }
}

function parsePreviewEndpoint(raw: string): string {
  const match = raw.match(/Endpoint\s*=\s*([^\r\n]+)/i);
  return match ? match[1].trim() : raw.trim().startsWith('vpn://') ? 'vpn:// tunnel' : '127.0.0.1:51820';
}

export const modulesExtBridge = {
  async loadVpnConfig(): Promise<AmneziaSettings> {
    const res = await invokeTauri<AmneziaSettings>('load_vpn_config');
    if (res) {
      return {
        ...DEFAULT_AMNEZIA_SETTINGS,
        ...res,
        tor: { ...DEFAULT_AMNEZIA_SETTINGS.tor, ...(res.tor ?? {}) },
        traffic: { ...DEFAULT_AMNEZIA_SETTINGS.traffic, ...(res.traffic ?? {}) },
      };
    }
    const stored = readJson(LS_VPN, DEFAULT_AMNEZIA_SETTINGS);
    return {
      ...DEFAULT_AMNEZIA_SETTINGS,
      ...stored,
      tor: { ...DEFAULT_AMNEZIA_SETTINGS.tor, ...(stored.tor ?? {}) },
      traffic: { ...DEFAULT_AMNEZIA_SETTINGS.traffic, ...(stored.traffic ?? {}) },
    };
  },

  async saveVpnConfig(config: AmneziaSettings): Promise<AmneziaSettings> {
    const res = await invokeTauri<AmneziaSettings>('save_vpn_config', { config });
    const next = res ?? config;
    writeJson(LS_VPN, next);
    return next;
  },

  async importVpnProfile(rawInput: string, suggestedName?: string): Promise<VpnImportResult> {
    const res = await invokeTauri<VpnImportResult>('import_vpn_profile_text', {
      rawInput,
      suggestedName: suggestedName?.trim() || null,
    });
    if (res) return res;
    const trimmed = rawInput.trim();
    if (!trimmed) {
      throw new Error('Вставьте текст конфига AmneziaWG (.conf) или ссылку vpn://');
    }
    const cur = await this.loadVpnConfig();
    const added: AmneziaConfigMeta = {
      id: `awg-preview-${Date.now().toString(36)}`,
      name: suggestedName?.trim() || `Профиль #${cur.configs_meta.length + 1}`,
      priority: cur.configs_meta.length + 1,
      endpoint: parsePreviewEndpoint(trimmed),
      protocol_tag: trimmed.startsWith('vpn://') ? 'vpn://' : 'AWG',
    };
    const next: AmneziaSettings = {
      ...cur,
      configs_meta: [...cur.configs_meta, added],
      active_config_id: cur.active_config_id || added.id,
    };
    writeJson(LS_VPN, next);
    return { config: next, added };
  },

  async removeVpnProfile(profileId: string): Promise<AmneziaSettings> {
    const res = await invokeTauri<AmneziaSettings>('remove_vpn_profile', { profileId });
    if (res) return res;
    const cur = await this.loadVpnConfig();
    const filtered = cur.configs_meta.filter((m) => m.id !== profileId);
    const next: AmneziaSettings = {
      ...cur,
      configs_meta: filtered,
      active_config_id:
        cur.active_config_id === profileId ? filtered[0]?.id ?? '' : cur.active_config_id,
    };
    writeJson(LS_VPN, next);
    return next;
  },

  async resetVpnTrafficStats(): Promise<AmneziaSettings> {
    const res = await invokeTauri<AmneziaSettings>('reset_vpn_traffic_stats');
    if (res) return res;
    const cur = await this.loadVpnConfig();
    const now = new Date();
    const monthKey = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
    const next: AmneziaSettings = {
      ...cur,
      traffic: {
        month_key: monthKey,
        month_rx_bytes: 0,
        month_tx_bytes: 0,
        total_rx_bytes: 0,
        total_tx_bytes: 0,
        updated_at: Math.floor(Date.now() / 1000),
      },
    };
    writeJson(LS_VPN, next);
    return next;
  },

  async loadMusicConfig(): Promise<MusicSettings> {
    const res = await invokeTauri<MusicSettings>('load_music_config');
    const src = res ?? readJson(LS_MUSIC, DEFAULT_MUSIC_SETTINGS);
    return {
      ...DEFAULT_MUSIC_SETTINGS,
      ...src,
      providers: { ...DEFAULT_MUSIC_SETTINGS.providers, ...(src.providers ?? {}) },
    };
  },

  async saveMusicConfig(config: MusicSettings): Promise<MusicSettings> {
    const res = await invokeTauri<MusicSettings>('save_music_config', { config });
    const next = res ?? config;
    writeJson(LS_MUSIC, next);
    return next;
  },

  async resetMusicTasteCache(): Promise<string> {
    const res = await invokeTauri<string>('reset_music_taste_cache');
    return res ?? 'Профиль музыкальных вкусов и история очищены (предпросмотр)';
  },

  async loadP2pConfig(): Promise<P2pSettings> {
    const res = await invokeTauri<P2pSettings>('load_p2p_config');
    return { ...DEFAULT_P2P_SETTINGS, ...(res ?? readJson(LS_P2P, DEFAULT_P2P_SETTINGS)) };
  },

  async saveP2pConfig(config: P2pSettings): Promise<P2pSettings> {
    const clamped: P2pSettings = {
      ...config,
      group_ttl_days: Math.max(7, Math.min(3650, Math.round(config.group_ttl_days || 90))),
      blobs_limit_gb: Math.max(1, Math.min(500, Math.round(config.blobs_limit_gb || 5))),
      custom_relays: config.custom_relays.map((s) => s.trim()).filter(Boolean),
    };
    const res = await invokeTauri<P2pSettings>('save_p2p_config', { config: clamped });
    const next = res ?? clamped;
    writeJson(LS_P2P, next);
    return next;
  },

  async fetchMusicCharts(limit = 35): Promise<import('../types/argus').MediaRow[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<import('../types/argus').MediaRow[]>('music_fetch_charts', { limit });
  },

  async searchMusicTracks(query: string, limit = 30): Promise<import('../types/argus').MediaRow[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<import('../types/argus').MediaRow[]>('music_search_tracks', { query, limit });
  },

  async buildMusicWave(genre: string, language: string, vibe: string, subgenre = ''): Promise<import('../types/argus').MediaRow[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<import('../types/argus').MediaRow[]>('music_build_wave', { genre, language, vibe, subgenre });
  },

  async resolveMusicStreamUrl(streamUrl: string, artist?: string, title?: string): Promise<string> {
    if (!isTauriRuntime()) return streamUrl;
    return invokeTauri<string>('music_resolve_stream_url', { streamUrl, artist, title });
  },

  async saveMusicTrackOffline(streamUrl: string, artist: string, title: string): Promise<string> {
    if (!isTauriRuntime()) throw new Error('Доступно только в Tauri v2');
    return invokeTauri<string>('music_save_track_offline', { streamUrl, artist, title });
  },
};
