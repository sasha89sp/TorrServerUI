import React, { useEffect, useRef, useState } from 'react';
import type { LiveTelemetry } from '../../types/argus';
import type { PlaylistRecord } from '../../types/stage3';
import { ArgusIcon } from '../ArgusIcon';
import { UiBadge } from '../primitives/UiBadge';
import { UiButton } from '../primitives/UiControl';

export type ReleaseFilterKey = 'all' | 'fav' | '4k' | 'series' | 'cached' | 'done';

interface ReleasesControlBarProps {
  activeFilter: ReleaseFilterKey;
  counts: Record<ReleaseFilterKey, number>;
  selectedCount: number;
  clipboardMonitor: boolean;
  telemetry: LiveTelemetry;
  speedHistory: number[];
  onSelectFilter: (f: ReleaseFilterKey) => void;
  onToggleClipboard: () => void;
  onOpenAddTorrent: () => void;
  onDropRamCache: () => void;
  onExportM3uAll: () => void;
  onExportJson: () => void;
  onBulkPlay: () => void;
  onBulkFavorite: () => void;
  onBulkCopyMagnet: () => void;
  onBulkDelete: () => void;
  onClearSelection: () => void;
  onBulkOpenMove?: (anchor: { x: number; y: number }) => void;
  onBulkRemoveFromPlaylist?: () => void;
  canBulkRemoveFromPlaylist?: boolean;
  onQuickAddMagnet?: (link: string) => void;
  playlistFilter?: string;
  onPlaylistFilterChange?: (pl: string) => void;
  sortMode?: string;
  onSortModeChange?: (mode: string) => void;
  playlists?: PlaylistRecord[];
  playlistLinks?: Record<string, string[]>;
  onOpenPlaylistsManager?: () => void;
  onPickTorrentFile?: () => void;
  onPasteFromClipboard?: () => void;
  onRefreshSeeds?: () => void;
  onForceRefreshAllMeta?: () => void;
  seedsBusy?: boolean;
  lampaPlaylistId?: string;
  onToggleLampaPlaylist?: (playlistId: string) => void;
  missingPlaylistCount?: number;
  showMissingPlaylistRows?: boolean;
  onToggleMissingPlaylistRows?: () => void;
  onClearMissingPlaylistRows?: () => void;
  restoreProgress?: { active: boolean; done: number; total: number };
  onRestoreMissingPlaylistRows?: () => void;
  compact?: boolean;
  onHideSlot?: () => void;
}

const RELEASE_CHIPS: { key: ReleaseFilterKey; label: string }[] = [
  { key: 'all', label: 'Все' },
  { key: 'fav', label: 'Избранное' },
  { key: '4k', label: '4K HDR' },
  { key: 'series', label: 'Сериалы' },
  { key: 'cached', label: 'В кэше' },
  { key: 'done', label: 'Готовые' },
];

export const ReleasesControlBar: React.FC<ReleasesControlBarProps> = ({
  activeFilter,
  counts,
  selectedCount,
  clipboardMonitor,
  onSelectFilter,
  onToggleClipboard,
  onOpenAddTorrent,
  onDropRamCache,
  onExportM3uAll,
  onExportJson,
  onBulkPlay,
  onBulkFavorite,
  onBulkCopyMagnet,
  onBulkDelete,
  onClearSelection,
  onBulkOpenMove,
  onBulkRemoveFromPlaylist,
  canBulkRemoveFromPlaylist = false,
  onQuickAddMagnet,
  playlistFilter,
  onPlaylistFilterChange,
  sortMode: sortModeProp,
  onSortModeChange,
  playlists,
  playlistLinks,
  onOpenPlaylistsManager,
  onPickTorrentFile,
  onPasteFromClipboard,
  onRefreshSeeds,
  onForceRefreshAllMeta,
  seedsBusy,
  lampaPlaylistId = '',
  onToggleLampaPlaylist,
  missingPlaylistCount = 0,
  showMissingPlaylistRows = false,
  onToggleMissingPlaylistRows,
  onClearMissingPlaylistRows,
  restoreProgress,
  onRestoreMissingPlaylistRows,
  compact = false,
  onHideSlot,
}) => {
  const [magnetOpen, setMagnetOpen] = useState(false);
  const [magnetDraft, setMagnetDraft] = useState('');
  const [addMenuOpen, setAddMenuOpen] = useState(false);
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const [filterPopOpen, setFilterPopOpen] = useState(false);
  const [activePlLocal, setActivePlLocal] = useState('Все');
  const [sortModeLocal, setSortModeLocal] = useState('new');
  const addRef = useRef<HTMLDivElement | null>(null);
  const moreRef = useRef<HTMLDivElement | null>(null);
  const filterPopRef = useRef<HTMLDivElement | null>(null);

  const activePl = playlistFilter ?? activePlLocal;
  const setActivePl = onPlaylistFilterChange ?? setActivePlLocal;
  const sortMode = sortModeProp ?? sortModeLocal;
  const setSortMode = onSortModeChange ?? setSortModeLocal;

  useEffect(() => {
    if (!addMenuOpen && !moreMenuOpen && !filterPopOpen) return;
    const onDown = (e: MouseEvent) => {
      if (addMenuOpen && addRef.current && !addRef.current.contains(e.target as Node)) setAddMenuOpen(false);
      if (moreMenuOpen && moreRef.current && !moreRef.current.contains(e.target as Node)) setMoreMenuOpen(false);
      if (filterPopOpen && filterPopRef.current && !filterPopRef.current.contains(e.target as Node)) setFilterPopOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setAddMenuOpen(false);
        setMoreMenuOpen(false);
        setFilterPopOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [addMenuOpen, moreMenuOpen, filterPopOpen]);

  const submitQuickMagnet = () => {
    const trimmed = magnetDraft.trim();
    if (!trimmed) {
      onOpenAddTorrent();
      return;
    }
    if (onQuickAddMagnet) {
      onQuickAddMagnet(trimmed);
      setMagnetDraft('');
      setMagnetOpen(false);
    } else {
      onOpenAddTorrent();
    }
  };

  const rawPlaylistItems =
    playlists && playlists.length > 0
      ? playlists.map((pl) => ({
          id: pl.id,
          name: pl.name,
          cnt: playlistLinks?.[pl.id]?.length ?? pl.count,
        }))
      : [
          { id: 'favorites', name: '★ Избранное', cnt: counts.fav },
          { id: 'mine', name: 'Мой', cnt: counts.fav },
          { id: 'shared', name: 'Общее', cnt: Math.max(0, counts.all - counts.fav) },
        ];
  const playlistItems = rawPlaylistItems.filter((pl, idx, arr) => {
    const key = pl.name.trim().toLowerCase();
    return arr.findIndex((p) => p.name.trim().toLowerCase() === key) === idx;
  });

  return (
    <div
      style={{
        background: 'var(--bg-surface)',
        borderBottom: '1px solid var(--border)',
        padding: '6px 12px',
        display: 'flex',
        flexDirection: 'column',
        gap: 6,
        flexShrink: 0,
      }}
    >
      {/* Compact single control row */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6, flexWrap: 'wrap' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          {!compact && (
            <select
              className="argus-inp"
              value={activePl}
              onChange={(e) => setActivePl(e.target.value)}
              style={{ height: 24, fontSize: 11, padding: '0 6px' }}
              title="Фильтр по плейлисту"
            >
              <option value="Все">Все в MatriX ({counts.all})</option>
              {playlistItems.map((pl) => (
                <option key={pl.id} value={pl.name}>
                  {pl.name} ({pl.cnt}){lampaPlaylistId === pl.id ? ' · TV' : ''}
                </option>
              ))}
            </select>
          )}
          {onToggleLampaPlaylist && (() => {
            const activePlObj = activePl !== 'Все' ? playlistItems.find((p) => p.name === activePl) : undefined;
            if (!activePlObj) return null;
            const isLampa = lampaPlaylistId === activePlObj.id;
            return (
              <button
                type="button"
                className={`argus-btn xs${isLampa ? ' accent' : ''}`}
                onClick={() => onToggleLampaPlaylist(activePlObj.id)}
                title={
                  isLampa
                    ? 'Этот плейлист сейчас отправляется в Lampa ТВ (нажмите, чтобы отдавать все раздачи)'
                    : 'Сделать этот плейлист активным для Lampa ТВ'
                }
              >
                <ArgusIcon name="tv" size={11} />
                <span>{isLampa ? 'В Lampa ТВ' : 'На Lampa ТВ'}</span>
              </button>
            );
          })()}
          {compact ? (
            <div ref={filterPopRef} style={{ position: 'relative', display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <button
                type="button"
                className={`argus-btn xs${filterPopOpen || activeFilter !== 'all' || showMissingPlaylistRows ? ' accent' : ''}`}
                onClick={() => setFilterPopOpen((v) => !v)}
              >
                <ArgusIcon name="filter" size={11} />
                <span>
                  {activeFilter === 'all'
                    ? `Фильтры (${counts.all})`
                    : `${RELEASE_CHIPS.find((c) => c.key === activeFilter)?.label || ''} (${counts[activeFilter]})`}
                </span>
                <ArgusIcon name="chevron-down" size={11} />
              </button>
              {activeFilter !== 'all' && (
                <button
                  type="button"
                  className="argus-btn xs"
                  style={{ padding: '0 5px' }}
                  onClick={() => onSelectFilter('all')}
                  title="Сбросить срез"
                >
                  <ArgusIcon name="x" size={10} />
                </button>
              )}
              {filterPopOpen && (
                <div className="vt-ctx-menu" style={{ position: 'absolute', left: 0, top: 'calc(100% + 4px)', minWidth: 210, maxWidth: 'calc(100vw - 24px)', padding: 6, zIndex: 60 }}>
                  {RELEASE_CHIPS.map((c) => (
                    <button
                      key={c.key}
                      type="button"
                      className="vt-ctx-item"
                      onClick={() => {
                        onSelectFilter(c.key);
                        setFilterPopOpen(false);
                      }}
                    >
                      <ArgusIcon name={activeFilter === c.key ? 'check' : 'layers'} size={12} />
                      <span style={{ flex: 1 }}>{c.label}</span>
                      <span className="mono tnum" style={{ opacity: 0.7 }}>{counts[c.key]}</span>
                    </button>
                  ))}
                  {missingPlaylistCount > 0 && onToggleMissingPlaylistRows && (
                    <>
                      <div className="vt-ctx-sep" />
                      <button
                        type="button"
                        className="vt-ctx-item"
                        onClick={() => {
                          onToggleMissingPlaylistRows();
                          setFilterPopOpen(false);
                        }}
                      >
                        <ArgusIcon name={showMissingPlaylistRows ? 'check-square' : 'square'} size={12} />
                        <span style={{ flex: 1 }}>{showMissingPlaylistRows ? 'Только SQLite' : 'Скрыты SQLite'}</span>
                        <span className="mono tnum" style={{ opacity: 0.7 }}>{missingPlaylistCount}</span>
                      </button>
                    </>
                  )}
                </div>
              )}
            </div>
          ) : (
            RELEASE_CHIPS.map((c) => {
              const active = activeFilter === c.key;
              return (
                <button
                  key={c.key}
                  type="button"
                  className={`argus-btn xs${active ? ' accent' : ''}`}
                  onClick={() => onSelectFilter(c.key)}
                >
                  <span>{c.label}</span>
                  <span className="mono tnum" style={{ opacity: 0.72, fontSize: 10 }}>
                    ({counts[c.key]})
                  </span>
                </button>
              );
            })
          )}
          {onRefreshSeeds && (
            <button
              type="button"
              className="argus-btn xs"
              onClick={onRefreshSeeds}
              disabled={seedsBusy}
              title="Обновить сиды и дозапросить только недостающие постеры, описания и оценки"
            >
              <ArgusIcon name="refresh" size={11} />
              <span>{seedsBusy ? 'Обновл…' : compact ? 'Обновить' : 'Обновить недостающие'}</span>
            </button>
          )}
          {onForceRefreshAllMeta && (
            <button
              type="button"
              className="argus-btn xs"
              onClick={onForceRefreshAllMeta}
              disabled={seedsBusy}
              title="Принудительно обновить все постеры, описания, оценки и сиды текущего списка (force refresh)"
              data-log-action="releases:force-refresh-all-meta"
            >
              <span>{compact ? '↻ Всё' : '↻ Обновить всё'}</span>
            </button>
          )}
          {!compact && missingPlaylistCount > 0 && onToggleMissingPlaylistRows && (
            <button
              type="button"
              className={`argus-btn xs${showMissingPlaylistRows ? ' accent' : ''}`}
              onClick={onToggleMissingPlaylistRows}
              title="Показать или скрыть записи из плейлиста SQLite, которых сейчас нет в MatriX"
            >
              <span>{showMissingPlaylistRows ? 'Только SQLite' : 'Скрыты SQLite'}</span>
              <span className="mono tnum" style={{ opacity: 0.72, fontSize: 10 }}>
                ({missingPlaylistCount})
              </span>
            </button>
          )}
          {missingPlaylistCount > 0 && onRestoreMissingPlaylistRows && (
            <button
              type="button"
              className={`argus-btn xs${restoreProgress?.active ? ' accent' : ''}`}
              disabled={restoreProgress?.active}
              onClick={onRestoreMissingPlaylistRows}
              title="Подгрузить названия, постеры и оценки для записей SQLite без добавления их в MatriX и загрузки"
            >
              <ArgusIcon name="refresh" size={11} />
              <span>
                {restoreProgress?.active
                  ? `Инфо ${restoreProgress.done}/${restoreProgress.total}…`
                  : `Инфо (${missingPlaylistCount})`}
              </span>
            </button>
          )}
          {showMissingPlaylistRows && onClearMissingPlaylistRows && (
            <button
              type="button"
              className="argus-btn xs"
              onClick={onClearMissingPlaylistRows}
              title="Удалить из этого плейлиста записи, которых больше нет в MatriX"
            >
              <ArgusIcon name="trash" size={11} />
              <span>Очистить</span>
            </button>
          )}
          {missingPlaylistCount === 0 && restoreProgress?.active && (
            <button type="button" className="argus-btn xs accent" disabled>
              <ArgusIcon name="refresh" size={11} />
              <span>Подгрузка {restoreProgress.done}/{restoreProgress.total}…</span>
            </button>
          )}
        </div>

        {selectedCount > 0 ? (
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <UiBadge tone="accent">Выбрано: {selectedCount}</UiBadge>
            {onBulkOpenMove && (
              <UiButton
                size="xs"
                variant="primary"
                onClick={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  onBulkOpenMove({ x: rect.left, y: rect.bottom });
                }}
                title={canBulkRemoveFromPlaylist ? 'Перенести выбранные в другой плейлист' : 'Добавить выбранные в плейлист'}
              >
                <ArgusIcon name="refresh" size={11} /> {canBulkRemoveFromPlaylist ? 'Перенести…' : 'В плейлист…'}
              </UiButton>
            )}
            {canBulkRemoveFromPlaylist && onBulkRemoveFromPlaylist && (
              <UiButton
                size="xs"
                onClick={onBulkRemoveFromPlaylist}
                title="Убрать выбранные из текущего плейлиста (без удаления из MatriX)"
              >
                <ArgusIcon name="x" size={11} /> Убрать
              </UiButton>
            )}
            <UiButton size="xs" onClick={onBulkPlay}><ArgusIcon name="play" size={11} /> Смотреть</UiButton>
            <UiButton size="xs" onClick={onBulkFavorite}><ArgusIcon name="star" size={11} /> Избранное</UiButton>
            <UiButton size="xs" onClick={onBulkCopyMagnet}><ArgusIcon name="copy" size={11} /> Magnet</UiButton>
            <UiButton size="xs" onClick={onBulkDelete}><ArgusIcon name="trash" size={11} /> Удалить</UiButton>
            <UiButton size="xs" onClick={onClearSelection}>Снять</UiButton>
          </div>
        ) : !compact ? (
          <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
            <select
              className="argus-inp"
              value={sortMode}
              onChange={(e) => setSortMode(e.target.value)}
              style={{ height: 24, fontSize: 11, padding: '0 6px' }}
              title="Сортировка раздач"
            >
              <option value="new">Сорт.: Новые</option>
              <option value="manual">Ручной порядок</option>
              <option value="name">По названию</option>
              <option value="seeds">По сидам</option>
              <option value="size">По размеру</option>
              <option value="kp">По КП</option>
            </select>

            <div ref={addRef} style={{ position: 'relative' }}>
              <button
                type="button"
                className={`argus-btn xs primary`}
                onClick={() => setAddMenuOpen((v) => !v)}
              >
                <ArgusIcon name="plus" size={11} />
                <span>Добавить</span>
                <ArgusIcon name="chevron-down" size={11} />
              </button>
              {addMenuOpen && (
                <div className="vt-ctx-menu" style={{ position: 'absolute', right: 0, top: 'calc(100% + 4px)', minWidth: 210, zIndex: 60 }}>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setMagnetOpen((v) => !v);
                      setAddMenuOpen(false);
                    }}
                  >
                    <ArgusIcon name="link" size={13} /> Вставить magnet / hash
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setAddMenuOpen(false);
                      if (onPasteFromClipboard) {
                        onPasteFromClipboard();
                      } else {
                        onOpenAddTorrent();
                      }
                    }}
                  >
                    <ArgusIcon name="copy" size={13} /> Добавить из буфера
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setAddMenuOpen(false);
                      (onPickTorrentFile ?? onOpenAddTorrent)();
                    }}
                  >
                    <ArgusIcon name="folder" size={13} /> Выбрать .torrent файл
                  </button>
                  <div className="vt-ctx-sep" />
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      onToggleClipboard();
                      setAddMenuOpen(false);
                    }}
                  >
                    <ArgusIcon name={clipboardMonitor ? 'check-square' : 'square'} size={13} />
                    <span>Следить за буфером (1.2с)</span>
                  </button>
                </div>
              )}
            </div>

            <div ref={moreRef} style={{ position: 'relative' }}>
              <button
                type="button"
                className={`argus-btn xs${moreMenuOpen ? ' accent' : ''}`}
                onClick={() => setMoreMenuOpen((v) => !v)}
              >
                <span>Ещё</span>
                <ArgusIcon name="chevron-down" size={11} />
              </button>
              {moreMenuOpen && (
                <div className="vt-ctx-menu" style={{ position: 'absolute', right: 0, top: 'calc(100% + 4px)', minWidth: 210, zIndex: 60 }}>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setMoreMenuOpen(false);
                      (onOpenPlaylistsManager ?? onOpenAddTorrent)();
                    }}
                  >
                    <ArgusIcon name="list-plus" size={13} /> Управление плейлистами
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setMoreMenuOpen(false);
                      onExportJson();
                    }}
                  >
                    <ArgusIcon name="download" size={13} /> Экспорт JSON плейлистов
                  </button>
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setMoreMenuOpen(false);
                      onExportM3uAll();
                    }}
                  >
                    <ArgusIcon name="file-text" size={13} /> Экспорт M3U всех
                  </button>
                  <div className="vt-ctx-sep" />
                  <button
                    type="button"
                    className="vt-ctx-item"
                    onClick={() => {
                      setMoreMenuOpen(false);
                      onDropRamCache();
                    }}
                  >
                    <ArgusIcon name="refresh" size={13} /> Сбросить кэш RAM
                  </button>
                </div>
              )}
            </div>
          </div>
        ) : (
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <button
              type="button"
              className="argus-btn xs"
              onClick={() => (onOpenPlaylistsManager ?? onOpenAddTorrent)()}
              title="Управление плейлистами"
            >
              <ArgusIcon name="list-plus" size={11} />
              <span>Плейлисты</span>
            </button>
            <button
              type="button"
              className="argus-btn xs"
              onClick={() => onDropRamCache()}
              title="Сбросить кэш RAM MatriX"
            >
              <ArgusIcon name="refresh" size={11} />
              <span>RAM</span>
            </button>
            {onHideSlot && (
              <button
                type="button"
                className="slot-hide-btn"
                onClick={onHideSlot}
                title="Скрыть вторую панель быстрых команд на этой вкладке"
              >
                Скрыть
              </button>
            )}
          </div>
        )}
        {selectedCount === 0 && !compact && onHideSlot && (
          <button
            type="button"
            className="slot-hide-btn"
            onClick={onHideSlot}
            title="Скрыть вторую панель быстрых команд на этой вкладке"
          >
            Скрыть
          </button>
        )}
      </div>

      {/* Expandable inline quick-magnet input bar */}
      {magnetOpen && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <input
            type="text"
            className="argus-inp mono"
            autoFocus
            value={magnetDraft}
            onChange={(e) => setMagnetDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                submitQuickMagnet();
              } else if (e.key === 'Escape') {
                setMagnetOpen(false);
              }
            }}
            placeholder="magnet:?xt=urn:btih:… или 40-символьный infohash"
            style={{ flex: 1, minWidth: 200, height: 24, fontSize: 11 }}
          />
          <UiButton variant="primary" size="xs" onClick={submitQuickMagnet}>Добавить</UiButton>
          <UiButton size="xs" onClick={() => setMagnetOpen(false)}>Закрыть</UiButton>
        </div>
      )}
    </div>
  );
};
