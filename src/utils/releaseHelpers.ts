import type { MediaRow } from '../types/argus';

export interface CachedPlaylistMeta {
  title: string;
  year: number;
  type: MediaRow['type'];
  studio: string;
  quality: string;
  hdr: string;
  size_gb: number;
  poster_url?: string;
  poster_code: string;
  poster_tint: string;
  kp: number | null;
  imdb: number | null;
  tracker?: string;
  description?: string;
  topic_url?: string;
  kp_id?: number;
  imdb_id?: string;
  files?: string[];
}

const PLAYLIST_META_CACHE_KEY = 'asrx_playlist_meta_cache_v1';
const MAX_CACHED_META = 1500;

export function loadPlaylistMetaCache(): Record<string, CachedPlaylistMeta> {
  try {
    const raw = window.localStorage.getItem(PLAYLIST_META_CACHE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return {};
    const map = parsed as Record<string, CachedPlaylistMeta>;
    for (const k of Object.keys(map)) {
      const m = map[k];
      if (m && m.year === 2025 && !String(m.title || '').includes('2025')) {
        map[k] = { ...m, year: 0 };
      }
    }
    return map;
  } catch {
    return {};
  }
}

export function updatePlaylistMetaCache(
  prev: Record<string, CachedPlaylistMeta>,
  rows: MediaRow[]
): Record<string, CachedPlaylistMeta> {
  let changed = false;
  let next: Record<string, CachedPlaylistMeta> | null = null;
  for (const r of rows) {
    if (!r.infohash) continue;
    const key = r.infohash.toLowerCase();
    const t = (r.title || '').trim();
    if (!t || (t.endsWith('…') && /^[0-9a-f]{10,}…$/i.test(t))) continue;
    if (r.not_in_matrix && !r.poster_url && r.size_gb <= 0 && r.kp == null && r.imdb == null && !(r.files && r.files.length > 0)) {
      continue;
    }
    const old = (next ?? prev)[key];
    const nextDesc = (r.description || '').trim();
    const oldDesc = (old?.description || '').trim();
    const isPlaceholderDesc = (s: string) =>
      !s || /описание пока не загружено/i.test(s);
    const hasBetterDesc =
      Boolean(nextDesc) &&
      !isPlaceholderDesc(nextDesc) &&
      nextDesc !== oldDesc &&
      (isPlaceholderDesc(oldDesc) || nextDesc.length > oldDesc.length + 12);
    const hasBetter =
      !old ||
      old.title !== t ||
      (r.poster_url && r.poster_url !== old.poster_url) ||
      (r.kp != null && r.kp !== old.kp) ||
      (r.imdb != null && r.imdb !== old.imdb) ||
      (r.size_gb > 0 && r.size_gb !== old.size_gb) ||
      (r.quality && r.quality !== '—' && r.quality !== old.quality) ||
      (r.year > 0 && r.year !== old.year) ||
      (r.topic_url && r.topic_url !== old.topic_url) ||
      (r.kp_id && r.kp_id !== old.kp_id) ||
      (r.imdb_id && r.imdb_id !== old.imdb_id) ||
      hasBetterDesc ||
      ((r.files?.length ?? 0) > (old.files?.length ?? 0));
    if (!hasBetter) continue;
    if (!next) next = { ...prev };
    next[key] = {
      title: t,
      year: r.year || old?.year || 0,
      type: r.type || old?.type || 'Фильм',
      studio: r.studio && r.studio !== 'Плейлист' ? r.studio : old?.studio || (r.not_in_matrix ? 'Плейлист' : 'MatriX'),
      quality: r.quality && r.quality !== '—' ? r.quality : old?.quality || '—',
      hdr: r.hdr && r.hdr !== '—' ? r.hdr : old?.hdr || '—',
      size_gb: r.size_gb > 0 ? r.size_gb : old?.size_gb || 0,
      poster_url: r.poster_url || old?.poster_url,
      poster_code: r.poster_code && r.poster_code !== 'PL' ? r.poster_code : old?.poster_code || 'PL',
      poster_tint: r.poster_tint || old?.poster_tint || '148, 163, 184',
      kp: r.kp ?? old?.kp ?? null,
      imdb: r.imdb ?? old?.imdb ?? null,
      tracker: r.tracker && r.tracker !== 'SQLite' ? r.tracker : old?.tracker,
      description: !isPlaceholderDesc(nextDesc) ? nextDesc : old?.description,
      topic_url: r.topic_url || old?.topic_url,
      kp_id: r.kp_id || old?.kp_id,
      imdb_id: r.imdb_id || old?.imdb_id,
      files: r.files && r.files.length > 0 ? r.files : old?.files,
    };
    changed = true;
  }
  if (!changed || !next) return prev;
  const keys = Object.keys(next);
  if (keys.length > MAX_CACHED_META) {
    const trimmed: Record<string, CachedPlaylistMeta> = {};
    for (const k of keys.slice(keys.length - MAX_CACHED_META)) {
      trimmed[k] = next[k];
    }
    next = trimmed;
  }
  scheduleMetaCacheSave(next);
  return next;
}

let metaCacheSaveTimer: number | null = null;
let metaCachePending: Record<string, CachedPlaylistMeta> | null = null;
let metaFlushBound = false;

function flushMetaCacheNow(): void {
  if (metaCacheSaveTimer !== null) {
    window.clearTimeout(metaCacheSaveTimer);
    metaCacheSaveTimer = null;
  }
  if (!metaCachePending) return;
  const payload = metaCachePending;
  metaCachePending = null;
  try {
    window.localStorage.setItem(PLAYLIST_META_CACHE_KEY, JSON.stringify(payload));
  } catch {
    // ignore storage quota errors
  }
}

function scheduleMetaCacheSave(next: Record<string, CachedPlaylistMeta>): void {
  if (typeof window === 'undefined') return;
  if (!metaFlushBound) {
    metaFlushBound = true;
    window.addEventListener('beforeunload', flushMetaCacheNow);
    window.addEventListener('pagehide', flushMetaCacheNow);
  }
  metaCachePending = next;
  if (metaCacheSaveTimer !== null) window.clearTimeout(metaCacheSaveTimer);
  metaCacheSaveTimer = window.setTimeout(flushMetaCacheNow, 1500);
}

/**
 * Merges live MatriX `mediaRows` with rows for any SQLite playlist infohashes
 * that are not yet present in MatriX, using cached metadata when available.
 */
export function mergePlaylistRowsWithMissing(
  mediaRows: MediaRow[],
  playlistName: string,
  orderedHashes: string[],
  metaCache?: Record<string, CachedPlaylistMeta>,
  linkDates?: Record<string, number>
): MediaRow[] {
  if (!playlistName || orderedHashes.length === 0) return mediaRows;
  const byHash = new Map(mediaRows.filter((r) => r.infohash).map((r) => [r.infohash.toLowerCase(), r]));
  const missing: MediaRow[] = [];
  for (const h of orderedHashes) {
    const low = h.toLowerCase();
    if (!byHash.has(low)) {
      const m = metaCache?.[low];
      const addedSec = linkDates?.[low] || 0;
      missing.push({
        id: `pl-missing-${low}`,
        title: m?.title || `${h.slice(0, 12)}…`,
        year: m?.year || 0,
        type: m?.type || 'Фильм',
        raw_name: m?.title || h,
        studio: m?.studio || 'Плейлист',
        tracker: m?.tracker && m.tracker !== 'SQLite' ? m.tracker : 'Плейлист',
        playlist: playlistName,
        quality: m?.quality || '—',
        hdr: m?.hdr || '—',
        kp: m?.kp ?? null,
        imdb: m?.imdb ?? null,
        seeds: 0,
        leechers: 0,
        peers: 0,
        size_gb: m?.size_gb || 0,
        downloaded_gb: 0,
        speed_dl_mb: 0,
        speed_ul_mb: 0,
        progress: 0,
        ratio: 0,
        eta: '—',
        status: 'Не в MatriX',
        date_ts: addedSec > 0 ? addedSec * 1000 : 0,
        in_lib: false,
        watched: false,
        resume: '—',
        opens: 0,
        poster_url: m?.poster_url,
        topic_url: m?.topic_url,
        kp_id: m?.kp_id,
        imdb_id: m?.imdb_id,
        poster_tint: m?.poster_tint || '148, 163, 184',
        poster_code: m?.poster_code || 'PL',
        not_in_matrix: true,
        infohash: low,
        magnet: `magnet:?xt=urn:btih:${low}`,
        note: '',
        files: m?.files || [],
        description:
          m?.description ||
          `Раздача есть в плейлисте «${playlistName}», но ещё не добавлена в MatriX. Нажмите «Воспроизвести» или «Скачать», чтобы подгрузить её.`,
      });
    }
  }
  return missing.length > 0 ? [...mediaRows, ...missing] : mediaRows;
}
