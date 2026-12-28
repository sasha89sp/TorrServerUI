import React, { useEffect, useRef, useState } from 'react';
import { libregetBridge } from '../../api/libregetBridge';
import type { LibreGetAudioController } from '../../hooks/useLibreGetAudioPlayer';
import type { LibreGetWorkspaceController, QueueFilter } from '../../hooks/useLibreGetWorkspace';
import type { CenterSlotKey, DesignConfig, LayoutConfig, MediaRow } from '../../types/argus';
import type { LibreGetQualityPreset, LibreGetToolChoice } from '../../types/libreget';
import type { TableV2Config } from '../../types/tableV2';
import {
  clearSearchHistory,
  getSearchHistory,
  isSearchHistoryEnabled,
  removeSearchHistoryItem,
  SEARCH_HISTORY_EVENT,
} from '../../utils/searchHistoryStore';
import { ArgusIcon } from '../ArgusIcon';
import { UnifiedTableV2 } from '../table/UnifiedTableV2';
import type { LibreGetRightTab } from './LibreGetRightPanel';

const QUALITY_OPTIONS: { id: LibreGetQualityPreset; label: string }[] = [
  { id: 'best', label: 'Лучшее видео (MP4)' },
  { id: '2160p', label: '4K · 2160p' },
  { id: '1080p', label: 'Full HD · 1080p' },
  { id: '720p', label: 'HD · 720p' },
  { id: '480p', label: 'SD · 480p' },
  { id: 'audio_mp3', label: 'Аудио · MP3 320' },
  { id: 'audio_m4a', label: 'Аудио · M4A AAC' },
  { id: 'audio_opus', label: 'Аудио · Opus' },
  { id: 'gallery', label: 'Галерея (gallery-dl)' },
];

const AUDIO_PRESETS = [
  { label: 'Топ русские', query: 'русские хиты 2025 2026', cat: 'music' as const },
  { label: 'Топ зарубеж.', query: 'top global hits music', cat: 'music' as const },
  { label: 'Новинки РФ', query: 'новые русские песни', cat: 'music' as const },
  { label: 'Рок', query: 'русский рок лучшие', cat: 'music' as const },
  { label: 'Спорт', query: 'workout remix hits', cat: 'music' as const },
  { label: 'Lo-Fi', query: 'lofi chill beats', cat: 'music' as const },
  { label: 'Саундтреки', query: 'лучшие саундтреки из фильмов', cat: 'music' as const },
  { label: 'Подкасты', query: 'русские подкасты интервью', cat: 'all' as const },
];

const VIDEO_PRESETS = [
  { label: 'Все', cat: 'all' as const, query: '' },
  { label: 'Клипы', cat: 'clips' as const, query: 'русские клипы 4k' },
  { label: 'Фильмы', cat: 'movies' as const, query: 'новые фильмы трейлер' },
  { label: 'Трейлеры', cat: 'movies' as const, query: 'официальный трейлер 2026' },
  { label: 'Подкасты', cat: 'all' as const, query: 'русские подкасты интервью видео' },
];

interface LibreGetViewProps {
  ws: LibreGetWorkspaceController;
  audioPlayer: LibreGetAudioController;
  design: DesignConfig;
  layout: LayoutConfig;
  tableConfig: TableV2Config;
  selectedId: string | null;
  checkedIds: Set<string>;
  editMode: boolean;
  skeletonMode?: boolean;
  showSearchSlot?: boolean;
  showQuick1Slot?: boolean;
  showQuick2Slot?: boolean;
  searchInputRef?: React.RefObject<HTMLInputElement | null>;
  telemetryBar?: React.ReactNode;
  rightPanelOpen: boolean;
  onToggleRightPanel: () => void;
  onOpenRightTab: (tab: LibreGetRightTab) => void;
  onOpenLibreGetSettings: () => void;
  onHideCenterSlot: (slot: CenterSlotKey) => void;
  onSelectRow: (row: MediaRow) => void;
  onToggleCheck: (id: string) => void;
  onToggleCheckAll: () => void;
  onUpdateTableConfig: (next: TableV2Config, undoLabel?: string) => void;
  onOpenTableConfig: (tab?: 'columns' | 'view' | 'summary') => void;
}

export const LibreGetView: React.FC<LibreGetViewProps> = ({
  ws,
  design,
  layout,
  tableConfig,
  selectedId,
  checkedIds,
  editMode,
  skeletonMode = false,
  showSearchSlot = true,
  showQuick1Slot = true,
  showQuick2Slot = true,
  searchInputRef,
  telemetryBar,
  rightPanelOpen,
  onToggleRightPanel,
  onOpenRightTab,
  onOpenLibreGetSettings,
  onHideCenterSlot,
  onSelectRow,
  onToggleCheck,
  onToggleCheckAll,
  onUpdateTableConfig,
  onOpenTableConfig,
}) => {
  const [showMore, setShowMore] = useState(false);
  const [histOpen, setHistOpen] = useState(false);
  const [histEnabled, setHistEnabled] = useState(() => isSearchHistoryEnabled());
  const [histItems, setHistItems] = useState<string[]>(() => getSearchHistory('tab_libreget'));
  const moreRef = useRef<HTMLDivElement | null>(null);
  const searchWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const sync = () => {
      setHistEnabled(isSearchHistoryEnabled());
      setHistItems(getSearchHistory('tab_libreget'));
    };
    window.addEventListener(SEARCH_HISTORY_EVENT, sync);
    return () => window.removeEventListener(SEARCH_HISTORY_EVENT, sync);
  }, []);

  useEffect(() => {
    if (!showMore && !histOpen) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (showMore && moreRef.current && !moreRef.current.contains(target)) {
        setShowMore(false);
      }
      if (histOpen && searchWrapRef.current && !searchWrapRef.current.contains(target)) {
        setHistOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [showMore, histOpen]);

  const qLow = ws.urlInput.trim().toLowerCase();
  const visibleHist = qLow ? histItems.filter((x) => x.toLowerCase().includes(qLow)) : histItems;

  return (
    <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      {/* Slot 4: Панель поиска / URL */}
      {showSearchSlot && (
        <div
          className="center-slot-bar"
          style={{
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border-soft)',
            padding: '5px 10px',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: '1 1 260px', minWidth: 200 }}>
            <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
              <button
                type="button"
                className={`seg-btn${ws.inputMode === 'search' ? ' active' : ''}`}
                style={{ padding: '0 8px', fontSize: 11 }}
                onClick={() => ws.setInputMode('search')}
              >
                Поиск
              </button>
              <button
                type="button"
                className={`seg-btn${ws.inputMode === 'url' ? ' active' : ''}`}
                style={{ padding: '0 8px', fontSize: 11 }}
                onClick={() => ws.setInputMode('url')}
              >
                URL
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                setHistOpen(false);
                const trimmed = ws.urlInput.trim();
                if (ws.inputMode === 'url' || /^https?:\/\//i.test(trimmed)) {
                  void ws.handleStartDownload();
                } else {
                  void ws.handleSearch();
                }
              }}
              style={{ flex: 1, maxWidth: 580, display: 'flex', alignItems: 'center', gap: 5 }}
            >
              <div className="search-box" ref={searchWrapRef} style={{ flex: 1, position: 'relative' }}>
                <span className="search-ico" style={{ left: 9 }}>
                  <ArgusIcon name="search" size={13} />
                </span>
                <input
                  ref={searchInputRef}
                  className="argus-inp"
                  style={{ width: '100%', paddingLeft: 28, paddingRight: ws.urlInput ? 28 : 48, height: 27 }}
                  value={ws.urlInput}
                  onFocus={() => setHistOpen(true)}
                  onChange={(e) => {
                    const v = e.target.value;
                    ws.setUrlInput(v);
                    if (/^https?:\/\//i.test(v.trim())) ws.setInputMode('url');
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') setHistOpen(false);
                  }}
                  placeholder={
                    ws.inputMode === 'url'
                      ? 'Вставьте URL видео, плейлиста или галереи…'
                      : 'Введите название клипа, фильма или трека…'
                  }
                />
                {ws.urlInput ? (
                  <button
                    type="button"
                    className="btn-icon"
                    style={{ position: 'absolute', right: 4, width: 20, height: 20 }}
                    onClick={() => ws.setUrlInput('')}
                    title="Очистить"
                  >
                    <ArgusIcon name="x" size={12} />
                  </button>
                ) : (
                  <span className="search-kbd mono">Ctrl+F</span>
                )}
                {histOpen && histEnabled && visibleHist.length > 0 && (
                  <div
                    className="vt-ctx-menu"
                    style={{
                      position: 'absolute',
                      left: 0,
                      right: 0,
                      top: 'calc(100% + 4px)',
                      maxHeight: 260,
                      overflowY: 'auto',
                      zIndex: 80,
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
                      <span>Недавние запросы LibreGet</span>
                      <button
                        type="button"
                        className="argus-btn xs"
                        onMouseDown={(e) => e.preventDefault()}
                        onClick={() => clearSearchHistory('tab_libreget')}
                      >
                        Очистить
                      </button>
                    </div>
                    {visibleHist.map((item) => (
                      <div key={item} style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                        <button
                          type="button"
                          className="vt-ctx-item"
                          style={{ flex: 1, minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={() => {
                            ws.setUrlInput(item);
                            ws.setInputMode('search');
                            setHistOpen(false);
                            void ws.handleSearch(item);
                          }}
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
                          onClick={() => removeSearchHistoryItem('tab_libreget', item)}
                        >
                          <ArgusIcon name="x" size={11} />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
              <button type="button" className="argus-btn xs" style={{ height: 27 }} onClick={() => void ws.handlePaste()} title="Вставить из буфера">
                <ArgusIcon name="copy" size={12} />
              </button>
              <button
                type="submit"
                className="argus-btn xs primary"
                style={{ height: 27 }}
                disabled={ws.isSearching || ws.probing}
              >
                {ws.inputMode === 'url' ? 'Скачать' : ws.isSearching ? '…' : 'Найти'}
              </button>
            </form>
          </div>

          <button
            type="button"
            className="slot-hide-btn"
            onClick={() => onHideCenterSlot('search')}
            title="Скрыть панель поиска на этой вкладке"
          >
            Скрыть
          </button>
        </div>
      )}

      {/* Slot 5: Быстрые команды (верхняя панель 1) */}
      {showQuick1Slot && (
        <div
          className="center-slot-bar"
          style={{
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border-soft)',
            padding: '4px 10px',
            display: 'flex',
            flexDirection: 'column',
            gap: 5,
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
                <button
                  type="button"
                  className={`seg-btn${ws.viewMode === 'audio' ? ' active' : ''}`}
                  style={{ padding: '0 9px' }}
                  onClick={() => ws.changeViewMode('audio')}
                >
                  Аудио
                </button>
                <button
                  type="button"
                  className={`seg-btn${ws.viewMode === 'video' ? ' active' : ''}`}
                  style={{ padding: '0 9px' }}
                  onClick={() => ws.changeViewMode('video')}
                >
                  Видео
                </button>
              </div>

              <button
                type="button"
                className={`argus-btn xs${ws.showFilters ? ' accent' : ''}`}
                style={{ height: 26 }}
                onClick={() => ws.setShowFilters((v) => !v)}
              >
                Фильтры ▾
              </button>

              <button
                type="button"
                className="argus-btn xs"
                style={{ height: 26 }}
                onClick={() => void ws.handleOpenInAppBrowser()}
                title="Открыть встроенный браузер с кнопкой «⬇ В LibreGet»"
              >
                <ArgusIcon name="globe" size={12} />
                <span>Браузер</span>
              </button>

              <div ref={moreRef} style={{ position: 'relative' }}>
                <button
                  type="button"
                  className={`argus-btn xs${showMore ? ' accent' : ''}`}
                  style={{ height: 26 }}
                  onClick={() => setShowMore((v) => !v)}
                >
                  Ещё ▾
                </button>
                {showMore && (
                  <div
                    className="vt-ctx-menu"
                    style={{
                      position: 'absolute',
                      left: 0,
                      top: 'calc(100% + 5px)',
                      minWidth: 224,
                      padding: 6,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 2,
                      zIndex: 70,
                    }}
                  >
                    <button type="button" className="vt-ctx-item" onClick={() => { setShowMore(false); void ws.handleProbe(); }}>
                      <ArgusIcon name="info" size={13} />
                      <span>Проверить URL (Форматы)</span>
                    </button>
                    <button type="button" className="vt-ctx-item" onClick={() => { setShowMore(false); void ws.handleStartDownload(); }}>
                      <ArgusIcon name="libreget" size={13} />
                      <span>Скачать URL в очередь</span>
                    </button>
                    <div className="vt-ctx-sep" />
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        onOpenLibreGetSettings();
                      }}
                    >
                      <ArgusIcon name="sliders" size={13} />
                      <span>Настройки LibreGet</span>
                    </button>
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        onOpenRightTab('bridge');
                      }}
                    >
                      <ArgusIcon name="layers" size={13} />
                      <span>Расширение и Cookies</span>
                    </button>
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        onToggleRightPanel();
                      }}
                    >
                      <ArgusIcon name="layout" size={13} />
                      <span>{rightPanelOpen ? 'Скрыть панель справа' : 'Показать панель справа'}</span>
                    </button>
                    <div className="vt-ctx-sep" />
                    <button
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        setShowMore(false);
                        void libregetBridge.openFolder(ws.cfg?.save_dir || ws.tools?.save_dir).catch(() => undefined);
                      }}
                    >
                      <ArgusIcon name="folder" size={13} />
                      <span>Открыть папку LibreGet</span>
                    </button>
                    {ws.counts.done + ws.counts.error > 0 && (
                      <button
                        type="button"
                        className="vt-ctx-item"
                        onClick={() => {
                          setShowMore(false);
                          void libregetBridge.clearCompleted().then(() => ws.refreshAll());
                        }}
                      >
                        <ArgusIcon name="trash" size={13} />
                        <span>Очистить готовые</span>
                      </button>
                    )}
                  </div>
                )}
              </div>
            </div>

            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('quick_1')}
              title="Скрыть верхнюю панель команд"
            >
              Скрыть
            </button>
          </div>

          {ws.showFilters && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                flexWrap: 'wrap',
                padding: '6px 8px',
                borderRadius: 5,
                background: 'var(--bg-chrome)',
                border: '1px solid var(--border-soft)',
                fontSize: 11.2,
              }}
            >
              <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--text-muted)' }}>
                Источник:
                <select
                  className="argus-select"
                  value={ws.searchProvider}
                  onChange={(e) => ws.setSearchProvider(e.target.value as 'auto' | 'youtube' | 'soundcloud')}
                >
                  <option value="auto">Все (YT + SC)</option>
                  <option value="youtube">YouTube</option>
                  <option value="soundcloud">SoundCloud</option>
                </select>
              </label>
              <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--text-muted)' }}>
                Движок:
                <select
                  className="argus-select"
                  value={ws.toolChoice}
                  onChange={(e) => ws.setToolChoice(e.target.value as LibreGetToolChoice)}
                >
                  <option value="auto">Авто (yt-dlp / gallery-dl)</option>
                  <option value="ytdlp">yt-dlp</option>
                  <option value="gallerydl">gallery-dl</option>
                </select>
              </label>
              <label style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--text-muted)' }}>
                Качество:
                <select
                  className="argus-select"
                  value={ws.quality}
                  onChange={(e) => ws.setQuality(e.target.value as LibreGetQualityPreset)}
                >
                  {QUALITY_OPTIONS.map((q) => (
                    <option key={q.id} value={q.id}>
                      {q.label}
                    </option>
                  ))}
                </select>
              </label>
              <button
                type="button"
                className="argus-btn xs"
                style={{ marginLeft: 'auto' }}
                onClick={() => void ws.handleProbe()}
              >
                Проверить URL
              </button>
            </div>
          )}
        </div>
      )}

      {/* Slot 6: Быстрые команды (вторая панель 2) */}
      {showQuick2Slot && (
        <div
          className="center-slot-bar"
          style={{
            background: 'var(--bg-surface)',
            borderBottom: '1px solid var(--border)',
            padding: '4px 10px',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 6,
            flexWrap: 'wrap',
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
            {(
              [
                ['search', `Результаты (${ws.searchResults.length})`],
                ['all', `Все (${ws.counts.all})`],
                ['favorites', `★ Избранное (${ws.favoriteItems.length})`],
                ['active', `Активные (${ws.counts.active})`],
                ['done', `Готовые (${ws.counts.done})`],
                ['error', `Ошибки (${ws.counts.error})`],
              ] as [QueueFilter, string][]
            ).map(([fid, flabel]) => (
              <button
                key={fid}
                type="button"
                className={`argus-btn xs${ws.filter === fid ? ' accent' : ''}`}
                onClick={() => ws.setFilter(fid)}
              >
                {flabel}
              </button>
            ))}

            <span style={{ width: 1, height: 14, background: 'var(--border)', margin: '0 2px' }} />

            {(ws.viewMode === 'audio' ? AUDIO_PRESETS : VIDEO_PRESETS).map((preset) => (
              <button
                key={preset.label}
                type="button"
                className={`argus-btn xs${
                  (preset.query && ws.lastSearchQuery === preset.query) || (!preset.query && ws.mediaCategory === preset.cat)
                    ? ' accent'
                    : ''
                }`}
                onClick={() => {
                  ws.setMediaCategory(preset.cat);
                  ws.setInputMode('search');
                  if (preset.query) {
                    ws.setUrlInput(preset.query);
                    void ws.handleSearch(preset.query, preset.cat);
                  } else if (ws.urlInput.trim() && !/^https?:\/\//i.test(ws.urlInput.trim())) {
                    void ws.handleSearch(ws.urlInput, preset.cat);
                  }
                }}
              >
                {preset.label}
              </button>
            ))}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
            <input
              type="text"
              className="argus-inp"
              style={{ width: 132, height: 22, fontSize: 11 }}
              value={ws.taskSearch}
              onChange={(e) => ws.setTaskSearch(e.target.value)}
              placeholder="Фильтр…"
            />
            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('quick_2')}
              title="Скрыть вторую панель команд"
            >
              Скрыть
            </button>
          </div>
        </div>
      )}

      {telemetryBar}

      {/* Slot 9: Единая таблица (без кнопки «Скрыть») */}
      <UnifiedTableV2
        rows={ws.rows}
        config={tableConfig}
        design={design}
        layout={layout}
        selectedId={selectedId}
        checkedIds={checkedIds}
        skeletonMode={skeletonMode}
        editMode={editMode}
        onSelect={onSelectRow}
        onToggleCheck={onToggleCheck}
        onToggleCheckAll={onToggleCheckAll}
        onRowAction={ws.handleRowAction}
        onUpdateConfig={onUpdateTableConfig}
        onOpenTableConfig={onOpenTableConfig}
        getRowPlayState={ws.getRowPlayState}
        emptyText={ws.emptyText}
      />
    </div>
  );
};
