export type LiteSection = 'movies' | 'search' | 'music' | 'clips' | 'downloads' | 'settings';
export type LiteMovieChip = 'top24' | 'all' | 'movie' | 'series' | 'animation' | '4k';

export interface LiteTopPreset {
  id: string;
  label: string;
  query: string;
  isHome?: boolean;
}

export const LITE_MOVIE_CHIPS: { id: LiteMovieChip; label: string }[] = [
  { id: 'top24', label: '🔥 Топ 24ч' },
  { id: 'all', label: 'Все' },
  { id: 'movie', label: 'Фильмы' },
  { id: 'series', label: 'Сериалы' },
  { id: 'animation', label: 'Мультфильмы' },
  { id: '4k', label: '4K' },
];

export const LITE_MUSIC_PRESETS: LiteTopPreset[] = [
  { id: 'ru_top', label: '🇷🇺 Топ России', query: 'Топ хиты Россия' },
  { id: 'hits', label: '🔥 Хиты', query: '', isHome: true },
  { id: 'lofi', label: '🎧 Для фона', query: 'музыка для фона lo-fi' },
  { id: 'rock', label: '🎸 Рок', query: 'русский рок хиты' },
  { id: 'pop', label: '💃 Поп', query: 'поп музыка хиты' },
  { id: 'road', label: '🚗 В дорогу', query: 'музыка в машину' },
];

export const LITE_CLIP_PRESETS: LiteTopPreset[] = [
  { id: 'ru_clips', label: '🇷🇺 Клипы России', query: 'русские клипы новинки' },
  { id: 'top_clips', label: '🔥 Топ клипы', query: 'лучшие музыкальные клипы' },
  { id: 'new_clips', label: '🎬 Новинки', query: 'новые клипы 2025 2026' },
  { id: 'concerts', label: '🎤 Концерты', query: 'живой концерт HD' },
  { id: 'dance', label: '🕺 Танцевальные', query: 'танцевальные клипы' },
  { id: 'kids', label: '👶 Детские', query: 'детские песни клипы' },
];

export const LITE_ANIMATION_RE = /мульт|анимац|animation|cartoon|anime|аниме|pixar|disney|dreamworks/i;
