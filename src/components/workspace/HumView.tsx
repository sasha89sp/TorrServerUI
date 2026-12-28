import React, { useEffect, useRef, useState } from 'react';
import { humBridge } from '../../api/humBridge';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { HumWorkspaceController } from '../../hooks/useHumWorkspace';
import type { CenterSlotKey, DesignConfig, LayoutConfig, MediaRow } from '../../types/argus';
import type { HumAlbum, HumArtist, HumPlaylist, HumSearchFilter } from '../../types/hum';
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

const HUM_QUICK_PRESETS: { label: string; query: string }[] = [
  { label: 'РФ', query: 'русские хиты новинки' },
  { label: 'Зарубеж.', query: 'top global pop hits' },
  { label: 'Рок', query: 'русский рок лучшие' },
  { label: 'Электро', query: 'deep house electronic mix' },
  { label: 'Lo-Fi', query: 'lofi chill beats' },
  { label: 'В дорогу', query: 'музыка в дорогу хиты' },
];

const FILTER_LABELS: { id: HumSearchFilter; label: string }[] = [
  { id: 'songs', label: 'Песни' },
  { id: 'albums', label: 'Альбомы' },
  { id: 'artists', label: 'Артисты' },
  { id: 'playlists', label: 'Плейлисты' },
  { id: 'all', label: 'Все' },
];

const HumAlbumCover: React.FC<{ url?: string; size?: number }> = ({ url, size = 82 }) => {
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    setFailed(false);
  }, [url]);

  if (!url || failed) {
    return (
      <div
        style={{
          width: '100%',
          height: size,
          borderRadius: 4,
          marginBottom: 5,
          background: 'linear-gradient(135deg, var(--bg-elevated), var(--bg-input))',
          border: '1px solid var(--border-soft)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--text-dim)',
        }}
      >
        <ArgusIcon name="disc" size={24} />
      </div>
    );
  }

  return (
    <img
      src={url}
      alt=""
      loading="lazy"
      onError={() => setFailed(true)}
      style={{
        width: '100%',
        height: size,
        objectFit: 'cover',
        borderRadius: 4,
        marginBottom: 5,
        border: '1px solid var(--border-soft)',
        display: 'block',
      }}
    />
  );
};

interface HumViewProps {
  ws: HumWorkspaceController;
  player: HumPlayerController;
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
  showPlaylistsSlot?: boolean;
  showAlbumsSlot?: boolean;
  searchInputRef?: React.RefObject<HTMLInputElement | null>;
  telemetryBar?: React.ReactNode;
  onHideCenterSlot: (slot: CenterSlotKey) => void;
  onSelectRow: (row: MediaRow) => void;
  onToggleCheck: (id: string) => void;
  onToggleCheckAll: () => void;
  onUpdateTableConfig: (next: TableV2Config, undoLabel?: string) => void;
  onOpenTableConfig: (tab?: 'columns' | 'view' | 'summary') => void;
  onToast: (msg: string) => void;
}

export const HumView: React.FC<HumViewProps> = ({
  ws,
  player,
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
  showPlaylistsSlot = true,
  showAlbumsSlot = true,
  searchInputRef,
  telemetryBar,
  onHideCenterSlot,
  onSelectRow,
  onToggleCheck,
  onToggleCheckAll,
  onUpdateTableConfig,
  onOpenTableConfig,
  onToast,
}) => {
  const [histOpen, setHistOpen] = useState(false);
  const [histEnabled, setHistEnabled] = useState(() => isSearchHistoryEnabled());
  const [histItems, setHistItems] = useState<string[]>(() => getSearchHistory('tab_hum'));
  const searchWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const sync = () => {
      setHistEnabled(isSearchHistoryEnabled());
      setHistItems(getSearchHistory('tab_hum'));
    };
    window.addEventListener(SEARCH_HISTORY_EVENT, sync);
    return () => window.removeEventListener(SEARCH_HISTORY_EVENT, sync);
  }, []);

  useEffect(() => {
    if (!histOpen) return;
    const onDown = (e: MouseEvent) => {
      if (searchWrapRef.current && !searchWrapRef.current.contains(e.target as Node)) {
        setHistOpen(false);
      }
    };
    window.addEventListener('mousedown', onDown);
    return () => window.removeEventListener('mousedown', onDown);
  }, [histOpen]);

  const curAlbums: HumAlbum[] =
    ws.subView === 'explore'
      ? ws.homeData?.albums || []
      : ws.subView === 'search'
        ? ws.searchData?.albums || []
        : ws.subView === 'browse'
          ? ws.browseData?.albums || []
          : [];

  const curArtists: HumArtist[] =
    ws.subView === 'explore'
      ? ws.homeData?.artists || []
      : ws.subView === 'search'
        ? ws.searchData?.artists || []
        : [];

  const curPlaylists: HumPlaylist[] =
    ws.subView === 'explore'
      ? ws.homeData?.playlists || []
      : ws.subView === 'search'
        ? ws.searchData?.playlists || []
        : ws.subView === 'browse'
          ? ws.browseData?.playlists || []
          : [];

  const hasPlaylistContent = ws.subView === 'browse' || curPlaylists.length > 0;
  const hasAlbumContent = ws.showAlbums && (curAlbums.length > 0 || curArtists.length > 0);
  const canPlayAll = ws.activeTracks.length > 0;
  const qLow = ws.query.trim().toLowerCase();
  const visibleHist = qLow ? histItems.filter((x) => x.toLowerCase().includes(qLow)) : histItems;

  return (
    <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      {/* Slot 4: Панель поиска */}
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
            flexShrink: 0,
          }}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              setHistOpen(false);
              ws.setActivePreset('');
              void ws.runSearch(ws.filter);
            }}
            style={{ flex: '1 1 240px', maxWidth: 560, display: 'flex', alignItems: 'center', gap: 6 }}
          >
            <div className="search-box" ref={searchWrapRef} style={{ flex: 1, position: 'relative' }}>
              <span className="search-ico" style={{ left: 9 }}>
                <ArgusIcon name="search" size={13} />
              </span>
              <input
                ref={searchInputRef}
                type="text"
                className="argus-inp"
                style={{ width: '100%', paddingLeft: 28, paddingRight: ws.query ? 28 : 48, height: 27 }}
                value={ws.query}
                onFocus={() => setHistOpen(true)}
                onChange={(e) => ws.setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') setHistOpen(false);
                }}
                placeholder="Hum: трек, артист, альбом…"
              />
              {ws.query ? (
                <button
                  type="button"
                  className="btn-icon"
                  style={{ position: 'absolute', right: 4, width: 20, height: 20 }}
                  onClick={() => ws.setQuery('')}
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
                    <span>Недавние запросы Hum</span>
                    <button
                      type="button"
                      className="argus-btn xs"
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => clearSearchHistory('tab_hum')}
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
                          ws.setQuery(item);
                          setHistOpen(false);
                          void ws.runSearch(ws.filter, item);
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
                        onClick={() => removeSearchHistoryItem('tab_hum', item)}
                      >
                        <ArgusIcon name="x" size={11} />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
            <button type="submit" className="argus-btn xs primary" style={{ height: 27 }} disabled={ws.loading}>
              {ws.loading ? '…' : 'Найти'}
            </button>
          </form>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
            <button
              type="button"
              className="btn-icon"
              disabled={ws.loading}
              onClick={() => void ws.loadExplore()}
              title="Обновить подборку"
            >
              <ArgusIcon name="refresh" size={13} />
            </button>
            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('search')}
              title="Скрыть панель поиска на этой вкладке"
            >
              Скрыть
            </button>
          </div>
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
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <div className="seg-row" style={{ width: 'auto', flexShrink: 0 }}>
              <button
                type="button"
                className={`seg-btn${ws.subView === 'explore' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => ws.setSubView('explore')}
              >
                Подборка
              </button>
              <button
                type="button"
                className={`seg-btn${ws.subView === 'search' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => ws.setSubView('search')}
              >
                Поиск
              </button>
              <button
                type="button"
                className={`seg-btn${ws.subView === 'queue' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => ws.setSubView('queue')}
              >
                Очередь ({player.queue.length})
              </button>
              <button
                type="button"
                className={`seg-btn${ws.subView === 'library' ? ' active' : ''}`}
                style={{ padding: '0 9px' }}
                onClick={() => {
                  ws.refreshLibrary();
                  ws.setSubView('library');
                }}
              >
                Медиатека ({ws.likedTracks.length})
              </button>
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
            {canPlayAll && (
              <button
                type="button"
                className="argus-btn xs accent"
                onClick={() => void player.playTrack(ws.activeTracks[0], ws.activeTracks)}
              >
                <ArgusIcon name="play" size={11} />
                <span>Играть всё</span>
              </button>
            )}
            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('quick_1')}
              title="Скрыть верхнюю панель команд"
            >
              Скрыть
            </button>
          </div>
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
            {HUM_QUICK_PRESETS.map((p) => (
              <button
                key={p.label}
                type="button"
                className={`argus-btn xs${ws.activePreset === p.label ? ' accent' : ''}`}
                onClick={() => {
                  ws.setActivePreset(p.label);
                  ws.setQuery(p.query);
                  void ws.runSearch('songs', p.query);
                }}
              >
                {p.label}
              </button>
            ))}

            {ws.subView === 'search' && (
              <>
                <span style={{ width: 1, height: 14, background: 'var(--border)', margin: '0 2px' }} />
                {FILTER_LABELS.map((f) => (
                  <button
                    key={f.id}
                    type="button"
                    className={`argus-btn xs${ws.filter === f.id ? ' accent' : ''}`}
                    onClick={() => {
                      ws.setFilter(f.id);
                      if (ws.query.trim()) void ws.runSearch(f.id);
                    }}
                  >
                    {f.label}
                  </button>
                ))}
              </>
            )}

            {ws.subView === 'queue' && (
              <>
                <span style={{ width: 1, height: 14, background: 'var(--border)', margin: '0 2px' }} />
                <button type="button" className={`argus-btn xs${player.radioEnabled ? ' accent' : ''}`} onClick={player.toggleRadio}>
                  <ArgusIcon name="radio" size={11} />
                  <span>{player.radioEnabled ? 'Радио ∞ ВКЛ' : 'Радио ∞ ВЫКЛ'}</span>
                </button>
                {player.queue.length > 0 && (
                  <button type="button" className="argus-btn xs rose" onClick={player.clearQueue}>
                    Очистить очередь
                  </button>
                )}
              </>
            )}

            {ws.subView === 'library' && (
              <>
                <span style={{ width: 1, height: 14, background: 'var(--border)', margin: '0 2px' }} />
                <button
                  type="button"
                  className={`argus-btn xs${ws.libTab === 'liked' ? ' accent' : ''}`}
                  onClick={() => ws.setLibTab('liked')}
                >
                  Любимые ({ws.likedTracks.length})
                </button>
                <button
                  type="button"
                  className={`argus-btn xs${ws.libTab === 'history' ? ' accent' : ''}`}
                  onClick={() => ws.setLibTab('history')}
                >
                  История ({ws.historyTracks.length})
                </button>
                {ws.libTab === 'history' && ws.historyTracks.length > 0 && (
                  <button
                    type="button"
                    className="argus-btn xs rose"
                    onClick={() =>
                      void humBridge.clearHistory().then(() => {
                        ws.refreshLibrary();
                        onToast('История Hum очищена');
                      })
                    }
                  >
                    Очистить историю
                  </button>
                )}
              </>
            )}
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
            {(ws.subView === 'explore' || ws.subView === 'search') && (
              <button
                type="button"
                className={`argus-btn xs${ws.showAlbums ? ' accent' : ''}`}
                onClick={() => ws.setShowAlbums((v) => !v)}
              >
                {ws.showAlbums ? 'Свернуть альбомы' : 'Альбомы'}
              </button>
            )}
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

      {/* Slot 7: Панель «Плейлисты» (и заголовок открытого альбома/плейлиста) */}
      {showPlaylistsSlot && hasPlaylistContent && (
        <div
          className="center-slot-bar"
          style={{
            padding: '7px 12px',
            borderBottom: '1px solid var(--border-soft)',
            background: 'var(--bg-surface)',
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
            {ws.subView === 'browse' ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
                <button
                  type="button"
                  className="argus-btn xs"
                  onClick={() => ws.setSubView(ws.searchData ? 'search' : 'explore')}
                >
                  ← Назад
                </button>
                {ws.browseData?.cover_url && (
                  <img
                    src={ws.browseData.cover_url}
                    alt=""
                    style={{ width: 34, height: 34, borderRadius: 5, objectFit: 'cover', border: '1px solid var(--border)' }}
                  />
                )}
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ fontSize: 12.6, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                    {ws.browseData?.title || 'Загрузка…'}
                  </div>
                  {ws.browseData?.subtitle && (
                    <div style={{ fontSize: 11, color: 'var(--text-muted)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                      {ws.browseData.subtitle}
                    </div>
                  )}
                </div>
                {ws.browseData?.tracks.length ? (
                  <button
                    type="button"
                    className="argus-btn xs"
                    onClick={() => void player.startRadioFromTrack(ws.browseData!.tracks[0])}
                  >
                    <ArgusIcon name="radio" size={12} />
                    <span>Радио ∞</span>
                  </button>
                ) : null}
              </div>
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', flex: 1 }}>
                <span style={{ fontSize: 10.5, color: 'var(--text-dim)', textTransform: 'uppercase' }}>Плейлисты:</span>
                {curPlaylists.map((pl) => (
                  <button
                    key={pl.browse_id}
                    type="button"
                    className="argus-btn xs"
                    onClick={() => void ws.openBrowse(pl.browse_id)}
                  >
                    <ArgusIcon name="list-music" size={12} />
                    <span>{pl.title}</span>
                    {pl.author && <span style={{ color: 'var(--text-dim)', fontSize: 10.2 }}>· {pl.author}</span>}
                  </button>
                ))}
              </div>
            )}

            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('playlists')}
              title="Скрыть панель плейлистов"
            >
              Скрыть
            </button>
          </div>
        </div>
      )}

      {/* Slot 8: Панель «Альбомы» */}
      {showAlbumsSlot && hasAlbumContent && (
        <div
          className="center-slot-bar"
          style={{
            padding: '8px 12px',
            borderBottom: '1px solid var(--border-soft)',
            background: 'var(--bg-chrome)',
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
            flexShrink: 0,
            maxHeight: 205,
            overflowY: 'auto',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
            <span style={{ fontSize: 10.5, color: 'var(--text-dim)', textTransform: 'uppercase', letterSpacing: '0.03em' }}>
              Альбомы и исполнители
            </span>
            <button
              type="button"
              className="slot-hide-btn"
              onClick={() => onHideCenterSlot('albums')}
              title="Скрыть панель альбомов"
            >
              Скрыть
            </button>
          </div>

          {curAlbums.length > 0 && (
            <div style={{ display: 'flex', gap: 8, overflowX: 'auto', paddingBottom: 3 }}>
              {curAlbums.map((a) => {
                const subtitle = [a.artist, a.year].filter(Boolean).join(' · ');
                return (
                  <button
                    key={a.browse_id}
                    type="button"
                    onClick={() => void ws.openBrowse(a.browse_id)}
                    style={{
                      width: 92,
                      flexShrink: 0,
                      textAlign: 'left',
                      padding: 5,
                      borderRadius: 'var(--radius)',
                      border: '1px solid var(--border)',
                      background: 'var(--bg-surface)',
                      color: 'var(--text)',
                      cursor: 'pointer',
                      fontFamily: 'inherit',
                      display: 'flex',
                      flexDirection: 'column',
                    }}
                  >
                    <HumAlbumCover url={a.cover_url} size={74} />
                    <div
                      style={{
                        fontSize: 11.5,
                        fontWeight: 600,
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                      title={a.title}
                    >
                      {a.title}
                    </div>
                    <div
                      style={{
                        fontSize: 10.5,
                        color: 'var(--text-muted)',
                        whiteSpace: 'nowrap',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                      }}
                      title={subtitle}
                    >
                      {subtitle || 'Альбом'}
                    </div>
                  </button>
                );
              })}
            </div>
          )}

          {curArtists.length > 0 && (
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
              {curArtists.map((ar) => (
                <button
                  key={ar.browse_id}
                  type="button"
                  className="argus-btn xs"
                  onClick={() => void ws.openBrowse(ar.browse_id)}
                >
                  <ArgusIcon name="mic" size={11} />
                  <span>{ar.name}</span>
                  {ar.subscribers && <span style={{ color: 'var(--text-dim)', fontSize: 10 }}>· {ar.subscribers}</span>}
                </button>
              ))}
            </div>
          )}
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
