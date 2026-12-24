import React, { useState } from 'react';
import { ArgusIcon } from '../ArgusIcon';
import { UiSelect } from '../primitives/UiControl';

export interface WaveFilterState {
  genre: string;
  subgenre: string;
  language: string;
  vibe: string;
  familiarity: string;
}

interface MusicWaveFilterBarProps {
  filters: WaveFilterState;
  qualityFilter?: string;
  onQualityFilterChange?: (q: string) => void;
  onChange: (next: WaveFilterState) => void;
  onReset: () => void;
}

const GENRES = ['Все', 'Рок', 'Поп', 'Электроника', 'Рэп/Хип-хоп', 'Джаз/Соул', 'Инди', 'Саундтреки'];
const SUBGENRES = ['Любой', 'Синтвейв', 'Lo-Fi', 'Альтернатива', 'Классич. рок', 'Deep House', 'Русский рок', '80–90-е', 'Chill'];
const LANGUAGES = ['Любой', 'Русский', 'Иностранный'];
const VIBES = ['Любое', 'Бодрое', 'Спокойное', 'В дорогу'];
const FAMILIARITY = ['Моё любимое', 'Баланс', 'Новые открытия'];

export const MusicWaveFilterBar: React.FC<MusicWaveFilterBarProps> = ({
  filters,
  qualityFilter = 'Все',
  onQualityFilterChange,
  onChange,
  onReset,
}) => {
  const [subExpanded, setSubExpanded] = useState(false);

  const hasCustom =
    filters.genre !== 'Все' ||
    filters.subgenre !== 'Любой' ||
    filters.language !== 'Любой' ||
    filters.vibe !== 'Любое' ||
    filters.familiarity !== 'Баланс' ||
    qualityFilter !== 'Все';

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '5px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 5,
        flexShrink: 0,
      }}
    >
      {/* Compact single-row dropdowns + expandable Subgenres accordion */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
        <UiSelect
          compact
          value={filters.genre}
          onChange={(v) => onChange({ ...filters, genre: v })}
          options={GENRES.map((g) => ({ value: g, label: g === 'Все' ? 'Жанр: Все' : g }))}
        />
        <UiSelect
          compact
          value={filters.language}
          onChange={(v) => onChange({ ...filters, language: v })}
          options={LANGUAGES.map((l) => ({ value: l, label: l === 'Любой' ? 'Язык: Любой' : l }))}
        />
        <UiSelect
          compact
          value={filters.vibe}
          onChange={(v) => onChange({ ...filters, vibe: v })}
          options={VIBES.map((v) => ({ value: v, label: v === 'Любое' ? 'Настроение: Любое' : v }))}
        />
        <UiSelect
          compact
          value={filters.familiarity}
          onChange={(v) => onChange({ ...filters, familiarity: v })}
          options={FAMILIARITY.map((f) => ({ value: f, label: f }))}
        />
        {onQualityFilterChange && (
          <UiSelect
            compact
            value={qualityFilter}
            onChange={onQualityFilterChange}
            options={[
              { value: 'Все', label: 'Фильтр: Все' },
              { value: 'FLAC', label: 'FLAC' },
              { value: 'Офлайн', label: 'Офлайн' },
              { value: 'Раздаются', label: 'Раздаются' },
              { value: 'Понравившиеся', label: 'Понравившиеся' },
            ]}
          />
        )}
        <button
          type="button"
          className={`argus-btn xs${subExpanded || filters.subgenre !== 'Любой' ? ' accent' : ''}`}
          style={{ whiteSpace: 'nowrap' }}
          onClick={() => setSubExpanded((v) => !v)}
        >
          <ArgusIcon name={subExpanded ? 'chevron-down' : 'chevron-right'} size={11} />
          <span>{filters.subgenre !== 'Любой' ? `Поджанр: ${filters.subgenre}` : 'Поджанры'}</span>
        </button>
        {hasCustom && (
          <button
            type="button"
            className="argus-btn xs"
            style={{ marginLeft: 'auto', whiteSpace: 'nowrap' }}
            onClick={() => {
              onReset();
              if (onQualityFilterChange) onQualityFilterChange('Все');
            }}
          >
            <ArgusIcon name="x" size={11} />
            <span>Сброс</span>
          </button>
        )}
      </div>

      {/* Expandable Subgenres accordion row */}
      {subExpanded && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, overflowX: 'auto', paddingBottom: 2 }}>
          {SUBGENRES.map((s) => (
            <button
              key={s}
              type="button"
              className={`argus-btn xs${filters.subgenre === s ? ' accent' : ''}`}
              style={{ whiteSpace: 'nowrap' }}
              onClick={() => onChange({ ...filters, subgenre: s })}
            >
              {s}
            </button>
          ))}
        </div>
      )}
    </div>
  );
};
