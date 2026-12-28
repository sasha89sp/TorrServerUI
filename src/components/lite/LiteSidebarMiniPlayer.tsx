import React from 'react';
import { Play, Pause, SkipBack, SkipForward, Square } from 'lucide-react';
import type { HumPlayerController } from '../../hooks/useHumPlayer';
import { LitePoster } from './LitePoster';

interface LiteSidebarMiniPlayerProps {
  humPlayer: HumPlayerController;
  onOpenMusic: () => void;
}

export const LiteSidebarMiniPlayer: React.FC<LiteSidebarMiniPlayerProps> = ({
  humPlayer,
  onOpenMusic,
}) => {
  const track = humPlayer.currentTrack;
  if (!track) return null;

  const pct =
    humPlayer.durationSec > 0
      ? Math.max(0, Math.min(100, (humPlayer.progressSec / humPlayer.durationSec) * 100))
      : 0;

  return (
    <div className="lite-side-player" aria-label="Мини-плеер музыки">
      <button
        type="button"
        className="lite-side-player-head"
        onClick={onOpenMusic}
        title="Открыть раздел «Музыка»"
      >
        <LitePoster posterUrl={track.cover_url} title={track.title} kind="audio" size="square" />
        <div className="lite-side-player-meta">
          <strong>{track.title}</strong>
          <span>{track.artist || (humPlayer.loadingStream ? 'Подготовка…' : 'Hum')}</span>
        </div>
      </button>

      <div className="lite-side-player-bar">
        <div className="lite-side-player-fill" style={{ width: `${pct}%` }} />
      </div>

      <div className="lite-side-player-btns">
        <button
          type="button"
          className="lite-side-ctrl"
          onClick={() => void humPlayer.prevTrack()}
          aria-label="Предыдущий трек"
        >
          <SkipBack size={16} />
        </button>
        <button
          type="button"
          className="lite-side-ctrl main"
          onClick={() => void humPlayer.togglePlay()}
          aria-label={humPlayer.isPlaying ? 'Пауза' : 'Играть'}
        >
          {humPlayer.isPlaying ? <Pause size={17} /> : <Play size={17} />}
        </button>
        <button
          type="button"
          className="lite-side-ctrl"
          onClick={() => void humPlayer.nextTrack()}
          aria-label="Следующий трек"
        >
          <SkipForward size={16} />
        </button>
        <button
          type="button"
          className="lite-side-ctrl"
          onClick={() => void humPlayer.stop()}
          aria-label="Остановить"
        >
          <Square size={14} />
        </button>
      </div>
    </div>
  );
};
