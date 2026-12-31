export type MoviesTopFeedId =
  | '24h'
  | 'month'
  | 'year'
  | 'top_all'
  | 'top_5y'
  | 'top_series'
  | 'top_4k'
  | 'top_ru';

export const MOVIES_TOP_ITEMS: {
  id: MoviesTopFeedId;
  label: string;
  icon: string;
  title: string;
}[] = [
  { id: '24h', label: 'Топ 24ч', icon: 'flame', title: 'Самые популярные раздачи за последние 24 часа (RuTor Top + JacRed)' },
  { id: 'month', label: 'Топ месяц', icon: 'calendar', title: 'Популярные фильмы за месяц по числу сидов' },
  { id: 'year', label: 'Топ год', icon: 'sparkles', title: 'Лучшие раздачи текущего и прошлого года по сидам' },
  { id: 'top_all', label: 'Топ за всё время', icon: 'star', title: 'Популярные зарубежные и мировые фильмы по числу сидов' },
  { id: 'top_5y', label: 'За 5 лет', icon: 'clock', title: 'Хиты за последние 5 лет, отсортированные по сидам' },
  { id: 'top_series', label: 'Сериалы · Топ', icon: 'tv', title: 'Популярные сериалы по числу сидов' },
  { id: 'top_4k', label: '4K HDR', icon: 'film', title: 'Фильмы и сериалы в качестве 2160p / 4K HDR' },
  { id: 'top_ru', label: 'Российские', icon: 'globe', title: 'Популярные российские фильмы по числу сидов' },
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
