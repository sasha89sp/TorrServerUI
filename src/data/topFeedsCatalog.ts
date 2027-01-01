export type MoviesTopFeedId =
  | '24h'
  | 'month'
  | 'year'
  | 'top_all'
  | 'top_5y'
  | 'top_series'
  | 'top_4k'
  | 'top_ru'
  | 'rt_movies_foreign'
  | 'rt_movies_ru'
  | 'rt_movies_sci'
  | 'rt_series_foreign'
  | 'rt_series_ru'
  | 'rt_tv'
  | 'rt_animation'
  | 'rt_anime'
  | 'rt_foreign_rel'
  | 'rt_sport'
  | 'rt_humor';

export type DownloadsTopFeedId =
  | 'rt_music'
  | 'rt_games'
  | 'rt_soft'
  | 'rt_household'
  | 'rt_books'
  | 'rt_other';

export interface TopFeedCatalogItem<TId extends string = string> {
  id: TId;
  label: string;
  icon: string;
  title: string;
  group?: string;
}

export const MOVIES_TOP_ITEMS: TopFeedCatalogItem<MoviesTopFeedId>[] = [
  { id: '24h', label: 'Топ 24ч', icon: 'flame', group: 'Подборки', title: 'Самые популярные раздачи за последние 24 часа (1-я секция RuTor /top + JacRed)' },
  { id: 'month', label: 'Топ месяц', icon: 'calendar', group: 'Подборки', title: 'Популярные фильмы за месяц по числу сидов' },
  { id: 'year', label: 'Топ год', icon: 'sparkles', group: 'Подборки', title: 'Лучшие раздачи текущего и прошлого года по сидам' },
  { id: 'top_all', label: 'Топ за всё время', icon: 'star', group: 'Подборки', title: 'Популярные зарубежные и мировые фильмы по числу сидов' },
  { id: 'top_5y', label: 'За 5 лет', icon: 'clock', group: 'Подборки', title: 'Хиты за последние 5 лет, отсортированные по сидам' },
  { id: 'top_series', label: 'Сериалы (по сидам)', icon: 'tv', group: 'Подборки', title: 'Каталог всех популярных сериалов по числу сидов (browse)' },
  { id: 'top_4k', label: '4K HDR', icon: 'film', group: 'Подборки', title: 'Фильмы и сериалы в качестве 2160p / 4K HDR' },
  { id: 'top_ru', label: 'Российские (по сидам)', icon: 'globe', group: 'Подборки', title: 'Каталог всех популярных российских фильмов по числу сидов (browse)' },
  { id: 'rt_movies_foreign', label: 'Зарубежные фильмы', icon: 'film', group: 'Категории RuTor /top', title: 'Топ раздела «Зарубежные фильмы» с rutor.info/top' },
  { id: 'rt_movies_ru', label: 'Наши фильмы', icon: 'film', group: 'Категории RuTor /top', title: 'Топ раздела «Наши фильмы» с rutor.info/top' },
  { id: 'rt_movies_sci', label: 'Научно-популярные', icon: 'sparkles', group: 'Категории RuTor /top', title: 'Топ раздела «Научно-популярные фильмы» с rutor.info/top' },
  { id: 'rt_series_foreign', label: 'Зарубежные сериалы', icon: 'tv', group: 'Категории RuTor /top', title: 'Топ раздела «Зарубежные сериалы» с rutor.info/top' },
  { id: 'rt_series_ru', label: 'Наши сериалы', icon: 'tv', group: 'Категории RuTor /top', title: 'Топ раздела «Наши сериалы» с rutor.info/top' },
  { id: 'rt_tv', label: 'Телевизор', icon: 'tv', group: 'Категории RuTor /top', title: 'Топ раздела «Телевизор» с rutor.info/top' },
  { id: 'rt_animation', label: 'Мультипликация', icon: 'star', group: 'Категории RuTor /top', title: 'Топ раздела «Мультипликация» с rutor.info/top' },
  { id: 'rt_anime', label: 'Аниме', icon: 'sparkles', group: 'Категории RuTor /top', title: 'Топ раздела «Аниме» с rutor.info/top' },
  { id: 'rt_foreign_rel', label: 'Иностранные релизы', icon: 'globe', group: 'Категории RuTor /top', title: 'Топ раздела «Иностранные релизы» с rutor.info/top' },
  { id: 'rt_sport', label: 'Спорт и Здоровье', icon: 'flame', group: 'Категории RuTor /top', title: 'Топ раздела «Спорт и Здоровье» с rutor.info/top' },
  { id: 'rt_humor', label: 'Юмор', icon: 'star', group: 'Категории RuTor /top', title: 'Топ раздела «Юмор» с rutor.info/top' },
];

export const DOWNLOADS_TOP_ITEMS: TopFeedCatalogItem<DownloadsTopFeedId>[] = [
  { id: 'rt_music', label: 'Музыка', icon: 'music', group: 'Категории RuTor /top', title: 'Топ раздела «Музыка» с rutor.info/top (без авто-поиска КП/IMDb)' },
  { id: 'rt_games', label: 'Игры', icon: 'bolt', group: 'Категории RuTor /top', title: 'Топ раздела «Игры» с rutor.info/top (без авто-поиска КП/IMDb)' },
  { id: 'rt_soft', label: 'Софт', icon: 'layers', group: 'Категории RuTor /top', title: 'Топ раздела «Софт» с rutor.info/top (без авто-поиска КП/IMDb)' },
  { id: 'rt_household', label: 'Хозяйство и Быт', icon: 'folder', group: 'Категории RuTor /top', title: 'Топ раздела «Хозяйство и Быт» с rutor.info/top (без авто-поиска КП/IMDb)' },
  { id: 'rt_books', label: 'Книги', icon: 'file-text', group: 'Категории RuTor /top', title: 'Топ раздела «Книги» с rutor.info/top (без авто-поиска КП/IMDb)' },
  { id: 'rt_other', label: 'Другое', icon: 'star', group: 'Категории RuTor /top', title: 'Топ раздела «Другое» с rutor.info/top (без авто-поиска КП/IMDb)' },
];

export type LibreGetPresetCategory = 'all' | 'clips' | 'music' | 'movies';

export interface LibreGetTopPreset {
  id: string;
  label: string;
  icon: string;
  cat: LibreGetPresetCategory;
  query: string;
  title: string;
}

export const LIBREGET_VIDEO_PRESETS: LibreGetTopPreset[] = [
  { id: 'v_all', label: 'Все', icon: 'layers', cat: 'all', query: '', title: 'Показать все категории без фильтра' },
  { id: 'v_clips4k', label: 'Клипы 4K', icon: 'film', cat: 'clips', query: 'русские клипы 4k 2025 2026', title: 'Свежие музыкальные клипы в высоком качестве 4K' },
  { id: 'v_ru_hits', label: 'Русские хиты', icon: 'flame', cat: 'clips', query: 'русские музыкальные клипы новинки', title: 'Популярные российские клипы и новинки' },
  { id: 'v_global', label: 'Мировые хиты', icon: 'globe', cat: 'clips', query: 'official music video 4k hits', title: 'Зарубежные официальные клипы' },
  { id: 'v_shanson', label: 'Шансон и ретро', icon: 'disc', cat: 'clips', query: 'русский шансон ретро хиты 90х клипы', title: 'Русский шансон и золотые хиты 80–90-х' },
  { id: 'v_rock', label: 'Русский рок', icon: 'music', cat: 'clips', query: 'русский рок лучшие клипы live', title: 'Классика и новинки русского рока' },
  { id: 'v_live', label: 'Концерты / Live', icon: 'radio', cat: 'clips', query: 'живой концерт русский live 4k', title: 'Полные живые концерты и выступления' },
  { id: 'v_trailers', label: 'Трейлеры 2026', icon: 'sparkles', cat: 'movies', query: 'официальный трейлер на русском 2026', title: 'Новые официальные трейлеры фильмов и сериалов' },
  { id: 'v_movies', label: 'Фильмы', icon: 'tv', cat: 'movies', query: 'лучшие фильмы на русском трейлер', title: 'Популярные фильмы и обзоры' },
  { id: 'v_standup', label: 'Стендап / Юмор', icon: 'star', cat: 'all', query: 'стендап на русском лучшие выступления', title: 'Стендап, шоу и комедийные выступления' },
  { id: 'v_podcasts', label: 'Подкасты', icon: 'clock', cat: 'all', query: 'русские подкасты интервью видео', title: 'Подкасты и большие интервью на русском' },
  { id: 'v_remix', label: 'Ремиксы / Клуб', icon: 'shuffle', cat: 'clips', query: 'русские ремиксы club mix видео', title: 'Танцевальные ремиксы и сеты' },
];

export const LIBREGET_AUDIO_PRESETS: LibreGetTopPreset[] = [
  { id: 'a_ru_top', label: 'Топ русские', icon: 'flame', cat: 'music', query: 'русские хиты 2025 2026', title: 'Главные российские хиты' },
  { id: 'a_ru_new', label: 'Новинки РФ', icon: 'sparkles', cat: 'music', query: 'новые русские песни 2026', title: 'Свежие релизы российских исполнителей' },
  { id: 'a_global', label: 'Топ зарубеж.', icon: 'globe', cat: 'music', query: 'top global hits music', title: 'Мировые чарты и хиты' },
  { id: 'a_rock', label: 'Русский рок', icon: 'music', cat: 'music', query: 'русский рок лучшие песни', title: 'Лучшие треки русского рока' },
  { id: 'a_retro', label: 'Ретро 80–90-х', icon: 'disc', cat: 'music', query: 'дискотека 80 90 русские хиты', title: 'Дискотека 80-х и 90-х' },
  { id: 'a_shanson', label: 'Шансон', icon: 'radio', cat: 'music', query: 'лучший русский шансон хиты', title: 'Русский шансон и душевные песни' },
  { id: 'a_car', label: 'В машину', icon: 'play', cat: 'music', query: 'музыка в машину русские басы', title: 'Бодрый плейлист в дорогу' },
  { id: 'a_sport', label: 'Спорт', icon: 'flame', cat: 'music', query: 'workout remix hits', title: 'Энергичная музыка для тренировок' },
  { id: 'a_lofi', label: 'Lo-Fi', icon: 'clock', cat: 'music', query: 'lofi chill beats', title: 'Спокойный фон для работы и отдыха' },
  { id: 'a_ost', label: 'Саундтреки', icon: 'film', cat: 'music', query: 'лучшие саундтреки из фильмов', title: 'Музыка из фильмов и сериалов' },
  { id: 'a_remix', label: 'Ремиксы', icon: 'shuffle', cat: 'music', query: 'русские ремиксы 2026', title: 'Клубные и танцевальные ремиксы' },
  { id: 'a_podcasts', label: 'Подкасты', icon: 'star', cat: 'all', query: 'русские подкасты интервью', title: 'Подкасты и интервью на русском' },
];

export const LAST_TOP_KEYS = {
  movies: 'asrx.last_top_movies_v1',
  downloads: 'asrx.last_top_downloads_v1',
  libregetVideo: 'asrx.last_top_libreget_video_v1',
  libregetAudio: 'asrx.last_top_libreget_audio_v1',
} as const;

export function readLastTopId<TId extends string>(
  key: string,
  validIds: readonly TId[],
  fallback: TId
): TId {
  try {
    const raw = localStorage.getItem(key);
    if (raw && (validIds as readonly string[]).includes(raw)) {
      return raw as TId;
    }
  } catch {
    // Ignore storage errors
  }
  return fallback;
}

export function saveLastTopId(key: string, id: string): void {
  try {
    localStorage.setItem(key, id);
  } catch {
    // Ignore storage errors
  }
}

