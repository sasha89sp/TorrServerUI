import { invokeTauri, isTauriRuntime } from './tauriBridge';

export interface LanBridgeStatus {
  running: boolean;
  port: number;
  lan_ip: string;
  base_url: string;
  m3u_url: string;
  msx_url: string;
  lampa_plugin_url: string;
  short_plugin_url?: string;
  setup_page_url?: string;
  dlna_enabled?: boolean;
  dlna_xml_url?: string;
}

export interface LanInterfaceInfo {
  ip: string;
  name: string;
  is_virtual: boolean;
  score: number;
  is_preferred: boolean;
}

export interface DlnaTvDevice {
  name: string;
  model?: string;
  manufacturer?: string;
  host_ip?: string;
  location: string;
  control_url: string;
  rendering_control_url?: string;
  connection_manager_url?: string;
  is_legacy_tv?: boolean;
  is_samsung?: boolean;
  protocol?: 'dlna' | 'cast' | 'kodi';
  cast_port?: number;
}

export type LegacyTvRemuxMode = 'auto' | 'always' | 'off';
export type LegacyTvVideoMode = 'auto' | 'always' | 'off';
export type LegacyTvAudioMode = 'auto' | 'ac3' | 'aac' | 'copy';
export type LegacyTvEncoderMode = 'auto' | 'cpu';
export type TvStreamMode = 'auto' | 'direct' | 'mpegts' | 'hls';

const PREFERRED_TV_KEY = 'asrx.dlna.selected_tv.v1';
const CACHED_TV_KEY = 'asrx.dlna.cached_tv.v1';
const CACHED_TV_MAP_KEY = 'asrx.dlna.cached_tv_map.v1';
const LEGACY_TV_MODE_KEY = 'asrx.dlna.legacy_remux.v1';
const LEGACY_TV_VIDEO_MODE_KEY = 'asrx.dlna.video_h264.v1';
const LEGACY_TV_AUDIO_MODE_KEY = 'asrx.dlna.audio_mode.v1';
const LEGACY_TV_ENCODER_MODE_KEY = 'asrx.dlna.encoder_mode.v1';
const DLNA_REMOTE_ENABLED_KEY = 'asrx.dlna.remote_enabled.v1';
const DLNA_POSITIONS_KEY = 'asrx.dlna.positions.v1';
const DLNA_TV_PROFILES_KEY = 'asrx.dlna.tv_profiles.v1';

export interface DlnaTvProfile {
  remuxMode?: LegacyTvRemuxMode;
  videoMode?: LegacyTvVideoMode;
  audioMode?: LegacyTvAudioMode;
  encoderMode?: LegacyTvEncoderMode;
  legacyOverride?: 'auto' | 'yes' | 'no';
  streamMode?: TvStreamMode;
  lastWorkingMode?: 'direct' | 'mpegts' | 'hls';
  lastWorkingAt?: number;
  hashModes?: Record<string, { mode: 'direct' | 'mpegts' | 'hls'; at: number }>;
}

export interface DlnaCachedTv {
  name: string;
  model?: string;
  manufacturer?: string;
  control_url: string;
  rendering_control_url: string;
  connection_manager_url?: string;
  location: string;
  host_ip?: string;
  is_legacy_tv?: boolean;
  is_samsung?: boolean;
  protocol?: 'dlna' | 'cast' | 'kodi';
  cast_port?: number;
  cachedAt: number;
}

export interface DlnaProtocolCaps {
  fetched: boolean;
  supported_count: number;
  raw_sample: string[];
  supports_mkv: boolean;
  supports_mp4: boolean;
  supports_mpegts: boolean;
  supports_hls: boolean;
  supports_hevc: boolean;
  supports_ac3: boolean;
  supports_eac3: boolean;
  supports_dts: boolean;
  supports_aac: boolean;
  supports_mp3: boolean;
  supports_flac: boolean;
  error?: string | null;
}

export interface DlnaSelfCheckReport {
  lan_ip: string;
  lan_preferred: boolean;
  lan_is_virtual: boolean;
  physical_ifaces: string[];
  bridge_running: boolean;
  bridge_url: string;
  bridge_echo_ok: boolean;
  bridge_echo_ms: number;
  ffmpeg_found: boolean;
  ffmpeg_path: string;
  tv_reachable: boolean;
  tv_transport_state: string;
  protocol_caps?: DlnaProtocolCaps | null;
  recommended_mode: 'direct' | 'mpegts' | 'hls' | string;
  recommendations: string[];
}

export interface DlnaVideoStreamInfo {
  codec: string;
  width: number;
  height: number;
  pix_fmt: string;
  is_10bit: boolean;
  is_hdr: boolean;
  is_high_res: boolean;
  needs_legacy_transcode: boolean;
  needs_universal_h264?: boolean;
  summary: string;
}

export function inferDlnaTvFlags(dev?: {
  name?: string;
  model?: string;
  manufacturer?: string;
  is_legacy_tv?: boolean;
  is_samsung?: boolean;
} | null): { isLegacyTv: boolean; isSamsung: boolean } {
  const combo = `${dev?.name || ''} ${dev?.model || ''} ${dev?.manufacturer || ''}`.toLowerCase();
  const isSamsung =
    typeof dev?.is_samsung === 'boolean'
      ? dev.is_samsung
      : /samsung|allshare|tizen|orsay/.test(combo);
  const explicitLegacy =
    /allshare|orsay|nettv|netcast|saphi|dlna 1\.0/.test(combo) ||
    /\b(?:ue|un|ps)\d{2}[bcdefhj][\dus]/i.test(combo) ||
    /\b\d{2}(?:pfl|pfh|pft|pfk)/i.test(combo);
  const isLegacyTv =
    typeof dev?.is_legacy_tv === 'boolean' ? dev.is_legacy_tv : explicitLegacy;
  return { isLegacyTv, isSamsung };
}

export interface DlnaPositionInfo {
  transport_state: string;
  rel_time_secs: number;
  duration_secs: number;
  rel_time_text: string;
  duration_text: string;
  track_uri: string;
}

export interface DlnaVolumeInfo {
  supported: boolean;
  volume: number;
  muted: boolean;
}

export type DlnaAspectMode = 'fit' | '16:9' | 'crop_16_9' | '4:3';

export interface DlnaEpisodeOption {
  rawIdx: number;
  label: string;
  shortLabel?: string;
  fileName?: string;
}

export interface DlnaRemoteSession {
  controlUrl: string;
  renderingControlUrl: string;
  tvName: string;
  mediaUrl: string;
  title: string;
  infohash?: string;
  targetKey?: string;
  posterUrl?: string;
  episodeIdx?: number;
  episodeLabel?: string;
  episodes?: DlnaEpisodeOption[];
  fileName?: string;
  totalEpisodes?: number;
  isMovie?: boolean;
  isLegacyTv?: boolean;
  isSamsung?: boolean;
  autoResume?: boolean;
  rememberPosition?: boolean;
  savedPositionSecs?: number;
  initialRemuxActive?: boolean;
  initialOffsetSecs?: number;
  initialDurationSecs?: number;
  protocol?: 'dlna' | 'cast' | 'kodi';
  streamMode?: TvStreamMode;
  hlsSessionId?: string;
  initialCastDetail?: string;
  canonicalKey?: string;
  startedAt: number;
}

export interface DlnaCastResult {
  mode: string;
  remux_active: boolean;
  start_secs: number;
  duration_secs?: number;
  video_transcode: boolean;
  is_hdr: boolean;
  tonemapped?: boolean;
  audio_plan: string;
  detail: string;
  protocol?: 'dlna' | 'cast' | 'kodi';
  hls_session_id?: string;
}

export interface CastStatusInfo {
  transport_state: string;
  rel_time_secs: number;
  duration_secs: number;
  volume: number;
  muted: boolean;
  volume_supported: boolean;
  track_uri: string;
}

export interface HlsSessionInfo {
  session_id: string;
  playlist_url: string;
  encoder: string;
  audio_plan: string;
  start_secs: number;
}

export interface EpisodeSavedPosition {
  position_secs: number;
  duration_secs: number;
  episode_idx: number;
  episode_label: string;
  watched: boolean;
  pos_updated_at?: number;
  is_exact?: boolean;
  canonical_key?: string;
  progress_pct?: number;
  last_device?: string;
  last_source?: string;
  from_canonical?: boolean;
  source_infohash?: string;
}

export interface SaveMediaPositionInput {
  infohash: string;
  title?: string;
  position_secs?: number;
  duration_secs?: number;
  episode_idx?: number;
  episode_label?: string;
  source?: string;
  is_movie?: boolean;
  file_name?: string;
  total_episodes?: number;
  device_label?: string;
  pos_updated_at?: number;
  is_exact?: boolean;
  reset_position?: boolean;
  canonical_key?: string;
  progress_pct?: number;
}

export interface SaveMediaPositionResult {
  infohash?: string;
  resume_text: string;
  auto_watched: boolean;
  position_secs: number;
  duration_secs: number;
  episode_idx: number;
  episode_label: string;
  pos_updated_at?: number;
  is_exact?: boolean;
  canonical_key?: string;
  progress_pct?: number;
  stale_ignored?: boolean;
  approx_blocked?: boolean;
}

export function buildCanonicalMediaKey(
  meta: { kp_id?: number | null; imdb_id?: string | null; title?: string } | null | undefined,
  isMovie: boolean,
  epIdx = 0,
  fileName = ''
): string {
  if (!meta) return '';
  const kp = typeof meta.kp_id === 'number' && meta.kp_id > 0 ? Math.floor(meta.kp_id) : 0;
  const imdb = typeof meta.imdb_id === 'string' ? meta.imdb_id.trim().toLowerCase() : '';
  const prefix = kp > 0 ? `kp:${kp}` : /^tt\d+$/.test(imdb) ? `tt:${imdb}` : '';
  if (!prefix) return '';
  if (isMovie) return `${prefix}:0`;
  const text = `${fileName} ${meta.title || ''}`;
  const m = text.match(/\bs(\d{1,2})[\s._-]*e(\d{1,3})\b/i) || text.match(/\b(\d{1,2})x(\d{1,3})\b/i);
  if (m) {
    return `${prefix}:s${String(parseInt(m[1], 10)).padStart(2, '0')}e${String(parseInt(m[2], 10)).padStart(2, '0')}`;
  }
  return `${prefix}:e${String(Math.max(1, Math.floor(epIdx || 1))).padStart(2, '0')}`;
}

export interface TrackedPlayerLaunch {
  mode: 'mpv_ipc' | 'vlc_http' | 'external' | string;
  tracked: boolean;
  pid: number;
  start_secs: number;
  message: string;
}

export interface TrackedPlayerStatus {
  connected: boolean;
  position_secs: number;
  duration_secs: number;
  paused: boolean;
  backend: 'mpv' | 'vlc' | 'none' | string;
  error_hint?: string | null;
}

export type ModuleVpnKey =
  | 'hum'
  | 'libreget'
  | 'music'
  | 'search'
  | 'movies'
  | 'torrents'
  | 'rqbit'
  | 'lampa'
  | 'community';

export type ModuleVpnMode = 'auto' | 'vpn' | 'direct';

export interface ModuleVpnStatus {
  module: ModuleVpnKey | string;
  mode: ModuleVpnMode | string;
  effective_route: 'vpn' | 'tor' | 'direct' | string;
  vpn_available: boolean;
  tor_available: boolean;
  proxy_url?: string | null;
  tor_proxy_url?: string | null;
  scope_note: string;
  warning?: string | null;
}

export interface BrowserBookmarkItem {
  id: number;
  url: string;
  title: string;
  created_at: number;
}

export interface BrowserNetworkStatus {
  mode: string;
  label: string;
  proxy_addr: string;
}

export interface DlnaSavedPosition {
  title: string;
  positionSecs: number;
  durationSecs: number;
  updatedAt: number;
}

export function getDlnaRemoteEnabled(): boolean {
  try {
    const v = localStorage.getItem(DLNA_REMOTE_ENABLED_KEY);
    return v === null ? true : v === 'true';
  } catch {
    return true;
  }
}

export function setDlnaRemoteEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(DLNA_REMOTE_ENABLED_KEY, enabled ? 'true' : 'false');
  } catch {
    // ignore storage errors
  }
}

export function getSavedDlnaPosition(mediaKey: string): DlnaSavedPosition | null {
  try {
    const raw = localStorage.getItem(DLNA_POSITIONS_KEY);
    if (!raw) return null;
    const map = JSON.parse(raw) as Record<string, DlnaSavedPosition>;
    return map[mediaKey] || null;
  } catch {
    return null;
  }
}

export function saveDlnaPosition(mediaKey: string, title: string, positionSecs: number, durationSecs: number): void {
  if (!mediaKey || positionSecs < 5) return;
  try {
    const raw = localStorage.getItem(DLNA_POSITIONS_KEY);
    const map = raw ? (JSON.parse(raw) as Record<string, DlnaSavedPosition>) : {};
    map[mediaKey] = { title, positionSecs: Math.floor(positionSecs), durationSecs: Math.floor(durationSecs), updatedAt: Date.now() };
    const entries = Object.entries(map).sort((a, b) => b[1].updatedAt - a[1].updatedAt).slice(0, 120);
    localStorage.setItem(DLNA_POSITIONS_KEY, JSON.stringify(Object.fromEntries(entries)));
  } catch {
    // ignore storage errors
  }
}

export function getPreferredDlnaTv(): string {
  try {
    return localStorage.getItem(PREFERRED_TV_KEY) || '';
  } catch {
    return '';
  }
}

function loadCachedTvMap(): Record<string, DlnaCachedTv> {
  try {
    const raw = localStorage.getItem(CACHED_TV_MAP_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, DlnaCachedTv>) : {};
  } catch {
    return {};
  }
}

export function getAllCachedDlnaTvs(maxAgeMs = 0): DlnaCachedTv[] {
  const map = loadCachedTvMap();
  const now = Date.now();
  const list = Object.values(map).filter(
    (it) => it && it.control_url && (maxAgeMs <= 0 || now - (it.cachedAt || 0) <= maxAgeMs)
  );
  if (list.length === 0) {
    try {
      const raw = localStorage.getItem(CACHED_TV_KEY);
      if (raw) {
        const single = JSON.parse(raw) as DlnaCachedTv;
        if (single?.control_url && (maxAgeMs <= 0 || now - (single.cachedAt || 0) <= maxAgeMs)) {
          return [single];
        }
      }
    } catch {
      // ignore storage errors
    }
  }
  return list.sort((a, b) => (b.cachedAt || 0) - (a.cachedAt || 0));
}

export function getCachedDlnaTv(controlUrl?: string, maxAgeMs = 10 * 60 * 1000): DlnaCachedTv | null {
  try {
    const map = loadCachedTvMap();
    if (controlUrl && map[controlUrl]) {
      const hit = map[controlUrl];
      if (maxAgeMs <= 0 || Date.now() - (hit.cachedAt || 0) <= maxAgeMs) {
        return hit;
      }
      return null;
    }
    const raw = localStorage.getItem(CACHED_TV_KEY);
    if (raw) {
      const item = JSON.parse(raw) as DlnaCachedTv;
      if (item && item.control_url && (!controlUrl || item.control_url === controlUrl)) {
        if (maxAgeMs <= 0 || Date.now() - (item.cachedAt || 0) <= maxAgeMs) {
          return item;
        }
        return null;
      }
    }
    if (!controlUrl) {
      const first = Object.values(map).sort((a, b) => (b.cachedAt || 0) - (a.cachedAt || 0))[0];
      if (first && (maxAgeMs <= 0 || Date.now() - (first.cachedAt || 0) <= maxAgeMs)) {
        return first;
      }
    }
    return null;
  } catch {
    return null;
  }
}

export function saveCachedDlnaTv(dev: DlnaTvDevice): void {
  if (!dev?.control_url) return;
  try {
    const flags = inferDlnaTvFlags(dev);
    const entry: DlnaCachedTv = {
      name: dev.name || 'Smart TV',
      model: dev.model,
      manufacturer: dev.manufacturer,
      control_url: dev.control_url,
      rendering_control_url: dev.rendering_control_url || '',
      connection_manager_url: dev.connection_manager_url || '',
      location: dev.location || '',
      host_ip: dev.host_ip,
      is_legacy_tv: flags.isLegacyTv,
      is_samsung: flags.isSamsung,
      protocol:
        dev.protocol ||
        (dev.control_url.startsWith('cast://')
          ? 'cast'
          : dev.control_url.startsWith('kodi://')
            ? 'kodi'
            : 'dlna'),
      cast_port: dev.cast_port ?? 0,
      cachedAt: Date.now(),
    };
    const map = loadCachedTvMap();
    map[entry.control_url] = entry;
    const trimmed = Object.entries(map)
      .sort((a, b) => (b[1].cachedAt || 0) - (a[1].cachedAt || 0))
      .slice(0, 20);
    localStorage.setItem(CACHED_TV_MAP_KEY, JSON.stringify(Object.fromEntries(trimmed)));
    const pref = getPreferredDlnaTv();
    if (!pref || pref === entry.control_url) {
      localStorage.setItem(CACHED_TV_KEY, JSON.stringify(entry));
    }
  } catch {
    // ignore storage errors
  }
}

export function setPreferredDlnaTv(controlUrl: string, dev?: DlnaTvDevice): void {
  try {
    if (!controlUrl || controlUrl === 'auto') {
      localStorage.removeItem(PREFERRED_TV_KEY);
    } else {
      localStorage.setItem(PREFERRED_TV_KEY, controlUrl);
      if (dev) {
        saveCachedDlnaTv(dev);
      } else {
        const hit = getCachedDlnaTv(controlUrl, 0);
        if (hit) localStorage.setItem(CACHED_TV_KEY, JSON.stringify(hit));
      }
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

export function getLegacyTvVideoMode(): LegacyTvVideoMode {
  try {
    const v = localStorage.getItem(LEGACY_TV_VIDEO_MODE_KEY);
    return v === 'always' || v === 'off' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

export function setLegacyTvVideoMode(mode: LegacyTvVideoMode): void {
  try {
    localStorage.setItem(LEGACY_TV_VIDEO_MODE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

export function getLegacyTvAudioMode(): LegacyTvAudioMode {
  try {
    const v = localStorage.getItem(LEGACY_TV_AUDIO_MODE_KEY);
    return v === 'ac3' || v === 'aac' || v === 'copy' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

export function setLegacyTvAudioMode(mode: LegacyTvAudioMode): void {
  try {
    localStorage.setItem(LEGACY_TV_AUDIO_MODE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

export function getLegacyTvEncoderMode(): LegacyTvEncoderMode {
  try {
    const v = localStorage.getItem(LEGACY_TV_ENCODER_MODE_KEY);
    return v === 'cpu' ? 'cpu' : 'auto';
  } catch {
    return 'auto';
  }
}

export function setLegacyTvEncoderMode(mode: LegacyTvEncoderMode): void {
  try {
    localStorage.setItem(LEGACY_TV_ENCODER_MODE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

export function getDlnaTvProfiles(): Record<string, DlnaTvProfile> {
  try {
    const raw = localStorage.getItem(DLNA_TV_PROFILES_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, DlnaTvProfile>) : {};
  } catch {
    return {};
  }
}

export function getDlnaTvProfile(controlUrl: string): DlnaTvProfile | null {
  if (!controlUrl || controlUrl === 'auto') return null;
  const all = getDlnaTvProfiles();
  return all[controlUrl] ?? null;
}

export function setDlnaTvProfile(controlUrl: string, profile: DlnaTvProfile | null): void {
  if (!controlUrl || controlUrl === 'auto') return;
  try {
    const all = { ...getDlnaTvProfiles() };
    if (!profile) {
      delete all[controlUrl];
    } else {
      all[controlUrl] = profile;
    }
    localStorage.setItem(DLNA_TV_PROFILES_KEY, JSON.stringify(all));
  } catch {
    // ignore storage errors
  }
}

export function rememberDlnaWorkingMode(
  controlUrl: string,
  mode: 'direct' | 'mpegts' | 'hls',
  opts?: { infohash?: string; isLegacyTv?: boolean }
): DlnaTvProfile | null {
  if (!controlUrl || controlUrl === 'auto') return null;
  const prev = getDlnaTvProfile(controlUrl) ?? {};
  const hashLow = opts?.infohash?.trim().toLowerCase() || '';
  const now = Date.now();
  const next: DlnaTvProfile = { ...prev };
  let changed = false;

  if (hashLow) {
    const prevHash = prev.hashModes?.[hashLow];
    if (!prevHash || prevHash.mode !== mode || now - prevHash.at >= 60_000) {
      const merged: Record<string, { mode: 'direct' | 'mpegts' | 'hls'; at: number }> = {
        ...(prev.hashModes ?? {}),
        [hashLow]: { mode, at: now },
      };
      const entries = Object.entries(merged);
      if (entries.length > 80) {
        entries.sort((a, b) => b[1].at - a[1].at);
        next.hashModes = Object.fromEntries(entries.slice(0, 80));
      } else {
        next.hashModes = merged;
      }
      changed = true;
    }
  }

  // On modern (non-legacy) TVs, a single problematic release falling back to MPEG-TS/HLS
  // must NOT overwrite the TV's global DIRECT default for all other films.
  const updateGlobal =
    mode === 'direct' || Boolean(opts?.isLegacyTv) || (!hashLow && !prev.lastWorkingMode);
  if (updateGlobal && (prev.lastWorkingMode !== mode || !prev.lastWorkingAt || now - prev.lastWorkingAt >= 60_000)) {
    next.lastWorkingMode = mode;
    next.lastWorkingAt = now;
    changed = true;
  }

  if (!changed) return prev;
  setDlnaTvProfile(controlUrl, next);
  return next;
}

/**
 * Applies a user-selected TV stream mode and clears stale fallback history when switching
 * back to `direct` or `auto` so a previously saved `HLS` mode cannot override the choice.
 */
export function applyDlnaStreamMode(
  controlUrl: string,
  mode: TvStreamMode,
  infohash?: string
): DlnaTvProfile | null {
  if (!controlUrl || controlUrl === 'auto') {
    setLegacyTvRemuxMode(mode === 'mpegts' ? 'always' : 'auto');
    return null;
  }
  const prev = getDlnaTvProfile(controlUrl) ?? {};
  const next: DlnaTvProfile = { ...prev };
  const hashLow = infohash?.trim().toLowerCase() || '';
  if (mode === 'direct') {
    next.streamMode = 'direct';
    next.remuxMode = 'auto';
    if (next.lastWorkingMode && next.lastWorkingMode !== 'direct') {
      delete next.lastWorkingMode;
      delete next.lastWorkingAt;
    }
    if (hashLow && next.hashModes?.[hashLow]) {
      const copy = { ...next.hashModes };
      delete copy[hashLow];
      next.hashModes = copy;
    }
  } else if (mode === 'mpegts') {
    next.streamMode = 'mpegts';
    next.remuxMode = 'always';
  } else if (mode === 'hls') {
    next.streamMode = 'hls';
    next.remuxMode = 'auto';
  } else {
    next.streamMode = 'auto';
    next.remuxMode = 'auto';
    if (next.lastWorkingMode === 'hls' || next.lastWorkingMode === 'mpegts') {
      delete next.lastWorkingMode;
      delete next.lastWorkingAt;
    }
    if (hashLow && next.hashModes?.[hashLow]) {
      const copy = { ...next.hashModes };
      delete copy[hashLow];
      next.hashModes = copy;
    }
  }
  setDlnaTvProfile(controlUrl, next);
  return next;
}

export function getEffectiveDlnaCompat(
  controlUrl: string,
  dev?: {
    name?: string;
    model?: string;
    manufacturer?: string;
    is_legacy_tv?: boolean;
    is_samsung?: boolean;
  } | null,
  infohash?: string
): {
  remuxMode: LegacyTvRemuxMode;
  videoMode: LegacyTvVideoMode;
  audioMode: LegacyTvAudioMode;
  encoderMode: LegacyTvEncoderMode;
  streamMode: TvStreamMode;
  effectiveStreamMode: TvStreamMode;
  lastWorkingMode?: 'direct' | 'mpegts' | 'hls';
  isLegacyTv: boolean;
  isSamsung: boolean;
  hasCustomProfile: boolean;
} {
  const baseFlags = inferDlnaTvFlags(dev);
  const prof = getDlnaTvProfile(controlUrl);
  const isLegacyTv =
    prof?.legacyOverride === 'yes'
      ? true
      : prof?.legacyOverride === 'no'
        ? false
        : baseFlags.isLegacyTv;
  const hashLow = infohash?.trim().toLowerCase() || '';
  const hashMode = hashLow ? prof?.hashModes?.[hashLow]?.mode : undefined;
  const explicitStream = prof?.streamMode ?? 'auto';
  const effectiveStreamMode: TvStreamMode =
    explicitStream !== 'auto'
      ? explicitStream
      : hashMode === 'hls'
        ? 'hls'
        : hashMode === 'mpegts'
          ? 'mpegts'
          : hashMode === 'direct'
            ? 'direct'
            : prof?.lastWorkingMode === 'hls'
              ? 'hls'
              : prof?.lastWorkingMode === 'mpegts'
                ? 'mpegts'
                : 'auto';
  return {
    remuxMode: explicitStream === 'mpegts' ? 'always' : (prof?.remuxMode ?? getLegacyTvRemuxMode()),
    videoMode: prof?.videoMode ?? getLegacyTvVideoMode(),
    audioMode: prof?.audioMode ?? getLegacyTvAudioMode(),
    encoderMode: prof?.encoderMode ?? getLegacyTvEncoderMode(),
    streamMode: explicitStream,
    effectiveStreamMode,
    lastWorkingMode: hashMode ?? prof?.lastWorkingMode,
    isLegacyTv,
    isSamsung: baseFlags.isSamsung,
    hasCustomProfile: Boolean(
      prof &&
        (prof.remuxMode ||
          prof.videoMode ||
          prof.audioMode ||
          prof.encoderMode ||
          (prof.streamMode && prof.streamMode !== 'auto') ||
          prof.lastWorkingMode ||
          (prof.legacyOverride && prof.legacyOverride !== 'auto'))
    ),
  };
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
  node_id_short?: string;
  enabled?: boolean;
  running?: boolean;
  relay_only?: boolean;
  chat_db_bytes?: number;
  blobs_bytes?: number;
  display_name?: string;
  paused_reason?: string;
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
  async listLanInterfaces(refresh = false): Promise<LanInterfaceInfo[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<LanInterfaceInfo[]>('lan_list_interfaces', { refresh });
  },
  async setPreferredLanIp(ip: string | null): Promise<string | null> {
    if (!isTauriRuntime()) return ip;
    return invokeTauri<string | null>('lan_set_preferred_ip', { ip: ip && ip !== 'auto' ? ip : null });
  },
  async discoverTvs(timeoutMs = 2400): Promise<DlnaTvDevice[]> {
    if (!isTauriRuntime()) return [];
    const list = await invokeTauri<DlnaTvDevice[]>('dlna_discover_tvs', { timeoutMs });
    list.forEach(saveCachedDlnaTv);
    return list;
  },
  async castDiscoverTvs(timeoutMs = 2400): Promise<DlnaTvDevice[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<DlnaTvDevice[]>('cast_discover_tvs', { timeoutMs });
  },
  async discoverAllTvs(timeoutMs = 2400): Promise<DlnaTvDevice[]> {
    if (!isTauriRuntime()) return [];
    const [dlna, cast] = await Promise.all([
      invokeTauri<DlnaTvDevice[]>('dlna_discover_tvs', { timeoutMs }).catch(() => [] as DlnaTvDevice[]),
      invokeTauri<DlnaTvDevice[]>('cast_discover_tvs', { timeoutMs }).catch(() => [] as DlnaTvDevice[]),
    ]);
    const combined = [
      ...dlna.map((d) => ({ ...d, protocol: d.protocol || ('dlna' as const) })),
      ...cast.map((c) => ({ ...c, protocol: 'cast' as const })),
    ];
    combined.forEach(saveCachedDlnaTv);
    return combined;
  },
  async castProbeIp(ip: string, port?: number): Promise<DlnaTvDevice> {
    const dev = await invokeTauri<DlnaTvDevice>('cast_probe_ip', { ip, port: port ?? null });
    return { ...dev, protocol: 'cast' };
  },
  async probeTvByIp(ip: string, port?: number): Promise<DlnaTvDevice> {
    const dev = await invokeTauri<DlnaTvDevice>('tv_probe_ip', { ip, port: port ?? null });
    const proto: 'dlna' | 'cast' | 'kodi' =
      dev.protocol === 'kodi' || dev.control_url.startsWith('kodi://')
        ? 'kodi'
        : dev.protocol === 'cast' || dev.control_url.startsWith('cast://')
          ? 'cast'
          : 'dlna';
    const normalized: DlnaTvDevice = {
      ...dev,
      protocol: proto,
    };
    saveCachedDlnaTv(normalized);
    return normalized;
  },
  async castUrlToChromecast(
    controlUrl: string,
    mediaUrl: string,
    title: string,
    opts?: {
      posterUrl?: string;
      streamMode?: TvStreamMode;
      startSecs?: number;
      audioIdx?: number;
      audioCodec?: string;
      audioMode?: LegacyTvAudioMode;
      encoderMode?: LegacyTvEncoderMode;
      forceH264?: boolean;
      aspectMode?: DlnaAspectMode;
    }
  ): Promise<{
    mode: string;
    stream_url: string;
    content_type: string;
    hls_session_id: string;
    encoder: string;
    audio_plan: string;
    start_secs: number;
    detail: string;
  }> {
    return invokeTauri('cast_url', {
      controlUrl,
      mediaUrl,
      title,
      posterUrl: opts?.posterUrl ?? null,
      streamMode: opts?.streamMode ?? 'auto',
      startSecs: opts?.startSecs && opts.startSecs >= 5 ? Math.floor(opts.startSecs) : null,
      audioIdx: opts?.audioIdx ?? 0,
      audioCodec: opts?.audioCodec ?? null,
      audioMode: opts?.audioMode ?? null,
      encoderMode: opts?.encoderMode ?? null,
      forceH264: opts?.forceH264 ?? false,
      aspectMode: opts?.aspectMode ?? null,
    });
  },
  async castControl(controlUrl: string, action: 'play' | 'pause' | 'stop'): Promise<void> {
    await invokeTauri('cast_control', { controlUrl, action });
  },
  async castSeek(controlUrl: string, targetSecs: number): Promise<void> {
    await invokeTauri('cast_seek', { controlUrl, targetSecs: Math.max(0, Math.floor(targetSecs)) });
  },
  async castGetStatus(controlUrl: string): Promise<CastStatusInfo> {
    return invokeTauri<CastStatusInfo>('cast_get_status', { controlUrl });
  },
  async castSetVolume(controlUrl: string, volume: number): Promise<void> {
    await invokeTauri('cast_set_volume', { controlUrl, volume: Math.max(0, Math.min(100, Math.round(volume))) });
  },
  async castSetMute(controlUrl: string, muted: boolean): Promise<void> {
    await invokeTauri('cast_set_mute', { controlUrl, muted });
  },
  async kodiUrl(controlUrl: string, mediaUrl: string, title: string): Promise<string> {
    return invokeTauri<string>('kodi_url', { controlUrl, mediaUrl, title });
  },
  async kodiControl(controlUrl: string, action: 'play' | 'pause' | 'stop'): Promise<void> {
    await invokeTauri('kodi_control', { controlUrl, action });
  },
  async kodiSeek(controlUrl: string, targetSecs: number): Promise<void> {
    await invokeTauri('kodi_seek', { controlUrl, targetSecs: Math.max(0, Math.floor(targetSecs)) });
  },
  async kodiGetStatus(controlUrl: string): Promise<CastStatusInfo> {
    return invokeTauri<CastStatusInfo>('kodi_get_status_cmd', { controlUrl });
  },
  async kodiSetVolume(controlUrl: string, volume: number): Promise<void> {
    await invokeTauri('kodi_set_volume_cmd', { controlUrl, volume: Math.max(0, Math.min(100, Math.round(volume))) });
  },
  async kodiSetMute(controlUrl: string, muted: boolean): Promise<void> {
    await invokeTauri('kodi_set_mute_cmd', { controlUrl, muted });
  },
  async hlsStartRemux(params: {
    media_url: string;
    seek_secs?: number;
    audio_idx?: number;
    audio_codec?: string;
    aspect_mode?: string;
    force_h264_1080p?: boolean;
    audio_mode?: string;
    encoder_mode?: string;
    is_samsung?: boolean;
    owner_key?: string;
  }): Promise<HlsSessionInfo> {
    return invokeTauri<HlsSessionInfo>('hls_start_remux', { params });
  },
  async hlsStopRemux(sessionId: string): Promise<void> {
    if (!sessionId || !isTauriRuntime()) return;
    await invokeTauri('hls_stop_remux', { sessionId }).catch(() => undefined);
  },
  async dlnaCastHls(opts: {
    controlUrl: string;
    mediaUrl: string;
    title: string;
    posterUrl?: string;
    seekSecs?: number;
    audioIdx?: number;
    audioCodec?: string;
    aspectMode?: DlnaAspectMode;
    forceH264?: boolean;
    audioMode?: LegacyTvAudioMode;
    encoderMode?: LegacyTvEncoderMode;
    isSamsung?: boolean;
  }): Promise<HlsSessionInfo> {
    return invokeTauri<HlsSessionInfo>('dlna_cast_hls', {
      controlUrl: opts.controlUrl,
      mediaUrl: opts.mediaUrl,
      title: opts.title,
      posterUrl: opts.posterUrl ?? null,
      seekSecs: opts.seekSecs && opts.seekSecs >= 5 ? Math.floor(opts.seekSecs) : 0,
      audioIdx: opts.audioIdx ?? 0,
      audioCodec: opts.audioCodec ?? null,
      aspectMode: opts.aspectMode ?? 'fit',
      forceH264: opts.forceH264 ?? false,
      audioMode: opts.audioMode ?? getLegacyTvAudioMode(),
      encoderMode: opts.encoderMode ?? getLegacyTvEncoderMode(),
      isSamsung: opts.isSamsung ?? false,
    });
  },
  async castUrlToTv(
    controlUrl: string,
    mediaUrl: string,
    title: string,
    opts?: {
      posterUrl?: string;
      remuxLegacy?: boolean;
      remuxMode?: LegacyTvRemuxMode;
      videoMode?: LegacyTvVideoMode;
      audioMode?: LegacyTvAudioMode;
      encoderMode?: LegacyTvEncoderMode;
      isLegacyTv?: boolean;
      isSamsung?: boolean;
      startSecs?: number;
    }
  ): Promise<DlnaCastResult | null> {
    return invokeTauri<DlnaCastResult>('dlna_cast_url', {
      controlUrl,
      mediaUrl,
      title,
      posterUrl: opts?.posterUrl ?? null,
      remuxLegacy: opts?.remuxLegacy ?? false,
      remuxMode: opts?.remuxMode ?? getLegacyTvRemuxMode(),
      videoMode: opts?.videoMode ?? getLegacyTvVideoMode(),
      audioMode: opts?.audioMode ?? getLegacyTvAudioMode(),
      encoderMode: opts?.encoderMode ?? getLegacyTvEncoderMode(),
      isLegacyTv: opts?.isLegacyTv ?? false,
      isSamsung: opts?.isSamsung ?? false,
      startSecs: opts?.startSecs && opts.startSecs >= 5 ? Math.floor(opts.startSecs) : null,
    });
  },
  async controlTv(controlUrl: string, action: 'play' | 'pause' | 'stop'): Promise<void> {
    await invokeTauri('dlna_control_tv', { controlUrl, action });
  },
  async dlnaGetPosition(controlUrl: string): Promise<DlnaPositionInfo> {
    return invokeTauri<DlnaPositionInfo>('dlna_get_position', { controlUrl });
  },
  async dlnaSeek(controlUrl: string, targetSecs: number): Promise<void> {
    await invokeTauri('dlna_seek', { controlUrl, targetSecs: Math.max(0, Math.floor(targetSecs)) });
  },
  async dlnaGetVolume(renderingControlUrl: string): Promise<DlnaVolumeInfo> {
    return invokeTauri<DlnaVolumeInfo>('dlna_get_volume', { renderingControlUrl });
  },
  async dlnaSetVolume(renderingControlUrl: string, volume: number): Promise<void> {
    await invokeTauri('dlna_set_volume', { renderingControlUrl, volume: Math.max(0, Math.min(100, Math.round(volume))) });
  },
  async dlnaSetMute(renderingControlUrl: string, muted: boolean): Promise<void> {
    await invokeTauri('dlna_set_mute', { renderingControlUrl, muted });
  },
  async dlnaRecastRemux(opts: {
    controlUrl: string;
    mediaUrl: string;
    title: string;
    posterUrl?: string;
    seekSecs: number;
    audioIdx: number;
    audioCodec?: string;
    subIdx: number | null;
    subCodec?: string;
    aspectMode: DlnaAspectMode;
    videoH264?: boolean;
    audioMode?: LegacyTvAudioMode;
    encoderMode?: LegacyTvEncoderMode;
    isSamsung?: boolean;
    isHdr?: boolean;
  }): Promise<string> {
    return invokeTauri<string>('dlna_recast_remux', {
      controlUrl: opts.controlUrl,
      mediaUrl: opts.mediaUrl,
      title: opts.title,
      posterUrl: opts.posterUrl ?? null,
      seekSecs: Math.max(0, Math.floor(opts.seekSecs)),
      audioIdx: opts.audioIdx,
      audioCodec: opts.audioCodec ?? null,
      subIdx: opts.subIdx,
      subCodec: opts.subCodec ?? null,
      aspectMode: opts.aspectMode,
      videoH264: opts.videoH264 ?? false,
      audioMode: opts.audioMode ?? getLegacyTvAudioMode(),
      encoderMode: opts.encoderMode ?? getLegacyTvEncoderMode(),
      isSamsung: opts.isSamsung ?? false,
      isHdr: opts.isHdr ?? false,
    });
  },
  async dlnaGetProtocolInfo(opts: {
    controlUrl: string;
    connectionManagerUrl?: string;
    location?: string;
    forceRefresh?: boolean;
  }): Promise<DlnaProtocolCaps> {
    return invokeTauri<DlnaProtocolCaps>('dlna_get_protocol_info', {
      controlUrl: opts.controlUrl,
      connectionManagerUrl: opts.connectionManagerUrl || null,
      location: opts.location || null,
      forceRefresh: opts.forceRefresh ?? false,
    });
  },
  async dlnaSelfCheck(opts: {
    controlUrl?: string;
    connectionManagerUrl?: string;
    location?: string;
    isLegacyTv?: boolean;
    isSamsung?: boolean;
  }): Promise<DlnaSelfCheckReport> {
    return invokeTauri<DlnaSelfCheckReport>('dlna_self_check', {
      controlUrl: opts.controlUrl || null,
      connectionManagerUrl: opts.connectionManagerUrl || null,
      location: opts.location || null,
      isLegacyTv: opts.isLegacyTv ?? false,
      isSamsung: opts.isSamsung ?? false,
    });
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
  async sendP2pDaemonCommand(command: Record<string, unknown>, port = 17890): Promise<unknown> {
    return invokeTauri('p2p_daemon_command', { command, port });
  },
  async fetchP2pDaemonEvents(after = 0, port = 17890): Promise<{ next_seq: number; events: Array<{ seq: number; event: Record<string, unknown> }> }> {
    if (!isTauriRuntime()) return { next_seq: after, events: [] };
    return invokeTauri('p2p_daemon_events', { after, port });
  },
  async setWindowsSystemProxy(enable: boolean, hostPort: string): Promise<void> {
    await invokeTauri('os_set_system_proxy', { enable, hostPort });
  },
  async setWindowsAutostart(mode: 'off' | 'normal' | 'minimized'): Promise<void> {
    await invokeTauri('os_set_autostart', { mode });
  },
  async tvProbeAudioTracks(mediaUrl: string): Promise<{
    ffmpeg_found: boolean;
    ffmpeg_path: string;
    duration_secs?: number;
    video?: DlnaVideoStreamInfo | null;
    tracks: Array<{ index: number; lang: string; codec: string; summary: string }>;
    subtitles?: Array<{ index: number; lang: string; codec: string; summary: string }>;
    raw_summary: string;
  }> {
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
  async getPlayerAutoResume(): Promise<boolean> {
    if (!isTauriRuntime()) {
      try {
        const raw = localStorage.getItem('asrx.player_auto_resume.v1');
        if (raw === '0' || raw === 'false') return false;
      } catch {
        // ignore storage errors
      }
      return true;
    }
    return invokeTauri<boolean>('get_player_auto_resume').catch(() => true);
  },
  async setPlayerAutoResume(enabled: boolean): Promise<boolean> {
    if (!isTauriRuntime()) {
      try {
        localStorage.setItem('asrx.player_auto_resume.v1', enabled ? '1' : '0');
      } catch {
        // ignore storage errors
      }
      return enabled;
    }
    return invokeTauri<boolean>('set_player_auto_resume', { enabled });
  },
  async launchTrackedPlayer(
    url: string,
    title: string,
    startSecs?: number,
    customPath?: string,
    playerMode?: 'embedded_mpv' | 'external_exe' | 'system_default'
  ): Promise<TrackedPlayerLaunch> {
    return invokeTauri<TrackedPlayerLaunch>('launch_tracked_player_cmd', {
      url,
      title,
      startSecs: startSecs && startSecs >= 5 ? Math.floor(startSecs) : null,
      customPath: customPath ?? null,
      playerMode: playerMode ?? null,
    });
  },
  async trackedPlayerStatus(): Promise<TrackedPlayerStatus> {
    return invokeTauri<TrackedPlayerStatus>('tracked_player_status');
  },
  async toggleTrackedPlayerPause(): Promise<boolean> {
    return invokeTauri<boolean>('toggle_tracked_player_pause_cmd');
  },
  async getAllModuleVpnRoutes(): Promise<ModuleVpnStatus[]> {
    const keys: ModuleVpnKey[] = [
      'hum',
      'libreget',
      'music',
      'search',
      'movies',
      'torrents',
      'rqbit',
      'lampa',
      'community',
    ];
    if (!isTauriRuntime()) {
      let saved: Record<string, string> = {};
      try {
        saved = JSON.parse(localStorage.getItem('asrx.module_vpn_routes.v1') || '{}') as Record<string, string>;
      } catch {
        saved = {};
      }
      return keys.map((k) => {
        const m = saved[k] === 'vpn' || saved[k] === 'direct' ? saved[k] : 'auto';
        return {
          module: k,
          mode: m,
          effective_route: m === 'direct' ? 'direct' : 'vpn',
          vpn_available: true,
          tor_available: false,
          scope_note:
            k === 'movies' || k === 'torrents' || k === 'rqbit'
              ? 'Метаданные, постеры и трекеры (P2P напрямую)'
              : k === 'lampa'
                ? 'Прокси постеров для ТВ (видеопоток LAN напрямую)'
                : 'Все сетевые запросы вкладки',
          warning: null,
        };
      });
    }
    return invokeTauri<ModuleVpnStatus[]>('get_all_module_vpn_routes');
  },
  async setModuleVpnMode(module: ModuleVpnKey, mode: ModuleVpnMode): Promise<ModuleVpnStatus> {
    if (!isTauriRuntime()) {
      try {
        const saved = JSON.parse(localStorage.getItem('asrx.module_vpn_routes.v1') || '{}') as Record<string, string>;
        saved[module] = mode;
        localStorage.setItem('asrx.module_vpn_routes.v1', JSON.stringify(saved));
      } catch {
        // ignore storage errors
      }
      return {
        module,
        mode,
        effective_route: mode === 'direct' ? 'direct' : 'vpn',
        vpn_available: true,
        tor_available: false,
        scope_note:
          module === 'movies' || module === 'torrents' || module === 'rqbit'
            ? 'Метаданные, постеры и трекеры (P2P напрямую)'
            : module === 'lampa'
              ? 'Прокси постеров для ТВ (видеопоток LAN напрямую)'
              : 'Все сетевые запросы вкладки',
        warning: null,
      };
    }
    return invokeTauri<ModuleVpnStatus>('set_module_vpn_mode', { module, mode });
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
        lampa_playlist_id: 'favorites',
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
  async saveMediaPosition(input: SaveMediaPositionInput): Promise<SaveMediaPositionResult | null> {
    if (!isTauriRuntime() || !input.infohash) return null;
    return invokeTauri<SaveMediaPositionResult>('save_media_position', { input });
  },
  async getMediaEpisodePosition(
    infohash: string,
    fileIndex: number,
    canonicalKey?: string
  ): Promise<EpisodeSavedPosition | null> {
    if (!isTauriRuntime() || (!infohash && !canonicalKey)) return null;
    return invokeTauri<EpisodeSavedPosition>('get_media_episode_position', {
      infohash: infohash || '',
      fileIndex: Math.max(0, Math.floor(fileIndex)),
      canonicalKey: canonicalKey || null,
    }).catch(() => null);
  },
  async listBrowserBookmarks(): Promise<BrowserBookmarkItem[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<BrowserBookmarkItem[]>('list_browser_bookmarks');
  },
  async addBrowserBookmark(url: string, title: string): Promise<BrowserBookmarkItem[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<BrowserBookmarkItem[]>('add_browser_bookmark', { url, title });
  },
  async removeBrowserBookmark(url: string): Promise<BrowserBookmarkItem[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<BrowserBookmarkItem[]>('remove_browser_bookmark', { url });
  },
  async getBrowserNetworkStatus(): Promise<BrowserNetworkStatus> {
    if (!isTauriRuntime()) return { mode: 'direct', label: 'Прямое', proxy_addr: '' };
    return invokeTauri<BrowserNetworkStatus>('get_browser_network_status');
  },
  async getEngineRestoreMode(): Promise<'restore_last' | 'defaults'> {
    if (!isTauriRuntime()) return 'restore_last';
    const v = await invokeTauri<string>('get_engine_restore_mode');
    return v === 'defaults' ? 'defaults' : 'restore_last';
  },
  async setEngineRestoreMode(mode: 'restore_last' | 'defaults'): Promise<'restore_last' | 'defaults'> {
    if (!isTauriRuntime()) return mode;
    const v = await invokeTauri<string>('set_engine_restore_mode', { mode });
    return v === 'defaults' ? 'defaults' : 'restore_last';
  },
  async loadSmartPlaylistsPrefs(): Promise<{
    default_playlist: string;
    hide_foreign: boolean;
    publish_lampa: boolean;
    publish_tv_sync: boolean;
  } | null> {
    if (!isTauriRuntime()) return null;
    return invokeTauri('load_smart_playlists_prefs');
  },
  async saveSmartPlaylistsPrefs(prefs: {
    default_playlist: string;
    hide_foreign: boolean;
    publish_lampa: boolean;
    publish_tv_sync: boolean;
  }): Promise<void> {
    if (!isTauriRuntime()) return;
    await invokeTauri('save_smart_playlists_prefs', { prefs });
  },
  async applySecretStoreMode(opts: {
    mode: 'dpapi' | 'master_password';
    masterPassword?: string;
    webdavUser?: string;
    webdavPass?: string;
  }): Promise<{ mode: string; file_path: string; size_bytes: number; updated_at: number }> {
    return invokeTauri('apply_secret_store_mode', {
      mode: opts.mode,
      masterPassword: opts.masterPassword ?? null,
      webdavUser: opts.webdavUser ?? '',
      webdavPass: opts.webdavPass ?? '',
    });
  },
  async getWindowStateRemember(): Promise<boolean> {
    if (!isTauriRuntime()) return true;
    return invokeTauri<boolean>('get_window_state_remember');
  },
  async setWindowStateRemember(remember: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return remember;
    return invokeTauri<boolean>('set_window_state_remember', { remember });
  },
  async getPlaylistMetaCache(): Promise<
    Record<
      string,
      {
        infohash: string;
        title: string;
        year: number;
        type: string;
        studio: string;
        tracker: string;
        quality: string;
        hdr: string;
        size_gb: number;
        files: string[];
        poster_url?: string | null;
        kp?: number | null;
        imdb?: number | null;
        description?: string | null;
        topic_url?: string | null;
        kp_id?: number | null;
        imdb_id?: string | null;
        source: string;
      }
    >
  > {
    if (!isTauriRuntime()) return {};
    return invokeTauri('get_playlist_meta_cache');
  },
  async savePlaylistMetaCache(
    items: Array<{
      infohash: string;
      title: string;
      year: number;
      type: string;
      studio: string;
      tracker: string;
      quality: string;
      hdr: string;
      size_gb: number;
      files: string[];
      poster_url?: string | null;
      kp?: number | null;
      imdb?: number | null;
      description?: string | null;
      topic_url?: string | null;
      kp_id?: number | null;
      imdb_id?: string | null;
      source: string;
    }>
  ): Promise<number> {
    if (!isTauriRuntime() || items.length === 0) return 0;
    return invokeTauri<number>('save_playlist_meta_cache', { items });
  },
  async getLampaTvClients(): Promise<TvClientRecord[]> {
    if (!isTauriRuntime()) return [];
    return invokeTauri<TvClientRecord[]>('get_lampa_tv_clients');
  },
  async tvAdbStatus(ip: string): Promise<TvAdbStatus> {
    if (!isTauriRuntime()) {
      return {
        adb_found: false,
        adb_path: '',
        adb_source: 'Браузерный режим',
        tv_ip: ip,
        port_5555_open: false,
        device_state: '',
        hint: 'Wi-Fi ADB доступен в приложении AsrX (Tauri v2).',
      };
    }
    return invokeTauri<TvAdbStatus>('tv_adb_status', { ip });
  },
  async tvAdbInstallTools(): Promise<TvAdbActionResult> {
    if (!isTauriRuntime()) {
      return { ok: false, message: 'Доступно только в Tauri v2', detail: '' };
    }
    return invokeTauri<TvAdbActionResult>('tv_adb_install_tools');
  },
  async tvAdbRunAction(
    ip: string,
    action: 'connect' | 'send_text' | 'open_url' | 'grant_bubbleupnp',
    payload?: string
  ): Promise<TvAdbActionResult> {
    if (!isTauriRuntime()) {
      return { ok: false, message: 'Доступно только в Tauri v2', detail: '' };
    }
    return invokeTauri<TvAdbActionResult>('tv_adb_run_action', {
      ip,
      action,
      payload: payload ?? null,
    });
  },
};

export interface TvAdbStatus {
  adb_found: boolean;
  adb_path: string;
  adb_source: string;
  tv_ip: string;
  port_5555_open: boolean;
  device_state: string;
  hint: string;
}

export interface TvAdbActionResult {
  ok: boolean;
  message: string;
  detail: string;
}

export interface TvClientRecord {
  client_key: string;
  label: string;
  ip: string;
  has_plugin: boolean;
  ua_short: string;
  last_seen: number;
  last_title?: string;
  last_resume?: string;
  last_hash?: string;
}

