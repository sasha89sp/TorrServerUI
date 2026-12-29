import React from 'react';
import { ArgusIcon } from '../ArgusIcon';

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

interface LibreGetTopBarProps {
  viewMode: 'audio' | 'video';
  lastSearchQuery: string;
  mediaCategory: LibreGetPresetCategory;
  busy?: boolean;
  resultCount?: number;
  onSelectPreset: (preset: LibreGetTopPreset) => void;
  onHideSlot?: () => void;
}

export const LibreGetTopBar: React.FC<LibreGetTopBarProps> = ({
  viewMode,
  lastSearchQuery,
  mediaCategory,
  busy = false,
  resultCount,
  onSelectPreset,
  onHideSlot,
}) => {
  const presets = viewMode === 'audio' ? LIBREGET_AUDIO_PRESETS : LIBREGET_VIDEO_PRESETS;

  return (
    <div
      className="center-slot-bar"
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border-soft)',
        padding: '7px 14px',
        minHeight: 48,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 10,
        flexShrink: 0,
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 7,
          overflowX: 'auto',
          minWidth: 0,
          flex: 1,
          paddingBottom: 1,
        }}
      >
        <span
          style={{
            fontSize: 11,
            fontWeight: 600,
            color: 'var(--text-dim)',
            textTransform: 'uppercase',
            letterSpacing: '0.04em',
            whiteSpace: 'nowrap',
            marginRight: 2,
          }}
        >
          {viewMode === 'audio' ? 'Подборки:' : 'Топ клипов:'}
        </span>

        {presets.map((preset) => {
          const active =
            (Boolean(preset.query) && lastSearchQuery === preset.query) ||
            (!preset.query && !lastSearchQuery && mediaCategory === preset.cat);
          return (
            <button
              key={preset.id}
              type="button"
              disabled={busy && active}
              className={`argus-btn xs${active ? ' accent' : ''}`}
              style={{
                whiteSpace: 'nowrap',
                flexShrink: 0,
                height: 33,
                fontSize: 12.8,
                padding: '0 13px',
                borderRadius: 7,
                gap: 6,
                fontWeight: active ? 600 : 500,
              }}
              onClick={() => onSelectPreset(preset)}
              title={preset.title}
              data-log-action={`libreget-top:${preset.id}`}
            >
              <ArgusIcon name={preset.icon} size={13} />
              <span>{preset.label}</span>
            </button>
          );
        })}
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
        {(busy || (typeof resultCount === 'number' && resultCount > 0)) && (
          <span style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
            {busy ? 'Поиск…' : `${resultCount} шт.`}
          </span>
        )}
        {onHideSlot && (
          <button
            type="button"
            className="slot-hide-btn"
            onClick={onHideSlot}
            title="Скрыть панель подборок на вкладке Видеоклипы"
          >
            Скрыть
          </button>
        )}
      </div>
    </div>
  );
};
