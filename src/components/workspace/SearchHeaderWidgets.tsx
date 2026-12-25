import React from 'react';
import type { SearchMusicSourceFilter, SearchPresetId } from '../../types/argus';
import type { DownloadBackendKind } from '../../types/modules234';
import { ArgusIcon } from '../ArgusIcon';
import { UiSelect } from '../primitives/UiControl';

const SEARCH_PRESETS: { id: SearchPresetId; label: string; icon: string; title: string }[] = [
  { id: 'movies', label: 'Видео', icon: 'film', title: 'Кино и сериалы (RuTor + JacRed + RuTracker, оценки КП/IMDb и постеры)' },
  { id: 'music', label: 'Музыка', icon: 'music', title: 'Онлайн-парсеры и музыкальные торренты (FLAC / MP3)' },
  { id: 'all_torrents', label: 'Торренты', icon: 'layers', title: 'Все торренты без ограничений: игры, программы, образы и любые файлы' },
];

export const SearchPresetsSeg: React.FC<{
  activePreset: SearchPresetId;
  searchBusy: boolean;
  onSelectPreset: (preset: SearchPresetId) => void;
}> = ({ activePreset, searchBusy, onSelectPreset }) => (
  <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
    {SEARCH_PRESETS.map((p) => {
      const active = activePreset === p.id;
      return (
        <button
          key={p.id}
          type="button"
          data-log-action={`Пресет поиска: ${p.label}`}
          className={`seg-btn${active ? ' active' : ''}`}
          style={{ padding: '0 8px', whiteSpace: 'nowrap', display: 'inline-flex', alignItems: 'center', gap: 4 }}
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
);

export const TopPeriodToggle: React.FC<{
  activePreset: SearchPresetId;
  isTopMode: boolean;
  topPeriod: string;
  searchBusy: boolean;
  onToggleTopMode: () => void;
  onTopPeriodChange: (period: string) => void;
}> = ({ activePreset, isTopMode, topPeriod, searchBusy, onToggleTopMode, onTopPeriodChange }) => {
  if (activePreset === 'all_torrents') return null;
  return (
    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 3, flexShrink: 0 }}>
      <button
        type="button"
        data-log-action={`Тумблер Топ (${activePreset})`}
        className={`argus-btn xs${isTopMode ? ' accent' : ''}`}
        style={{ fontWeight: isTopMode ? 600 : 400, whiteSpace: 'nowrap', height: 26 }}
        disabled={searchBusy}
        onClick={onToggleTopMode}
        title={activePreset === 'music' ? 'Топ музыки за период' : 'Топ видео за период'}
      >
        <ArgusIcon name="flame" size={11} />
        <span>Топ</span>
      </button>
      <UiSelect
        compact
        value={topPeriod}
        onChange={onTopPeriodChange}
        options={[
          { value: 'day', label: '24ч' },
          { value: 'month', label: 'Мес.' },
          { value: 'year', label: 'Год' },
        ]}
      />
    </div>
  );
};

export const MusicSubFiltersSeg: React.FC<{
  musicSourceFilter: SearchMusicSourceFilter;
  onMusicSourceFilterChange: (f: SearchMusicSourceFilter) => void;
  qualityFilter: string;
  onQualityFilterChange: (q: string) => void;
}> = ({ musicSourceFilter, onMusicSourceFilterChange, qualityFilter, onQualityFilterChange }) => (
  <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
    <div className="seg-row" style={{ width: 'auto', height: 24 }}>
      {([
        ['all', 'Все'],
        ['parsers', 'Онлайн'],
        ['trackers', 'Трекеры'],
      ] as const).map(([id, label]) => (
        <button
          key={id}
          type="button"
          className={`seg-btn${musicSourceFilter === id ? ' active' : ''}`}
          style={{ padding: '0 7px', whiteSpace: 'nowrap', fontSize: 11 }}
          onClick={() => onMusicSourceFilterChange(id)}
        >
          {label}
        </button>
      ))}
    </div>
    <div className="seg-row" style={{ width: 'auto', height: 24 }}>
      {(['Все', 'FLAC', 'MP3'] as const).map((fmt) => {
        const active =
          (fmt === 'Все' && qualityFilter !== 'FLAC' && qualityFilter !== 'MP3') ||
          qualityFilter === fmt;
        return (
          <button
            key={fmt}
            type="button"
            className={`seg-btn${active ? ' active' : ''}`}
            style={{ padding: '0 7px', whiteSpace: 'nowrap', fontSize: 11 }}
            onClick={() => onQualityFilterChange(fmt)}
          >
            {fmt}
          </button>
        );
      })}
    </div>
  </div>
);

export const ActiveSearchFilterChips: React.FC<{
  searchPreset: SearchPresetId;
  qualityFilter: string;
  onQualityFilterChange: (q: string) => void;
  musicSourceFilter: SearchMusicSourceFilter;
  onMusicSourceFilterChange: (f: SearchMusicSourceFilter) => void;
  searchTracker: string;
  onSearchTrackerChange: (t: string) => void;
  downloadBackend: DownloadBackendKind;
  onDownloadBackendChange: (b: DownloadBackendKind) => void;
}> = ({
  searchPreset,
  qualityFilter,
  onQualityFilterChange,
  musicSourceFilter,
  onMusicSourceFilterChange,
  searchTracker,
  onSearchTrackerChange,
  downloadBackend,
  onDownloadBackendChange,
}) => {
  const chips: { key: string; label: string; clear: () => void }[] = [];
  if (searchPreset === 'music' && musicSourceFilter !== 'all') {
    chips.push({
      key: 'msrc',
      label: musicSourceFilter === 'parsers' ? 'Онлайн' : 'Трекеры',
      clear: () => onMusicSourceFilterChange('all'),
    });
  }
  if (qualityFilter && qualityFilter !== 'Все') {
    chips.push({
      key: 'q',
      label: qualityFilter === '2160p' ? '4K HDR' : qualityFilter,
      clear: () => onQualityFilterChange('Все'),
    });
  }
  if (searchTracker && searchTracker !== 'all') {
    chips.push({
      key: 'trk',
      label: searchTracker,
      clear: () => onSearchTrackerChange('all'),
    });
  }
  if (searchPreset === 'all_torrents' && downloadBackend !== 'hybrid') {
    chips.push({
      key: 'dlb',
      label: downloadBackend === 'rqbit' ? 'librqbit' : downloadBackend,
      clear: () => onDownloadBackendChange('hybrid'),
    });
  }
  if (chips.length === 0) return null;
  return (
    <>
      {chips.map((c) => (
        <button
          key={c.key}
          type="button"
          className="argus-btn xs accent"
          style={{ gap: 4, padding: '0 6px', height: 24 }}
          onClick={c.clear}
          title="Снять фильтр"
        >
          <span>{c.label}</span>
          <ArgusIcon name="x" size={10} />
        </button>
      ))}
    </>
  );
};
