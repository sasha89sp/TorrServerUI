import React, { useMemo, useState } from 'react';
import {
  Play,
  Pause,
  ArrowUpDown,
  ArrowUp,
  ArrowDown,
  RefreshCw,
} from 'lucide-react';
import type { HumTrack } from '../../types/hum';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import { LitePoster } from './LitePoster';

type MusicSortKey = 'title' | 'artist' | 'duration';
type SortDir = 'asc' | 'desc';

interface LiteMusicViewProps {
  tracks: HumTrack[];
  busy: boolean;
  error: string | null;
  searchQuery: string;
  humPlayer: HumPlayerController;
  onRefresh: () => void;
}

export const LiteMusicView: React.FC<LiteMusicViewProps> = ({
  tracks,
  busy,
  error,
  searchQuery,
  humPlayer,
  onRefresh,
}) => {
  const [sortKey, setSortKey] = useState<MusicSortKey>('title');
  const [sortDir, setSortDir] = useState<SortDir>('asc');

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
        <p>{error || 'Треки пока не загружены. Попробуйте выбрать подборку выше или нажать «Обновить».'}</p>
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
            <th className="col-title">
              <button type="button" className={`lite-th-btn${sortKey === 'title' ? ' active' : ''}`} onClick={() => toggleSort('title')}>
                <span>Трек</span>
                <SortIcon col="title" />
              </button>
            </th>
            <th className="col-artist">
              <button type="button" className={`lite-th-btn${sortKey === 'artist' ? ' active' : ''}`} onClick={() => toggleSort('artist')}>
                <span>Исполнитель</span>
                <SortIcon col="artist" />
              </button>
            </th>
            <th className="col-size">
              <button type="button" className={`lite-th-btn${sortKey === 'duration' ? ' active' : ''}`} onClick={() => toggleSort('duration')}>
                <span>Время</span>
                <SortIcon col="duration" />
              </button>
            </th>
            <th className="col-actions-compact">Действия</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((track) => {
            const isCurrent = humPlayer.currentTrack?.video_id === track.video_id;
            const isPlayingThis = isCurrent && humPlayer.isPlaying;
            return (
              <tr
                key={track.video_id}
                className={isPlayingThis ? 'is-playing' : undefined}
                onClick={() => handleTrackClick(track)}
              >
                <td className="col-title">
                  <div className="lite-cell-media">
                    <LitePoster posterUrl={track.cover_url} title={track.title} kind="audio" size="square" />
                    <div className="lite-cell-text">
                      <span className="lite-row-title">{track.title}</span>
                      {track.album && <span className="lite-cell-desc">{track.album}</span>}
                    </div>
                  </div>
                </td>
                <td className="col-artist">
                  <span className="lite-val-bold">{track.artist || '—'}</span>
                </td>
                <td className="col-size">
                  <span className="lite-badge lite-badge-size">{track.duration || '—'}</span>
                </td>
                <td className="col-actions-compact" onClick={(e) => e.stopPropagation()}>
                  <button
                    type="button"
                    className={`lite-btn lite-btn-play${isPlayingThis ? ' active' : ''}`}
                    onClick={() => handleTrackClick(track)}
                  >
                    {isPlayingThis ? <Pause size={16} /> : <Play size={16} />}
                    <span>{isPlayingThis ? 'Пауза' : 'Слушать'}</span>
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
