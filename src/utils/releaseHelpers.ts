import type { MediaRow } from '../types/argus';
import type { PlaylistsStatePayload } from '../types/stage3';
import { isRawOrPlaceholderDesc } from './mediaText';
import type { SqlitePlaylistMetaEntry } from './sqliteMediaRows';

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
    const hasBetterDesc =
      Boolean(nextDesc) &&
      !isRawOrPlaceholderDesc(nextDesc) &&
      nextDesc !== oldDesc &&
      (isRawOrPlaceholderDesc(oldDesc) || nextDesc.length > oldDesc.length + 12);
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
      description: !isRawOrPlaceholderDesc(nextDesc) ? nextDesc : (!isRawOrPlaceholderDesc(oldDesc) ? oldDesc : undefined),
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

const SYSTEM_FAVORITES_ID_HELPER = 'pl-system-favorites';

const isPlaceholderDescText = isRawOrPlaceholderDesc;

const cleanTrackerLabel = (tracker?: string | null, fallback = 'Плейлист'): string => {
  const t = (tracker || '').trim();
  if (!t || t === 'SQLite') return fallback;
  return t;
};

/**
 * Builds a complete SQLite `asrx_playlist_meta` snapshot payload from a MediaRow.
 */
export function buildPlaylistMetaRecord(
  r: MediaRow,
  source: string
): SqlitePlaylistMetaEntry | null {
  const h = (r.infohash || '').trim().toLowerCase();
  if (!h) return null;
  const title = (r.title || '').trim();
  if (!title || (title.endsWith('…') && /^[0-9a-f]{10,}…$/i.test(title))) return null;
  return {
    infohash: h,
    title,
    year: r.year || 0,
    type: r.type || 'Фильм',
    studio: r.studio && r.studio !== 'SQLite' ? r.studio : 'Плейлист',
    tracker: cleanTrackerLabel(r.tracker, r.not_in_matrix ? 'Плейлист' : 'TorrServer'),
    quality: r.quality || '—',
    hdr: r.hdr || '—',
    size_gb: r.size_gb || 0,
    files: r.files || [],
    poster_url: r.poster_url || null,
    kp: r.kp && r.kp > 0 ? r.kp : null,
    imdb: r.imdb && r.imdb > 0 ? r.imdb : null,
    description: !isPlaceholderDescText(r.description) ? (r.description || '').trim() : null,
    topic_url: r.topic_url || null,
    kp_id: r.kp_id && r.kp_id > 0 ? r.kp_id : null,
    imdb_id: r.imdb_id || null,
    source,
  };
}

/**
 * Merges a new SQLite metadata snapshot into an existing in-memory entry without
 * erasing previously fetched description, poster, ratings, IDs, or file lists.
 */
export function mergeSqliteMetaRecord(
  prev: SqlitePlaylistMetaEntry | undefined,
  next: SqlitePlaylistMetaEntry
): SqlitePlaylistMetaEntry {
  const nextDesc = !isPlaceholderDescText(next.description) ? (next.description || '').trim() : '';
  const prevDesc = !isPlaceholderDescText(prev?.description) ? (prev?.description || '').trim() : '';
  if (!prev) {
    return nextDesc ? { ...next, description: nextDesc } : { ...next, description: null };
  }
  return {
    ...prev,
    ...next,
    title: next.title?.trim() || prev.title,
    year: next.year > 0 ? next.year : prev.year,
    type: next.type || prev.type,
    studio: next.studio && next.studio !== 'Плейлист' ? next.studio : prev.studio || next.studio,
    tracker: next.tracker && next.tracker !== 'Плейлист' ? next.tracker : prev.tracker || next.tracker,
    quality: next.quality && next.quality !== '—' ? next.quality : prev.quality || next.quality,
    hdr: next.hdr && next.hdr !== '—' ? next.hdr : prev.hdr || next.hdr,
    size_gb: next.size_gb > 0 ? next.size_gb : prev.size_gb,
    files: (next.files?.length ?? 0) >= (prev.files?.length ?? 0) ? (next.files || []) : (prev.files || []),
    poster_url: next.poster_url || prev.poster_url || null,
    kp: next.kp != null && next.kp > 0 ? next.kp : prev.kp ?? null,
    imdb: next.imdb != null && next.imdb > 0 ? next.imdb : prev.imdb ?? null,
    description: nextDesc || prevDesc || null,
    topic_url: next.topic_url || prev.topic_url || null,
    kp_id: next.kp_id != null && next.kp_id > 0 ? next.kp_id : prev.kp_id ?? null,
    imdb_id: next.imdb_id || prev.imdb_id || null,
    source: next.source || prev.source,
  };
}

/**
 * Single source of truth for the Movies / Releases library:
 *   - All live rows currently in MatriX (enriched with playlist memberships & cached metadata when missing)
 *   - All unique infohashes present in ANY playlist in SQLite (hydrated from playlistMetaCache + sqliteMetaCache)
 * Orphaned cache rows that are neither in MatriX nor in any playlist are NOT included.
 */
export function buildUnifiedReleasesPool(
  liveRows: MediaRow[],
  playlistsState: PlaylistsStatePayload,
  metaCache?: Record<string, CachedPlaylistMeta>,
  sqliteMetaCache?: Record<string, SqlitePlaylistMetaEntry>
): MediaRow[] {
  const plNameById = new Map<string, string>();
  const plNamesByHash = new Map<string, string[]>();
  const firstAddedTsByHash = new Map<string, number>();
  const allPlaylistHashes: string[] = [];
  const seenPlHash = new Set<string>();

  for (const pl of playlistsState.playlists) {
    plNameById.set(pl.id, pl.name);
    const hs = playlistsState.links[pl.id] || [];
    const dates = playlistsState.link_dates?.[pl.id];
    for (const rawH of hs) {
      const low = (rawH || '').trim().toLowerCase();
      if (!low) continue;
      if (!seenPlHash.has(low)) {
        seenPlHash.add(low);
        allPlaylistHashes.push(low);
      }
      const list = plNamesByHash.get(low);
      if (list) {
        if (!list.includes(pl.name)) list.push(pl.name);
      } else {
        plNamesByHash.set(low, [pl.name]);
      }
      const rawTs = dates?.[low] ?? 0;
      if (rawTs > 0) {
        const ms = rawTs < 10_000_000_000 ? rawTs * 1000 : rawTs;
        const prevTs = firstAddedTsByHash.get(low) ?? 0;
        if (ms > prevTs) firstAddedTsByHash.set(low, ms);
      }
    }
  }

  const hasSysFav = playlistsState.playlists.some((p) => p.id === SYSTEM_FAVORITES_ID_HELPER);
  const sysFavSet = new Set(
    (playlistsState.links[SYSTEM_FAVORITES_ID_HELPER] || []).map((h) => (h || '').trim().toLowerCase())
  );

  const pickMeta = (low: string) => {
    const cm = metaCache?.[low];
    const sm = sqliteMetaCache?.[low];
    if (!cm && !sm) return null;
    const cmDesc = (cm?.description || '').trim();
    const smDesc = (sm?.description || '').trim();
    const bestDesc = !isPlaceholderDescText(cmDesc)
      ? cmDesc
      : !isPlaceholderDescText(smDesc)
        ? smDesc
        : '';
    return {
      title: cm?.title || sm?.title || '',
      year: cm?.year || sm?.year || 0,
      type: (cm?.type || sm?.type || 'Фильм') as MediaRow['type'],
      studio: cm?.studio || sm?.studio || 'Плейлист',
      tracker: cleanTrackerLabel(cm?.tracker || sm?.tracker, 'Плейлист'),
      quality: cm?.quality && cm.quality !== '—' ? cm.quality : sm?.quality || '—',
      hdr: cm?.hdr && cm.hdr !== '—' ? cm.hdr : sm?.hdr || '—',
      size_gb: (cm?.size_gb ?? 0) > 0 ? cm!.size_gb : sm?.size_gb || 0,
      poster_url: cm?.poster_url || sm?.poster_url || undefined,
      poster_code: cm?.poster_code || 'PL',
      poster_tint: cm?.poster_tint || '148, 163, 184',
      kp: cm?.kp ?? (sm?.kp && sm.kp > 0 ? sm.kp : null),
      imdb: cm?.imdb ?? (sm?.imdb && sm.imdb > 0 ? sm.imdb : null),
      description: bestDesc,
      topic_url: cm?.topic_url || sm?.topic_url || undefined,
      kp_id: cm?.kp_id || (sm?.kp_id && sm.kp_id > 0 ? sm.kp_id : undefined),
      imdb_id: cm?.imdb_id || sm?.imdb_id || undefined,
      files: (cm?.files?.length ?? 0) >= (sm?.files?.length ?? 0) ? cm?.files || [] : sm?.files || [],
    };
  };

  const out: MediaRow[] = [];
  const seenLive = new Set<string>();

  for (const row of liveRows) {
    const low = (row.infohash || '').trim().toLowerCase();
    if (low) seenLive.add(low);
    const names = low ? plNamesByHash.get(low) : undefined;
    const joinedPl = names && names.length > 0 ? names.join(', ') : row.playlist;
    const nextInLib = low && hasSysFav ? sysFavSet.has(low) : row.in_lib;
    const m = low ? pickMeta(low) : null;
    const nextPoster = row.poster_url || m?.poster_url;
    const nextKp = row.kp ?? m?.kp ?? null;
    const nextImdb = row.imdb ?? m?.imdb ?? null;
    const nextDesc = !isPlaceholderDescText(row.description)
      ? row.description
      : m?.description || row.description;
    const nextTopic = row.topic_url || m?.topic_url;
    const nextKpId = row.kp_id || m?.kp_id;
    const nextImdbId = row.imdb_id || m?.imdb_id;
    const nextYear = row.year > 0 ? row.year : m?.year || 0;
    const nextFiles = (row.files?.length ?? 0) > 0 ? row.files : m?.files || [];
    const nextTracker = cleanTrackerLabel(row.tracker, m?.tracker || 'TorrServer');
    if (
      joinedPl === row.playlist &&
      nextInLib === row.in_lib &&
      nextPoster === row.poster_url &&
      nextKp === row.kp &&
      nextImdb === row.imdb &&
      nextDesc === row.description &&
      nextTopic === row.topic_url &&
      nextKpId === row.kp_id &&
      nextImdbId === row.imdb_id &&
      nextYear === row.year &&
      nextFiles === row.files &&
      nextTracker === row.tracker
    ) {
      out.push(row);
    } else {
      out.push({
        ...row,
        playlist: joinedPl,
        in_lib: nextInLib,
        poster_url: nextPoster,
        kp: nextKp,
        imdb: nextImdb,
        description: nextDesc,
        topic_url: nextTopic,
        kp_id: nextKpId,
        imdb_id: nextImdbId,
        year: nextYear,
        files: nextFiles,
        tracker: nextTracker,
      });
    }
  }

  for (const low of allPlaylistHashes) {
    if (seenLive.has(low)) continue;
    const names = plNamesByHash.get(low) || [];
    const primaryName = names[0] || plNameById.get(SYSTEM_FAVORITES_ID_HELPER) || 'Плейлист';
    const joinedName = names.length > 0 ? names.join(', ') : primaryName;
    const m = pickMeta(low);
    const title = m?.title || `${low.slice(0, 12)}…`;
    out.push({
      id: `pl-missing-${low}`,
      title,
      year: m?.year || 0,
      type: m?.type || 'Фильм',
      raw_name: m?.title || low,
      studio: m?.studio || 'Плейлист',
      tracker: m?.tracker || 'Плейлист',
      playlist: joinedName,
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
      date_ts: firstAddedTsByHash.get(low) || 0,
      in_lib: hasSysFav ? sysFavSet.has(low) : false,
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
        `Раздача в плейлисте «${primaryName}». Нажмите «Смотреть», «На ТВ» или «Скачать», чтобы подгрузить её в движок.`,
    });
  }

  return out;
}
