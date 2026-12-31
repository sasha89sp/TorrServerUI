import React, { useEffect, useMemo, useRef, useState } from 'react';
import { libregetBridge } from '../../api/libregetBridge';
import type { LibreGetAudioController } from '../../hooks/useLibreGetAudioPlayer';
import type { LibreGetWorkspaceController, QueueFilter } from '../../hooks/useLibreGetWorkspace';
import type { CenterSlotKey, DesignConfig, LayoutConfig, MediaRow } from '../../types/argus';
import type { LibreGetQualityPreset, LibreGetToolChoice } from '../../types/libreget';
import type { TableV2Config } from '../../types/tableV2';
import {
  SYSTEM_FAVORITES_ID,
  type StartupPlaylistPolicyMode,
} from '../../utils/tabPlaylistsStore';
import { ArgusIcon } from '../ArgusIcon';
import { BulkPlaylistMovePopover } from '../table/BulkPlaylistMovePopover';
import { PlaylistPickerPopover } from '../table/PlaylistPickerPopover';
import { UnifiedTableV2 } from '../table/UnifiedTableV2';
import { DualSearchBar } from './DualSearchBar';
import { LibreGetTopBar } from './LibreGetTopBar';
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
  showAlbumsSlot?: boolean;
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
  onClearSelection?: () => void;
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
  showAlbumsSlot = true,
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
  onClearSelection,
  onUpdateTableConfig,
  onOpenTableConfig,
}) => {
  const [showMore, setShowMore] = useState(false);
  const [newPlOpen, setNewPlOpen] = useState(false);
  const [newPlDraft, setNewPlDraft] = useState('');
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [bulkMoveAnchor, setBulkMoveAnchor] = useState<{ x: number; y: number } | null>(null);
  const moreRef = useRef<HTMLDivElement | null>(null);
  const onClearRef = useRef(onClearSelection);
  onClearRef.current = onClearSelection;

  useEffect(() => {
    setBulkMoveAnchor(null);
    onClearRef.current?.();
  }, [ws.filter]);

  const selectedRows = useMemo(
    () => ws.rows.filter((r) => checkedIds.has(r.id)),
    [ws.rows, checkedIds]
  );

  const activePlaylistName = ws.activePlaylistId
    ? ws.tabPlaylists.find((p) => p.id === ws.activePlaylistId)?.name
    : undefined;

  useEffect(() => {
    if (!showMore) return;
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (moreRef.current && !moreRef.current.contains(target)) {
        setShowMore(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [showMore]);

  return (
    <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      {/* Slot 4: Панель поиска / URL */}
      {showSearchSlot && (
        <DualSearchBar
          className="center-slot-bar"
          query={ws.urlInput}
          onQueryChange={(v) => {
            ws.setUrlInput(v);
            if (/^https?:\/\//i.test(v.trim())) ws.setInputMode('url');
          }}
          onSubmit={(override) => {
            const eff = (override ?? ws.urlInput).trim();
            if (ws.inputMode === 'url' || /^https?:\/\//i.test(eff)) {
              void ws.handleStartDownload();
            } else {
              void ws.handleSearch(eff || undefined);
            }
          }}
          searchInputRef={searchInputRef}
          searchHistoryScope="tab_libreget"
          searchHistoryLabel="Недавние запросы LibreGet"
          searchPlaceholder={
            ws.inputMode === 'url'
              ? 'Вставьте URL видео, плейлиста или галереи…'
              : 'Введите название клипа, фильма или трека…'
          }
          submitBusy={ws.isSearching || ws.probing}
          submitLabel={ws.inputMode === 'url' ? 'Скачать' : 'Найти'}
          leftSlot={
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
          }
          searchExtraAfter={
            <button
              type="button"
              className="argus-btn xs"
              style={{ height: 34, padding: '0 9px', borderRadius: 7 }}
              onClick={() => void ws.handlePaste()}
              title="Вставить из буфера"
            >
              <ArgusIcon name="copy" size={13} />
            </button>
          }
          tableFilter={ws.taskSearch}
          onTableFilterChange={ws.setTaskSearch}
          tableFilterPlaceholder="Фильтр таблицы…"
          tableFilterHistoryScope="filter_libreget"
          rightControls={
            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('search')}
              title="Скрыть панель поиска на этой вкладке"
            >
              Скрыть
            </button>
          }
        />
      )}

      {/* Выделенная укрупнённая строка подборок (сразу под поиском, как в Фильмах) */}
      {showAlbumsSlot && (
        <LibreGetTopBar
          viewMode={ws.viewMode}
          lastSearchQuery={ws.lastSearchQuery}
          mediaCategory={ws.mediaCategory}
          busy={ws.isSearching}
          resultCount={ws.searchResults.length}
          onSelectPreset={(preset) => {
            ws.setMediaCategory(preset.cat);
            ws.setInputMode('search');
            if (preset.query) {
              ws.setUrlInput(preset.query);
              void ws.handleSearch(preset.query, preset.cat);
            } else if (ws.urlInput.trim() && !/^https?:\/\//i.test(ws.urlInput.trim())) {
              void ws.handleSearch(ws.urlInput, preset.cat);
            }
          }}
          onHideSlot={() => onHideCenterSlot('albums')}
        />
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

              {ws.viewMode === 'video' && (
                <label
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 5,
                    fontSize: 11.2,
                    color: 'var(--text-muted)',
                  }}
                  title="Чем открывать видеоклипы при нажатии Play"
                >
                  <span>Плеер:</span>
                  <select
                    className="argus-select"
                    style={{ height: 26, fontSize: 11.2, padding: '0 24px 0 8px' }}
                    value={ws.videoPlayerMode}
                    onChange={(e) =>
                      ws.setVideoPlayerMode(
                        e.target.value as 'embedded_mpv' | 'builtin_browser' | 'external_player'
                      )
                    }
                    data-log-action="libreget:video-player-mode"
                  >
                    <option value="embedded_mpv">Встроенный MPV</option>
                    <option value="builtin_browser">Встроенный браузер</option>
                    <option value="external_player">Внешний плеер</option>
                  </select>
                </label>
              )}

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
            {ws.tabPlaylists.map((pl) => {
              const isSystem = pl.is_system || pl.id === SYSTEM_FAVORITES_ID;
              const filterKey = isSystem ? SYSTEM_FAVORITES_ID : `pl:${pl.id}`;
              const active = ws.filter === filterKey;
              if (renamingId === pl.id) {
                return (
                  <input
                    key={pl.id}
                    type="text"
                    className="argus-inp"
                    autoFocus
                    value={renameDraft}
                    onChange={(e) => setRenameDraft(e.target.value)}
                    onBlur={() => {
                      if (renameDraft.trim()) ws.handleRenamePlaylist(pl.id, renameDraft.trim());
                      setRenamingId(null);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        if (renameDraft.trim()) ws.handleRenamePlaylist(pl.id, renameDraft.trim());
                        setRenamingId(null);
                      }
                      if (e.key === 'Escape') setRenamingId(null);
                    }}
                    style={{ height: 22, width: 120, fontSize: 11, padding: '0 6px' }}
                  />
                );
              }
              return (
                <div key={pl.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
                  <button
                    type="button"
                    className={`argus-btn xs${active ? ' accent' : ''}`}
                    onClick={() => ws.setFilter(filterKey)}
                    onDoubleClick={() => {
                      if (!isSystem) {
                        setRenamingId(pl.id);
                        setRenameDraft(pl.name);
                      }
                    }}
                    title={isSystem ? 'Приоритетный плейлист LibreGet' : 'Двойной клик для переименования'}
                  >
                    {pl.name} ({isSystem ? ws.favoriteItems.length : pl.itemKeys.length})
                  </button>
                  {active && !isSystem && (
                    <button
                      type="button"
                      className="btn-icon"
                      style={{ width: 18, height: 18, color: 'var(--rose)' }}
                      onClick={() => ws.handleDeletePlaylist(pl.id)}
                      title={`Удалить «${pl.name}»`}
                    >
                      <ArgusIcon name="x" size={10} />
                    </button>
                  )}
                </div>
              );
            })}

            {newPlOpen ? (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  if (newPlDraft.trim()) ws.handleCreatePlaylist(newPlDraft.trim());
                  setNewPlDraft('');
                  setNewPlOpen(false);
                }}
                style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}
              >
                <input
                  type="text"
                  className="argus-inp"
                  autoFocus
                  value={newPlDraft}
                  onChange={(e) => setNewPlDraft(e.target.value)}
                  placeholder="Новый плейлист…"
                  style={{ height: 22, width: 120, fontSize: 11, padding: '0 6px' }}
                />
                <button type="submit" className="argus-btn xs primary" disabled={!newPlDraft.trim()}>
                  OK
                </button>
                <button
                  type="button"
                  className="argus-btn xs"
                  onClick={() => {
                    setNewPlOpen(false);
                    setNewPlDraft('');
                  }}
                >
                  <ArgusIcon name="x" size={10} />
                </button>
              </form>
            ) : (
              <button
                type="button"
                className="argus-btn xs"
                onClick={() => setNewPlOpen(true)}
                title="Создать свой плейлист LibreGet"
              >
                <ArgusIcon name="plus" size={10} /> Плейлист
              </button>
            )}

            <span style={{ width: 1, height: 14, background: 'var(--border)', margin: '0 2px' }} />

            {(
              [
                ['search', `Результаты (${ws.searchResults.length})`],
                ['all', `Все (${ws.counts.all})`],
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
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0, flexWrap: 'wrap' }}>
            <select
              className="argus-inp"
              value={
                ws.startupPolicy.mode === 'specific' && ws.startupPolicy.specificId
                  ? `specific:${ws.startupPolicy.specificId}`
                  : ws.startupPolicy.mode
              }
              onChange={(e) => {
                const v = e.target.value;
                ws.handleChangeStartupPolicy(
                  v.startsWith('specific:')
                    ? { mode: 'specific', specificId: v.slice('specific:'.length) }
                    : { mode: v as StartupPlaylistPolicyMode }
                );
              }}
              style={{ height: 22, fontSize: 10.6, padding: '0 6px' }}
              title="Что открывать по умолчанию во вкладке «Видеоклипы / LibreGet»"
            >
              <option value="last_used">Старт: Последний</option>
              <option value="always_favorites">Старт: ★ Избранное</option>
              <option value="all">Старт: Все загрузки</option>
              {ws.tabPlaylists.map((pl) => (
                <option key={pl.id} value={`specific:${pl.id}`}>
                  Старт: {pl.name}
                </option>
              ))}
            </select>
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

      {checkedIds.size > 0 && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            flexWrap: 'wrap',
            gap: 6,
            padding: '5px 10px',
            background: 'rgba(var(--accent-rgb), 0.1)',
            borderBottom: '1px solid rgba(var(--accent-rgb), 0.28)',
            fontSize: 11.5,
            flexShrink: 0,
          }}
        >
          <span className="argus-badge accent">Выбрано: {checkedIds.size}</span>
          <button
            type="button"
            className="argus-btn xs primary"
            onClick={(e) => {
              const rect = e.currentTarget.getBoundingClientRect();
              setBulkMoveAnchor({ x: rect.left, y: rect.bottom });
            }}
            title={
              ws.activePlaylistId
                ? 'Перенести или скопировать выбранные записи в другой плейлист LibreGet'
                : 'Добавить выбранные записи в плейлист LibreGet'
            }
          >
            <ArgusIcon name={ws.activePlaylistId ? 'refresh' : 'plus'} size={11} />
            <span>{ws.activePlaylistId ? 'Перенести…' : 'В плейлист…'}</span>
          </button>
          {ws.activePlaylistId && (
            <button
              type="button"
              className="argus-btn xs rose"
              onClick={() =>
                void ws.handleBulkRemoveFromPlaylist(ws.activePlaylistId!, selectedRows).then(() => {
                  onClearSelection?.();
                })
              }
              title={`Убрать выбранные записи из «${activePlaylistName || ws.activePlaylistId}»`}
            >
              <ArgusIcon name="x" size={11} />
              <span>Убрать</span>
            </button>
          )}
          <button
            type="button"
            className="argus-btn xs"
            style={{ marginLeft: 'auto' }}
            onClick={() => onClearSelection?.()}
          >
            Снять
          </button>
        </div>
      )}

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
        playlistMemberHashes={ws.playlistMemberHashes}
        onSelect={onSelectRow}
        onToggleCheck={onToggleCheck}
        onToggleCheckAll={onToggleCheckAll}
        onRowAction={ws.handleRowAction}
        onOpenPlaylistPicker={(row, anchor) => ws.setPlaylistPicker({ row, anchor })}
        onUpdateConfig={onUpdateTableConfig}
        onOpenTableConfig={onOpenTableConfig}
        getRowPlayState={ws.getRowPlayState}
        emptyText={ws.emptyText}
      />

      {ws.playlistPicker && (
        <PlaylistPickerPopover
          row={ws.playlistPicker.row}
          anchor={ws.playlistPicker.anchor}
          playlists={ws.playlistRecordsForPicker}
          playlistLinks={ws.playlistLinksForPicker}
          lampaPlaylistId=""
          isInMatrix={false}
          mode="local"
          subtitle="Личные плейлисты LibreGet"
          currentPlaylistId={ws.activePlaylistId}
          currentPlaylistName={
            ws.activePlaylistId
              ? ws.tabPlaylists.find((p) => p.id === ws.activePlaylistId)?.name
              : undefined
          }
          onToggle={ws.handleToggleItemPlaylist}
          onMoveToPlaylist={ws.handleMoveBetweenPlaylists}
          onCreateAndAdd={ws.handleCreateAndAddPlaylist}
          onToggleLampaPlaylist={() => undefined}
          onDeleteMusicPlaylist={async (plId) => ws.handleDeletePlaylist(plId)}
          onClose={() => ws.setPlaylistPicker(null)}
        />
      )}

      {bulkMoveAnchor && checkedIds.size > 0 && (
        <BulkPlaylistMovePopover
          anchor={bulkMoveAnchor}
          selectedCount={selectedRows.length || checkedIds.size}
          playlists={ws.tabPlaylists.map((p) => ({
            id: p.id,
            name: p.name,
            is_system: Boolean(p.is_system || p.id === SYSTEM_FAVORITES_ID),
            count:
              p.id === SYSTEM_FAVORITES_ID ? ws.favoriteItems.length : p.itemKeys.length,
          }))}
          currentPlaylistId={ws.activePlaylistId}
          currentPlaylistName={activePlaylistName}
          subtitle="Личные плейлисты LibreGet"
          onMoveToPlaylist={async (toId) => {
            await ws.handleBulkMoveBetweenPlaylists(ws.activePlaylistId, toId, selectedRows, false);
            onClearSelection?.();
            setBulkMoveAnchor(null);
          }}
          onCopyToPlaylist={async (toId) => {
            await ws.handleBulkMoveBetweenPlaylists(ws.activePlaylistId, toId, selectedRows, true);
            onClearSelection?.();
            setBulkMoveAnchor(null);
          }}
          onCreateAndMove={async (name) => {
            await ws.handleBulkCreateAndMovePlaylist(name, ws.activePlaylistId, selectedRows);
            onClearSelection?.();
            setBulkMoveAnchor(null);
          }}
          onClose={() => setBulkMoveAnchor(null)}
        />
      )}
    </div>
  );
};
