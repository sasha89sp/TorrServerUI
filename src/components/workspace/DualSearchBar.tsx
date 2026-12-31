import React, { useEffect, useRef, useState } from 'react';
import {
  addSearchHistory,
  clearSearchHistory,
  getSearchHistory,
  isSearchHistoryEnabled,
  removeSearchHistoryItem,
  SEARCH_HISTORY_EVENT,
} from '../../utils/searchHistoryStore';
import { ArgusIcon } from '../ArgusIcon';

interface HistoryDropdownProps {
  scope: string;
  query: string;
  label: string;
  items: string[];
  onPick: (value: string) => void;
}

const HistoryDropdown: React.FC<HistoryDropdownProps> = ({
  scope,
  query,
  label,
  items,
  onPick,
}) => {
  const qLow = query.trim().toLowerCase();
  const visible = qLow ? items.filter((x) => x.toLowerCase().includes(qLow)) : items;
  if (visible.length === 0) return null;

  return (
    <div
      className="vt-ctx-menu"
      style={{
        position: 'absolute',
        left: 0,
        right: 0,
        top: 'calc(100% + 4px)',
        maxHeight: 280,
        overflowY: 'auto',
        zIndex: 90,
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '4px 10px 6px',
          fontSize: 10.5,
          color: 'var(--text-muted)',
          borderBottom: '1px solid var(--border)',
        }}
      >
        <span>{label} ({visible.length})</span>
        <button
          type="button"
          className="argus-btn xs"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => clearSearchHistory(scope)}
        >
          Очистить
        </button>
      </div>
      {visible.map((item) => (
        <div key={item} style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            type="button"
            className="vt-ctx-item"
            style={{
              flex: 1,
              minWidth: 0,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onPick(item)}
          >
            <ArgusIcon name="clock" size={12} />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{item}</span>
          </button>
          <button
            type="button"
            className="btn-icon"
            style={{ width: 22, height: 22, flexShrink: 0 }}
            title="Удалить запрос"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => removeSearchHistoryItem(scope, item)}
          >
            <ArgusIcon name="x" size={11} />
          </button>
        </div>
      ))}
    </div>
  );
};

export interface DualSearchBarProps {
  query: string;
  onQueryChange: (q: string) => void;
  onSubmit: (overrideQuery?: string) => void;
  searchPlaceholder: string;
  searchHistoryScope: string;
  searchHistoryLabel?: string;
  searchInputRef?: React.RefObject<HTMLInputElement | null>;
  submitLabel?: string;
  submitBusy?: boolean;
  searchInnerRight?: React.ReactNode;
  searchExtraAfter?: React.ReactNode;
  leftSlot?: React.ReactNode;

  tableFilter?: string;
  onTableFilterChange?: (q: string) => void;
  tableFilterPlaceholder?: string;
  tableFilterHistoryScope?: string;
  tableFilterDisabled?: boolean;

  rightControls?: React.ReactNode;
  className?: string;
}

export const DualSearchBar: React.FC<DualSearchBarProps> = ({
  query,
  onQueryChange,
  onSubmit,
  searchPlaceholder,
  searchHistoryScope,
  searchHistoryLabel = 'Недавние запросы',
  searchInputRef,
  submitLabel = 'Найти',
  submitBusy = false,
  searchInnerRight,
  searchExtraAfter,
  leftSlot,
  tableFilter = '',
  onTableFilterChange,
  tableFilterPlaceholder = 'Фильтр таблицы…',
  tableFilterHistoryScope,
  tableFilterDisabled = false,
  rightControls,
  className = '',
}) => {
  const [histEnabled, setHistEnabled] = useState(() => isSearchHistoryEnabled());
  const [searchHist, setSearchHist] = useState<string[]>(() => getSearchHistory(searchHistoryScope));
  const [filterHist, setFilterHist] = useState<string[]>(() =>
    tableFilterHistoryScope ? getSearchHistory(tableFilterHistoryScope) : []
  );
  const [searchFocused, setSearchFocused] = useState(false);
  const [filterFocused, setFilterFocused] = useState(false);
  const [searchHistOpen, setSearchHistOpen] = useState(false);
  const [filterHistOpen, setFilterHistOpen] = useState(false);
  const searchWrapRef = useRef<HTMLDivElement | null>(null);
  const filterWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const sync = () => {
      setHistEnabled(isSearchHistoryEnabled());
      setSearchHist(getSearchHistory(searchHistoryScope));
      setFilterHist(tableFilterHistoryScope ? getSearchHistory(tableFilterHistoryScope) : []);
    };
    sync();
    window.addEventListener(SEARCH_HISTORY_EVENT, sync);
    return () => window.removeEventListener(SEARCH_HISTORY_EVENT, sync);
  }, [searchHistoryScope, tableFilterHistoryScope]);

  useEffect(() => {
    if (!searchHistOpen && !filterHistOpen) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (searchHistOpen && searchWrapRef.current && !searchWrapRef.current.contains(target)) {
        setSearchHistOpen(false);
      }
      if (filterHistOpen && filterWrapRef.current && !filterWrapRef.current.contains(target)) {
        setFilterHistOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [searchHistOpen, filterHistOpen]);

  const showFilter = Boolean(onTableFilterChange) && !tableFilterDisabled;
  const effectiveFilterScope = tableFilterHistoryScope || `${searchHistoryScope}_filter`;

  const triggerSubmit = (val?: string) => {
    const eff = (val ?? query).trim();
    if (eff) addSearchHistory(searchHistoryScope, eff);
    setSearchHistOpen(false);
    onSubmit(val);
  };

  return (
    <div
      className={`dual-search-row ${className}`.trim()}
      style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 10,
        padding: '8px 12px',
        minHeight: 54,
        flexWrap: 'wrap',
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border-soft)',
        flexShrink: 0,
      }}
    >
      {/* Left slot (keeps main search visually centered on desktop) */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          flex: '1 1 120px',
          minWidth: leftSlot ? 120 : 0,
          justifyContent: 'flex-start',
        }}
      >
        {leftSlot}
      </div>

      {/* Center: Prominent Global Search input ONLY */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          triggerSubmit();
        }}
        style={{
          flex: '2 1 360px',
          width: '100%',
          maxWidth: 740,
          minWidth: 'min(100%, 240px)',
          display: 'flex',
          alignItems: 'center',
          gap: 7,
          justifyContent: 'center',
        }}
      >
        <div
          className="search-box"
          ref={searchWrapRef}
          style={{
            position: 'relative',
            flex: 1,
            minWidth: 0,
            borderRadius: 7,
            background: 'var(--bg-input)',
            border: searchFocused
              ? '1px solid var(--accent)'
              : '1px solid rgba(var(--accent-rgb), 0.34)',
            boxShadow: searchFocused
              ? '0 0 0 2px rgba(var(--accent-rgb), 0.16)'
              : '0 1px 4px rgba(0, 0, 0, 0.18)',
            transition: 'border-color 0.15s ease, box-shadow 0.15s ease',
          }}
        >
          <span
            className="search-ico"
            style={{
              left: 12,
              color: searchFocused ? 'var(--accent)' : 'var(--text-muted)',
              pointerEvents: 'none',
            }}
          >
            <ArgusIcon name="search" size={16} />
          </span>
          <input
            ref={searchInputRef}
            type="text"
            className="argus-inp"
            value={query}
            onFocus={() => {
              setSearchFocused(true);
              setSearchHistOpen(true);
            }}
            onBlur={() => setSearchFocused(false)}
            onChange={(e) => onQueryChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                setSearchHistOpen(false);
              }
            }}
            placeholder={searchPlaceholder}
            style={{
              width: '100%',
              height: 40,
              paddingLeft: 38,
              paddingRight: searchInnerRight
                ? (query ? 62 : 84)
                : (query ? 34 : 56),
              fontSize: 14,
              background: 'transparent',
              border: 'none',
              boxShadow: 'none',
            }}
          />
          <div
            style={{
              position: 'absolute',
              right: 6,
              top: '50%',
              transform: 'translateY(-50%)',
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              zIndex: 4,
            }}
          >
            {searchInnerRight}
            {query ? (
              <button
                type="button"
                className="btn-icon"
                style={{ width: 22, height: 22 }}
                onClick={() => {
                  onQueryChange('');
                  searchInputRef?.current?.focus();
                }}
                title="Очистить запрос"
              >
                <ArgusIcon name="x" size={13} />
              </button>
            ) : (
              <span className="search-kbd mono" style={{ position: 'static', fontSize: 10 }}>
                Ctrl+F
              </span>
            )}
          </div>
          {searchHistOpen && histEnabled && (
            <HistoryDropdown
              scope={searchHistoryScope}
              query={query}
              label={searchHistoryLabel}
              items={searchHist}
              onPick={(item) => {
                onQueryChange(item);
                triggerSubmit(item);
              }}
            />
          )}
        </div>

        <button
          type="submit"
          className="argus-btn primary"
          disabled={submitBusy}
          style={{
            height: 40,
            padding: '0 16px',
            fontWeight: 600,
            fontSize: 12.8,
            flexShrink: 0,
            borderRadius: 7,
          }}
          data-log-action={`dual-search-submit:${searchHistoryScope}`}
        >
          {submitBusy ? '…' : submitLabel}
        </button>
        {searchExtraAfter}
      </form>

      {/* Right: Compact local table filter + utility buttons */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 6,
          flex: '1 1 200px',
          justifyContent: 'flex-end',
          minWidth: 0,
          flexWrap: 'nowrap',
        }}
      >
        {showFilter && (
          <div
            ref={filterWrapRef}
            style={{
              position: 'relative',
              width: 'min(200px, 100%)',
              minWidth: 132,
              flex: '0 1 200px',
            }}
          >
            <span
              style={{
                position: 'absolute',
                left: 8,
                top: '50%',
                transform: 'translateY(-50%)',
                color: filterFocused ? 'var(--accent)' : 'var(--text-dim)',
                pointerEvents: 'none',
                display: 'inline-flex',
              }}
            >
              <ArgusIcon name="filter" size={12} />
            </span>
            <input
              type="text"
              className="argus-inp"
              value={tableFilter}
              onFocus={() => {
                setFilterFocused(true);
                setFilterHistOpen(true);
              }}
              onBlur={() => setFilterFocused(false)}
              onChange={(e) => onTableFilterChange?.(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Escape') {
                  setFilterHistOpen(false);
                } else if (e.key === 'Enter') {
                  e.preventDefault();
                  const t = tableFilter.trim();
                  if (t) addSearchHistory(effectiveFilterScope, t);
                  setFilterHistOpen(false);
                }
              }}
              placeholder={tableFilterPlaceholder}
              title="Быстрый фильтр только по строкам текущей таблицы (без поиска в сети)"
              style={{
                width: '100%',
                height: 28,
                paddingLeft: 26,
                paddingRight: tableFilter ? 24 : 8,
                fontSize: 11.6,
                borderRadius: 6,
              }}
            />
            {tableFilter && (
              <button
                type="button"
                className="btn-icon"
                style={{
                  position: 'absolute',
                  right: 3,
                  top: '50%',
                  transform: 'translateY(-50%)',
                  width: 19,
                  height: 19,
                }}
                onClick={() => onTableFilterChange?.('')}
                title="Сбросить фильтр таблицы"
              >
                <ArgusIcon name="x" size={11} />
              </button>
            )}
            {filterHistOpen && histEnabled && (
              <HistoryDropdown
                scope={effectiveFilterScope}
                query={tableFilter}
                label="Недавние фильтры"
                items={filterHist}
                onPick={(item) => {
                  onTableFilterChange?.(item);
                  setFilterHistOpen(false);
                }}
              />
            )}
          </div>
        )}
        {rightControls}
      </div>
    </div>
  );
};
