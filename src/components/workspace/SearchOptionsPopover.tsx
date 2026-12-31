import React, { useEffect, useRef, useState } from 'react';
import {
  DEFAULT_SEARCH_QUERY_OPTIONS,
  hasQuotedSearchPhrase,
  isComplexSearchQuery,
  isSearchQueryOptionsDefault,
  type SearchMatchMode,
  type SearchQueryOptions,
  type SearchScopeMode,
  type SearchSortBy,
  type SearchSortDir,
} from '../../types/argus';
import { ArgusIcon } from '../ArgusIcon';
import { UiSelect } from '../primitives/UiControl';

interface SearchOptionsPopoverProps {
  query: string;
  options: SearchQueryOptions;
  onChange: (next: SearchQueryOptions) => void;
  onApply: (next: SearchQueryOptions) => void;
  preset?: 'movies' | 'all_torrents' | 'music';
  extraFiltersCount?: number;
  extraFiltersContent?: React.ReactNode;
}

const MATCH_OPTIONS: { value: SearchMatchMode; label: string }[] = [
  { value: 'default', label: 'По умолчанию' },
  { value: 'exact', label: 'Фразу полностью' },
  { value: 'all', label: 'Все слова' },
  { value: 'any', label: 'Любое слово' },
];

const SCOPE_OPTIONS: { value: SearchScopeMode; label: string }[] = [
  { value: 'title', label: 'В названии' },
  { value: 'all', label: 'В названии и описании' },
];

const CATEGORY_OPTIONS = [
  { value: '0', label: 'Любая категория' },
  { value: '1', label: 'Фильмы' },
  { value: '5', label: 'Наши фильмы' },
  { value: '4', label: 'Сериалы' },
  { value: '16', label: 'Наши сериалы' },
  { value: '7', label: 'Мультфильмы' },
  { value: '10', label: 'Аниме' },
];

const SORT_OPTIONS: { value: SearchSortBy; label: string }[] = [
  { value: 'seeds', label: 'Сиды' },
  { value: 'date', label: 'Дата добавления' },
  { value: 'size', label: 'Размер' },
  { value: 'name', label: 'Название' },
];

export const SearchOptionsPopover: React.FC<SearchOptionsPopoverProps> = ({
  query,
  options,
  onChange,
  onApply,
  preset = 'movies',
  extraFiltersCount = 0,
  extraFiltersContent,
}) => {
  const [open, setOpen] = useState(false);
  const [showExtra, setShowExtra] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const optsCustom = !isSearchQueryOptionsDefault(options);
  const quotedAuto = options.match_mode === 'default' && hasQuotedSearchPhrase(query);
  const complexHint = isComplexSearchQuery(query);
  const highlighted = open || optsCustom || extraFiltersCount > 0 || complexHint;

  const updateField = <K extends keyof SearchQueryOptions>(
    key: K,
    value: SearchQueryOptions[K]
  ) => {
    const next = { ...options, [key]: value };
    onChange(next);
  };

  const tooltip = optsCustom
    ? `Поиск и сортировка активны (${options.match_mode}, ${options.sort_by}:${options.sort_dir})`
    : quotedAuto
      ? 'Фраза в кавычках — авторежим «Фразу полностью»'
      : complexHint
        ? 'Сложный запрос — нажмите для настройки точности и сортировки'
        : 'Поиск и сортировка (по умолчанию выключено)';

  return (
    <div ref={wrapRef} style={{ position: 'relative', display: 'inline-flex', alignItems: 'center' }}>
      <button
        type="button"
        className="btn-icon"
        aria-label="Поиск и сортировка"
        title={tooltip}
        data-log-action="search-options-toggle"
        onClick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          setOpen((v) => !v);
        }}
        style={{
          position: 'relative',
          width: 24,
          height: 24,
          borderRadius: 5,
          opacity: highlighted ? 1 : 0.62,
          color: highlighted ? 'var(--accent)' : 'var(--text-muted)',
          background: highlighted ? 'rgba(var(--accent-rgb), 0.14)' : 'transparent',
          border: highlighted
            ? '1px solid rgba(var(--accent-rgb), 0.36)'
            : '1px solid transparent',
        }}
      >
        <ArgusIcon name="sliders" size={13} />
        {(optsCustom || extraFiltersCount > 0 || quotedAuto) && (
          <span
            style={{
              position: 'absolute',
              top: 2,
              right: 2,
              width: 5,
              height: 5,
              borderRadius: 999,
              background: 'var(--accent)',
            }}
          />
        )}
      </button>

      {open && (
        <div
          className="vt-ctx-menu"
          onMouseDown={(e) => e.stopPropagation()}
          style={{
            position: 'absolute',
            right: -6,
            top: 'calc(100% + 10px)',
            width: 'min(310px, calc(100vw - 24px))',
            padding: 10,
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            zIndex: 110,
            boxShadow: '0 10px 28px rgba(0, 0, 0, 0.45)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
            <span style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text)' }}>
              Поиск и сортировка
            </span>
            {quotedAuto && (
              <span style={{ fontSize: 10, color: 'var(--accent)' }}>
                Авто: фраза полностью
              </span>
            )}
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
            <label style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Совпадение</span>
              <UiSelect
                compact
                value={options.match_mode}
                onChange={(v) => updateField('match_mode', v as SearchMatchMode)}
                options={MATCH_OPTIONS}
              />
            </label>
            <label style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Где искать</span>
              <UiSelect
                compact
                value={options.scope}
                onChange={(v) => updateField('scope', v as SearchScopeMode)}
                options={SCOPE_OPTIONS}
              />
            </label>
          </div>

          {preset !== 'music' && (
            <label style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Категория</span>
              <UiSelect
                compact
                value={options.category}
                onChange={(v) => updateField('category', v)}
                options={CATEGORY_OPTIONS}
              />
            </label>
          )}

          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Упорядочить по</span>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr auto', gap: 5, alignItems: 'center' }}>
              <UiSelect
                compact
                value={options.sort_by}
                onChange={(v) => updateField('sort_by', v as SearchSortBy)}
                options={SORT_OPTIONS}
              />
              <div className="seg-row" style={{ width: 'auto', height: 24 }}>
                {([
                  { id: 'desc' as SearchSortDir, label: '↓ Убыв.' },
                  { id: 'asc' as SearchSortDir, label: '↑ Возр.' },
                ]).map((d) => (
                  <button
                    key={d.id}
                    type="button"
                    className={`seg-btn${options.sort_dir === d.id ? ' active' : ''}`}
                    style={{ padding: '0 6px', fontSize: 10.5, whiteSpace: 'nowrap' }}
                    onClick={() => updateField('sort_dir', d.id)}
                  >
                    {d.label}
                  </button>
                ))}
              </div>
            </div>
          </div>

          {extraFiltersContent && (
            <div style={{ borderTop: '1px solid var(--border-soft)', paddingTop: 6 }}>
              <button
                type="button"
                className="vt-ctx-item"
                style={{ padding: '4px 6px', fontSize: 11, color: 'var(--text-muted)' }}
                onClick={() => setShowExtra((v) => !v)}
              >
                <ArgusIcon name="filter" size={12} />
                <span>
                  Доп. фильтры{extraFiltersCount > 0 ? ` (${extraFiltersCount})` : ''}
                </span>
                <span style={{ marginLeft: 'auto', display: 'inline-flex' }}>
                  <ArgusIcon name={showExtra ? 'chevron-up' : 'chevron-down'} size={12} />
                </span>
              </button>
              {showExtra && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6, marginTop: 6 }}>
                  {extraFiltersContent}
                </div>
              )}
            </div>
          )}

          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 6,
              borderTop: '1px solid var(--border-soft)',
              paddingTop: 7,
            }}
          >
            <button
              type="button"
              className="argus-btn xs"
              disabled={!optsCustom}
              onClick={() => {
                onChange(DEFAULT_SEARCH_QUERY_OPTIONS);
                onApply(DEFAULT_SEARCH_QUERY_OPTIONS);
                setOpen(false);
              }}
            >
              Сбросить
            </button>
            <button
              type="button"
              className="argus-btn xs primary"
              data-log-action="search-options-apply"
              onClick={() => {
                onApply(options);
                setOpen(false);
              }}
            >
              Применить
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
