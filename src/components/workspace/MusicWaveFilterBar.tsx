import React, { useState } from 'react';
import { ArgusIcon } from '../ArgusIcon';

export interface WaveFilterState {
  genre: string;
  subgenre: string;
  language: string;
  vibe: string;
  familiarity: string;
}

interface MusicWaveFilterBarProps {
  filters: WaveFilterState;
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
  onChange,
  onReset,
}) => {
  const [subExpanded, setSubExpanded] = useState(false);

  const hasCustom =
    filters.genre !== 'Все' ||
    filters.subgenre !== 'Любой' ||
    filters.language !== 'Любой' ||
    filters.vibe !== 'Любое' ||
    filters.familiarity !== 'Баланс';

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '6px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
      }}
    >
      {/* Row 1: Primary Genres + Expandable Subgenres */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 5, overflowX: 'auto' }}>
        {GENRES.map((g) => (
          <button
            key={g}
            type="button"
            className={`argus-btn xs${filters.genre === g ? ' active' : ''}`}
            style={{ whiteSpace: 'nowrap' }}
            onClick={() => onChange({ ...filters, genre: g })}
          >
            {g}
          </button>
        ))}
        <button
          type="button"
          className={`argus-btn xs${subExpanded || filters.subgenre !== 'Любой' ? ' accent' : ''}`}
          style={{ whiteSpace: 'nowrap' }}
          onClick={() => setSubExpanded((v) => !v)}
        >
          <ArgusIcon name={subExpanded ? 'chevron-down' : 'chevron-right'} size={11} />
          <span>Поджанры</span>
        </button>
        {hasCustom && (
          <button
            type="button"
            className="argus-btn xs"
            style={{ marginLeft: 'auto', whiteSpace: 'nowrap' }}
            onClick={onReset}
          >
            <ArgusIcon name="x" size={11} />
            <span>Сброс</span>
          </button>
        )}
      </div>

      {/* Row 2: Expandable Subgenres */}
      {subExpanded && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, overflowX: 'auto' }}>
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

      {/* Row 3: Language / Vibe / Familiarity */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 14, flexWrap: 'wrap', fontSize: 11 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <span style={{ color: 'var(--text-dim)' }}>Язык:</span>
          {LANGUAGES.map((l) => (
            <button
              key={l}
              type="button"
              className={`argus-btn xs${filters.language === l ? ' accent' : ''}`}
              onClick={() => onChange({ ...filters, language: l })}
            >
              {l}
            </button>
          ))}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <span style={{ color: 'var(--text-dim)' }}>Настроение:</span>
          {VIBES.map((v) => (
            <button
              key={v}
              type="button"
              className={`argus-btn xs${filters.vibe === v ? ' accent' : ''}`}
              onClick={() => onChange({ ...filters, vibe: v })}
            >
              {v}
            </button>
          ))}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <span style={{ color: 'var(--text-dim)' }}>Знакомость:</span>
          {FAMILIARITY.map((f) => (
            <button
              key={f}
              type="button"
              className={`argus-btn xs${filters.familiarity === f ? ' accent' : ''}`}
              onClick={() => onChange({ ...filters, familiarity: f })}
            >
              {f}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};
