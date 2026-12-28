import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Play,
  Pause,
  FileText,
  Star,
  RefreshCw,
  SlidersHorizontal,
  Music,
} from 'lucide-react';
import type { HumTrack } from '../../types/hum';
import type { RowDisplaySettings } from '../../types/tableV2';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { LiteColumnDef } from './liteColumnConfig';
import type { LiteSortState } from './litePrefsStore';
import { LitePoster } from './LitePoster';
import { LiteTableHeaderRow } from './LiteTableHeaderRow';
import { RowSizeSliders } from '../table/RowSizeSliders';
import {
  clampExpandedHeaderScalePct,
  clampExpandedPosterPx,
} from '../../utils/mediaText';
import { logUiAction } from '../../utils/activityLogger';

type MusicSortKey = 'title' | 'artist' | 'duration';
type SortDir = 'asc' | 'desc';

interface LiteMusicViewProps {
  tracks: HumTrack[];
  columns: LiteColumnDef[];
  favoriteTracks: HumTrack[];
  showFavoritesOnly?: boolean;
  lockColumns?: boolean;
  initialSort?: LiteSortState;
  initialScrollTop?: number;
  busy: boolean;
  error: string | null;
  searchQuery: string;
  humPlayer: HumPlayerController;
  lyricsTrackId: string | null;
  rowDisplay: RowDisplaySettings;
  onChangeRowDisplay: (next: RowDisplaySettings) => void;
  onToggleFavorite: (track: HumTrack) => void;
  onToggleLyrics: (track: HumTrack) => void;
  onSortChange?: (sort: LiteSortState) => void;
  onScrollChange?: (scrollTop: number) => void;
  onReorderColumn: (fromId: string, toId: string) => void;
  onResizeColumn: (colId: string, width: number | undefined) => void;
  onToggleColumn: (colId: string) => void;
  onToggleLockColumns: (locked: boolean) => void;
  onResetColumns: () => void;
  onRefresh: () => void;
}

export const LiteMusicView: React.FC<LiteMusicViewProps> = ({
  tracks,
  columns,
  favoriteTracks,
  showFavoritesOnly = false,
  lockColumns = false,
  initialSort,
  initialScrollTop = 0,
  busy,
  error,
  searchQuery,
  humPlayer,
  lyricsTrackId,
  rowDisplay,
  onChangeRowDisplay,
  onToggleFavorite,
  onToggleLyrics,
  onSortChange,
  onScrollChange,
  onReorderColumn,
  onResizeColumn,
  onToggleColumn,
  onToggleLockColumns,
  onResetColumns,
  onRefresh,
}) => {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const restoredScrollRef = useRef(false);
  const [sortKey, setSortKey] = useState<MusicSortKey>((initialSort?.key as MusicSortKey) || 'title');
  const [sortDir, setSortDir] = useState<SortDir>(initialSort?.dir || 'asc');
  const [showSliders, setShowSliders] = useState(false);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);
  const favIds = useMemo(() => new Set(favoriteTracks.map((t) => t.video_id)), [favoriteTracks]);
  const isExpanded = rowDisplay.rowViewMode === 'expanded_poster';

  const toggleSort = (colId: string) => {
    const next = colId as MusicSortKey;
    const nextDir: SortDir = sortKey === next ? (sortDir === 'asc' ? 'desc' : 'asc') : 'asc';
    setSortKey(next);
    setSortDir(nextDir);
    onSortChange?.({ key: next, dir: nextDir });
  };

  const sourceList = showFavoritesOnly ? favoriteTracks : tracks;

  const sorted = useMemo(() => {
    const q = showFavoritesOnly ? searchQuery.trim().toLowerCase() : '';
    const list = q
      ? sourceList.filter(
          (t) =>
            (t.title || '').toLowerCase().includes(q) ||
            (t.artist || '').toLowerCase().includes(q)
        )
      : sourceList;
    const mult = sortDir === 'asc' ? 1 : -1;
    return [...list].sort((a, b) => {
      if (sortKey === 'title') return (a.title || '').localeCompare(b.title || '', 'ru') * mult;
      if (sortKey === 'artist') return (a.artist || '').localeCompare(b.artist || '', 'ru') * mult;
      return ((a.duration_sec || 0) - (b.duration_sec || 0)) * mult;
    });
  }, [sourceList, showFavoritesOnly, searchQuery, sortKey, sortDir]);

  useEffect(() => {
    if (restoredScrollRef.current || !wrapRef.current || initialScrollTop <= 0) return;
    wrapRef.current.scrollTop = initialScrollTop;
    restoredScrollRef.current = true;
  }, [initialScrollTop, sorted.length]);

  const handleTrackClick = (track: HumTrack, fromCover = false) => {
    const isCurrent = humPlayer.currentTrack?.video_id === track.video_id;
    const isPlayingThis = isCurrent && humPlayer.isPlaying;
    if (fromCover) {
      logUiAction('Лайт-режим', 'ok', isPlayingThis ? 'Пауза музыки по обложке' : 'Запуск музыки по обложке', track.title);
    }
    if (isCurrent) {
      void humPlayer.togglePlay();
    } else {
      void humPlayer.playTrack(track, sorted);
    }
  };

  const switchMode = (nextMode: RowDisplaySettings['rowViewMode']) => {
    logUiAction('Лайт-режим', 'ok', 'Изменён вид строк', `${nextMode === 'expanded_poster' ? 'Расширенный с постером' : 'Компактный'} (Музыка)`);
    onChangeRowDisplay({ ...rowDisplay, rowViewMode: nextMode });
  };

  if (busy && sorted.length === 0 && !showFavoritesOnly) {
    return <div className="lite-empty">Загружаем популярную музыку…</div>;
  }

  if (sorted.length === 0) {
    return (
      <div className="lite-empty">
        <p>
          {showFavoritesOnly
            ? 'В «Избранном» пока нет песен. Нажимайте звёздочку рядом с понравившейся песней.'
            : (error || 'Треки пока не загружены. Попробуйте выбрать подборку выше или нажать «Загрузить музыку».')}
        </p>
        {!showFavoritesOnly && (
          <button type="button" className="lite-btn lite-btn-play lite-btn-lg" onClick={onRefresh}>
            <RefreshCw size={17} />
            <span>Загрузить музыку</span>
          </button>
        )}
      </div>
    );
  }

  const posterPx = clampExpandedPosterPx(rowDisplay.expandedPosterPx);
  const scale = clampExpandedHeaderScalePct(rowDisplay.expandedHeaderScalePct) / 100;
  const estUpperH = Math.round(70 * scale);
  const lineH = Math.round(17 * Math.max(0.9, Math.min(1.15, scale)));
  const availDescH = Math.max(0, posterPx - estUpperH - 22);
  const clampLines = rowDisplay.expandedShowDesc && availDescH >= lineH ? Math.max(1, Math.min(5, Math.floor(availDescH / lineH))) : 0;

  return (
    <div className="lite-unified-table-wrap">
      <div className="lite-table-toolbar">
        <div className="lite-table-toolbar-group">
          <button
            type="button"
            className={`lite-chip${!isExpanded ? ' active' : ''}`}
            onClick={() => switchMode('compact')}
          >
            Компактный
          </button>
          <button
            type="button"
            className={`lite-chip${isExpanded ? ' active' : ''}`}
            onClick={() => switchMode('expanded_poster')}
          >
            Расширенный с постером
          </button>
          {isExpanded && (
            <>
              <button
                type="button"
                className={`lite-chip${sortKey === 'title' ? ' active' : ''}`}
                onClick={() => toggleSort('title')}
              >
                Название {sortKey === 'title' ? (sortDir === 'asc' ? '↑' : '↓') : ''}
              </button>
              <button
                type="button"
                className={`lite-chip${sortKey === 'artist' ? ' active' : ''}`}
                onClick={() => toggleSort('artist')}
              >
                Артист {sortKey === 'artist' ? (sortDir === 'asc' ? '↑' : '↓') : ''}
              </button>
              <button
                type="button"
                className={`lite-chip${sortKey === 'duration' ? ' active' : ''}`}
                onClick={() => toggleSort('duration')}
              >
                Время {sortKey === 'duration' ? (sortDir === 'asc' ? '↑' : '↓') : ''}
              </button>
            </>
          )}
        </div>

        <button
          type="button"
          className={`lite-btn lite-btn-sm${showSliders ? ' active-lyrics' : ''}`}
          onClick={() => setShowSliders((v) => !v)}
          title="Настроить размер постера, верхний блок и описание"
        >
          <SlidersHorizontal size={14} />
          <span>Настройка вида</span>
        </button>
      </div>

      {showSliders && (
        <div className="lite-inline-sliders">
          <RowSizeSliders
            compact
            hideWidthScale
            scopeLabel="Музыка (Лайт)"
            rowHeightPx={56}
            defaultRowHeightPx={56}
            isCustomHeight={false}
            widthScalePct={100}
            rowViewMode={rowDisplay.rowViewMode}
            expandedPosterPx={rowDisplay.expandedPosterPx}
            expandedHeaderScalePct={rowDisplay.expandedHeaderScalePct}
            expandedShowDesc={rowDisplay.expandedShowDesc}
            descCheckboxLabel="Показывать альбом и описание трека"
            onChangeRowViewMode={(m) => onChangeRowDisplay({ ...rowDisplay, rowViewMode: m })}
            onChangeExpandedPosterPx={(px) => onChangeRowDisplay({ ...rowDisplay, expandedPosterPx: px })}
            onChangeExpandedHeaderScalePct={(pct) => onChangeRowDisplay({ ...rowDisplay, expandedHeaderScalePct: pct })}
            onChangeExpandedShowDesc={(show) => onChangeRowDisplay({ ...rowDisplay, expandedShowDesc: show })}
            onChangeRowHeight={() => undefined}
            onResetRowHeight={() => undefined}
            onChangeWidthScale={() => undefined}
            onResetWidthScale={() => undefined}
          />
        </div>
      )}

      <div
        className="lite-table-wrap"
        ref={wrapRef}
        onScroll={(e) => onScrollChange?.(e.currentTarget.scrollTop)}
      >
        {isExpanded ? (
          <div className="lite-exp-list">
            {sorted.map((track) => {
              const isCurrent = humPlayer.currentTrack?.video_id === track.video_id;
              const isPlayingThis = isCurrent && humPlayer.isPlaying;
              const isLyricsActive = lyricsTrackId === track.video_id;
              const isFav = favIds.has(track.video_id);
              const descLine = [
                track.album ? `Альбом: ${track.album}` : '',
                track.artist ? `Исполнитель: ${track.artist}` : '',
                'YouTube Music · Hum',
              ]
                .filter(Boolean)
                .join(' · ');

              return (
                <div
                  key={track.video_id}
                  className={`vt-exp-card${isCurrent ? ' is-playing' : ''}`}
                  style={
                    {
                      '--exp-poster-h': `${posterPx}px`,
                      '--exp-poster-w': `${posterPx}px`,
                      '--exp-scale': String(scale),
                    } as React.CSSProperties
                  }
                  onClick={() => handleTrackClick(track, false)}
                >
                  <div className="vt-exp-poster-col">
                    <button
                      type="button"
                      className={`vt-exp-poster-btn${isPlayingThis ? ' is-playing' : ''}`}
                      title={isPlayingThis ? 'Пауза' : 'Слушать'}
                      aria-label={`${isPlayingThis ? 'Пауза' : 'Слушать'}: ${track.title}`}
                      style={{
                        background: 'linear-gradient(145deg, rgba(var(--accent-rgb), 0.24), rgba(15, 23, 42, 0.95))',
                      }}
                      onClick={(e) => {
                        e.stopPropagation();
                        handleTrackClick(track, true);
                      }}
                    >
                      {track.cover_url ? (
                        <img src={track.cover_url} alt={track.title} loading="lazy" />
                      ) : (
                        <Music size={Math.max(22, Math.round(posterPx * 0.28))} />
                      )}
                      <span className="vt-exp-poster-overlay" aria-hidden="true">
                        {isPlayingThis ? (
                          <Pause size={posterPx >= 130 ? 22 : 17} fill="currentColor" />
                        ) : (
                          <Play size={posterPx >= 130 ? 22 : 17} fill="currentColor" />
                        )}
                        {posterPx >= 120 && <span>{isPlayingThis ? 'Пауза' : 'Слушать'}</span>}
                      </span>
                    </button>
                  </div>

                  <div className="vt-exp-body">
                    <div className="vt-exp-top">
                      <div className="vt-exp-title-row">
                        <span className="vt-exp-title" title={track.title}>{track.title}</span>
                        {isPlayingThis && <span className="vt-exp-tag accent">Играет</span>}
                        {isFav && <span className="vt-exp-tag emerald">Избранное</span>}
                      </div>

                      <div className="vt-exp-subtitle">
                        {track.artist || '—'}{track.album ? ` · ${track.album}` : ''}
                      </div>

                      <div className="vt-exp-meta-bar" onClick={(e) => e.stopPropagation()}>
                        <div className="vt-exp-actions">
                          <button
                            type="button"
                            className={`lite-btn lite-btn-play lite-btn-sm${isPlayingThis ? ' active' : ''}`}
                            onClick={() => handleTrackClick(track, false)}
                          >
                            {isPlayingThis ? <Pause size={14} /> : <Play size={14} />}
                            <span>{isPlayingThis ? 'Пауза' : 'Слушать'}</span>
                          </button>
                          <button
                            type="button"
                            className={`lite-btn lite-btn-dl lite-btn-sm${isLyricsActive ? ' active-lyrics' : ''}`}
                            onClick={() => onToggleLyrics(track)}
                            title={isLyricsActive ? 'Закрыть текст песни' : 'Показать текст песни'}
                          >
                            <FileText size={14} />
                            <span>Текст</span>
                          </button>
                          <button
                            type="button"
                            className={`lite-fav-btn${isFav ? ' active' : ''}`}
                            onClick={() => onToggleFavorite(track)}
                            title={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                            aria-label={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                          >
                            <Star size={16} fill={isFav ? 'currentColor' : 'none'} />
                          </button>
                        </div>

                        <div className="vt-exp-chips">
                          <span className="vt-exp-muted tnum">{track.duration || '—'}</span>
                          <span className="vt-exp-pill engine">Hum</span>
                        </div>
                      </div>
                    </div>

                    {rowDisplay.expandedShowDesc && clampLines > 0 && (
                      <div className="vt-exp-desc-wrap">
                        <div className="vt-exp-desc" style={{ WebkitLineClamp: clampLines }}>
                          {descLine}
                        </div>
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <table className="lite-table is-fixed">
            <LiteTableHeaderRow
              allColumns={columns}
              visibleColumns={visibleCols}
              lockColumns={lockColumns}
              sortKey={sortKey}
              sortDir={sortDir}
              onToggleSort={toggleSort}
              onReorderColumn={onReorderColumn}
              onResizeColumn={onResizeColumn}
              onToggleColumn={onToggleColumn}
              onToggleLockColumns={onToggleLockColumns}
              onResetColumns={onResetColumns}
            />
            <tbody>
              {sorted.map((track) => {
                const isCurrent = humPlayer.currentTrack?.video_id === track.video_id;
                const isPlayingThis = isCurrent && humPlayer.isPlaying;
                const isLyricsActive = lyricsTrackId === track.video_id;
                const isFav = favIds.has(track.video_id);
                return (
                  <tr
                    key={track.video_id}
                    className={isPlayingThis ? 'is-playing' : undefined}
                    onClick={() => handleTrackClick(track, false)}
                  >
                    {visibleCols.map((col) => {
                      switch (col.id) {
                        case 'title':
                          return (
                            <td key={col.id} className={col.className}>
                              <div className="lite-cell-media">
                                <LitePoster
                                  posterUrl={track.cover_url}
                                  title={track.title}
                                  kind="audio"
                                  size="square"
                                  posterAction={() => handleTrackClick(track, true)}
                                  posterActionLabel=""
                                  posterActionIcon={isPlayingThis ? 'pause' : 'play'}
                                  posterActionTooltip={isPlayingThis ? 'Пауза' : 'Слушать'}
                                />
                                <div className="lite-cell-text">
                                  <div className="lite-row-title-line is-nowrap">
                                    <button
                                      type="button"
                                      className={`lite-fav-btn${isFav ? ' active' : ''}`}
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        onToggleFavorite(track);
                                      }}
                                      title={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                                      aria-label={isFav ? 'Убрать из избранного' : 'Добавить в избранное'}
                                    >
                                      <Star size={16} fill={isFav ? 'currentColor' : 'none'} />
                                    </button>
                                    <span className="lite-row-title">{track.title}</span>
                                  </div>
                                  {track.album && <span className="lite-cell-desc">{track.album}</span>}
                                </div>
                              </div>
                            </td>
                          );
                        case 'artist':
                          return (
                            <td key={col.id} className={col.className}>
                              <span className="lite-val-bold">{track.artist || '—'}</span>
                            </td>
                          );
                        case 'duration':
                          return (
                            <td key={col.id} className={col.className}>
                              <span className="lite-badge lite-badge-size">{track.duration || '—'}</span>
                            </td>
                          );
                        case 'actions':
                          return (
                            <td key={col.id} className={col.className} onClick={(e) => e.stopPropagation()}>
                              <div className="lite-actions-grid cols-2">
                                <button
                                  type="button"
                                  className={`lite-btn lite-btn-play${isPlayingThis ? ' active' : ''}`}
                                  onClick={() => handleTrackClick(track, false)}
                                >
                                  {isPlayingThis ? <Pause size={16} /> : <Play size={16} />}
                                  <span>{isPlayingThis ? 'Пауза' : 'Слушать'}</span>
                                </button>
                                <button
                                  type="button"
                                  className={`lite-btn lite-btn-dl${isLyricsActive ? ' active-lyrics' : ''}`}
                                  onClick={() => onToggleLyrics(track)}
                                  title={isLyricsActive ? 'Закрыть текст песни' : 'Показать текст песни'}
                                >
                                  <FileText size={15} />
                                  <span>Текст</span>
                                </button>
                              </div>
                            </td>
                          );
                        default:
                          return <td key={col.id} className={col.className}>—</td>;
                      }
                    })}
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </div>
  );
};

