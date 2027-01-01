import type { MediaRow } from '../types/argus';
import type { PlaylistsStatePayload } from '../types/stage3';

export interface SqlitePlaylistMetaEntry {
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

const VALID_TYPES = new Set<MediaRow['type']>([
  'Фильм',
  'Сериал',
  'Трек',
  'Альбом',
  'Плейлист',
  'Файл',
  'Игра',
  'Софт',
]);

function makePosterCode(title: string): string {
  const letters = title
    .replace(/[^A-Za-zА-Яа-яЁё0-9]+/g, ' ')
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w.charAt(0).toUpperCase())
    .join('');
  return letters || 'MV';
}

function makePosterTint(hash: string): string {
  const tints = ['#0e7490', '#1d4ed8', '#0f766e', '#334155', '#4338ca', '#155e75'];
  let sum = 0;
  for (let i = 0; i < Math.min(8, hash.length); i += 1) {
    sum += hash.charCodeAt(i);
  }
  return tints[sum % tints.length];
}

/**
 * Builds instant, interactive `MediaRow[]` directly from SQLite `asrx_playlist_meta`
 * and `listPlaylistsState()` so `Фильмы (Lampa TV Matrix)` renders in < 50 ms on boot
 * without waiting for `TorrServer MatriX` or music providers.
 */
export function buildInstantMediaRowsFromSqlite(
  metaCache: Record<string, SqlitePlaylistMetaEntry>,
  plState: PlaylistsStatePayload | null
): MediaRow[] {
  const plNameById = new Map<string, string>();
  if (plState?.playlists) {
    for (const p of plState.playlists) {
      plNameById.set(p.id, p.name);
    }
  }
  // Rust returns links: playlist_id -> infohash[] and link_dates: playlist_id -> { infohash: ts }.
  const primaryPlByHash = new Map<string, string>();
  const addedAtByHash = new Map<string, number>();
  if (plState?.links) {
    for (const [plId, hashes] of Object.entries(plState.links)) {
      if (!Array.isArray(hashes)) continue;
      for (const rawH of hashes) {
        const h = (rawH || '').trim().toLowerCase();
        if (h && !primaryPlByHash.has(h)) {
          primaryPlByHash.set(h, plId);
        }
      }
    }
  }
  if (plState?.link_dates) {
    for (const [plId, datesMap] of Object.entries(plState.link_dates)) {
      if (!datesMap || typeof datesMap !== 'object') continue;
      for (const [rawH, ts] of Object.entries(datesMap)) {
        const h = (rawH || '').trim().toLowerCase();
        if (!h || !ts) continue;
        const primary = primaryPlByHash.get(h);
        if (!addedAtByHash.has(h) || primary === plId) {
          addedAtByHash.set(h, ts);
        }
      }
    }
  }
  const rows: MediaRow[] = [];

  for (const [rawHash, rec] of Object.entries(metaCache || {})) {
    const hash = (rec.infohash || rawHash || '').trim().toLowerCase();
    if (!hash || !rec.title?.trim()) continue;

    const primaryPlId = primaryPlByHash.get(hash) || '';
    const playlistName = primaryPlId ? plNameById.get(primaryPlId) || 'Мой' : 'Мой';
    const assignedDate = addedAtByHash.get(hash) || 0;
    const mediaType: MediaRow['type'] = VALID_TYPES.has(rec.type as MediaRow['type'])
      ? (rec.type as MediaRow['type'])
      : 'Фильм';

    rows.push({
      id: `mtx-cache-${hash}`,
      title: rec.title,
      year: rec.year || 0,
      type: mediaType,
      raw_name: rec.title,
      studio: rec.studio || 'Плейлист',
      tracker: rec.tracker && rec.tracker !== 'SQLite' ? rec.tracker : 'Плейлист',
      playlist: playlistName,
      quality: rec.quality || '—',
      hdr: rec.hdr || '—',
      kp: rec.kp && rec.kp > 0 ? rec.kp : null,
      imdb: rec.imdb && rec.imdb > 0 ? rec.imdb : null,
      seeds: 0,
      leechers: 0,
      peers: 0,
      size_gb: rec.size_gb || 0,
      downloaded_gb: 0,
      speed_dl_mb: 0,
      speed_ul_mb: 0,
      progress: 0,
      ratio: 0,
      eta: '—',
      status: 'Кэш SQLite',
      date_ts: assignedDate > 0 ? assignedDate : 0,
      in_lib: true,
      watched: false,
      resume: '',
      opens: 0,
      offline_state: 'online',
      poster_tint: makePosterTint(hash),
      poster_code: makePosterCode(rec.title),
      poster_url: rec.poster_url || undefined,
      topic_url: rec.topic_url || undefined,
      kp_id: rec.kp_id && rec.kp_id > 0 ? rec.kp_id : undefined,
      imdb_id: rec.imdb_id || undefined,
      not_in_matrix: true,
      infohash: hash,
      note: '',
      files: rec.files || [],
      description: rec.description || '',
    });
  }

  rows.sort((a, b) => (b.date_ts || 0) - (a.date_ts || 0));
  return rows;
}
