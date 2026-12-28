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
  onHideSlot?: () => void;
}

const GENRES = ['Все', 'Рок', 'Поп', 'Электроника', 'Рэп/Хип-хоп', 'Джаз/Соул', 'Инди', 'Саундтреки'];
const SUBGENRES = ['Любой', 'Синтвейв', 'Lo-Fi', 'Альтернатива', 'Классич. рок', 'Deep House', 'Русский рок', '80–90-е', 'Chill'];
const LANGUAGES = ['Любой', 'Русский', 'Иностранный'];
const VIBES = ['Любое', 'Бодрое', 'Спокойное', 'В дорогу'];
const FAMILIARITY = ['Моё любимое', 'Баланс', 'Новые открытия'];

export const WAVE_GENRES = GENRES;
export const WAVE_SUBGENRES = SUBGENRES;
export const WAVE_LANGUAGES = LANGUAGES;
export const WAVE_VIBES = VIBES;
export const WAVE_FAMILIARITY = FAMILIARITY;

export const MusicWaveFilterFields: React.FC<{
  filters: WaveFilterState;
  qualityFilter?: string;
  onQualityFilterChange?: (q: string) => void;
  onChange: (next: WaveFilterState) => void;
  onReset: () => void;
}> = ({ filters, qualityFilter = 'Все', onQualityFilterChange, onChange, onReset }) => (
  <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
    <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Жанр / Поджанр</span>
      <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
        <UiSelect compact value={filters.genre} onChange={(v) => onChange({ ...filters, genre: v })} options={GENRES.map((g) => ({ value: g, label: g === 'Все' ? 'Жанр: Все' : g }))} />
        <UiSelect compact value={filters.subgenre} onChange={(v) => onChange({ ...filters, subgenre: v })} options={SUBGENRES.map((s) => ({ value: s, label: s === 'Любой' ? 'Поджанр: Любой' : s }))} />
      </div>
    </div>
    <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Язык / Настроение</span>
      <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
        <UiSelect compact value={filters.language} onChange={(v) => onChange({ ...filters, language: v })} options={LANGUAGES.map((l) => ({ value: l, label: l === 'Любой' ? 'Язык: Любой' : l }))} />
        <UiSelect compact value={filters.vibe} onChange={(v) => onChange({ ...filters, vibe: v })} options={VIBES.map((v) => ({ value: v, label: v === 'Любое' ? 'Настроение: Любое' : v }))} />
      </div>
    </div>
    <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Баланс / Формат</span>
      <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
        <UiSelect compact value={filters.familiarity} onChange={(v) => onChange({ ...filters, familiarity: v })} options={FAMILIARITY.map((f) => ({ value: f, label: f }))} />
        {onQualityFilterChange && (
          <UiSelect
            compact
            value={qualityFilter}
            onChange={onQualityFilterChange}
            options={[
              { value: 'Все', label: 'Формат: Все' },
              { value: 'FLAC', label: 'FLAC' },
              { value: 'Офлайн', label: 'Офлайн' },
              { value: 'Раздаются', label: 'Раздаются' },
              { value: 'Понравившиеся', label: 'Понравившиеся' },
            ]}
          />
        )}
      </div>
    </div>
    <button
      type="button"
      className="vt-ctx-item"
      onClick={() => {
        onReset();
        onQualityFilterChange?.('Все');
      }}
    >
      <ArgusIcon name="x" size={12} />
      <span>Сбросить фильтры волны</span>
    </button>
  </div>
);

export const MusicWaveFilterBar: React.FC<MusicWaveFilterBarProps> = ({
  filters,
  qualityFilter = 'Все',
  onQualityFilterChange,
  onChange,
  onReset,
  onHideSlot,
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
        {onHideSlot && (
          <button
            type="button"
            className="slot-hide-btn"
            style={{ marginLeft: hasCustom ? 0 : 'auto' }}
            onClick={onHideSlot}
            title="Скрыть фильтры волны на этой вкладке"
          >
            Скрыть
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
