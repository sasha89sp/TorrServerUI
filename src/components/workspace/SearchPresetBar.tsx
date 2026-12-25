import React from 'react';
import type { SearchMusicSourceFilter, SearchPresetId } from '../../types/argus';
import type { DownloadBackendKind } from '../../types/modules234';
import { ArgusIcon } from '../ArgusIcon';
import { UiSelect } from '../primitives/UiControl';

interface SearchPresetBarProps {
  activePreset: SearchPresetId;
  onSelectPreset: (preset: SearchPresetId) => void;
  isTopMode: boolean;
  onToggleTopMode: () => void;
  topPeriod: string;
  onTopPeriodChange: (period: string) => void;
  searchQuery: string;
  searchBusy: boolean;
  resultCount: number;
  downloadBackend: DownloadBackendKind;
  onDownloadBackendChange: (backend: DownloadBackendKind) => void;
  musicSourceFilter: SearchMusicSourceFilter;
  onMusicSourceFilterChange: (filter: SearchMusicSourceFilter) => void;
  qualityFilter: string;
  onQualityFilterChange: (quality: string) => void;
  onRefreshTop: () => void;
  onRunPresetSearch: (preset: SearchPresetId) => void;
}

const PRESETS: { id: SearchPresetId; label: string; icon: string; title: string }[] = [
  {
    id: 'movies',
    label: 'Видео',
    icon: 'film',
    title: 'Кино и сериалы (RuTor + JacRed + RuTracker, оценки КП/IMDb и постеры)',
  },
  {
    id: 'music',
    label: 'Музыка',
    icon: 'music',
    title: 'Онлайн-парсеры и музыкальные торренты (FLAC / MP3)',
  },
  {
    id: 'all_torrents',
    label: 'Торренты · Всё',
    icon: 'layers',
    title: 'Все торренты без ограничений: игры, программы, образы и любые файлы',
  },
];

export const SearchPresetBar: React.FC<SearchPresetBarProps> = ({
  activePreset,
  onSelectPreset,
  isTopMode,
  onToggleTopMode,
  topPeriod,
  onTopPeriodChange,
  searchQuery,
  searchBusy,
  resultCount,
  downloadBackend,
  onDownloadBackendChange,
  musicSourceFilter,
  onMusicSourceFilterChange,
  qualityFilter,
  onQualityFilterChange,
  onRefreshTop,
  onRunPresetSearch,
}) => {
  const supportsTop = activePreset !== 'all_torrents';

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '5px 12px',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        flexWrap: 'wrap',
        flexShrink: 0,
      }}
    >
      {/* Left: Top toggle + Period dropdown (hidden for unrestricted torrents) */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', minHeight: 24 }}>
        {supportsTop ? (
          <>
            <button
              type="button"
              data-log-action={`Тумблер Топ (${activePreset})`}
              className={`argus-btn xs${isTopMode ? ' accent' : ''}`}
              style={{ fontWeight: isTopMode ? 600 : 400, whiteSpace: 'nowrap' }}
              disabled={searchBusy}
              onClick={onToggleTopMode}
              title={
                activePreset === 'music'
                  ? 'Показать Топ музыки за выбранный период'
                  : 'Показать Топ видео за выбранный период'
              }
            >
              <ArgusIcon name="flame" size={11} />
              <span>Топ</span>
            </button>
            <UiSelect
              compact
              value={topPeriod}
              onChange={(v) => {
                onTopPeriodChange(v);
              }}
              options={[
                { value: 'day', label: '24 часа' },
                { value: 'month', label: 'Месяц' },
                { value: 'year', label: 'Год' },
              ]}
            />
            {isTopMode && (
              <button
                type="button"
                className="btn-icon"
                style={{ width: 22, height: 22 }}
                disabled={searchBusy}
                onClick={onRefreshTop}
                title="Обновить Топ"
              >
                <ArgusIcon name="refresh" size={11} />
              </button>
            )}
          </>
        ) : (
          <UiSelect
            compact
            value={downloadBackend}
            onChange={(v) => onDownloadBackendChange(v as DownloadBackendKind)}
            options={[
              { value: 'hybrid', label: 'Движок: Гибрид' },
              { value: 'rqbit', label: 'Движок: librqbit' },
              { value: 'aria2', label: 'Движок: aria2c' },
              { value: 'matrix', label: 'Движок: MatriX' },
            ]}
          />
        )}

        {activePreset === 'music' && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
            {([
              ['all', 'Все'],
              ['parsers', 'Онлайн'],
              ['trackers', 'Трекеры'],
            ] as const).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`argus-btn xs${musicSourceFilter === id ? ' accent' : ''}`}
                onClick={() => onMusicSourceFilterChange(id)}
              >
                {label}
              </button>
            ))}
            {(['Все', 'FLAC', 'MP3'] as const).map((fmt) => {
              const active =
                (fmt === 'Все' && qualityFilter !== 'FLAC' && qualityFilter !== 'MP3') ||
                qualityFilter === fmt;
              return (
                <button
                  key={fmt}
                  type="button"
                  className={`argus-btn xs${active ? ' accent' : ''}`}
                  onClick={() => onQualityFilterChange(fmt)}
                >
                  {fmt}
                </button>
              );
            })}
          </div>
        )}

        {!searchBusy && resultCount > 0 && (
          <span style={{ fontSize: 10.4, color: 'var(--text-dim)', whiteSpace: 'nowrap' }}>
            {resultCount}
          </span>
        )}
      </div>

      {/* Right: Three compact mode toggles */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap', marginLeft: 'auto' }}>
        <div className="seg-row" style={{ width: 'auto' }}>
          {PRESETS.map((p) => {
            const active = activePreset === p.id;
            return (
              <button
                key={p.id}
                type="button"
                data-log-action={`Пресет поиска: ${p.label}`}
                className={`seg-btn${active ? ' active' : ''}`}
                style={{ padding: '0 9px', whiteSpace: 'nowrap', display: 'inline-flex', alignItems: 'center', gap: 4 }}
                title={p.title}
                disabled={searchBusy && active}
                onClick={() => onSelectPreset(p.id)}
              >
                <ArgusIcon name={p.icon} size={11} />
                <span>{p.label}</span>
              </button>
            );
          })}
        </div>

        {searchQuery.trim() && (
          <button
            type="button"
            className="argus-btn xs"
            disabled={searchBusy}
            onClick={() => onRunPresetSearch(activePreset)}
            title="Повторить поиск"
          >
            <ArgusIcon name="refresh" size={11} />
          </button>
        )}
      </div>
    </div>
  );
};
