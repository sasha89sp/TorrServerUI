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

function parsePreviewEndpoint(raw: string): { endpoint: string; tag: string } {
  const t = raw.trim();
  const match = t.match(/Endpoint\s*=\s*([^\r\n]+)/i);
  if (match) return { endpoint: match[1].trim(), tag: /Jc\s*=|S1\s*=/i.test(t) ? 'AWG' : 'WG' };
  if (t.startsWith('vpn://')) return { endpoint: 'vpn:// tunnel', tag: 'vpn://' };
  if (t.startsWith('{')) return { endpoint: 'sing-box JSON', tag: 'JSON' };
  for (const [pref, tag] of [
    ['vless://', 'VLESS'],
    ['vmess://', 'VMESS'],
    ['trojan://', 'TROJAN'],
    ['hy2://', 'HY2'],
    ['hysteria2://', 'HY2'],
    ['ss://', 'SS'],
  ] as const) {
    if (t.toLowerCase().startsWith(pref)) {
      const m = t.match(/@([^/?#]+)/);
      return { endpoint: m ? m[1] : pref.replace('://', ''), tag };
    }
  }
  return { endpoint: '127.0.0.1:51820', tag: 'AWG' };
}

export const modulesExtBridge = {
  async loadVpnConfig(): Promise<AmneziaSettings> {
    const res = isTauriRuntime() ? await invokeTauri<AmneziaSettings>('load_vpn_config') : null;
    if (res) {
      return {
        ...DEFAULT_AMNEZIA_SETTINGS,
        ...res,
        disabled_config_ids: Array.isArray(res.disabled_config_ids) ? res.disabled_config_ids : [],
        auto_failover: res.auto_failover ?? true,
        last_working_config_id: res.last_working_config_id ?? '',
        sys_proxy_enabled: Boolean(res.sys_proxy_enabled),
        youtube_route_mode:
          res.youtube_route_mode === 'direct' || res.youtube_route_mode === 'vpn_only'
            ? res.youtube_route_mode
            : 'auto',
        tor: { ...DEFAULT_AMNEZIA_SETTINGS.tor, ...(res.tor ?? {}) },
        traffic: { ...DEFAULT_AMNEZIA_SETTINGS.traffic, ...(res.traffic ?? {}) },
      };
    }
    const stored = readJson(LS_VPN, DEFAULT_AMNEZIA_SETTINGS);
    return {
      ...DEFAULT_AMNEZIA_SETTINGS,
      ...stored,
      disabled_config_ids: Array.isArray(stored.disabled_config_ids) ? stored.disabled_config_ids : [],
      auto_failover: stored.auto_failover ?? true,
      last_working_config_id: stored.last_working_config_id ?? '',
      sys_proxy_enabled: Boolean(stored.sys_proxy_enabled),
      youtube_route_mode:
        stored.youtube_route_mode === 'direct' || stored.youtube_route_mode === 'vpn_only'
          ? stored.youtube_route_mode
          : 'auto',
      tor: { ...DEFAULT_AMNEZIA_SETTINGS.tor, ...(stored.tor ?? {}) },
      traffic: { ...DEFAULT_AMNEZIA_SETTINGS.traffic, ...(stored.traffic ?? {}) },
    };
  },

  async saveVpnConfig(config: AmneziaSettings): Promise<AmneziaSettings> {
    const res = isTauriRuntime() ? await invokeTauri<AmneziaSettings>('save_vpn_config', { config }) : null;
    const next = res ?? config;
    writeJson(LS_VPN, next);
    return next;
  },

  async startVpn(): Promise<string> {
    const res = isTauriRuntime() ? await invokeTauri<string>('vpn_start_amnezia_box') : null;
    return res ?? 'amnezia-box запущен (режим preview)';
  },

  async stopVpn(): Promise<string> {
    const res = isTauriRuntime() ? await invokeTauri<string>('vpn_stop_amnezia_box') : null;
    return res ?? 'amnezia-box остановлен';
  },

  async importVpnProfile(rawInput: string, suggestedName?: string): Promise<VpnImportResult> {
    const res = isTauriRuntime()
      ? await invokeTauri<VpnImportResult>('import_vpn_profile_text', {
          rawInput,
          suggestedName: suggestedName?.trim() || null,
        })
      : null;
    if (res) return res;
    const trimmed = rawInput.trim();
    if (!trimmed) {
      throw new Error('Вставьте конфиг (.conf, vpn://, vless://, hy2://, trojan://, ss://, vmess:// или JSON)');
    }
    const cur = await this.loadVpnConfig();
    const parsed = parsePreviewEndpoint(trimmed);
    const added: AmneziaConfigMeta = {
      id: `vpn-preview-${Date.now().toString(36)}`,
      name: suggestedName?.trim() || `${parsed.tag} #${cur.configs_meta.length + 1}`,
      priority: cur.configs_meta.length + 1,
      endpoint: parsed.endpoint,
      protocol_tag: parsed.tag,
    };
    const next: AmneziaSettings = {
      ...cur,
      configs_meta: [...cur.configs_meta, added],
      active_config_id: cur.active_config_id || added.id,
    };
    writeJson(LS_VPN, next);
    return { config: next, added };
  },

  async pickAndImportVpnConfig(suggestedName?: string): Promise<VpnImportResult | null> {
    if (!isTauriRuntime()) return null;
    const res = await invokeTauri<VpnImportResult | null>('pick_and_import_vpn_config', {
      suggestedName: suggestedName?.trim() || null,
    });
    return res ?? null;
  },

  async removeVpnProfile(profileId: string): Promise<AmneziaSettings> {
    const res = isTauriRuntime() ? await invokeTauri<AmneziaSettings>('remove_vpn_profile', { profileId }) : null;
    if (res) return res;
    const cur = await this.loadVpnConfig();
    const filtered = cur.configs_meta.filter((m) => m.id !== profileId);
    const nextDisabled = (cur.disabled_config_ids ?? []).filter((id) => id !== profileId);
    const next: AmneziaSettings = {
      ...cur,
      configs_meta: filtered,
      disabled_config_ids: nextDisabled,
      active_config_id:
        cur.active_config_id === profileId
          ? filtered.find((m) => !nextDisabled.includes(m.id))?.id ?? filtered[0]?.id ?? ''
          : cur.active_config_id,
    };
    writeJson(LS_VPN, next);
    return next;
  },

  async resetVpnTrafficStats(): Promise<AmneziaSettings> {
    const res = isTauriRuntime() ? await invokeTauri<AmneziaSettings>('reset_vpn_traffic_stats') : null;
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

  async getVpnTrafficDetails(): Promise<import('../types/modules567').VpnTrafficDetailsPayload> {
    if (isTauriRuntime()) {
      return invokeTauri<import('../types/modules567').VpnTrafficDetailsPayload>('get_vpn_traffic_details');
    }
    const cur = await this.loadVpnConfig();
    const now = Date.now();
    return {
      vpn_running: true,
      clash_api_ok: true,
      controller_port: (cur.local_socks_port || 10808) + 4,
      active_profile_name:
        cur.configs_meta.find((m) => m.id === cur.active_config_id)?.name || 'Preview VPN',
      route_mode: cur.route_mode || 'proxy',
      vpn_dl_bps: 1_240_000,
      vpn_ul_bps: 145_000,
      session_vpn_rx: 42_500_000,
      session_vpn_tx: 4_800_000,
      session_direct_rx: 186_000_000,
      session_direct_tx: 12_400_000,
      session_tor_rx: 0,
      session_tor_tx: 0,
      month_rx_bytes: cur.traffic.month_rx_bytes + 42_500_000,
      month_tx_bytes: cur.traffic.month_tx_bytes + 4_800_000,
      total_rx_bytes: cur.traffic.total_rx_bytes + 42_500_000,
      total_tx_bytes: cur.traffic.total_tx_bytes + 4_800_000,
      active_vpn_conns: 3,
      hosts: [
        { host: 'rutor.info', rx_bytes: 18_200_000, tx_bytes: 1_100_000, active: true, last_seen_ms: now },
        { host: 'query.wikidata.org', rx_bytes: 12_400_000, tx_bytes: 2_300_000, active: true, last_seen_ms: now },
        { host: 'image.tmdb.org', rx_bytes: 9_800_000, tx_bytes: 900_000, active: true, last_seen_ms: now },
      ],
      updated_at_ms: now,
    };
  },

  async getP2pTrafficDetails(): Promise<import('../types/modules567').P2pTrafficDetailsPayload> {
    if (isTauriRuntime()) {
      return invokeTauri<import('../types/modules567').P2pTrafficDetailsPayload>('get_p2p_traffic_details');
    }
    const now = Date.now();
    const d = new Date();
    const monthKey = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
    return {
      matrix_online: true,
      rqbit_online: true,
      server_url: 'http://127.0.0.1:8090',
      ping_ms: 8,
      cache_bytes: 33_554_432,
      free_disk_gb: 245.4,
      active_torrents: 2,
      offline_count: 1,
      dl_bps: 4_850_000,
      ul_bps: 420_000,
      matrix_dl_bps: 3_620_000,
      matrix_ul_bps: 310_000,
      rqbit_dl_bps: 1_230_000,
      rqbit_ul_bps: 110_000,
      peak_dl_bps: 8_400_000,
      peak_ul_bps: 920_000,
      session_rx_bytes: 482_000_000,
      session_tx_bytes: 44_200_000,
      session_matrix_rx: 342_000_000,
      session_matrix_tx: 31_000_000,
      session_rqbit_rx: 140_000_000,
      session_rqbit_tx: 13_200_000,
      month_key: monthKey,
      month_rx_bytes: 18_420_000_000,
      month_tx_bytes: 1_650_000_000,
      total_rx_bytes: 64_180_000_000,
      total_tx_bytes: 5_210_000_000,
      awg_mode: 'auto',
      tor_on: false,
      updated_at_ms: now,
    };
  },

  async resetP2pTrafficStats(resetAll = false): Promise<void> {
    if (isTauriRuntime()) {
      await invokeTauri<void>('reset_p2p_traffic_stats', { resetAll });
    }
  },

  async readVpnLogTail(maxLines = 60): Promise<string> {
    if (!isTauriRuntime()) return 'Лог amnezia-box доступен в собранном приложении AsrX';
    return invokeTauri<string>('read_vpn_log_tail', { maxLines });
  },

  async startTor(): Promise<string> {
    const res = isTauriRuntime() ? await invokeTauri<string>('vpn_start_tor') : null;
    return res ?? 'Tor запущен (режим preview)';
  },

  async stopTor(): Promise<string> {
    const res = isTauriRuntime() ? await invokeTauri<string>('vpn_stop_tor') : null;
    return res ?? 'Tor остановлен';
  },

  async torNewnym(): Promise<string> {
    const res = isTauriRuntime() ? await invokeTauri<string>('vpn_tor_newnym') : null;
    return res ?? 'Новая цепочка Tor запрошена (режим preview)';
  },

  async readTorLogTail(maxLines = 60): Promise<string> {
    if (!isTauriRuntime()) return 'Лог Tor доступен в собранном приложении AsrX';
    return invokeTauri<string>('read_tor_log_tail', { maxLines });
  },

  async loadMusicConfig(): Promise<MusicSettings> {
    const res = isTauriRuntime() ? await invokeTauri<MusicSettings>('load_music_config') : null;
    const src = res ?? readJson(LS_MUSIC, DEFAULT_MUSIC_SETTINGS);
    return {
      ...DEFAULT_MUSIC_SETTINGS,
      ...src,
      providers: { ...DEFAULT_MUSIC_SETTINGS.providers, ...(src.providers ?? {}) },
    };
  },

  async saveMusicConfig(config: MusicSettings): Promise<MusicSettings> {
    const res = isTauriRuntime() ? await invokeTauri<MusicSettings>('save_music_config', { config }) : null;
    const next = res ?? config;
    writeJson(LS_MUSIC, next);
    return next;
  },

  async resetMusicTasteCache(): Promise<string> {
    const res = isTauriRuntime() ? await invokeTauri<string>('reset_music_taste_cache') : null;
    return res ?? 'Профиль музыкальных вкусов и история очищены (предпросмотр)';
  },

  async loadP2pConfig(): Promise<P2pSettings> {
    const res = isTauriRuntime() ? await invokeTauri<P2pSettings>('load_p2p_config') : null;
    return { ...DEFAULT_P2P_SETTINGS, ...(res ?? readJson(LS_P2P, DEFAULT_P2P_SETTINGS)) };
  },

  async saveP2pConfig(config: P2pSettings): Promise<P2pSettings> {
    const clamped: P2pSettings = {
      ...config,
      group_ttl_days: Math.max(7, Math.min(3650, Math.round(config.group_ttl_days || 90))),
      blobs_limit_gb: Math.max(1, Math.min(500, Math.round(config.blobs_limit_gb || 5))),
      custom_relays: config.custom_relays.map((s) => s.trim()).filter(Boolean),
    };
    const res = isTauriRuntime() ? await invokeTauri<P2pSettings>('save_p2p_config', { config: clamped }) : null;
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

  async buildMusicWave(
    genre: string,
    language: string,
    vibe: string,
    subgenre = '',
    familiarity = 'Баланс',
    excludeKeys: string[] = []
  ): Promise<import('../types/argus').MediaRow[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<import('../types/argus').MediaRow[]>('music_build_wave', {
      genre,
      language,
      vibe,
      subgenre,
      familiarity,
      excludeKeys,
    });
  },

  async recordMusicFeedback(
    trackKey: string,
    artist: string,
    title: string,
    source: string,
    action: 'like' | 'unlike' | 'dislike' | 'undislike' | 'play' | 'complete' | 'skip'
  ): Promise<void> {
    if (!isTauriRuntime()) return;
    await invokeTauri<void>('music_record_feedback', { trackKey, artist, title, source, action });
  },

  async createMusicPlaylist(name: string): Promise<import('../types/stage3').MusicPlaylistRecord> {
    if (!isTauriRuntime()) {
      const now = Math.floor(Date.now() / 1000);
      return { id: `mpl-${Date.now()}`, name: name.trim(), source_url: '', created_at: now, updated_at: now, track_count: 0 };
    }
    return invokeTauri<import('../types/stage3').MusicPlaylistRecord>('create_music_playlist', { name });
  },

  async renameMusicPlaylist(playlistId: string, name: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invokeTauri<void>('rename_music_playlist', { playlistId, name });
  },

  async deleteMusicPlaylist(playlistId: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invokeTauri<void>('delete_music_playlist', { playlistId });
  },

  async listMusicPlaylistTracks(playlistId: string): Promise<import('../types/argus').MediaRow[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<import('../types/argus').MediaRow[]>('list_music_playlist_tracks', { playlistId });
  },

  async listMusicPlaylistLinks(): Promise<Record<string, string[]>> {
    if (!isTauriRuntime()) return {};
    return invokeTauri<Record<string, string[]>>('list_music_playlist_links');
  },

  async toggleMusicPlaylistTrack(
    playlistId: string,
    track: import('../types/argus').MediaRow,
    assigned: boolean
  ): Promise<void> {
    if (!isTauriRuntime()) return;
    await invokeTauri<void>('toggle_music_playlist_track', {
      playlistId,
      trackId: track.id || track.infohash,
      trackJson: JSON.stringify(track),
      assigned,
    });
  },

  async transferMusicPlaylistTrack(
    fromPlaylistId: string | null,
    toPlaylistId: string,
    track: import('../types/argus').MediaRow,
    removeSource: boolean,
    preserveDate = true
  ): Promise<number> {
    if (!isTauriRuntime()) return Math.floor(Date.now() / 1000);
    return invokeTauri<number>('transfer_music_playlist_track', {
      fromPlaylistId,
      toPlaylistId,
      trackId: track.id || track.infohash,
      trackJson: JSON.stringify(track),
      removeSource,
      preserveDate,
    });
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
