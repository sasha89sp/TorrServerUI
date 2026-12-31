import React, { useEffect, useMemo, useRef, useState } from 'react';
import { humBridge } from '../../api/humBridge';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { HumWorkspaceController } from '../../hooks/useHumWorkspace';
import type { CenterSlotKey, DesignConfig, LayoutConfig, MediaRow } from '../../types/argus';
import type { HumAlbum, HumArtist, HumPlaylist, HumSearchFilter } from '../../types/hum';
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
  onClearSelection?: () => void;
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
  onClearSelection,
  onUpdateTableConfig,
  onOpenTableConfig,
  onToast,
}) => {
  const [tableFilter, setTableFilter] = useState('');
  const [newPlOpen, setNewPlOpen] = useState(false);
  const [newPlDraft, setNewPlDraft] = useState('');
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [bulkMoveAnchor, setBulkMoveAnchor] = useState<{ x: number; y: number } | null>(null);
  const onClearRef = useRef(onClearSelection);
  onClearRef.current = onClearSelection;

  useEffect(() => {
    setBulkMoveAnchor(null);
    onClearRef.current?.();
  }, [ws.subView, ws.libTab]);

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
  const filteredRows = useMemo(() => {
    const q = tableFilter.trim().toLowerCase();
    if (!q) return ws.rows;
    return ws.rows.filter((r) =>
      `${r.title} ${r.artist || ''} ${r.album || ''} ${r.raw_name || ''} ${r.description || ''}`
        .toLowerCase()
        .includes(q)
    );
  }, [ws.rows, tableFilter]);

  const selectedRows = useMemo(() => {
    const inFiltered = filteredRows.filter((r) => checkedIds.has(r.id));
    return inFiltered.length > 0 ? inFiltered : ws.rows.filter((r) => checkedIds.has(r.id));
  }, [filteredRows, ws.rows, checkedIds]);

  const activePlaylistId =
    ws.subView === 'library' && ws.libTab !== 'history' ? ws.libTab : undefined;
  const activePlaylistName = activePlaylistId
    ? ws.tabPlaylists.find((p) => p.id === activePlaylistId)?.name
    : undefined;

  return (
    <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
      {/* Slot 4: Панель поиска */}
      {showSearchSlot && (
        <DualSearchBar
          className="center-slot-bar"
          query={ws.query}
          onQueryChange={ws.setQuery}
          onSubmit={(override) => {
            ws.setActivePreset('');
            void ws.runSearch(ws.filter, override);
          }}
          searchInputRef={searchInputRef}
          searchHistoryScope="tab_hum"
          searchHistoryLabel="Недавние запросы Hum"
          searchPlaceholder="Hum: поиск трека, артиста, альбома…"
          submitBusy={ws.loading}
          submitLabel="Найти"
          tableFilter={tableFilter}
          onTableFilterChange={setTableFilter}
          tableFilterPlaceholder="Фильтр треков…"
          tableFilterHistoryScope="filter_hum"
          rightControls={
            <>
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
            </>
          }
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
                {ws.tabPlaylists.map((pl) => {
                  const active = ws.libTab === pl.id;
                  const isSystem = pl.is_system || pl.id === SYSTEM_FAVORITES_ID;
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
                        onClick={() => ws.setLibTab(pl.id)}
                        onDoubleClick={() => {
                          if (!isSystem) {
                            setRenamingId(pl.id);
                            setRenameDraft(pl.name);
                          }
                        }}
                        title={isSystem ? 'Приоритетный плейлист Hum' : 'Двойной клик для переименования'}
                      >
                        {pl.name} ({isSystem ? ws.likedTracks.length : pl.itemKeys.length})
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
                <button
                  type="button"
                  className={`argus-btn xs${ws.libTab === 'history' ? ' accent' : ''}`}
                  onClick={() => ws.setLibTab('history')}
                >
                  История ({ws.historyTracks.length})
                </button>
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
                      placeholder="Название…"
                      style={{ height: 22, width: 115, fontSize: 11, padding: '0 6px' }}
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
                    title="Создать свой плейлист Hum"
                  >
                    <ArgusIcon name="plus" size={10} /> Плейлист
                  </button>
                )}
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
                  title="Какой плейлист Hum открывать по умолчанию"
                >
                  <option value="last_used">Старт: Последний</option>
                  <option value="always_favorites">Старт: ★ Избранное</option>
                  {ws.tabPlaylists.map((pl) => (
                    <option key={pl.id} value={`specific:${pl.id}`}>
                      Старт: {pl.name}
                    </option>
                  ))}
                </select>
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
              activePlaylistId
                ? 'Перенести или скопировать выбранные треки в другой плейлист Hum'
                : 'Добавить выбранные треки в плейлист Hum'
            }
          >
            <ArgusIcon name={activePlaylistId ? 'refresh' : 'plus'} size={11} />
            <span>{activePlaylistId ? 'Перенести…' : 'В плейлист…'}</span>
          </button>
          {activePlaylistId && (
            <button
              type="button"
              className="argus-btn xs rose"
              onClick={() =>
                void ws.handleBulkRemoveFromPlaylist(activePlaylistId, selectedRows).then(() => {
                  onClearSelection?.();
                })
              }
              title={`Убрать выбранные треки из «${activePlaylistName || activePlaylistId}»`}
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
        rows={filteredRows}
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
          subtitle="Личные плейлисты Hum"
          currentPlaylistId={ws.subView === 'library' && ws.libTab !== 'history' ? ws.libTab : undefined}
          currentPlaylistName={
            ws.subView === 'library' && ws.libTab !== 'history'
              ? ws.tabPlaylists.find((p) => p.id === ws.libTab)?.name
              : undefined
          }
          onToggle={ws.handleTogglePlaylistTrack}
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
              p.id === SYSTEM_FAVORITES_ID ? ws.likedTracks.length : p.itemKeys.length,
          }))}
          currentPlaylistId={activePlaylistId}
          currentPlaylistName={activePlaylistName}
          subtitle="Личные плейлисты Hum"
          onMoveToPlaylist={async (toId) => {
            await ws.handleBulkMoveBetweenPlaylists(activePlaylistId, toId, selectedRows, false);
            onClearSelection?.();
            setBulkMoveAnchor(null);
          }}
          onCopyToPlaylist={async (toId) => {
            await ws.handleBulkMoveBetweenPlaylists(activePlaylistId, toId, selectedRows, true);
            onClearSelection?.();
            setBulkMoveAnchor(null);
          }}
          onCreateAndMove={async (name) => {
            await ws.handleBulkCreateAndMovePlaylist(name, activePlaylistId, selectedRows);
            onClearSelection?.();
            setBulkMoveAnchor(null);
          }}
          onClose={() => setBulkMoveAnchor(null)}
        />
      )}
    </div>
  );
};
