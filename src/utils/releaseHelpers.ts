import type { MediaRow } from '../types/argus';

/**
 * Merges live MatriX `mediaRows` with placeholder rows for any SQLite playlist infohashes
 * that are not yet present in MatriX, so imported/assigned playlists are always visible.
 */
export function mergePlaylistRowsWithMissing(
  mediaRows: MediaRow[],
  playlistName: string,
  orderedHashes: string[]
): MediaRow[] {
  if (!playlistName || orderedHashes.length === 0) return mediaRows;
  const byHash = new Map(mediaRows.map((r) => [r.infohash.toLowerCase(), r]));
  const missing: MediaRow[] = [];
  for (const h of orderedHashes) {
    const low = h.toLowerCase();
    if (!byHash.has(low)) {
      missing.push({
        id: `pl-missing-${low}`,
        title: `${h.slice(0, 12)}…`,
        year: 0,
        type: 'Фильм',
        raw_name: h,
        studio: 'Плейлист',
        tracker: 'SQLite',
        playlist: playlistName,
        quality: '—',
        hdr: '—',
        kp: null,
        imdb: null,
        seeds: 0,
        leechers: 0,
        peers: 0,
        size_gb: 0,
        downloaded_gb: 0,
        speed_dl_mb: 0,
        speed_ul_mb: 0,
        progress: 0,
        ratio: 0,
        eta: '—',
        status: 'Не в MatriX',
        date_ts: 0,
        in_lib: false,
        watched: false,
        resume: '—',
        opens: 0,
        poster_tint: '148, 163, 184',
        poster_code: 'PL',
        not_in_matrix: true,
        infohash: low,
        magnet: `magnet:?xt=urn:btih:${low}`,
        note: '',
        files: [],
        description: `Раздача есть в плейлисте «${playlistName}», но ещё не добавлена в MatriX. Нажмите «Воспроизвести» или «Скачать», чтобы подгрузить её.`,
      });
    }
  }
  return missing.length > 0 ? [...mediaRows, ...missing] : mediaRows;
}
