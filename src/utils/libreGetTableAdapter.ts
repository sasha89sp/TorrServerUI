import type { MediaRow } from '../types/argus';
import type { LibreGetSearchResult, LibreGetTask } from '../types/libreget';

export type LibreGetViewMode = 'audio' | 'video';

const AUDIO_EXT_SET = new Set(['mp3', 'm4a', 'opus', 'flac', 'ogg', 'wav', 'aac', 'webm']);

function formatViewsCount(v: number): string {
  if (!v || v <= 0) return '';
  if (v >= 1_000_000) return `${(v / 1_000_000).toFixed(1)}M просм.`;
  if (v >= 1_000) return `${(v / 1_000).toFixed(0)}K просм.`;
  return `${v} просм.`;
}

function statusToRussian(status: string): string {
  switch (status) {
    case 'done':
      return 'Готово';
    case 'downloading':
      return 'Загрузка';
    case 'queued':
      return 'Очередь';
    case 'paused':
      return 'Пауза';
    case 'error':
      return 'Ошибка';
    default:
      return status || '—';
  }
}

export function libreSearchKey(item: LibreGetSearchResult, idx: number, viewMode: LibreGetViewMode): string {
  const prefix = viewMode === 'audio' ? 'lga' : 'lgv';
  return `${prefix}-${item.id || idx}-${idx}`;
}

export function libreSearchToMediaRow(
  item: LibreGetSearchResult,
  idx: number,
  opts: {
    viewMode: LibreGetViewMode;
    isFav: boolean;
    isCurrent: boolean;
    isPlaying: boolean;
  }
): MediaRow {
  const isAudio = opts.viewMode === 'audio';
  const viewsStr = formatViewsCount(item.view_count);
  const srcShort =
    item.provider === 'SoundCloud' ? 'SC' : item.provider === 'YouTube' ? 'YT' : item.provider || 'LG';

  const desc = [
    item.uploader ? `Канал / автор: ${item.uploader}` : '',
    viewsStr,
    item.provider ? `Источник: ${item.provider}` : '',
  ]
    .filter(Boolean)
    .join(' · ');

  return {
    id: libreSearchKey(item, idx, opts.viewMode),
    title: item.title,
    year: 0,
    type: isAudio ? 'Трек' : 'Файл',
    raw_name: item.title,
    studio: item.uploader || item.provider || 'LibreGet',
    tracker: srcShort,
    playlist: '',
    quality: isAudio ? 'AUDIO' : 'VIDEO',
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
    progress: opts.isCurrent ? 100 : 0,
    ratio: 0,
    eta: '—',
    status: opts.isCurrent ? (opts.isPlaying ? 'Играет' : 'Пауза') : opts.isFav ? 'Избранное' : 'Онлайн',
    date_ts: Math.max(1, 1_000_000 - idx),
    in_lib: opts.isFav,
    watched: false,
    resume: '—',
    opens: 0,
    artist: item.uploader || '—',
    album: item.provider || '—',
    format: srcShort,
    bitrate: isAudio ? 192 : 0,
    duration: item.duration_str || '—',
    source: isAudio ? 'libreget_audio' : 'libreget_video',
    stream_url: item.url,
    liked: opts.isFav,
    offline_state: 'online',
    poster_tint: isAudio ? '34, 211, 238' : '56, 189, 248',
    poster_code: srcShort,
    poster_url: item.thumbnail || undefined,
    topic_url: item.url,
    infohash: item.url,
    note: item.url,
    files: [],
    description: desc || item.url,
  };
}

export function libreTaskKey(task: LibreGetTask, viewMode: LibreGetViewMode): string {
  const extLow = (task.ext || '').toLowerCase();
  const qLow = (task.quality || '').toLowerCase();
  const isAudioTask =
    viewMode === 'audio' ||
    AUDIO_EXT_SET.has(extLow) ||
    qLow.startsWith('audio_');
  return `${isAudioTask ? 'lga-task' : 'lgv-task'}-${task.id}`;
}

export function libreTaskToMediaRow(task: LibreGetTask, viewMode: LibreGetViewMode): MediaRow {
  const extLow = (task.ext || '').toLowerCase();
  const qLow = (task.quality || '').toLowerCase();
  const isAudioTask =
    viewMode === 'audio' ||
    AUDIO_EXT_SET.has(extLow) ||
    qLow.startsWith('audio_');

  const sizeGb = (task.size_bytes || 0) / (1024 * 1024 * 1024);
  const pct = Math.max(0, Math.min(100, task.progress_pct || 0));
  const dlGb = sizeGb * (pct / 100);
  const desc = [
    task.error_msg || '',
    `${task.extractor || task.tool} · ${task.quality}`,
    task.speed_text ? `${task.speed_text}${task.eta_text && task.status === 'downloading' ? ` · ${task.eta_text}` : ''}` : '',
    task.cookie_domain ? `Cookies: ${task.cookie_domain}` : '',
  ]
    .filter(Boolean)
    .join(' · ');

  return {
    id: libreTaskKey(task, viewMode),
    title: task.title || task.url,
    year: 0,
    type: isAudioTask ? 'Трек' : 'Файл',
    raw_name: task.file_path || task.title || task.url,
    studio: task.extractor || task.tool || 'LibreGet',
    tracker: task.extractor || task.tool || 'LibreGet',
    playlist: '',
    quality: task.quality || '—',
    hdr: '—',
    kp: null,
    imdb: null,
    seeds: 0,
    leechers: 0,
    peers: 0,
    size_gb: sizeGb,
    downloaded_gb: dlGb,
    speed_dl_mb: 0,
    speed_ul_mb: 0,
    progress: pct,
    ratio: 0,
    eta: task.eta_text || '—',
    status: statusToRussian(task.status),
    date_ts: task.created_at || 0,
    in_lib: false,
    watched: task.status === 'done',
    resume: '—',
    opens: 0,
    artist: task.extractor || task.tool || '—',
    album: task.quality || '—',
    format: (task.ext || task.tool || 'MEDIA').toUpperCase(),
    bitrate: 0,
    duration: '—',
    source: isAudioTask ? 'libreget_audio' : 'libreget_video',
    stream_url: task.file_path || task.url,
    offline_state: task.status === 'done' ? 'offline' : 'online',
    poster_tint: '56, 189, 248',
    poster_code: (task.ext || task.tool || 'LG').toUpperCase().slice(0, 4),
    poster_url: task.thumb_url || undefined,
    topic_url: task.url,
    infohash: task.id,
    note: task.error_msg || task.speed_text || '',
    output_folder: task.file_path || task.output_dir || undefined,
    files: task.file_path ? [task.file_path] : [],
    description: desc || task.file_path || task.url,
  };
}
