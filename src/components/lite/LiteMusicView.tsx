import React, { useMemo, useState } from 'react';
import {
  Play,
  Pause,
  FileText,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  RefreshCw,
  GripVertical,
} from 'lucide-react';
import type { HumTrack } from '../../types/hum';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import type { LiteColumnDef } from './liteColumnConfig';
import { LitePoster } from './LitePoster';
import { useLiteColDrag } from './useLiteColDrag';

type MusicSortKey = 'title' | 'artist' | 'duration';
type SortDir = 'asc' | 'desc';

interface LiteMusicViewProps {
  tracks: HumTrack[];
  columns: LiteColumnDef[];
  busy: boolean;
  error: string | null;
  searchQuery: string;
  humPlayer: HumPlayerController;
  lyricsTrackId: string | null;
  onToggleLyrics: (track: HumTrack) => void;
  onReorderColumn: (fromId: string, toId: string) => void;
  onRefresh: () => void;
}

export const LiteMusicView: React.FC<LiteMusicViewProps> = ({
  tracks,
  columns,
  busy,
  error,
  searchQuery,
  humPlayer,
  lyricsTrackId,
  onToggleLyrics,
  onReorderColumn,
  onRefresh,
}) => {
  const [sortKey, setSortKey] = useState<MusicSortKey>('title');
  const [sortDir, setSortDir] = useState<SortDir>('asc');
  const { overColId, getHeaderDragProps } = useLiteColDrag(onReorderColumn);

  const visibleCols = useMemo(() => columns.filter((c) => c.visible || c.locked), [columns]);

  const toggleSort = (next: MusicSortKey) => {
    if (sortKey === next) setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
    else {
      setSortKey(next);
      setSortDir('asc');
    }
  };

  const sorted = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const list = q
      ? tracks.filter(
          (t) =>
            (t.title || '').toLowerCase().includes(q) ||
            (t.artist || '').toLowerCase().includes(q)
        )
      : tracks;
    const mult = sortDir === 'asc' ? 1 : -1;
    return [...list].sort((a, b) => {
      if (sortKey === 'title') return (a.title || '').localeCompare(b.title || '', 'ru') * mult;
      if (sortKey === 'artist') return (a.artist || '').localeCompare(b.artist || '', 'ru') * mult;
      return ((a.duration_sec || 0) - (b.duration_sec || 0)) * mult;
    });
  }, [tracks, searchQuery, sortKey, sortDir]);

  const SortIcon = ({ col }: { col: MusicSortKey }) =>
    sortKey !== col ? <ArrowUpDown size={14} opacity={0.5} /> : sortDir === 'asc' ? <ArrowUp size={14} /> : <ArrowDown size={14} />;

  const handleTrackClick = (track: HumTrack) => {
    if (humPlayer.currentTrack?.video_id === track.video_id) {
      void humPlayer.togglePlay();
    } else {
      void humPlayer.playTrack(track, sorted);
    }
  };

  if (busy && sorted.length === 0) {
    return <div className="lite-empty">Загружаем популярную музыку…</div>;
  }

  if (sorted.length === 0) {
    return (
      <div className="lite-empty">
        <p>{error || 'Треки пока не загружены. Попробуйте выбрать подборку выше или нажать «Загрузить музыку».'}</p>
        <button type="button" className="lite-btn lite-btn-play lite-btn-lg" onClick={onRefresh}>
          <RefreshCw size={17} />
          <span>Загрузить музыку</span>
        </button>
      </div>
    );
  }

  return (
    <div className="lite-table-wrap">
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
                  <div className="lite-th-inner" title="Перетащите заголовок, чтобы поменять порядок колонок">
                    <GripVertical size={13} className="lite-th-grip" aria-hidden="true" />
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
                              <span className="lite-row-title">{track.title}</span>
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
