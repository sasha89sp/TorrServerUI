import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Play,
  Pause,
  FileText,
  Star,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  RefreshCw,
  GripVertical,
} from 'lucide-react';
import type { HumTrack } from '../../types/hum';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { LiteColumnDef } from './liteColumnConfig';
import type { LiteSortState } from './litePrefsStore';
import { LitePoster } from './LitePoster';
import { useLiteColDrag } from './useLiteColDrag';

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
  onToggleFavorite: (track: HumTrack) => void;
  onToggleLyrics: (track: HumTrack) => void;
  onSortChange?: (sort: LiteSortState) => void;
  onScrollChange?: (scrollTop: number) => void;
  onReorderColumn: (fromId: string, toId: string) => void;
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
  onToggleFavorite,
  onToggleLyrics,
  onSortChange,
  onScrollChange,
  onReorderColumn,
  onRefresh,
}) => {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const restoredScrollRef = useRef(false);
  const [sortKey, setSortKey] = useState<MusicSortKey>((initialSort?.key as MusicSortKey) || 'title');
  const [sortDir, setSortDir] = useState<SortDir>(initialSort?.dir || 'asc');
  const { overColId, getHeaderDragProps } = useLiteColDrag(onReorderColumn, lockColumns);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);
  const favIds = useMemo(() => new Set(favoriteTracks.map((t) => t.video_id)), [favoriteTracks]);

  const toggleSort = (next: MusicSortKey) => {
    const nextDir: SortDir = sortKey === next ? (sortDir === 'asc' ? 'desc' : 'asc') : 'asc';
    setSortKey(next);
    setSortDir(nextDir);
    onSortChange?.({ key: next, dir: nextDir });
  };

  const sourceList = showFavoritesOnly ? favoriteTracks : tracks;

  const sorted = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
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
  }, [sourceList, searchQuery, sortKey, sortDir]);

  useEffect(() => {
    if (restoredScrollRef.current || !wrapRef.current || initialScrollTop <= 0) return;
    wrapRef.current.scrollTop = initialScrollTop;
    restoredScrollRef.current = true;
  }, [initialScrollTop, sorted.length]);

  const SortIcon = ({ col }: { col: MusicSortKey }) =>
    sortKey !== col ? <ArrowUpDown size={14} opacity={0.5} /> : sortDir === 'asc' ? <ArrowUp size={14} /> : <ArrowDown size={14} />;

  const handleTrackClick = (track: HumTrack) => {
    if (humPlayer.currentTrack?.video_id === track.video_id) {
      void humPlayer.togglePlay();
    } else {
      void humPlayer.playTrack(track, sorted);
    }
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

  return (
    <div
      className="lite-table-wrap"
      ref={wrapRef}
      onScroll={(e) => onScrollChange?.(e.currentTarget.scrollTop)}
    >
      <table className="lite-table">
        <thead>
          <tr>
            {visibleCols.map((col) => {
              const sortable = col.sortable && col.id !== 'actions';
              const sKey = col.id as MusicSortKey;
              return (
                <th
                  key={col.id}
                  className={`${col.className}${overColId === col.id ? ' is-drag-over' : ''}`}
                  {...getHeaderDragProps(col.id)}
                >
                  <div
                    className={`lite-th-inner${lockColumns ? ' is-locked' : ''}`}
                    title={lockColumns ? 'Колонки зафиксированы в настройках' : 'Перетащите заголовок, чтобы поменять порядок колонок'}
                  >
                    {!lockColumns && <GripVertical size={13} className="lite-th-grip" aria-hidden="true" />}
                    {sortable ? (
                      <button
                        type="button"
                        className={`lite-th-btn${sortKey === sKey ? ' active' : ''}`}
                        onClick={() => toggleSort(sKey)}
                      >
                        <span>{col.label}</span>
                        <SortIcon col={sKey} />
                      </button>
                    ) : (
                      <span>{col.label}</span>
                    )}
                  </div>
                </th>
              );
            })}
          </tr>
        </thead>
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
                onClick={() => handleTrackClick(track)}
              >
                {visibleCols.map((col) => {
                  switch (col.id) {
                    case 'title':
                      return (
                        <td key={col.id} className={col.className}>
                          <div className="lite-cell-media">
                            <LitePoster posterUrl={track.cover_url} title={track.title} kind="audio" size="square" />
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
                              onClick={() => handleTrackClick(track)}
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
    </div>
  );
};
