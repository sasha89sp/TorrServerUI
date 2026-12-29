import React from 'react';
import { ArgusIcon } from '../ArgusIcon';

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

interface MoviesTopBarProps {
  activeFeed: 'library' | 'query' | MoviesTopFeedId;
  queryLabel?: string;
  resultCount?: number;
  busy?: boolean;
  onSelectLibrary: () => void;
  onSelectTop: (id: MoviesTopFeedId) => void;
  onHideSlot?: () => void;
}

export const MoviesTopBar: React.FC<MoviesTopBarProps> = ({
  activeFeed,
  queryLabel,
  resultCount,
  busy = false,
  onSelectLibrary,
  onSelectTop,
  onHideSlot,
}) => {
  const isLibrary = activeFeed === 'library';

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
          Топ и подборки:
        </span>

        <button
          type="button"
          className={`argus-btn xs${isLibrary ? ' accent' : ''}`}
          style={{
            whiteSpace: 'nowrap',
            flexShrink: 0,
            height: 33,
            fontSize: 12.8,
            padding: '0 13px',
            borderRadius: 7,
            gap: 6,
            fontWeight: isLibrary ? 600 : 500,
          }}
          onClick={onSelectLibrary}
          data-log-action="movies-top:library"
          title="Вернуться к вашей библиотеке и плейлистам MatriX"
        >
          <ArgusIcon name="layers" size={13} />
          <span>Моя библиотека</span>
        </button>

        {MOVIES_TOP_ITEMS.map((item) => {
          const active = activeFeed === item.id;
          return (
            <button
              key={item.id}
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
              onClick={() => (active ? onSelectLibrary() : onSelectTop(item.id))}
              title={item.title}
              data-log-action={`movies-top:${item.id}`}
            >
              <ArgusIcon name={item.icon} size={13} />
              <span>{item.label}</span>
            </button>
          );
        })}

        {activeFeed === 'query' && queryLabel && (
          <button
            type="button"
            className="argus-btn xs accent"
            style={{
              whiteSpace: 'nowrap',
              flexShrink: 0,
              height: 33,
              fontSize: 12.6,
              padding: '0 12px',
              borderRadius: 7,
              gap: 5,
            }}
            onClick={onSelectLibrary}
            title="Сбросить поиск и вернуться к библиотеке"
          >
            <span>Поиск: «{queryLabel.slice(0, 28)}»</span>
            {typeof resultCount === 'number' && <span className="tnum">({resultCount})</span>}
            <ArgusIcon name="x" size={12} />
          </button>
        )}
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
        {!isLibrary && (
          <span style={{ fontSize: 10.6, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
            {busy ? 'Загрузка…' : typeof resultCount === 'number' ? `${resultCount} раздач` : ''}
          </span>
        )}
        {onHideSlot && (
          <button
            type="button"
            className="slot-hide-btn"
            onClick={onHideSlot}
            title="Скрыть панель «Альбомы / Топ» на вкладке Фильмы"
          >
            Скрыть
          </button>
        )}
      </div>
    </div>
  );
};
