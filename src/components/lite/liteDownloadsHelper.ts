import type { MediaRow } from '../../types/argus';
import type { LibreGetTask } from '../../types/libreget';
import {
  LITE_ANIMATION_RE,
  LITE_AUDIO_TORRENT_RE,
  LITE_SOFTWARE_TORRENT_RE,
  LITE_VIDEO_TORRENT_RE,
  type LiteDownloadChip,
  type LiteMovieChip,
  type LiteSection,
  type LiteTorrentSearchChip,
} from './litePresets';

export function clipTaskToMediaRow(task: LibreGetTask): MediaRow {
  const sizeGb = task.size_bytes > 0 ? task.size_bytes / (1024 * 1024 * 1024) : 0;
  const downloadedGb = task.downloaded_bytes > 0 ? task.downloaded_bytes / (1024 * 1024 * 1024) : 0;
  const isDone = task.status === 'done';
  return {
    id: `lg-${task.id}`,
    title: task.title || 'Видеоклип',
    year: 0,
    type: 'Файл',
    raw_name: task.file_path || task.title || 'Видеоклип',
    studio: task.extractor || 'LibreGet',
    tracker: 'LibreGet',
    playlist: 'Загрузки',
    quality: task.quality || '—',
    hdr: '',
    kp: null,
    imdb: null,
    seeds: 0,
    leechers: 0,
    peers: 0,
    size_gb: sizeGb,
    downloaded_gb: downloadedGb,
    speed_dl_mb: 0,
    speed_ul_mb: 0,
    progress: isDone ? 100 : Math.round(task.progress_pct || 0),
    ratio: 0,
    eta: task.eta_text || '',
    status: isDone ? 'Готово' : task.status === 'paused' ? 'Пауза' : 'Загрузка',
    date_ts: task.created_at || 0,
    in_lib: true,
    watched: false,
    resume: '',
    opens: 0,
    format: task.ext ? task.ext.toUpperCase() : '',
    source: 'LibreGet',
    stream_url: task.url || '',
    offline_state: isDone ? 'offline' : 'online',
    poster_tint: '#1e293b',
    poster_code: 'LG',
    poster_url: task.thumb_url || '',
    topic_url: task.url || '',
    infohash: '',
    note: '',
    files: task.file_path ? [task.file_path] : [],
    description: task.extractor ? `Скачано через LibreGet (${task.extractor})` : 'Скачано через LibreGet',
    output_folder: task.output_dir || task.file_path || '',
    finished_at: task.finished_at || undefined,
  };
}

export function getClipFilePath(row: MediaRow): string {
  return row.files?.[0] || row.output_folder || '';
}

interface FilterLiteVideoArgs {
  section: LiteSection;
  isMovieSearchActive: boolean;
  isDownloadSearchActive: boolean;
  mediaRows: MediaRow[];
  searchRows: MediaRow[];
  combinedDownloads: MediaRow[];
  movieChip: LiteMovieChip;
  downloadChip: LiteDownloadChip;
  torrentChip: LiteTorrentSearchChip;
  favoriteMovieIds?: string[];
  favoriteMovieItems?: MediaRow[];
}

export function filterLiteVideoRows({
  section,
  isMovieSearchActive,
  isDownloadSearchActive,
  mediaRows,
  searchRows,
  combinedDownloads,
  movieChip,
  downloadChip,
  torrentChip,
  favoriteMovieIds = [],
  favoriteMovieItems = [],
}: FilterLiteVideoArgs): MediaRow[] {
  if (section === 'movies') {
    let source: MediaRow[];
    if (isMovieSearchActive) {
      source = searchRows;
    } else if (movieChip === 'fav') {
      const liveById = new Map<string, MediaRow>();
      for (const sr of searchRows) liveById.set(sr.id, sr);
      for (const mr of mediaRows) liveById.set(mr.id, mr);
      const seen = new Set<string>();
      const merged: MediaRow[] = [];
      for (const saved of favoriteMovieItems) {
        if (seen.has(saved.id)) continue;
        seen.add(saved.id);
        merged.push(liveById.get(saved.id) || saved);
      }
      for (const id of favoriteMovieIds) {
        if (seen.has(id)) continue;
        const live = liveById.get(id);
        if (live) {
          seen.add(id);
          merged.push(live);
        }
      }
      source = merged;
    } else {
      source = mediaRows;
    }
    return source.filter((r) => {
      if (movieChip === 'fav' && !favoriteMovieIds.includes(r.id) && !favoriteMovieItems.some((m) => m.id === r.id)) return false;
      if (movieChip === 'movie' && r.type !== 'Фильм') return false;
      if (movieChip === 'series' && r.type !== 'Сериал') return false;
      if (movieChip === 'animation' && !LITE_ANIMATION_RE.test(`${r.title} ${r.raw_name || ''} ${r.description || ''}`)) {
        return false;
      }
      if (movieChip === '4k') {
        const qStr = `${r.quality || ''} ${r.hdr || ''} ${r.raw_name || ''}`.toUpperCase();
        if (!qStr.includes('4K') && !qStr.includes('2160')) return false;
      }
      return true;
    });
  }
  if (section === 'downloads') {
    if (isDownloadSearchActive) {
      return searchRows.filter((r) => {
        const hay = `${r.title} ${r.raw_name || ''} ${r.description || ''}`;
        if (torrentChip === 'video') return LITE_VIDEO_TORRENT_RE.test(hay) || r.type === 'Фильм' || r.type === 'Сериал';
        if (torrentChip === 'audio') return LITE_AUDIO_TORRENT_RE.test(hay);
        if (torrentChip === 'software') return LITE_SOFTWARE_TORRENT_RE.test(hay);
        if (torrentChip === 'files') return !LITE_VIDEO_TORRENT_RE.test(hay) && !LITE_AUDIO_TORRENT_RE.test(hay);
        return true;
      });
    }
    return combinedDownloads.filter((r) => {
      const isDone = (r.progress || 0) >= 100 || r.status === 'Готово';
      const isClip = r.source === 'LibreGet';
      if (downloadChip === 'done' && !isDone) return false;
      if (downloadChip === 'active' && isDone) return false;
      if (downloadChip === 'movies' && isClip) return false;
      if (downloadChip === 'clips' && !isClip) return false;
      return true;
    });
  }
  return [];
}
