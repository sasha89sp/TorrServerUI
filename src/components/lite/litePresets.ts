export type LiteSection = 'movies' | 'music' | 'clips' | 'downloads' | 'settings';
export type LiteMovieChip = 'top24' | 'all' | 'fav' | 'movie' | 'series' | 'animation' | '4k';
export type LiteDownloadChip = 'all' | 'done' | 'active' | 'movies' | 'clips';
export type LiteTorrentSearchChip = 'all' | 'video' | 'audio' | 'software' | 'files';

export interface LiteTopPreset {
  id: string;
  label: string;
  query: string;
  isHome?: boolean;
}

export const LITE_MOVIE_CHIPS: { id: LiteMovieChip; label: string }[] = [
  { id: 'top24', label: '🔥 Топ 24ч' },
  { id: 'all', label: 'Все' },
  { id: 'fav', label: '★ Избранное' },
  { id: 'movie', label: 'Фильмы' },
  { id: 'series', label: 'Сериалы' },
  { id: 'animation', label: 'Мультфильмы' },
  { id: '4k', label: '4K' },
];

export const LITE_DOWNLOAD_CHIPS: { id: LiteDownloadChip; label: string }[] = [
  { id: 'all', label: 'Все' },
  { id: 'done', label: 'Готовые' },
  { id: 'active', label: 'В процессе' },
  { id: 'movies', label: 'Фильмы' },
  { id: 'clips', label: 'Клипы' },
];

export const LITE_TORRENT_SEARCH_CHIPS: { id: LiteTorrentSearchChip; label: string }[] = [
  { id: 'all', label: 'Все' },
  { id: 'video', label: 'Видео' },
  { id: 'audio', label: 'Аудио' },
  { id: 'software', label: 'Программы' },
  { id: 'files', label: 'Файлы' },
];

export const LITE_MUSIC_PRESETS: LiteTopPreset[] = [
  { id: 'ru_top', label: '🇷🇺 Топ России', query: 'Топ хиты Россия' },
  { id: 'hits', label: '🔥 Хиты', query: '', isHome: true },
  { id: 'fav', label: '★ Избранное', query: '' },
  { id: 'lofi', label: '🎧 Для фона', query: 'музыка для фона lo-fi' },
  { id: 'rock', label: '🎸 Рок', query: 'русский рок хиты' },
  { id: 'pop', label: '💃 Поп', query: 'поп музыка хиты' },
  { id: 'road', label: '🚗 В дорогу', query: 'музыка в машину' },
];

export const LITE_CLIP_PRESETS: LiteTopPreset[] = [
  { id: 'ru_clips', label: '🇷🇺 Клипы России', query: 'русские клипы новинки' },
  { id: 'top_clips', label: '🔥 Топ клипы', query: 'лучшие музыкальные клипы' },
  { id: 'fav', label: '★ Избранное', query: '' },
  { id: 'new_clips', label: '🎬 Новинки', query: 'новые клипы 2025 2026' },
  { id: 'concerts', label: '🎤 Концерты', query: 'живой концерт HD' },
  { id: 'dance', label: '🕺 Танцевальные', query: 'танцевальные клипы' },
  { id: 'kids', label: '👶 Детские', query: 'детские песни клипы' },
];

export const LITE_ANIMATION_RE = /мульт|анимац|animation|cartoon|anime|аниме|pixar|disney|dreamworks/i;
export const LITE_AUDIO_TORRENT_RE = /mp3|flac|lossless|album|альбом|дискограф|ost|саундтрек|audio|аудио/i;
export const LITE_SOFTWARE_TORRENT_RE = /repack|portable|windows|macos|linux|adobe|office|x64|crack|игра|game|pc|setup|iso/i;
export const LITE_VIDEO_TORRENT_RE = /1080p|2160p|720p|4k|web-dl|bdrip|remux|hdr|hdrip|dvdrip|сериал|фильм|movie/i;

export function cleanEpisodeLabel(raw: string, idx: number): string {
  const base = raw.split(/[\\/]/).pop() || raw;
  const sxe = base.match(/s(\d{1,2})\s*e(\d{1,3})/i);
  if (sxe) return `Сезон ${Number(sxe[1])} · Серия ${Number(sxe[2])}`;
  const ep = base.match(/(?:ep\.?|сери[яи])\s*(\d{1,3})/i);
  if (ep) return `Серия ${Number(ep[1])}`;
  return `Серия ${idx + 1}`;
}

/** Shared search-history scopes matching Main Mode (`tab_${activeTab}`). */
export function getLiteHistoryScope(section: Exclude<LiteSection, 'settings'>): string {
  switch (section) {
    case 'movies':
      return 'tab_releases';
    case 'music':
      return 'tab_hum';
    case 'clips':
      return 'tab_libreget';
    case 'downloads':
      return 'tab_offline_downloads';
  }
}

