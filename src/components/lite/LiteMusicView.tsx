import React from 'react';
import { Play, Pause, SkipBack, SkipForward, Volume2, Square, RefreshCw } from 'lucide-react';
import type { MediaRow } from '../../types/argus';
import { LitePoster } from './LitePoster';

export interface LiteMusicDeckProps {
  currentTrack: MediaRow | null;
  isPlaying: boolean;
  isResolving: boolean;
  progressSec: number;
  durationSec: number;
  volume: number;
  togglePlay: () => void;
  prevTrack: () => void;
  nextTrack: () => void;
  seek: (sec: number) => void;
  setVolume: (v: number) => void;
  stop: () => void;
}

interface LiteMusicViewProps {
  rows: MediaRow[];
  busy: boolean;
  searchQuery: string;
  deck: LiteMusicDeckProps;
  onPlayTrack: (row: MediaRow) => void;
  onRefresh: () => void;
}

function fmtSec(sec: number): string {
  const s = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, '0')}`;
}

export const LiteMusicView: React.FC<LiteMusicViewProps> = ({
  rows,
  busy,
  searchQuery,
  deck,
  onPlayTrack,
  onRefresh,
}) => {
  const q = searchQuery.trim().toLowerCase();
  const filtered = q
    ? rows.filter(
        (r) =>
          (r.title || '').toLowerCase().includes(q) ||
          (r.artist || '').toLowerCase().includes(q)
      )
    : rows;

  return (
    <div className="lite-music-wrap">
      <div className="lite-list-scroll">
        {busy && filtered.length === 0 ? (
          <div className="lite-empty">Загружаем подборку музыки…</div>
        ) : filtered.length === 0 ? (
          <div className="lite-empty">
            <p>Список треков пока пуст.</p>
            <button
              type="button"
              className="lite-btn lite-btn-play lite-btn-lg"
              onClick={onRefresh}
            >
              <RefreshCw size={17} />
              <span>Загрузить музыку</span>
            </button>
          </div>
        ) : (
          filtered.map((track) => {
            const isCurrent =
              Boolean(deck.currentTrack) && deck.currentTrack!.id === track.id;
            const isPlayingThis = isCurrent && deck.isPlaying;
            return (
              <article
                key={track.id}
                className={`lite-row${isPlayingThis ? ' is-playing' : ''}`}
                onClick={() => onPlayTrack(track)}
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onPlayTrack(track);
                  }
                }}
              >
                <LitePoster
                  posterUrl={track.poster_url}
                  title={track.title}
                  tint={track.poster_tint}
                  kind="audio"
                  size="square"
                />
                <div className="lite-row-info">
                  <div className="lite-row-title-line">
                    <span className="lite-row-title">{track.title}</span>
                  </div>
                  <div className="lite-row-meta">
                    {track.artist && (
                      <span className="lite-music-artist">{track.artist}</span>
                    )}
                    {track.duration && (
                      <span className="lite-badge lite-badge-size">{track.duration}</span>
                    )}
                  </div>
                </div>
                <div className="lite-row-actions" onClick={(e) => e.stopPropagation()}>
                  <button
                    type="button"
                    className={`lite-btn lite-btn-play${isPlayingThis ? ' active' : ''}`}
                    onClick={() => onPlayTrack(track)}
                  >
                    {isPlayingThis ? <Pause size={17} /> : <Play size={17} />}
                    <span>{isPlayingThis ? 'Пауза' : 'Слушать'}</span>
                  </button>
                </div>
              </article>
            );
          })
        )}
      </div>

      {deck.currentTrack && (
        <div className="lite-audio-bar" aria-label="Управление музыкой">
          <div className="lite-audio-info">
            <LitePoster
              posterUrl={deck.currentTrack.poster_url}
              title={deck.currentTrack.title}
              tint={deck.currentTrack.poster_tint}
              kind="audio"
              size="square"
            />
            <div className="lite-audio-text">
              <strong>{deck.currentTrack.title}</strong>
              <span>{deck.currentTrack.artist || (deck.isResolving ? 'Подготовка…' : 'Музыка')}</span>
            </div>
          </div>

          <div className="lite-audio-center">
            <div className="lite-audio-controls">
              <button type="button" className="lite-audio-btn" onClick={deck.prevTrack} aria-label="Предыдущий трек">
                <SkipBack size={20} />
              </button>
              <button type="button" className="lite-audio-btn main" onClick={deck.togglePlay} aria-label={deck.isPlaying ? 'Пауза' : 'Воспроизвести'}>
                {deck.isPlaying ? <Pause size={22} /> : <Play size={22} />}
              </button>
              <button type="button" className="lite-audio-btn" onClick={deck.nextTrack} aria-label="Следующий трек">
                <SkipForward size={20} />
              </button>
              <button type="button" className="lite-audio-btn" onClick={deck.stop} aria-label="Остановить">
                <Square size={16} />
              </button>
            </div>
            <div className="lite-audio-seek">
              <span>{fmtSec(deck.progressSec)}</span>
              <input
                type="range"
                min={0}
                max={Math.max(1, Math.floor(deck.durationSec || 1))}
                value={Math.min(Math.floor(deck.progressSec || 0), Math.max(1, Math.floor(deck.durationSec || 1)))}
                onChange={(e) => deck.seek(Number(e.target.value))}
                aria-label="Позиция трека"
              />
              <span>{fmtSec(deck.durationSec)}</span>
            </div>
          </div>

          <div className="lite-audio-vol">
            <Volume2 size={18} />
            <input
              type="range"
              min={0}
              max={1}
              step={0.02}
              value={deck.volume}
              onChange={(e) => deck.setVolume(Number(e.target.value))}
              aria-label="Громкость"
            />
          </div>
        </div>
      )}
    </div>
  );
};
