import React, { useEffect, useMemo, useRef, useState } from 'react';
import { isMusicTab } from '../data/argusCatalog';
import {
  HEADER_WIDGET_CATALOG,
  isWidgetRelevantForTab,
  splitRow1RightOverflow,
} from '../data/headerRegistry';
import type { DesignConfig, LayoutConfig, LiveTelemetry, TabId, ZoneId } from '../types/argus';
import type { HeaderConfig } from '../types/tableV2';
import { ArgusIcon } from './ArgusIcon';
import { UiBadge } from './primitives/UiBadge';
import { UiButton, UiSelect } from './primitives/UiControl';
import { UiSurface } from './primitives/UiSurface';

interface UnifiedHeaderProps {
  activeTab: TabId;
  onSelectTab: (tab: TabId) => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  design: DesignConfig;
  layout: LayoutConfig;
  headerConfig: HeaderConfig;
  telemetry: LiveTelemetry;
  onOpenHeaderModal: () => void;
  onOpenZoneModal: (zone: ZoneId) => void;
  onToggleInspector: () => void;
  onPrimaryAction: () => void;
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
  editMode: boolean;
  onToast: (msg: string) => void;
}

function fmtSpeed(bps: number): string {
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} MB/s`;
  if (bps >= 1_000) return `${Math.round(bps / 1_000)} KB/s`;
  return `${bps} B/s`;
}

export const UnifiedHeader: React.FC<UnifiedHeaderProps> = ({
  activeTab,
  onSelectTab,
  searchQuery,
  onSearchChange,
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
  editMode,
  onToast,
}) => {
  const headerRef = useRef<HTMLElement | null>(null);
  const moreRef = useRef<HTMLDivElement | null>(null);
  const [headerW, setHeaderW] = useState(1100);
  const [moreOpen, setMoreOpen] = useState(false);
  const [searchPeriod, setSearchPeriod] = useState('month');
  const [searchTypeLocal, setSearchTypeLocal] = useState('all');
  const [searchTrackerLocal, setSearchTrackerLocal] = useState('all');
  const [searchGenre, setSearchGenre] = useState('all');
  const [searchSortLocal, setSearchSortLocal] = useState('seeds');
  const searchType = searchTypeProp ?? searchTypeLocal;
  const setSearchType = onSearchTypeChange ?? setSearchTypeLocal;
  const searchTracker = searchTrackerProp ?? searchTrackerLocal;
  const setSearchTracker = onSearchTrackerChange ?? setSearchTrackerLocal;
  const searchSort = searchSortProp ?? searchSortLocal;
  const setSearchSort = onSearchSortChange ?? setSearchSortLocal;
  const [topSource, setTopSource] = useState<'chart' | 'trackers'>('chart');
  const [topPeriod, setTopPeriod] = useState('week');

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
    if (!moreOpen) return;
    const onDown = (e: MouseEvent) => {
      if (moreRef.current && !moreRef.current.contains(e.target as Node)) setMoreOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [moreOpen]);

  const { shown: rightShown, more: moreIds } = useMemo(
    () => splitRow1RightOverflow(headerConfig, activeTab, headerW),
    [headerConfig, activeTab, headerW]
  );

  if (!layout.zones.header.visible) return null;
  const isMusic = isMusicTab(activeTab);
  const isMagnet = /^magnet:\?|^[0-9a-f]{40}$/i.test(searchQuery.trim());
  const gridMode = layout.zones.header.grid === 'inherit' ? design.grid.mode : layout.zones.header.grid;
  const capStyle = layout.zones.header.capsules === 'inherit'
    ? design.capsules.enabled ? design.capsules.style : 'off'
    : layout.zones.header.capsules;

  const isVisibleAt = (id: string, placement: string) =>
    headerConfig.widgets.some(
      (w) => w.id === id && w.visible && w.placement === placement && isWidgetRelevantForTab(id, activeTab)
    );

  const showRow2 =
    layout.header_rows >= 2 &&
    (isVisibleAt('filters_chips', 'row2_left') ||
      isVisibleAt('period_select', 'row2_right') ||
      isVisibleAt('sort_select', 'row2_right') ||
      isVisibleAt('refresh_btn', 'row2_right'));

  const showRow3 = layout.header_rows >= 3 || headerConfig.showRow3;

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
            else onToast(label);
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
      case 'primary_cta':
        return (
          <UiButton key={id} variant="primary" onClick={onPrimaryAction}>
            {isMagnet
              ? '+ Добавить'
              : activeTab === 'releases'
                ? '+ Magnet'
                : activeTab === 'offline_downloads'
                  ? 'Раздавать все'
                  : 'Найти'}
          </UiButton>
        );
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
          <UiButton key={id} onClick={() => onToast('Источники: RuTor · RuTracker · JacRed (12 зеркал)')}>
            JacRed
          </UiButton>
        );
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
        <div ref={headerRef as React.RefObject<HTMLDivElement>} className="z3-row">
          <div className="z3-slot">
            {isVisibleAt('mode_switch', 'row1_left') && isMusic && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
                <div className="seg-row" style={{ width: 'auto' }}>
                  {[
                    { id: 'my_wave' as TabId, lbl: 'Моя волна' },
                    { id: 'top' as TabId, lbl: 'Топ' },
                    { id: 'search' as TabId, lbl: 'Поиск' },
                    { id: 'my_tracks' as TabId, lbl: 'Мои треки (12)' },
                    { id: 'queue' as TabId, lbl: 'Очередь (18)' },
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
                <UiButton size="xs" onClick={() => onToast('Папка музыки открыта')}>Папка музыки</UiButton>
                <UiButton size="xs" onClick={() => onToast('↑ Запущена раздача всех сохранённых треков')}>↑ Раздавать все</UiButton>
              </div>
            )}

            {isVisibleAt('engine_disk_eco', 'row1_left') && activeTab === 'offline_downloads' && (
              <>
                <UiSelect
                  compact
                  value="librqbit"
                  onChange={() => undefined}
                  options={[
                    { value: 'librqbit', label: 'librqbit (встроен.)' },
                    { value: 'aria2c', label: 'aria2c' },
                    { value: 'matrix', label: 'MatriX' },
                  ]}
                />
                <span className="tnum" style={{ fontSize: 11, color: 'var(--emerald)', whiteSpace: 'nowrap' }}>
                  {telemetry.free_disk_gb.toFixed(1)} GB
                </span>
              </>
            )}

            {isVisibleAt('mode_switch', 'row1_left') && (activeTab === 'history' || activeTab === 'favorites') && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <div className="seg-row" style={{ width: 'auto' }}>
                  <button
                    type="button"
                    className={`seg-btn${activeTab === 'history' ? ' active' : ''}`}
                    style={{ padding: '0 10px' }}
                    onClick={() => onSelectTab('history')}
                  >
                    Вся история (24)
                  </button>
                  <button
                    type="button"
                    className={`seg-btn${activeTab === 'favorites' ? ' active' : ''}`}
                    style={{ padding: '0 10px' }}
                    onClick={() => onSelectTab('favorites')}
                  >
                    Избранное ★ (9)
                  </button>
                </div>
                <UiButton size="xs" onClick={() => onToast('История просмотров очищена (доступна отмена)')}>
                  Очистить историю
                </UiButton>
              </div>
            )}

            {isVisibleAt('mode_switch', 'row1_left') && !isMusic && activeTab !== 'offline_downloads' && activeTab !== 'history' && activeTab !== 'favorites' && activeTab !== 'releases' && (
              <div className="seg-row" style={{ width: 'auto' }}>
                <button
                  type="button"
                  className={`seg-btn${activeTab !== 'top' ? ' active' : ''}`}
                  style={{ padding: '0 10px' }}
                  onClick={() => onSelectTab('search_and_top')}
                >
                  Поиск
                </button>
                <button
                  type="button"
                  className={`seg-btn${activeTab === 'top' ? ' active' : ''}`}
                  style={{ padding: '0 10px' }}
                  onClick={() => onSelectTab('top')}
                >
                  Топ
                </button>
              </div>
            )}

            {isVisibleAt('playlist_chip', 'row1_left') && activeTab === 'releases' && (
              <UiSelect
                compact
                value="all"
                onChange={(v) => onToast(`Фильтр плейлиста: ${v}`)}
                options={[
                  { value: 'all', label: 'Все плейлисты' },
                  { value: 'mine', label: 'Мой' },
                  { value: 'shared', label: 'Общее' },
                ]}
              />
            )}
          </div>

          <div className="z3-center" style={{ flex: `0 1 ${headerConfig.searchWidthPx}px` }}>
            <div className="search-box">
              <span className="search-ico">
                <ArgusIcon name="search" size={14} />
              </span>
              <input
                ref={searchInputRef}
                type="text"
                className="argus-inp"
                value={searchQuery}
                onChange={(e) => onSearchChange(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    onPrimaryAction();
                  }
                }}
                placeholder={
                  activeTab === 'releases' || activeTab === 'offline_downloads'
                    ? 'Поиск или вставьте magnet: / infohash…'
                    : 'Поиск фильмов, музыки, трекера…'
                }
              />
              {searchQuery ? (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ position: 'absolute', right: 4, width: 20, height: 20 }}
                  onClick={() => onSearchChange('')}
                  title="Очистить"
                >
                  <ArgusIcon name="x" size={12} />
                </button>
              ) : (
                <span className="search-kbd mono">Ctrl+F</span>
              )}
            </div>
          </div>

          <div className="z3-slot">
            {rightShown.map((id) => renderWidget(id, false))}
            {moreIds.length > 0 && (
              <div ref={moreRef} style={{ position: 'relative' }}>
                <UiButton onClick={() => setMoreOpen((v) => !v)}>
                  Ещё <ArgusIcon name="chevron-down" size={12} />
                </UiButton>
                {moreOpen && (
                  <div className="vt-ctx-menu" style={{ position: 'absolute', right: 0, top: 'calc(100% + 4px)', minWidth: 196 }}>
                    {moreIds.map((id) => renderWidget(id, true))}
                  </div>
                )}
              </div>
            )}
            <button
              type="button"
              className="btn-icon gear-btn"
              onClick={onOpenHeaderModal}
              title="Настройки Единой шапки (15 виджетов)"
            >
              <ArgusIcon name="gear" size={14} />
            </button>
          </div>
        </div>

        {showRow2 && (
          <div className="z3-row r2">
            <div className="z3-slot" style={{ overflowX: 'auto', gap: 5 }}>
              {isVisibleAt('filters_chips', 'row2_left') &&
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
                ) : (
                  <>
                    <UiSelect compact value={searchPeriod} onChange={setSearchPeriod} options={[{ value: 'month', label: 'Период: Месяц' }, { value: 'week', label: 'Неделя' }, { value: 'year', label: 'Год' }, { value: 'all', label: 'За всё время' }]} />
                    <UiSelect compact value={qualityFilter} onChange={onQualityFilterChange} options={[{ value: 'Все', label: 'Все' }, { value: '2160p', label: '2160p (4K)' }, { value: '1080p', label: '1080p' }, { value: 'Офлайн', label: 'Офлайн' }]} />
                    <UiSelect compact value={searchType} onChange={setSearchType} options={[{ value: 'all', label: 'Все типы' }, { value: 'movie', label: 'Фильмы' }, { value: 'series', label: 'Сериалы' }, { value: 'anime', label: 'Аниме' }]} />
                    <UiSelect compact value={searchTracker} onChange={setSearchTracker} options={[{ value: 'all', label: 'Все трекеры' }, { value: 'rutor', label: 'RuTor' }, { value: 'rutracker', label: 'RuTracker' }, { value: 'jacred', label: 'JacRed' }]} />
                    <UiSelect compact value={searchGenre} onChange={setSearchGenre} options={[{ value: 'all', label: 'Все жанры' }, { value: 'action', label: 'Боевик' }, { value: 'scifi', label: 'Фантастика' }, { value: 'drama', label: 'Драма' }]} />
                    <UiSelect compact value={searchSort} onChange={setSearchSort} options={[{ value: 'seeds', label: 'Сортировка: Сиды' }, { value: 'date', label: 'Новые' }, { value: 'size', label: 'Размер' }, { value: 'kp', label: 'Рейтинг КП' }]} />
                    <UiBadge tone="accent">— Мой</UiBadge>
                  </>
                ))}
            </div>
            <div className="z3-slot z3-speed-slot">
              <span className="tnum mono" style={{ fontSize: 10.8, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
                ↓ {fmtSpeed(telemetry.dl_bps)} · ↑ {fmtSpeed(telemetry.ul_bps)} · Ping {telemetry.ping_ms} ms
              </span>
              {isVisibleAt('refresh_btn', 'row2_right') && (
                <button type="button" className="btn-icon" onClick={onRefresh} title="Обновить список">
                  <ArgusIcon name="refresh" size={13} />
                </button>
              )}
            </div>
          </div>
        )}

        {showRow3 && (
          <div className="z3-row3">
            <span className="mono" style={{ fontSize: 10.2, color: 'var(--accent)' }}>Ряд 3</span>
            <span>Быстрые команды:</span>
            <button type="button" className="argus-btn xs" onClick={() => onToast('Автоподбор 4K HDR')}>Только 4K HDR</button>
            <button type="button" className="argus-btn xs" onClick={() => onToast('Проверено 12 зеркал JacRed')}>Проверить зеркала</button>
            <button type="button" className="argus-btn xs" onClick={onOpenHeaderModal}>Настроить виджеты</button>
          </div>
        )}
      </UiSurface>
    </>
  );
};
