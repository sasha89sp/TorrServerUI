import React, { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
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
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [menuPos, setMenuPos] = useState<{
    top: number;
    left: number;
    width: number;
    maxHeight: number;
  } | null>(null);

  const recomputePos = useCallback(() => {
    const el = wrapRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const pad = 12;
    const width = Math.min(310, Math.max(220, vw - pad * 2));
    let left = rect.right - width + 6;
    if (left + width > vw - pad) left = vw - pad - width;
    if (left < pad) left = pad;

    const spaceBelow = vh - rect.bottom - pad - 8;
    const spaceAbove = rect.top - pad - 8;
    const estHeight = Math.min(showExtra ? 430 : 340, vh - pad * 2);
    let top: number;
    let maxHeight: number;
    if (spaceBelow >= estHeight || spaceBelow >= spaceAbove) {
      top = Math.max(pad, rect.bottom + 8);
      maxHeight = Math.max(200, vh - top - pad);
    } else {
      maxHeight = Math.max(200, spaceAbove);
      const h = Math.min(estHeight, maxHeight);
      top = Math.max(pad, rect.top - 8 - h);
    }
    setMenuPos({ top, left, width, maxHeight });
  }, [showExtra]);

  useEffect(() => {
    if (!open) return;
    recomputePos();
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (wrapRef.current?.contains(target)) return;
      if (menuRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    const onReflow = () => recomputePos();
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', onReflow);
    window.addEventListener('scroll', onReflow, true);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', onReflow);
      window.removeEventListener('scroll', onReflow, true);
    };
  }, [open, recomputePos]);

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

      {open && menuPos && typeof document !== 'undefined' && createPortal(
        <div
          ref={menuRef}
          className="vt-ctx-menu"
          onMouseDown={(e) => e.stopPropagation()}
          style={{
            position: 'fixed',
            left: menuPos.left,
            top: menuPos.top,
            width: menuPos.width,
            maxHeight: menuPos.maxHeight,
            overflowY: 'auto',
            padding: 10,
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            zIndex: 1100,
            boxShadow: '0 14px 36px rgba(0, 0, 0, 0.52)',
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
        </div>,
        document.body
      )}
    </div>
  );
};
