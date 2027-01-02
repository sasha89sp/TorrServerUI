import React, { useEffect, useMemo, useRef, useState } from 'react';
import { isMusicTab } from '../data/argusCatalog';
import {
  HEADER_WIDGET_CATALOG,
  isWidgetRelevantForTab,
  splitRow1RightOverflow,
} from '../data/headerRegistry';
import type { DesignConfig, LayoutConfig, LiveTelemetry, SearchMusicSourceFilter, SearchPresetId, SearchQueryOptions, TabId, ZoneId } from '../types/argus';
import type { DownloadBackendKind } from '../types/modules234';
import type { HeaderConfig } from '../types/tableV2';
import { ArgusIcon } from './ArgusIcon';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect } from './primitives/UiControl';
import { UiSurface } from './primitives/UiSurface';
import {
  ActiveSearchFilterChips,
  MusicSubFiltersSeg,
  SearchPresetsSeg,
  TopPeriodToggle,
} from './workspace/SearchHeaderWidgets';
import { MusicWaveFilterFields, type WaveFilterState } from './workspace/MusicWaveFilterBar';
import { DualSearchBar } from './workspace/DualSearchBar';
import { SearchOptionsPopover } from './workspace/SearchOptionsPopover';

interface UnifiedHeaderProps {
  activeTab: TabId;
  onSelectTab: (tab: TabId) => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  tableFilter?: string;
  onTableFilterChange?: (q: string) => void;
  tableFilterPlaceholder?: string;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  design: DesignConfig;
  layout: LayoutConfig;
  headerConfig: HeaderConfig;
  telemetry: LiveTelemetry;
  onOpenHeaderModal: () => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onToggleInspector: () => void;
  onPrimaryAction: (overrideQuery?: string) => void;
  onOpenRutrackerAuth: () => void;
  onRefresh: () => void;
  onToggleVpn: () => void;
  qualityFilter: string;
  onQualityFilterChange: (v: string) => void;
  searchType?: string;
  onSearchTypeChange?: (v: string) => void;
  searchTracker?: string;
  onSearchTrackerChange?: (v: string) => void;
  searchSort?: string;
  onSearchSortChange?: (v: string) => void;
  searchPeriod?: string;
  onSearchPeriodChange?: (v: string) => void;
  searchGenre?: string;
  onSearchGenreChange?: (v: string) => void;
  topSource?: 'chart' | 'trackers';
  onTopSourceChange?: (v: 'chart' | 'trackers') => void;
  topPeriod?: string;
  onTopPeriodChange?: (v: string) => void;
  onlyMine?: boolean;
  onToggleOnlyMine?: () => void;
  downloadBackend?: DownloadBackendKind;
  onDownloadBackendChange?: (v: DownloadBackendKind) => void;
  releasePlaylist?: string;
  onReleasePlaylistChange?: (v: string) => void;
  playlists?: { id: string; name: string }[];
  musicTracksCount?: number;
  musicQueueCount?: number;
  historyCount?: number;
  favoritesCount?: number;
  onOpenMusicFolder?: () => void;
  onSeedAllMusic?: () => void;
  onOpenMusicSettings?: () => void;
  onOpenSearchSettings?: () => void;
  onOpenImportExport?: () => void;
  hideSpeedInRow2?: boolean;
  onClearHistory?: () => void;
  trashCount?: number;
  onRestoreAllTrash?: () => void;
  onEmptyTrash?: () => void;
  editMode: boolean;
  searchBusy?: boolean;
  onToast: (msg: string) => void;
  searchPreset?: SearchPresetId;
  onSelectSearchPreset?: (preset: SearchPresetId) => void;
  isTopFeedMode?: boolean;
  onToggleTopMode?: () => void;
  musicSourceFilter?: SearchMusicSourceFilter;
  onMusicSourceFilterChange?: (filter: SearchMusicSourceFilter) => void;
  searchResultCount?: number;
  waveFilters?: WaveFilterState;
  onWaveFiltersChange?: (next: WaveFilterState) => void;
  onResetWaveFilters?: () => void;
  showSearchSlot?: boolean;
  showQuick1Slot?: boolean;
  showQuick2Slot?: boolean;
  onHideCenterSlot?: (slot: 'search' | 'quick_1' | 'quick_2') => void;
  belowSearchSlot?: React.ReactNode;
  smartInputBadge?: { label: string; tone: 'accent' | 'emerald' | 'amber' | 'default' } | null;
  searchQueryOptions?: SearchQueryOptions;
  onSearchQueryOptionsChange?: (next: SearchQueryOptions) => void;
  onApplySearchOptions?: (next: SearchQueryOptions) => void;
}

function fmtSpeed(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} МБ/с`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} КБ/с`;
  return `${bps} Б/с`;
}

export const UnifiedHeader: React.FC<UnifiedHeaderProps> = ({
  activeTab,
  onSelectTab,
  searchQuery,
  onSearchChange,
  tableFilter = '',
  onTableFilterChange,
  tableFilterPlaceholder,
  searchInputRef,
  design,
  layout,
  headerConfig,
  telemetry,
  onOpenHeaderModal,
  onToggleInspector,
  onPrimaryAction,
  onOpenRutrackerAuth,
  onRefresh,
  onToggleVpn,
  qualityFilter,
  onQualityFilterChange,
  searchType: searchTypeProp,
  onSearchTypeChange,
  searchTracker: searchTrackerProp,
  onSearchTrackerChange,
  searchSort: searchSortProp,
  onSearchSortChange,
  searchPeriod: searchPeriodProp,
  onSearchPeriodChange,
  searchGenre: searchGenreProp,
  onSearchGenreChange,
  topSource: topSourceProp,
  onTopSourceChange,
  topPeriod: topPeriodProp,
  onTopPeriodChange,
  onlyMine = false,
  onToggleOnlyMine,
  downloadBackend = 'rqbit',
  onDownloadBackendChange,
  releasePlaylist = 'Все',
  onReleasePlaylistChange,
  playlists,
  musicTracksCount = 0,
  musicQueueCount = 0,
  historyCount = 0,
  favoritesCount = 0,
  onOpenMusicFolder,
  onSeedAllMusic,
  onOpenMusicSettings,
  onOpenSearchSettings,
  onOpenImportExport,
  hideSpeedInRow2 = false,
  onClearHistory,
  trashCount = 0,
  onRestoreAllTrash,
  onEmptyTrash,
  editMode,
  searchBusy = false,
  onToast,
  searchPreset = 'movies',
  onSelectSearchPreset,
  isTopFeedMode = false,
  onToggleTopMode,
  musicSourceFilter = 'all',
  onMusicSourceFilterChange,
  searchResultCount = 0,
  waveFilters,
  onWaveFiltersChange,
  onResetWaveFilters,
  showSearchSlot = true,
  showQuick1Slot = true,
  showQuick2Slot = true,
  onHideCenterSlot,
  belowSearchSlot,
  smartInputBadge,
  searchQueryOptions,
  onSearchQueryOptionsChange,
  onApplySearchOptions,
}) => {
  const headerRef = useRef<HTMLElement | null>(null);
  const moreRef = useRef<HTMLDivElement | null>(null);
  const musicActRef = useRef<HTMLDivElement | null>(null);
  const filtersRef = useRef<HTMLDivElement | null>(null);
  const [headerW, setHeaderW] = useState(1100);
  const [moreOpen, setMoreOpen] = useState(false);
  const [musicActOpen, setMusicActOpen] = useState(false);
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [searchPeriodLocal, setSearchPeriodLocal] = useState('all');
  const [searchTypeLocal, setSearchTypeLocal] = useState('all');
  const [searchTrackerLocal, setSearchTrackerLocal] = useState('all');
  const [searchGenreLocal, setSearchGenreLocal] = useState('all');
  const [searchSortLocal, setSearchSortLocal] = useState('seeds');
  const searchType = searchTypeProp ?? searchTypeLocal;
  const setSearchType = onSearchTypeChange ?? setSearchTypeLocal;
  const searchTracker = searchTrackerProp ?? searchTrackerLocal;
  const setSearchTracker = onSearchTrackerChange ?? setSearchTrackerLocal;
  const searchSort = searchSortProp ?? searchSortLocal;
  const setSearchSort = onSearchSortChange ?? setSearchSortLocal;
  const searchPeriod = searchPeriodProp ?? searchPeriodLocal;
  const setSearchPeriod = onSearchPeriodChange ?? setSearchPeriodLocal;
  const searchGenre = searchGenreProp ?? searchGenreLocal;
  const setSearchGenre = onSearchGenreChange ?? setSearchGenreLocal;
  const [topSourceLocal, setTopSourceLocal] = useState<'chart' | 'trackers'>('chart');
  const [topPeriodLocal, setTopPeriodLocal] = useState('week');
  const topSource = topSourceProp ?? topSourceLocal;
  const setTopSource = onTopSourceChange ?? setTopSourceLocal;
  const topPeriod = topPeriodProp ?? topPeriodLocal;
  const setTopPeriod = onTopPeriodChange ?? setTopPeriodLocal;

  useEffect(() => {
    const el = headerRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) setHeaderW(Math.floor(entry.contentRect.width));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (!moreOpen && !musicActOpen && !filtersOpen) return;
    const onDown = (e: MouseEvent) => {
      if (moreOpen && moreRef.current && !moreRef.current.contains(e.target as Node)) setMoreOpen(false);
      if (musicActOpen && musicActRef.current && !musicActRef.current.contains(e.target as Node)) setMusicActOpen(false);
      if (filtersOpen && filtersRef.current && !filtersRef.current.contains(e.target as Node)) setFiltersOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [moreOpen, musicActOpen, filtersOpen]);

  const { shown: rightShown, more: moreIds } = useMemo(
    () => splitRow1RightOverflow(headerConfig, activeTab, headerW),
    [headerConfig, activeTab, headerW]
  );

  if (!layout.zones.header.visible || (!showSearchSlot && !showQuick1Slot && !showQuick2Slot && !belowSearchSlot)) return null;
  const isMusic = isMusicTab(activeTab);
  const isSearchTab = activeTab === 'search' || activeTab === 'search_and_top' || activeTab === 'top';
  const isMagnet = /^magnet:\?|^[0-9a-f]{40}$/i.test(searchQuery.trim());
  const gridMode = layout.zones.header.grid === 'inherit' ? design.grid.mode : layout.zones.header.grid;
  const capStyle = layout.zones.header.capsules === 'inherit'
    ? design.capsules.enabled ? design.capsules.style : 'off'
    : layout.zones.header.capsules;

  const isVisibleAt = (id: string, placement: string) =>
    headerConfig.widgets.some(
      (w) => w.id === id && w.visible && w.placement === placement && isWidgetRelevantForTab(id, activeTab)
    );

  const hasRow2 = (id: string) => isVisibleAt(id, 'row2_left') || isVisibleAt(id, 'row2_right');
  const showRow2 = isSearchTab
    ? ['filters_chips', 'music_subfilters', 'hdr_chip', 'search_count', 'sort_select', 'period_select', 'refresh_btn'].some(hasRow2)
    : !isMusic &&
      activeTab !== 'releases' &&
      activeTab !== 'offline_downloads' &&
      activeTab !== 'trash' &&
      layout.header_rows >= 2 &&
      (isVisibleAt('filters_chips', 'row2_left') ||
        isVisibleAt('period_select', 'row2_right') ||
        isVisibleAt('sort_select', 'row2_right') ||
        isVisibleAt('refresh_btn', 'row2_right'));

  const showRow3 =
    headerConfig.showRow3 ||
    headerConfig.widgets.some((w) => w.visible && w.placement === 'row3' && isWidgetRelevantForTab(w.id, activeTab));

  const extraFilterCount =
    (searchPeriod !== 'all' ? 1 : 0) +
    (searchType !== 'all' ? 1 : 0) +
    (searchGenre !== 'all' ? 1 : 0) +
    (onlyMine ? 1 : 0) +
    (isSearchTab && isVisibleAt('filters_chips', 'row1_right')
      ? (qualityFilter !== 'Все' ? 1 : 0) +
        (searchTracker !== 'all' ? 1 : 0) +
        (searchPreset === 'music' && musicSourceFilter !== 'all' ? 1 : 0) +
        (searchPreset === 'all_torrents' && downloadBackend !== 'rqbit' ? 1 : 0)
      : 0);

  const renderFiltersPopover = (alignRight: boolean) => (
    <div ref={filtersRef} style={{ position: 'relative' }}>
      <button
        type="button"
        className={`argus-btn xs${filtersOpen || extraFilterCount > 0 ? ' accent' : ''}`}
        style={{ height: 26 }}
        onClick={() => setFiltersOpen((v) => !v)}
        title="Фильтры поиска"
      >
        <ArgusIcon name="filter" size={11} />
        <span>Фильтры{extraFilterCount > 0 ? ` (${extraFilterCount})` : ''}</span>
        <ArgusIcon name="chevron-down" size={11} />
      </button>
      {filtersOpen && (
        <div
          className="vt-ctx-menu"
          style={{
            position: 'absolute',
            ...(alignRight ? { right: 0 } : { left: 0 }),
            top: 'calc(100% + 4px)',
            minWidth: 244,
            maxWidth: 'calc(100vw - 24px)',
            padding: 9,
            display: 'flex',
            flexDirection: 'column',
            gap: 7,
            zIndex: 60,
          }}
        >
          {isSearchTab && searchPreset === 'music' && onMusicSourceFilterChange && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Тип и формат</span>
              <MusicSubFiltersSeg
                musicSourceFilter={musicSourceFilter}
                onMusicSourceFilterChange={onMusicSourceFilterChange}
                qualityFilter={qualityFilter}
                onQualityFilterChange={onQualityFilterChange}
              />
            </div>
          )}
          {isSearchTab && searchPreset === 'movies' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Качество</span>
              <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                <UiSelect
                  compact
                  value={qualityFilter}
                  onChange={onQualityFilterChange}
                  options={[
                    { value: 'Все', label: 'Все' },
                    { value: '2160p', label: '2160p (4K)' },
                    { value: '1080p', label: '1080p' },
                    { value: 'Офлайн', label: 'Офлайн' },
                  ]}
                />
                <button
                  type="button"
                  className={`argus-btn xs${qualityFilter === '2160p' ? ' accent' : ''}`}
                  onClick={() => onQualityFilterChange(qualityFilter === '2160p' ? 'Все' : '2160p')}
                >
                  4K HDR
                </button>
              </div>
            </div>
          )}
          {isSearchTab && searchPreset === 'all_torrents' && onDownloadBackendChange && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Движок загрузки</span>
              <UiSelect
                compact
                value={downloadBackend}
                onChange={(v) => onDownloadBackendChange(v as DownloadBackendKind)}
                options={[
                  { value: 'rqbit', label: 'librqbit (встроен.)' },
                  { value: 'matrix', label: 'MatriX' },
                ]}
              />
            </div>
          )}
          {isSearchTab && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Источник / Трекер</span>
              <UiSelect
                compact
                value={searchTracker}
                onChange={setSearchTracker}
                options={
                  searchPreset === 'music'
                    ? [
                        { value: 'all', label: 'Все источники' },
                        { value: 'hitmotop', label: 'Hitmotop' },
                        { value: 'audius', label: 'Audius' },
                        { value: 'archive', label: 'Archive' },
                        { value: 'rutor', label: 'RuTor' },
                        { value: 'rutracker', label: 'RuTracker' },
                      ]
                    : [
                        { value: 'all', label: 'Все трекеры' },
                        { value: 'rutor', label: 'RuTor' },
                        { value: 'rutracker', label: 'RuTracker' },
                        { value: 'jacred', label: 'JacRed' },
                      ]
                }
              />
            </div>
          )}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Период</span>
            <UiSelect compact value={searchPeriod} onChange={setSearchPeriod} options={[{ value: 'all', label: 'Все' }, { value: 'week', label: 'Неделя' }, { value: 'month', label: 'Месяц' }, { value: 'year', label: 'Год' }]} />
          </div>
          {searchPreset !== 'music' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Тип</span>
              <UiSelect compact value={searchType} onChange={setSearchType} options={[{ value: 'all', label: 'Все типы' }, { value: 'movie', label: 'Фильмы' }, { value: 'series', label: 'Сериалы' }, { value: 'anime', label: 'Аниме' }]} />
            </div>
          )}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Жанр (по словам)</span>
            <UiSelect compact value={searchGenre} onChange={setSearchGenre} options={[{ value: 'all', label: 'Все жанры' }, { value: 'action', label: 'Боевик' }, { value: 'scifi', label: 'Фантастика' }, { value: 'drama', label: 'Драма' }]} />
          </div>
          <button
            type="button"
            className="vt-ctx-item"
            onClick={() => (onToggleOnlyMine ? onToggleOnlyMine() : onToast('Фильтр «Мой»'))}
          >
            <ArgusIcon name={onlyMine ? 'check-square' : 'square'} size={13} />
            <span>Только из «Мой»</span>
          </button>
          <button
            type="button"
            className="vt-ctx-item"
            onClick={() => {
              onQualityFilterChange('Все');
              setSearchTracker('all');
              onMusicSourceFilterChange?.('all');
              setSearchPeriod('all');
              setSearchType('all');
              setSearchGenre('all');
              if (onlyMine && onToggleOnlyMine) onToggleOnlyMine();
              setFiltersOpen(false);
            }}
          >
            <ArgusIcon name="x" size={13} />
            <span>Сбросить фильтры</span>
          </button>
        </div>
      )}
    </div>
  );

  const renderWidget = (id: string, inMore = false) => {
    const label = HEADER_WIDGET_CATALOG.find((s) => s.id === id)?.label || id;
    if (inMore) {
      return (
        <button
          key={id}
          type="button"
          className="vt-ctx-item"
          onClick={() => {
            setMoreOpen(false);
            if (id === 'browser_btn') onOpenRutrackerAuth();
            else if (id === 'vpn_quick') onToggleVpn();
            else if (id === 'inspector_toggle') onToggleInspector();
            else if (id === 'refresh_btn') onRefresh();
            else if (id === 'sources_btn') {
              if (onOpenSearchSettings) onOpenSearchSettings();
              else onToast('Источники: RuTor · RuTracker · JacRed');
            } else if (id === 'import_export') {
              if (onOpenImportExport) onOpenImportExport();
              else onToast('Импорт / Экспорт плейлистов');
            } else onToast(label);
          }}
        >
          <ArgusIcon
            name={
              id === 'browser_btn' ? 'globe'
                : id === 'vpn_quick' ? 'shield'
                  : id === 'sources_btn' ? 'database'
                    : id === 'import_export' ? 'download'
                      : 'sliders'
            }
            size={13}
          />
          {label}
        </button>
      );
    }

    switch (id) {
      case 'primary_cta': {
        const trimmedQ = searchQuery.trim();
        const ctaLabel = isMagnet
          ? '+ Добавить'
          : searchBusy
            ? 'Поиск…'
            : trimmedQ && activeTab === 'releases'
              ? 'Найти фильм'
              : trimmedQ && activeTab === 'offline_downloads'
                ? 'Найти торрент'
                : trimmedQ && isMusic
                  ? 'Найти музыку'
                  : activeTab === 'releases'
                    ? '+ Magnet'
                    : activeTab === 'offline_downloads'
                      ? 'Раздавать все'
                      : 'Найти';
        return (
          <UiButton key={id} variant="primary" disabled={searchBusy} onClick={() => onPrimaryAction()}>
            {ctaLabel}
          </UiButton>
        );
      }
      case 'inspector_toggle':
        return (
          <UiButton key={id} onClick={onToggleInspector} title="Показать / скрыть правый инспектор">
            Обзор
          </UiButton>
        );
      case 'vpn_quick':
        return (
          <UiButton key={id} onClick={onToggleVpn} title="Переключить AmneziaWG">
            {telemetry.awg_mode === 'on' ? 'AWG Вкл' : telemetry.awg_mode === 'auto' ? 'AWG Авто' : 'AWG Выкл'}
          </UiButton>
        );
      case 'browser_btn':
        return (
          <UiButton key={id} onClick={onOpenRutrackerAuth} title="Открыть окно авторизации WebViewWindow">
            Встроенный браузер ✓
          </UiButton>
        );
      case 'sources_btn':
        return (
          <UiButton
            key={id}
            onClick={() => {
              if (onOpenSearchSettings) onOpenSearchSettings();
              else onToast('Источники: RuTor · RuTracker · JacRed (12 зеркал)');
            }}
            title="Открыть настройки источников и зеркал JacRed"
          >
            JacRed
          </UiButton>
        );
      case 'top_toggle':
        return onToggleTopMode ? (
          <TopPeriodToggle
            key={id}
            activePreset={searchPreset}
            isTopMode={isTopFeedMode}
            topPeriod={topPeriod}
            searchBusy={searchBusy}
            onToggleTopMode={onToggleTopMode}
            onTopPeriodChange={setTopPeriod}
          />
        ) : null;
      case 'filters_chips':
        if (isSearchTab) {
          return (
            <React.Fragment key={id}>
              <ActiveSearchFilterChips
                searchPreset={searchPreset}
                qualityFilter={qualityFilter}
                onQualityFilterChange={onQualityFilterChange}
                musicSourceFilter={musicSourceFilter}
                onMusicSourceFilterChange={onMusicSourceFilterChange ?? (() => undefined)}
                searchTracker={searchTracker}
                onSearchTrackerChange={setSearchTracker}
                downloadBackend={downloadBackend}
                onDownloadBackendChange={onDownloadBackendChange ?? (() => undefined)}
              />
              {renderFiltersPopover(true)}
            </React.Fragment>
          );
        }
        if (isMusic && waveFilters && onWaveFiltersChange && onResetWaveFilters) {
          const waveCount =
            (waveFilters.genre !== 'Все' ? 1 : 0) +
            (waveFilters.subgenre !== 'Любой' ? 1 : 0) +
            (waveFilters.language !== 'Любой' ? 1 : 0) +
            (waveFilters.vibe !== 'Любое' ? 1 : 0) +
            (waveFilters.familiarity !== 'Баланс' ? 1 : 0) +
            (qualityFilter !== 'Все' ? 1 : 0);
          return (
            <div key={id} ref={filtersRef} style={{ position: 'relative' }}>
              <button
                type="button"
                className={`argus-btn xs${filtersOpen || waveCount > 0 ? ' accent' : ''}`}
                style={{ height: 26 }}
                onClick={() => setFiltersOpen((v) => !v)}
                title="Фильтры Моей волны"
              >
                <ArgusIcon name="filter" size={11} />
                <span>Фильтры{waveCount > 0 ? ` (${waveCount})` : ''}</span>
                <ArgusIcon name="chevron-down" size={11} />
              </button>
              {filtersOpen && (
                <div
                  className="vt-ctx-menu"
                  style={{
                    position: 'absolute',
                    right: 0,
                    top: 'calc(100% + 4px)',
                    minWidth: 260,
                    maxWidth: 'calc(100vw - 24px)',
                    padding: 9,
                    zIndex: 65,
                  }}
                >
                  <MusicWaveFilterFields
                    filters={waveFilters}
                    qualityFilter={qualityFilter}
                    onQualityFilterChange={onQualityFilterChange}
                    onChange={onWaveFiltersChange}
                    onReset={onResetWaveFilters}
                  />
                </div>
              )}
            </div>
          );
        }
        return null;
      case 'refresh_btn':
        return (
          <button key={id} type="button" className="btn-icon" disabled={searchBusy} onClick={onRefresh} title="Обновить список">
            <ArgusIcon name="refresh" size={13} />
          </button>
        );
      case 'search_count':
        return !searchBusy && searchResultCount > 0 ? (
          <span key={id} className="tnum mono" style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
            {searchResultCount}
          </span>
        ) : null;
      default:
        return null;
    }
  };

  return (
    <>
      <UiSurface
        as="header"
        id="z3-header"
        className="z3-header"
        gridMode={gridMode}
        capsuleStyle={capStyle}
        editable={editMode}
        style={{ position: 'relative' }}
      >
        {showSearchSlot && (
          <DualSearchBar
            query={searchQuery}
            onQueryChange={onSearchChange}
            onSubmit={(override) => onPrimaryAction(override)}
            searchInputRef={searchInputRef}
            searchHistoryScope={`tab_${activeTab}`}
            searchPlaceholder={
              isMusic
                ? 'Поиск музыки по треку, исполнителю…'
                : activeTab === 'offline_downloads'
                  ? 'Поиск любых торрентов или вставьте magnet: / infohash…'
                  : activeTab === 'releases'
                    ? 'Поиск фильмов и сериалов (или вставьте magnet: / infohash)…'
                    : activeTab === 'history' || activeTab === 'favorites'
                      ? 'Найти фильм или трек по истории и избранному…'
                      : activeTab === 'trash'
                        ? 'Найти фильм или торрент в сети…'
                        : 'Поиск фильмов, торрентов, музыки…'
            }
            submitBusy={searchBusy}
            searchInnerRight={
              <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                {smartInputBadge && (
                  <UiBadge tone={smartInputBadge.tone}>{smartInputBadge.label}</UiBadge>
                )}
                {searchQueryOptions && onSearchQueryOptionsChange ? (
                <SearchOptionsPopover
                  query={searchQuery}
                  options={searchQueryOptions}
                  onChange={onSearchQueryOptionsChange}
                  onApply={(next) => {
                    onSearchQueryOptionsChange(next);
                    onApplySearchOptions?.(next);
                  }}
                  preset={isMusic ? 'music' : activeTab === 'offline_downloads' ? 'all_torrents' : searchPreset}
                  extraFiltersCount={extraFilterCount}
                  extraFiltersContent={
                    !isSearchTab ? (
                      <>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                          <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Качество</span>
                          <UiSelect
                            compact
                            value={qualityFilter}
                            onChange={onQualityFilterChange}
                            options={[
                              { value: 'Все', label: 'Все' },
                              { value: '2160p', label: '2160p (4K)' },
                              { value: '1080p', label: '1080p' },
                              { value: 'Офлайн', label: 'Офлайн' },
                            ]}
                          />
                        </div>
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                          <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Трекер</span>
                          <UiSelect
                            compact
                            value={searchTracker}
                            onChange={setSearchTracker}
                            options={[
                              { value: 'all', label: 'Все трекеры' },
                              { value: 'rutor', label: 'RuTor' },
                              { value: 'rutracker', label: 'RuTracker' },
                              { value: 'jacred', label: 'JacRed' },
                            ]}
                          />
                        </div>
                        <button
                          type="button"
                          className="vt-ctx-item"
                          onClick={() => (onToggleOnlyMine ? onToggleOnlyMine() : onToast('Фильтр «Мой»'))}
                        >
                          <ArgusIcon name={onlyMine ? 'check-square' : 'square'} size={13} />
                          <span>Только из «Мой»</span>
                        </button>
                      </>
                    ) : undefined
                  }
                />
              ) : undefined}
              </div>
            }
            submitLabel={
              isMagnet
                ? '+ Добавить'
                : searchQuery.trim()
                  ? activeTab === 'releases'
                    ? 'Найти'
                    : activeTab === 'offline_downloads'
                      ? 'Найти'
                      : isMusic
                        ? 'Найти'
                        : 'Найти'
                  : activeTab === 'releases'
                    ? '+ Magnet'
                    : activeTab === 'offline_downloads'
                      ? 'Раздавать'
                      : 'Найти'
            }
            tableFilter={tableFilter}
            onTableFilterChange={onTableFilterChange}
            tableFilterPlaceholder={tableFilterPlaceholder || 'Фильтр таблицы…'}
            tableFilterHistoryScope={`filter_${activeTab}`}
            rightControls={
              <>
                <button
                  type="button"
                  className="btn-icon gear-btn"
                  onClick={onOpenHeaderModal}
                  title="Настройки панели поиска и команд в Настройках"
                >
                  <ArgusIcon name="gear" size={14} />
                </button>
                {onHideCenterSlot && (
                  <button
                    type="button"
                    className="slot-hide-btn"
                    onClick={() => onHideCenterSlot('search')}
                    title="Скрыть панель поиска на этой вкладке"
                  >
                    Скрыть
                  </button>
                )}
              </>
            }
          />
        )}

        {belowSearchSlot}

        {showQuick1Slot && (
        <div ref={headerRef as React.RefObject<HTMLDivElement>} className="z3-row">
          <div className="z3-slot">
            {headerConfig.widgets
              .filter((w) => w.visible && w.placement === 'row1_left' && isWidgetRelevantForTab(w.id, activeTab))
              .sort((a, b) => a.order - b.order)
              .map((w) => {
                if (w.id === 'mode_switch' && isMusic) {
                  return (
                    <div key={w.id} style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
                      <div className="seg-row" style={{ width: 'auto' }}>
                        {[
                          { id: 'my_wave' as TabId, lbl: headerConfig.preset === 'compact' ? 'Волна' : 'Моя волна' },
                          { id: 'my_tracks' as TabId, lbl: headerConfig.preset === 'compact' ? `Треки (${musicTracksCount})` : `Мои треки (${musicTracksCount})` },
                          { id: 'queue' as TabId, lbl: `Очередь (${musicQueueCount})` },
                          { id: 'music_playlists' as TabId, lbl: 'Плейлисты' },
                        ].map((st) => (
                          <button
                            key={st.id}
                            type="button"
                            className={`seg-btn${activeTab === st.id ? ' active' : ''}`}
                            style={{ padding: '0 7px', whiteSpace: 'nowrap' }}
                            onClick={() => onSelectTab(st.id)}
                          >
                            {st.lbl}
                          </button>
                        ))}
                      </div>
                      {headerConfig.preset !== 'compact' && (
                        <div ref={musicActRef} style={{ position: 'relative' }}>
                          <button
                            type="button"
                            className={`argus-btn xs${musicActOpen ? ' accent' : ''}`}
                            onClick={() => setMusicActOpen((v) => !v)}
                          >
                            <span>Действия</span>
                            <ArgusIcon name="chevron-down" size={11} />
                          </button>
                          {musicActOpen && (
                            <div className="vt-ctx-menu" style={{ position: 'absolute', left: 0, top: 'calc(100% + 4px)', minWidth: 204, zIndex: 50 }}>
                              <button type="button" className="vt-ctx-item" onClick={() => { setTopSource('chart'); setMusicActOpen(false); }}>
                                <ArgusIcon name={topSource === 'chart' ? 'check' : 'music'} size={13} /> Источник: Чарт
                              </button>
                              <button type="button" className="vt-ctx-item" onClick={() => { setTopSource('trackers'); setMusicActOpen(false); }}>
                                <ArgusIcon name={topSource === 'trackers' ? 'check' : 'layers'} size={13} /> Источник: Трекеры
                              </button>
                              <div className="vt-ctx-sep" />
                              <button type="button" className="vt-ctx-item" onClick={() => { onRefresh(); setMusicActOpen(false); }}>
                                <ArgusIcon name="refresh" size={13} /> Обновить чарт
                              </button>
                              <button type="button" className="vt-ctx-item" onClick={() => { if (onOpenMusicFolder) onOpenMusicFolder(); setMusicActOpen(false); }}>
                                <ArgusIcon name="folder" size={13} /> Папка музыки
                              </button>
                              <button type="button" className="vt-ctx-item" onClick={() => { if (onSeedAllMusic) onSeedAllMusic(); setMusicActOpen(false); }}>
                                <ArgusIcon name="arrow-up" size={13} /> Раздавать все
                              </button>
                              {onOpenMusicSettings && (
                                <>
                                  <div className="vt-ctx-sep" />
                                  <button type="button" className="vt-ctx-item" onClick={() => { onOpenMusicSettings(); setMusicActOpen(false); }}>
                                    <ArgusIcon name="settings" size={13} /> Настройки музыки
                                  </button>
                                </>
                              )}
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  );
                }
                if (w.id === 'engine_disk_eco' && activeTab === 'offline_downloads') {
                  return (
                    <UiSelect
                      key={w.id}
                      compact
                      value={downloadBackend}
                      onChange={(v) => {
                        const next = v as DownloadBackendKind;
                        if (onDownloadBackendChange) onDownloadBackendChange(next);
                        else onToast(`Движок загрузок: ${next}`);
                      }}
                      options={[
                        { value: 'rqbit', label: 'librqbit (встроен.)' },
                        { value: 'matrix', label: 'MatriX' },
                      ]}
                    />
                  );
                }
                if (w.id === 'mode_switch' && activeTab === 'history') {
                  return (
                    <div key={w.id} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <UiBadge tone="default">Общая история ({historyCount})</UiBadge>
                      <UiButton
                        size="xs"
                        disabled={historyCount === 0}
                        onClick={() => {
                          if (onClearHistory) onClearHistory();
                          else onToast('История просмотров очищена');
                        }}
                      >
                        Очистить историю
                      </UiButton>
                    </div>
                  );
                }
                if (w.id === 'mode_switch' && activeTab === 'trash') {
                  return (
                    <div key={w.id} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <UiBadge tone={trashCount > 0 ? 'amber' : 'default'}>
                        Корзина ({trashCount})
                      </UiBadge>
                      <UiButton size="xs" disabled={trashCount === 0} onClick={() => onRestoreAllTrash?.()}>
                        Восстановить все
                      </UiButton>
                      <UiButton size="xs" disabled={trashCount === 0} onClick={() => onEmptyTrash?.()}>
                        Очистить корзину
                      </UiButton>
                    </div>
                  );
                }
                if (w.id === 'search_presets' && isSearchTab && onSelectSearchPreset) {
                  return (
                    <SearchPresetsSeg
                      key={w.id}
                      activePreset={searchPreset}
                      searchBusy={searchBusy}
                      onSelectPreset={onSelectSearchPreset}
                    />
                  );
                }
                if (w.id === 'playlist_chip' && activeTab === 'releases') {
                  return (
                    <UiSelect
                      key={w.id}
                      compact
                      value={releasePlaylist}
                      onChange={(v) => {
                        if (onReleasePlaylistChange) onReleasePlaylistChange(v);
                        else onToast(`Фильтр плейлиста: ${v}`);
                      }}
                      options={[
                        { value: 'Все', label: 'Все плейлисты' },
                        ...(playlists && playlists.length > 0
                          ? playlists.map((p) => ({ value: p.name, label: p.name }))
                          : [
                              { value: '★ Избранное', label: '★ Избранное' },
                              { value: 'Мой', label: 'Мой' },
                              { value: 'Общее', label: 'Общее' },
                            ]),
                      ]}
                    />
                  );
                }
                return null;
              })}
          </div>

          <div className="z3-slot">
            {rightShown.filter((id) => id !== 'primary_cta').map((id) => renderWidget(id, false))}
            {moreIds.length > 0 && (
              <div ref={moreRef} style={{ position: 'relative' }}>
                <UiButton onClick={() => setMoreOpen((v) => !v)}>
                  Ещё <ArgusIcon name="chevron-down" size={12} />
                </UiButton>
                {moreOpen && (
                  <div className="vt-ctx-menu" style={{ position: 'absolute', right: 0, top: 'calc(100% + 4px)', minWidth: 204, zIndex: 65 }}>
                    {isMusic && headerConfig.preset === 'compact' && (
                      <>
                        <button type="button" className="vt-ctx-item" onClick={() => { if (onOpenMusicFolder) onOpenMusicFolder(); setMoreOpen(false); }}>
                          <ArgusIcon name="folder" size={13} /> Папка музыки
                        </button>
                        <button type="button" className="vt-ctx-item" onClick={() => { if (onSeedAllMusic) onSeedAllMusic(); setMoreOpen(false); }}>
                          <ArgusIcon name="arrow-up" size={13} /> Раздавать все
                        </button>
                        {onOpenMusicSettings && (
                          <button type="button" className="vt-ctx-item" onClick={() => { onOpenMusicSettings(); setMoreOpen(false); }}>
                            <ArgusIcon name="settings" size={13} /> Настройки музыки
                          </button>
                        )}
                        <div className="vt-ctx-sep" />
                      </>
                    )}
                    {moreIds.map((id) => renderWidget(id, true))}
                    <div className="vt-ctx-sep" />
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setMoreOpen(false);
                        onOpenHeaderModal();
                      }}
                    >
                      <ArgusIcon name="gear" size={13} />
                      Настроить шапку…
                    </button>
                  </div>
                )}
              </div>
            )}
            <button
              type="button"
              className="btn-icon gear-btn"
              onClick={onOpenHeaderModal}
              title={`Настройки Единой шапки (${HEADER_WIDGET_CATALOG.length} виджетов)`}
            >
              <ArgusIcon name="gear" size={14} />
            </button>
            {onHideCenterSlot && (
              <button
                type="button"
                className="slot-hide-btn"
                onClick={() => onHideCenterSlot('quick_1')}
                title="Скрыть быстрые команды 1 на этой вкладке"
              >
                Скрыть
              </button>
            )}
          </div>
        </div>
        )}

        {showQuick2Slot && showRow2 && (
          <div className="z3-row r2">
            <div className="z3-slot" style={{ gap: 5 }}>
              {isSearchTab ? (
                <>
                  {isVisibleAt('music_subfilters', 'row2_left') && searchPreset === 'music' && onMusicSourceFilterChange && (
                    <MusicSubFiltersSeg
                      musicSourceFilter={musicSourceFilter}
                      onMusicSourceFilterChange={onMusicSourceFilterChange}
                      qualityFilter={qualityFilter}
                      onQualityFilterChange={onQualityFilterChange}
                    />
                  )}
                  {isVisibleAt('hdr_chip', 'row2_left') && searchPreset === 'movies' && (
                    <button
                      type="button"
                      className={`argus-btn xs${qualityFilter === '2160p' ? ' accent' : ''}`}
                      onClick={() => onQualityFilterChange(qualityFilter === '2160p' ? 'Все' : '2160p')}
                    >
                      4K HDR
                    </button>
                  )}
                  {isVisibleAt('filters_chips', 'row2_left') && (
                    <>
                      {searchPreset === 'movies' && (
                        <UiSelect
                          compact
                          value={qualityFilter}
                          onChange={onQualityFilterChange}
                          options={[
                            { value: 'Все', label: 'Качество: Все' },
                            { value: '2160p', label: '2160p (4K)' },
                            { value: '1080p', label: '1080p' },
                            { value: 'Офлайн', label: 'Офлайн' },
                          ]}
                        />
                      )}
                      {searchPreset === 'all_torrents' && onDownloadBackendChange && (
                        <UiSelect
                          compact
                          value={downloadBackend}
                          onChange={(v) => onDownloadBackendChange(v as DownloadBackendKind)}
                          options={[
                            { value: 'rqbit', label: 'Движок: librqbit' },
                            { value: 'matrix', label: 'Движок: MatriX' },
                          ]}
                        />
                      )}
                      <UiSelect
                        compact
                        value={searchTracker}
                        onChange={setSearchTracker}
                        options={
                          searchPreset === 'music'
                            ? [
                                { value: 'all', label: 'Источник: Все' },
                                { value: 'hitmotop', label: 'Hitmotop' },
                                { value: 'audius', label: 'Audius' },
                                { value: 'archive', label: 'Archive' },
                                { value: 'rutor', label: 'RuTor' },
                                { value: 'rutracker', label: 'RuTracker' },
                              ]
                            : [
                                { value: 'all', label: 'Трекер: Все' },
                                { value: 'rutor', label: 'RuTor' },
                                { value: 'rutracker', label: 'RuTracker' },
                                { value: 'jacred', label: 'JacRed' },
                              ]
                        }
                      />
                      {renderFiltersPopover(false)}
                    </>
                  )}
                </>
              ) : isVisibleAt('filters_chips', 'row2_left') &&
                (isMusic ? (
                  <>
                    <UiButton size="xs" variant={topSource === 'chart' ? 'accent' : 'default'} onClick={() => setTopSource('chart')}>Чарт</UiButton>
                    <UiButton size="xs" variant={topSource === 'trackers' ? 'accent' : 'default'} onClick={() => setTopSource('trackers')}>Трекеры</UiButton>
                    <UiSelect compact value={topPeriod} onChange={setTopPeriod} options={[{ value: 'day', label: 'День' }, { value: 'week', label: 'Неделя' }, { value: 'month', label: 'Месяц' }]} />
                    {['Все', 'FLAC', 'Офлайн', 'Раздаются', 'Понравившиеся'].map((chip) => (
                      <button
                        key={chip}
                        type="button"
                        className={`argus-btn xs${qualityFilter === chip ? ' accent' : ''}`}
                        onClick={() => onQualityFilterChange(chip)}
                      >
                        {chip}
                      </button>
                    ))}
                  </>
                ) : (activeTab as string) === 'offline_downloads' ? (
                  <>
                    <UiSelect compact value={qualityFilter} onChange={onQualityFilterChange} options={[{ value: 'Все', label: 'Качество: Все' }, { value: '2160p', label: '2160p (4K)' }, { value: '1080p', label: '1080p' }, { value: 'FLAC', label: 'FLAC' }, { value: 'Офлайн', label: 'Офлайн' }]} />
                    <UiSelect compact value={searchSort} onChange={onSearchSortChange ?? (() => undefined)} options={[{ value: 'progress', label: 'Сорт.: Прогресс' }, { value: 'date', label: 'Новые' }, { value: 'size', label: 'Размер' }, { value: 'name', label: 'По названию' }]} />
                  </>
                ) : (
                  <>
                    <UiSelect compact value={qualityFilter} onChange={onQualityFilterChange} options={[{ value: 'Все', label: 'Качество: Все' }, { value: '2160p', label: '2160p (4K)' }, { value: '1080p', label: '1080p' }, { value: 'Офлайн', label: 'Офлайн' }]} />
                    <UiSelect compact value={searchTracker} onChange={setSearchTracker} options={[{ value: 'all', label: 'Трекер: Все' }, { value: 'rutor', label: 'RuTor' }, { value: 'rutracker', label: 'RuTracker' }, { value: 'jacred', label: 'JacRed' }]} />
                    <UiSelect
                      compact
                      value={
                        (activeTab === 'history' || activeTab === 'favorites') && searchSort === 'seeds'
                          ? 'date'
                          : searchSort
                      }
                      onChange={setSearchSort}
                      options={
                        activeTab === 'history' || activeTab === 'favorites'
                          ? [
                              { value: 'date', label: 'Сорт.: Дата' },
                              { value: 'size', label: 'Размер' },
                              { value: 'kp', label: 'Рейтинг КП' },
                              { value: 'name', label: 'По названию' },
                            ]
                          : [
                              { value: 'seeds', label: 'Сорт.: Сиды' },
                              { value: 'date', label: 'Новые' },
                              { value: 'size', label: 'Размер' },
                              { value: 'kp', label: 'Рейтинг КП' },
                              { value: 'name', label: 'По названию' },
                            ]
                      }
                    />
                    <div ref={filtersRef} style={{ position: 'relative' }}>
                      {(() => {
                        const activeExtra =
                          (searchPeriod !== 'all' ? 1 : 0) +
                          (searchType !== 'all' ? 1 : 0) +
                          (searchGenre !== 'all' ? 1 : 0) +
                          (onlyMine ? 1 : 0);
                        return (
                          <button
                            type="button"
                            className={`argus-btn xs${filtersOpen || activeExtra > 0 ? ' accent' : ''}`}
                            onClick={() => setFiltersOpen((v) => !v)}
                          >
                            <ArgusIcon name="filter" size={11} />
                            <span>Фильтры{activeExtra > 0 ? ` (${activeExtra})` : ''}</span>
                            <ArgusIcon name="chevron-down" size={11} />
                          </button>
                        );
                      })()}
                      {filtersOpen && (
                        <div
                          className="vt-ctx-menu"
                          style={{
                            position: 'absolute',
                            left: 0,
                            top: 'calc(100% + 4px)',
                            minWidth: 224,
                            padding: 9,
                            display: 'flex',
                            flexDirection: 'column',
                            gap: 7,
                            zIndex: 60,
                          }}
                        >
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                            <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Период</span>
                            <UiSelect compact value={searchPeriod} onChange={setSearchPeriod} options={[{ value: 'all', label: 'Все' }, { value: 'week', label: 'Неделя' }, { value: 'month', label: 'Месяц' }, { value: 'year', label: 'Год' }]} />
                          </div>
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                            <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Тип</span>
                            <UiSelect compact value={searchType} onChange={setSearchType} options={[{ value: 'all', label: 'Все типы' }, { value: 'movie', label: 'Фильмы' }, { value: 'series', label: 'Сериалы' }, { value: 'anime', label: 'Аниме' }]} />
                          </div>
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                            <span style={{ fontSize: 10.2, color: 'var(--text-dim)' }}>Жанр (по словам)</span>
                            <UiSelect compact value={searchGenre} onChange={setSearchGenre} options={[{ value: 'all', label: 'Все жанры' }, { value: 'action', label: 'Боевик' }, { value: 'scifi', label: 'Фантастика' }, { value: 'drama', label: 'Драма' }]} />
                          </div>
                          <button
                            type="button"
                            className="vt-ctx-item"
                            onClick={() => (onToggleOnlyMine ? onToggleOnlyMine() : onToast('Фильтр «Мой»'))}
                          >
                            <ArgusIcon name={onlyMine ? 'check-square' : 'square'} size={13} />
                            <span>Только из «Мой»</span>
                          </button>
                          <button
                            type="button"
                            className="vt-ctx-item"
                            onClick={() => {
                              setSearchPeriod('all');
                              setSearchType('all');
                              setSearchGenre('all');
                              if (onlyMine && onToggleOnlyMine) onToggleOnlyMine();
                              setFiltersOpen(false);
                            }}
                          >
                            <ArgusIcon name="x" size={13} />
                            <span>Сбросить доп. фильтры</span>
                          </button>
                        </div>
                      )}
                    </div>
                  </>
                ))}
            </div>
            <div className="z3-slot z3-speed-slot">
              {isSearchTab && isVisibleAt('sort_select', 'row2_right') && (
                <UiSelect
                  compact
                  value={searchSort}
                  onChange={setSearchSort}
                  options={[
                    { value: 'seeds', label: 'Сорт.: Сиды' },
                    { value: 'date', label: 'Новые' },
                    { value: 'size', label: 'Размер' },
                    { value: 'kp', label: 'Рейтинг КП' },
                    { value: 'name', label: 'По названию' },
                  ]}
                />
              )}
              {isSearchTab && isVisibleAt('search_count', 'row2_right') && !searchBusy && searchResultCount > 0 && (
                <span className="tnum mono" style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
                  {searchResultCount}
                </span>
              )}
              {!isSearchTab && !hideSpeedInRow2 && activeTab !== 'history' && activeTab !== 'favorites' && (
                <span className="tnum mono" style={{ fontSize: 10.8, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
                  ↓ {fmtSpeed(telemetry.dl_bps)} · ↑ {fmtSpeed(telemetry.ul_bps)} · {telemetry.ping_ms} мс
                </span>
              )}
              {isVisibleAt('refresh_btn', 'row2_right') && (
                <button type="button" className="btn-icon" disabled={searchBusy} onClick={onRefresh} title="Обновить список">
                  <ArgusIcon name="refresh" size={13} />
                </button>
              )}
              {onHideCenterSlot && (
                <button
                  type="button"
                  className="slot-hide-btn"
                  onClick={() => onHideCenterSlot('quick_2')}
                  title="Скрыть вторую панель быстрых команд на этой вкладке"
                >
                  Скрыть
                </button>
              )}
            </div>
          </div>
        )}

        {showQuick2Slot && showRow3 && (
          <div className="z3-row3">
            <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>Быстрые команды:</span>
            <button
              type="button"
              className="argus-btn xs"
              onClick={() => {
                onQualityFilterChange(qualityFilter === '2160p' ? 'Все' : '2160p');
                onToast(qualityFilter === '2160p' ? 'Фильтр качества сброшен' : 'Показаны релизы 4K / 2160p');
              }}
            >
              Только 4K HDR
            </button>
            <button
              type="button"
              className="argus-btn xs"
              onClick={() => {
                if (onOpenSearchSettings) onOpenSearchSettings();
                else onToast('Проверено 12 зеркал JacRed');
              }}
            >
              Проверить зеркала
            </button>
            <button type="button" className="argus-btn xs" onClick={onOpenHeaderModal}>Настроить виджеты</button>
          </div>
        )}
      </UiSurface>
    </>
  );
};
